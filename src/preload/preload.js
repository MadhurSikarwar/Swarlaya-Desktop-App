'use strict';
// What the pages may ask of the app: a handful of calls, nothing more. The
// pages themselves run sandboxed, with no access to Node or the file system.
const { contextBridge, ipcRenderer } = require('electron');

const EVENTS = new Set(['download:done', 'download:failed', 'desktop:tour', 'desktop:about', 'desktop:update-ready']);

contextBridge.exposeInMainWorld('swaralayaDesktop', {
  isDesktop: true,
  info: () => ipcRenderer.invoke('desktop:info'),
  showDownload: file => ipcRenderer.invoke('download:show', String(file)),
  on(channel, callback) {
    if (!EVENTS.has(channel) || typeof callback !== 'function') return () => {};
    const listener = (_event, payload) => callback(payload);
    ipcRenderer.on(channel, listener);
    return () => ipcRenderer.removeListener(channel, listener);
  },
});
