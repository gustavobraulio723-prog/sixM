'use strict';
const { app, BrowserWindow, ipcMain, dialog, shell } = require('electron');
const fs = require('fs');
const path = require('path');
const dl = require('./src/core/downloader');
const { launchGame, pingServer, sanitizePlayer } = require('./src/core/game');

const baseConfig = JSON.parse(fs.readFileSync(path.join(__dirname, 'launcher.config.json'), 'utf8'));
let win = null;
let manifest = null;
let abortCtl = null;
let busy = false;

// ---------- configurações do usuário ----------
const settingsFile = () => path.join(app.getPath('userData'), 'settings.json');
function defaultSettings() {
  return {
    installDir: path.join(app.getPath('home'), 'Games', 'Leonida VI Online'),
    player: '',
  };
}
function loadSettings() {
  try {
    return { ...defaultSettings(), ...JSON.parse(fs.readFileSync(settingsFile(), 'utf8')) };
  } catch {
    return defaultSettings();
  }
}
function saveSettings(s) {
  fs.mkdirSync(path.dirname(settingsFile()), { recursive: true });
  fs.writeFileSync(settingsFile(), JSON.stringify(s, null, 2));
}

// Override opcional (ex.: apontar para outro servidor sem recompilar)
function effectiveConfig() {
  let cfg = { ...baseConfig };
  try {
    const o = JSON.parse(fs.readFileSync(path.join(app.getPath('userData'), 'config.override.json'), 'utf8'));
    cfg = { ...cfg, ...o, server: { ...cfg.server, ...(o.server || {}) } };
  } catch {
    /* sem override */
  }
  return cfg;
}

const send = (ch, payload) => {
  if (win && !win.isDestroyed()) win.webContents.send(ch, payload);
};

function createWindow() {
  win = new BrowserWindow({
    width: 980,
    height: 620,
    minWidth: 860,
    minHeight: 560,
    backgroundColor: '#12071f',
    title: baseConfig.name,
    autoHideMenuBar: true,
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  });
  win.removeMenu();
  win.loadFile(path.join(__dirname, 'renderer', 'index.html'));
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.webContents.on('will-navigate', (e) => e.preventDefault());
}

// ---------- IPC ----------
ipcMain.handle('app:init', () => {
  const cfg = effectiveConfig();
  return { name: cfg.name, server: cfg.server, settings: loadSettings(), version: app.getVersion() };
});

ipcMain.handle('settings:save', (_e, patch) => {
  const s = loadSettings();
  if (typeof patch.player === 'string') s.player = patch.player.slice(0, 40);
  saveSettings(s);
  return s;
});

ipcMain.handle('settings:chooseDir', async () => {
  const r = await dialog.showOpenDialog(win, {
    title: 'Escolha a pasta de instalação',
    properties: ['openDirectory', 'createDirectory'],
  });
  if (r.canceled || !r.filePaths[0]) return null;
  const s = loadSettings();
  s.installDir = r.filePaths[0];
  saveSettings(s);
  return s;
});

ipcMain.handle('settings:openDir', async () => {
  const s = loadSettings();
  fs.mkdirSync(s.installDir, { recursive: true });
  await shell.openPath(s.installDir);
});

// Busca o manifest e devolve o estado: not_installed | update | repair | ready
ipcMain.handle('game:check', async () => {
  const cfg = effectiveConfig();
  const s = loadSettings();
  try {
    manifest = dl.validateManifest(await dl.fetchJson(cfg.manifestUrl));
  } catch (e) {
    manifest = null;
    return { ok: false, error: e.message };
  }
  const status = await dl.checkStatus(manifest, s.installDir);
  const totalBytes = manifest.files.reduce((a, f) => a + f.size, 0);
  return { ok: true, status, version: manifest.version, totalBytes };
});

ipcMain.handle('game:install', async () => {
  if (busy) return { ok: false, error: 'Já existe uma operação em andamento' };
  if (!manifest) return { ok: false, error: 'Manifest não carregado. Tente novamente.' };
  busy = true;
  abortCtl = new AbortController();
  const s = loadSettings();
  try {
    const r = await dl.install(manifest, s.installDir, {
      signal: abortCtl.signal,
      onProgress: (p) => send('install:progress', p),
    });
    return { ok: true, ...r };
  } catch (e) {
    if (e instanceof dl.CancelError) return { ok: false, cancelled: true };
    return { ok: false, error: e.message };
  } finally {
    busy = false;
    abortCtl = null;
  }
});

ipcMain.handle('game:cancel', () => {
  if (abortCtl) abortCtl.abort();
});

ipcMain.handle('game:play', async () => {
  if (!manifest) return { ok: false, error: 'Manifest não carregado' };
  const cfg = effectiveConfig();
  const s = loadSettings();
  if (!sanitizePlayer(s.player)) {
    return { ok: false, error: 'Informe um nome de jogador (3 a 20 caracteres)' };
  }
  try {
    const status = await dl.checkStatus(manifest, s.installDir);
    if (status !== 'ready') return { ok: false, error: 'O jogo precisa ser instalado/atualizado primeiro' };
    await launchGame({
      installDir: s.installDir,
      manifest,
      server: cfg.server,
      launchArgs: cfg.launchArgs,
      player: s.player,
    });
    return { ok: true };
  } catch (e) {
    return { ok: false, error: e.message };
  }
});

ipcMain.handle('server:ping', () => {
  const { host, port } = effectiveConfig().server;
  return pingServer(host, port);
});

// ---------- ciclo de vida ----------
if (!app.requestSingleInstanceLock()) {
  app.quit();
} else {
  app.on('second-instance', () => {
    if (win) {
      if (win.isMinimized()) win.restore();
      win.focus();
    }
  });
  app.whenReady().then(createWindow);
  app.on('window-all-closed', () => {
    if (abortCtl) abortCtl.abort();
    app.quit();
  });
}
