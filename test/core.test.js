'use strict';
const test = require('node:test');
const assert = require('node:assert');
const http = require('http');
const fs = require('fs');
const os = require('os');
const path = require('path');
const crypto = require('crypto');
const dl = require('../src/core/downloader');
const game = require('../src/core/game');

const sha = (b) => crypto.createHash('sha256').update(b).digest('hex');

function startServer(files, opts = {}) {
  let hits = [];
  const srv = http.createServer((req, res) => {
    const name = decodeURIComponent(req.url.slice(1));
    const body = files[name];
    hits.push({ name, range: req.headers.range });
    if (!body) { res.writeHead(404); return res.end(); }
    const m = /bytes=(\d+)-/.exec(req.headers.range || '');
    if (m && !opts.ignoreRange) {
      const start = Number(m[1]);
      res.writeHead(206, { 'Content-Length': body.length - start });
      return res.end(body.subarray(start));
    }
    res.writeHead(200, { 'Content-Length': body.length });
    res.end(body);
  });
  return new Promise((r) => srv.listen(0, '127.0.0.1', () => r({ srv, port: srv.address().port, hits: () => hits })));
}

function makeManifest(port, files, extra = {}) {
  return {
    version: '1.0.0',
    executable: 'game.exe',
    baseUrl: `http://127.0.0.1:${port}/`,
    files: Object.entries(files).map(([p, b]) => ({ path: p, size: b.length, sha256: sha(b) })),
    ...extra,
  };
}

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'leonida-'));
const content = {
  'game.exe': crypto.randomBytes(300000),
  'data/pack.bin': crypto.randomBytes(500000),
  'data/sub dir/a.txt': Buffer.from('olá mundo'),
};

test('instala, verifica status e pula arquivos já íntegros', async () => {
  const { srv, port, hits } = await startServer(content);
  const dir = tmp();
  const m = makeManifest(port, content);
  assert.equal(await dl.checkStatus(m, dir), 'not_installed');
  const events = [];
  const r = await dl.install(m, dir, { onProgress: (p) => events.push(p.phase) });
  assert.equal(r.downloaded, 3);
  assert.ok(events.includes('downloading') && events.includes('done'));
  assert.equal(fs.readFileSync(path.join(dir, 'data/sub dir/a.txt'), 'utf8'), 'olá mundo');
  assert.equal(await dl.checkStatus(m, dir), 'ready');
  const before = hits().length;
  const r2 = await dl.install(m, dir);
  assert.equal(r2.downloaded, 0);
  assert.equal(hits().length, before);
  assert.equal(await dl.checkStatus({ ...m, version: '2.0.0' }, dir), 'update');
  fs.writeFileSync(path.join(dir, 'game.exe'), 'x');
  assert.equal(await dl.checkStatus(m, dir), 'repair');
  const r3 = await dl.install(m, dir); // reparo
  assert.equal(r3.downloaded, 1);
  srv.close();
});

test('retoma download parcial com Range', async () => {
  const { srv, port, hits } = await startServer(content);
  const dir = tmp();
  const m = makeManifest(port, content);
  fs.mkdirSync(path.join(dir, 'data'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'data/pack.bin.part'), content['data/pack.bin'].subarray(0, 200000));
  await dl.install(m, dir);
  assert.ok(hits().some((h) => h.name === 'data/pack.bin' && h.range === 'bytes=200000-'));
  assert.deepEqual(fs.readFileSync(path.join(dir, 'data/pack.bin')), content['data/pack.bin']);
  srv.close();
});

test('recomeça se o servidor ignora Range', async () => {
  const { srv, port } = await startServer(content, { ignoreRange: true });
  const dir = tmp();
  const m = makeManifest(port, content);
  fs.mkdirSync(path.join(dir, 'data'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'data/pack.bin.part'), content['data/pack.bin'].subarray(0, 1000));
  await dl.install(m, dir);
  assert.deepEqual(fs.readFileSync(path.join(dir, 'data/pack.bin')), content['data/pack.bin']);
  srv.close();
});

test('rejeita arquivo adulterado (hash)', async () => {
  const bad = { ...content, 'game.exe': Buffer.from('trocado!') };
  const { srv, port } = await startServer(bad);
  const dir = tmp();
  const m = makeManifest(port, content); // manifest espera o original
  await assert.rejects(() => dl.install(m, dir), /Hash incorreto|Tamanho incorreto/);
  assert.ok(!fs.existsSync(path.join(dir, 'game.exe')));
  srv.close();
});

test('bloqueia path traversal e caminho absoluto no manifest', () => {
  const base = { version: '1', baseUrl: 'https://x.com/', executable: 'game.exe' };
  const f = (p) => ({ path: p, size: 1, sha256: 'a'.repeat(64) });
  assert.throws(() => dl.validateManifest({ ...base, files: [f('game.exe'), f('../evil.dll')] }), /fora/);
  assert.throws(() => dl.validateManifest({ ...base, files: [f('game.exe'), f('/etc/passwd')] }));
  assert.throws(() => dl.validateManifest({ ...base, files: [f('a.exe')] }), /executable/);
  assert.throws(() => dl.validateManifest({ ...base, baseUrl: 'http://evil.com/', files: [f('game.exe')] }), /HTTPS/);
  assert.ok(dl.validateManifest({ ...base, files: [f('game.exe')] }));
});

test('cancelamento mantém o .part para retomar', async () => {
  const big = { 'game.exe': crypto.randomBytes(5 * 1024 * 1024) };
  const { srv, port } = await startServer(big);
  const dir = tmp();
  const m = makeManifest(port, big);
  const ctl = new AbortController();
  await assert.rejects(
    () => dl.install(m, dir, { signal: ctl.signal, onProgress: (p) => p.phase === 'downloading' && ctl.abort() }),
    (e) => e.name === 'CancelError'
  );
  assert.equal(await dl.checkStatus(m, dir), 'not_installed');
  await dl.install(m, dir);
  assert.equal(await dl.checkStatus(m, dir), 'ready');
  srv.close();
});

test('ping do servidor e argumentos de launch', async () => {
  const { srv, port } = await startServer({});
  const up = await game.pingServer('127.0.0.1', port);
  assert.equal(up.online, true);
  srv.close();
  const down = await game.pingServer('127.0.0.1', port, 500);
  assert.equal(down.online, false);
  assert.deepEqual(
    game.buildArgs(['-online', '-connect', '{host}:{port}', '-name', '{player}'], { host: 'h', port: 1, player: 'Ana' }),
    ['-online', '-connect', 'h:1', '-name', 'Ana']
  );
  assert.equal(game.sanitizePlayer('ab'), null);
  assert.equal(game.sanitizePlayer('Jo$ão;rm'), 'Joãorm');
});

test('launchGame abre o exe com argumentos do modo online', async () => {
  if (process.platform === 'win32') return;
  const dir = tmp();
  const out = path.join(dir, 'args.txt');
  const exe = path.join(dir, 'game.exe');
  fs.writeFileSync(exe, `#!/bin/sh\necho "$@" > "${out}"\n`, { mode: 0o755 });
  await game.launchGame({
    installDir: dir,
    manifest: { executable: 'game.exe' },
    server: { host: '10.0.0.5', port: 30120 },
    launchArgs: ['-online', '-connect', '{host}:{port}', '-name', '{player}'],
    player: 'Brau',
  });
  for (let i = 0; i < 30 && !fs.existsSync(out); i++) await new Promise((r) => setTimeout(r, 100));
  assert.equal(fs.readFileSync(out, 'utf8').trim(), '-online -connect 10.0.0.5:30120 -name Brau');
});
