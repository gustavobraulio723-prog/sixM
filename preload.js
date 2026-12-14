'use strict';
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('api', {
  init: () => ipcRenderer.invoke('app:init'),
  saveSettings: (patch) => ipcRenderer.invoke('settings:save', patch),
  chooseDir: () => ipcRenderer.invoke('settings:chooseDir'),
  openDir: () => ipcRenderer.invoke('settings:openDir'),
  check: () => ipcRenderer.invoke('game:check'),
  install: () => ipcRenderer.invoke('game:install'),
  cancel: () => ipcRenderer.invoke('game:cancel'),
  play: () => ipcRenderer.invoke('game:play'),
  ping: () => ipcRenderer.invoke('server:ping'),
  onProgress: (cb) => {
    const h = (_e, p) => cb(p);
    ipcRenderer.on('install:progress', h);
    return () => ipcRenderer.removeListener('install:progress', h);
  },
});
