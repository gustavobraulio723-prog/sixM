'use strict';
// Launcher: conecta o .exe do jogo e entra no modo online.
const fs = require('fs');
const net = require('net');
const { spawn } = require('child_process');
const { safeJoin } = require('./downloader');

function sanitizePlayer(name) {
  const clean = String(name || '').replace(/[^\p{L}\p{N}_\- ]/gu, '').trim().slice(0, 20);
  return clean.length >= 3 ? clean : null;
}

function buildArgs(template, { host, port, player }) {
  return template.map((a) =>
    String(a).replace(/\{host\}/g, host).replace(/\{port\}/g, String(port)).replace(/\{player\}/g, player)
  );
}

// Abre o executável do jogo já apontando para o servidor online.
function launchGame({ installDir, manifest, server, launchArgs, player }) {
  const name = sanitizePlayer(player);
  if (!name) throw new Error('Nome de jogador inválido (3 a 20 letras, números, espaço, - ou _)');
  const exe = safeJoin(installDir, manifest.executable);
  if (!fs.existsSync(exe)) throw new Error('Executável do jogo não encontrado. Use "Reparar".');

  const args = buildArgs(launchArgs, { host: server.host, port: server.port, player: name });
  return new Promise((resolve, reject) => {
    const child = spawn(exe, args, { cwd: installDir, detached: true, stdio: 'ignore', shell: false });
    child.once('error', (e) => reject(new Error(`Não foi possível abrir o jogo: ${e.message}`)));
    child.once('spawn', () => {
      child.unref();
      resolve({ pid: child.pid });
    });
  });
}

// Testa se o servidor online responde (TCP) e mede o ping.
function pingServer(host, port, timeout = 3000) {
  return new Promise((resolve) => {
    const t0 = Date.now();
    const sock = net.connect({ host, port });
    const finish = (online) => {
      sock.destroy();
      resolve({ online, ms: online ? Date.now() - t0 : null });
    };
    sock.setTimeout(timeout, () => finish(false));
    sock.once('connect', () => finish(true));
    sock.once('error', () => finish(false));
  });
}

module.exports = { launchGame, pingServer, sanitizePlayer, buildArgs };
