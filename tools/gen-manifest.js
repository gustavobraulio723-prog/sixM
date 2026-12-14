#!/usr/bin/env node
'use strict';
// Gera o manifest.json a partir de uma pasta com os arquivos do jogo.
// Uso: node tools/gen-manifest.js <pasta-do-jogo> <baseUrl> <versao> <executavel> > manifest.json
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const [dir, baseUrl, version, executable] = process.argv.slice(2);
if (!dir || !baseUrl || !version || !executable) {
  console.error('Uso: node tools/gen-manifest.js <pasta> <baseUrl> <versao> <executavel> > manifest.json');
  process.exit(1);
}

function walk(root, rel = '') {
  const out = [];
  for (const e of fs.readdirSync(path.join(root, rel), { withFileTypes: true })) {
    const r = rel ? `${rel}/${e.name}` : e.name;
    if (e.isDirectory()) out.push(...walk(root, r));
    else if (e.isFile()) out.push(r);
  }
  return out;
}

function hash(file) {
  const h = crypto.createHash('sha256');
  const fd = fs.openSync(file, 'r');
  const buf = Buffer.alloc(1 << 20);
  let n;
  while ((n = fs.readSync(fd, buf, 0, buf.length, null)) > 0) h.update(buf.subarray(0, n));
  fs.closeSync(fd);
  return h.digest('hex');
}

const root = path.resolve(dir);
const files = walk(root).sort().map((p) => {
  const full = path.join(root, p);
  return { path: p, size: fs.statSync(full).size, sha256: hash(full) };
});
if (!files.some((f) => f.path === executable)) {
  console.error(`Executável "${executable}" não encontrado em ${root}`);
  process.exit(1);
}
process.stdout.write(JSON.stringify({ version, executable, baseUrl, files }, null, 2) + '\n');
