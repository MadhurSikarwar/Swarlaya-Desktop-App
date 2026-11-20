'use strict';
// What the pages may ask of the app: a handful of calls, nothing more. The
// pages themselves run sandboxed, with no access to Node or the file system.
const { contextBridge, ipcRenderer } = require('electron');

const EVENTS = new Set(['engine:progress', 'engine:open-panel', 'audiolab:ready', 'download:done', 'download:failed',
  'desktop:tour', 'desktop:about', 'desktop:update-ready']);

contextBridge.exposeInMainWorld('swaralayaDesktop', {
  isDesktop: true,
  info: () => ipcRenderer.invoke('desktop:info'),
  engineStatus: (refresh = false) => ipcRenderer.invoke('engine:status', { refresh: !!refresh }),
  installEngine: feature => ipcRenderer.invoke('engine:install', String(feature)),
  cancelInstall: () => ipcRenderer.invoke('engine:cancel'),
  openPythonDownload: () => ipcRenderer.invoke('shell:open-python-download'),
  showDownload: file => ipcRenderer.invoke('download:show', String(file)),
  on(channel, callback) {
    if (!EVENTS.has(channel) || typeof callback !== 'function') return () => {};
    const listener = (_event, payload) => callback(payload);
    ipcRenderer.on(channel, listener);
    return () => ipcRenderer.removeListener(channel, listener);
  },
});
