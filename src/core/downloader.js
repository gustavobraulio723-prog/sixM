'use strict';
// Sistema de download: manifest -> verificação -> download com resume -> sha256.
const fs = require('fs');
const fsp = fs.promises;
const path = require('path');
const crypto = require('crypto');
const http = require('http');
const https = require('https');
const { URL } = require('url');

const STATE_FILE = '.leonida-state.json';
const MAX_REDIRECTS = 5;

class CancelError extends Error {
  constructor() {
    super('Download cancelado');
    this.name = 'CancelError';
  }
}

// ---------- utilidades ----------

function safeJoin(root, rel) {
  if (typeof rel !== 'string' || !rel || rel.includes('\0')) {
    throw new Error('Caminho inválido no manifest');
  }
  const base = path.resolve(root);
  const full = path.resolve(base, rel);
  if (full !== base && !full.startsWith(base + path.sep)) {
    throw new Error(`Caminho fora da pasta de instalação: ${rel}`);
  }
  return full;
}

function isLocalHost(h) {
  return h === 'localhost' || h === '127.0.0.1' || h === '[::1]' || h === '::1';
}

function assertAllowedUrl(u) {
  const url = new URL(u);
  if (url.protocol === 'https:') return url;
  if (url.protocol === 'http:' && isLocalHost(url.hostname)) return url;
  throw new Error('Somente HTTPS é permitido (HTTP apenas em localhost para testes)');
}

function validateManifest(m) {
  if (!m || typeof m !== 'object') throw new Error('Manifest inválido');
  if (typeof m.version !== 'string' || !m.version) throw new Error('Manifest sem "version"');
  if (typeof m.executable !== 'string' || !m.executable) throw new Error('Manifest sem "executable"');
  if (typeof m.baseUrl !== 'string') throw new Error('Manifest sem "baseUrl"');
  assertAllowedUrl(m.baseUrl);
  if (!Array.isArray(m.files) || m.files.length === 0) throw new Error('Manifest sem "files"');
  const seen = new Set();
  for (const f of m.files) {
    if (!f || typeof f.path !== 'string') throw new Error('Arquivo sem "path" no manifest');
    if (!Number.isInteger(f.size) || f.size < 0) throw new Error(`Tamanho inválido: ${f.path}`);
    if (typeof f.sha256 !== 'string' || !/^[a-f0-9]{64}$/i.test(f.sha256)) {
      throw new Error(`sha256 inválido: ${f.path}`);
    }
    // valida contra traversal (o root é fictício, só valida a forma)
    safeJoin('/__root__', f.path);
    if (path.isAbsolute(f.path)) throw new Error(`Caminho absoluto no manifest: ${f.path}`);
    if (seen.has(f.path)) throw new Error(`Arquivo duplicado no manifest: ${f.path}`);
    seen.add(f.path);
  }
  if (!seen.has(m.executable)) throw new Error('O "executable" precisa estar na lista de "files"');
  return m;
}

function fileUrl(baseUrl, rel) {
  const base = baseUrl.endsWith('/') ? baseUrl : baseUrl + '/';
  return new URL(rel.split('/').map(encodeURIComponent).join('/'), base).toString();
}

// ---------- HTTP ----------

function httpGet(urlStr, { headers = {}, signal, timeout = 20000 } = {}, redirects = 0) {
  return new Promise((resolve, reject) => {
    if (signal && signal.aborted) return reject(new CancelError());
    let url;
    try {
      url = assertAllowedUrl(urlStr);
    } catch (e) {
      return reject(e);
    }
    const lib = url.protocol === 'https:' ? https : http;
    const req = lib.get(url, { headers: { 'User-Agent': 'LeonidaVI-Launcher', ...headers } }, (res) => {
      if ([301, 302, 303, 307, 308].includes(res.statusCode) && res.headers.location) {
        res.resume();
        if (redirects >= MAX_REDIRECTS) return reject(new Error('Redirecionamentos demais'));
        const next = new URL(res.headers.location, url).toString();
        return resolve(httpGet(next, { headers, signal, timeout }, redirects + 1));
      }
      resolve(res);
    });
    req.setTimeout(timeout, () => req.destroy(new Error('Tempo esgotado na conexão')));
    req.on('error', reject);
    if (signal) {
      signal.addEventListener('abort', () => req.destroy(new CancelError()), { once: true });
    }
  });
}

async function fetchJson(urlStr, opts = {}) {
  const res = await httpGet(urlStr, opts);
  if (res.statusCode !== 200) {
    res.resume();
    throw new Error(`Falha ao buscar manifest (HTTP ${res.statusCode})`);
  }
  const chunks = [];
  let total = 0;
  for await (const c of res) {
    total += c.length;
    if (total > 5 * 1024 * 1024) throw new Error('Manifest grande demais');
    chunks.push(c);
  }
  try {
    return JSON.parse(Buffer.concat(chunks).toString('utf8'));
  } catch {
    throw new Error('Manifest não é um JSON válido');
  }
}

// ---------- hash ----------

function sha256File(file, signal) {
  return new Promise((resolve, reject) => {
    const h = crypto.createHash('sha256');
    const s = fs.createReadStream(file);
    s.on('data', (d) => {
      if (signal && signal.aborted) {
        s.destroy();
        return reject(new CancelError());
      }
      h.update(d);
    });
    s.on('error', reject);
    s.on('end', () => resolve(h.digest('hex')));
  });
}

async function statSize(file) {
  try {
    const st = await fsp.stat(file);
    return st.isFile() ? st.size : -1;
  } catch {
    return -1;
  }
}

// ---------- download de um arquivo (com resume) ----------

async function downloadFile(url, dest, { size, sha256, onBytes, signal }) {
  const part = dest + '.part';
  await fsp.mkdir(path.dirname(dest), { recursive: true });

  let have = Math.max(await statSize(part), 0);
  if (have > size) {
    await fsp.rm(part, { force: true });
    have = 0;
  }

  if (have < size || size === 0) {
    const headers = have > 0 ? { Range: `bytes=${have}-` } : {};
    const res = await httpGet(url, { headers, signal });
    if (res.statusCode === 416) {
      res.resume();
      await fsp.rm(part, { force: true });
      throw new Error('Servidor recusou o resume; tentando de novo do zero');
    }
    if (res.statusCode !== 200 && res.statusCode !== 206) {
      res.resume();
      throw new Error(`HTTP ${res.statusCode} ao baixar ${url}`);
    }
    let flags = 'a';
    if (res.statusCode === 200) {
      // servidor ignorou o Range: recomeça
      have = 0;
      flags = 'w';
    }
    if (onBytes && have > 0) onBytes(have, true);
    const out = fs.createWriteStream(part, { flags });
    try {
      await new Promise((resolve, reject) => {
        res.on('data', (c) => {
          if (signal && signal.aborted) {
            res.destroy(new CancelError());
            return;
          }
          if (onBytes) onBytes(c.length, false);
        });
        res.on('error', reject);
        res.on('aborted', () => reject(new Error('Conexão interrompida')));
        out.on('error', reject);
        out.on('finish', resolve);
        res.pipe(out);
      });
    } catch (e) {
      out.destroy();
      throw e;
    }
  }

  const finalSize = await statSize(part);
  if (finalSize !== size) {
    throw new Error(`Tamanho incorreto em ${path.basename(dest)} (${finalSize} != ${size})`);
  }
  const got = await sha256File(part, signal);
  if (got.toLowerCase() !== sha256.toLowerCase()) {
    await fsp.rm(part, { force: true });
    throw new Error(`Hash incorreto em ${path.basename(dest)} (arquivo corrompido ou adulterado)`);
  }
  await fsp.rm(dest, { force: true });
  await fsp.rename(part, dest);
}

// ---------- estado ----------

async function readState(installDir) {
  try {
    return JSON.parse(await fsp.readFile(path.join(installDir, STATE_FILE), 'utf8'));
  } catch {
    return null;
  }
}

async function writeState(installDir, state) {
  await fsp.mkdir(installDir, { recursive: true });
  await fsp.writeFile(path.join(installDir, STATE_FILE), JSON.stringify(state, null, 2));
}

// Checagem rápida (só tamanhos): not_installed | update | repair | ready
async function checkStatus(manifest, installDir) {
  const state = await readState(installDir);
  if (!state) return 'not_installed';
  if (state.version !== manifest.version) return 'update';
  for (const f of manifest.files) {
    if ((await statSize(safeJoin(installDir, f.path))) !== f.size) return 'repair';
  }
  return 'ready';
}

// ---------- instalação / atualização / reparo ----------

async function install(manifest, installDir, { onProgress = () => {}, signal } = {}) {
  validateManifest(manifest);
  await fsp.mkdir(installDir, { recursive: true });
  const fileCount = manifest.files.length;

  // 1) verificação: descobre o que falta
  const todo = [];
  for (let i = 0; i < fileCount; i++) {
    if (signal && signal.aborted) throw new CancelError();
    const f = manifest.files[i];
    const dest = safeJoin(installDir, f.path);
    onProgress({ phase: 'verifying', file: f.path, fileIndex: i + 1, fileCount, done: 0, total: 0, speed: 0 });
    let ok = false;
    if ((await statSize(dest)) === f.size) {
      ok = (await sha256File(dest, signal)).toLowerCase() === f.sha256.toLowerCase();
    }
    if (!ok) todo.push(f);
  }

  // 2) download
  const total = todo.reduce((a, f) => a + f.size, 0);
  let done = 0;
  const started = Date.now();
  let lastEmit = 0;
  const emit = (file, idx, force) => {
    const now = Date.now();
    if (!force && now - lastEmit < 100) return;
    lastEmit = now;
    const secs = Math.max((now - started) / 1000, 0.001);
    onProgress({ phase: 'downloading', file, fileIndex: idx, fileCount: todo.length, done, total, speed: done / secs });
  };

  for (let i = 0; i < todo.length; i++) {
    const f = todo[i];
    const dest = safeJoin(installDir, f.path);
    const url = fileUrl(manifest.baseUrl, f.path);
    let attempt = 0;
    for (;;) {
      attempt++;
      let counted = 0;
      try {
        await downloadFile(url, dest, {
          size: f.size,
          sha256: f.sha256,
          signal,
          onBytes: (n, isResume) => {
            done += n;
            counted += n;
            emit(f.path, i + 1, isResume);
          },
        });
        break;
      } catch (e) {
        done -= counted; // desfaz a contagem; o resume recontará
        if (e instanceof CancelError || (signal && signal.aborted)) throw new CancelError();
        if (attempt >= 3) throw e;
        await new Promise((r) => setTimeout(r, 1000 * attempt));
      }
    }
    emit(f.path, i + 1, true);
  }

  await writeState(installDir, { version: manifest.version, installedAt: new Date().toISOString() });
  onProgress({ phase: 'done', file: '', fileIndex: todo.length, fileCount: todo.length, done: total, total, speed: 0 });
  return { downloaded: todo.length, bytes: total };
}

module.exports = {
  CancelError,
  STATE_FILE,
  safeJoin,
  validateManifest,
  fetchJson,
  fileUrl,
  sha256File,
  checkStatus,
  install,
  readState,
};
