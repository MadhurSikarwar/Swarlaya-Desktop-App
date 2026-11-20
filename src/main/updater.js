'use strict';
// Updates: an installed app checks GitHub Releases (the "publish" setting in
// package.json) a little after it starts, downloads a newer version in the
// background and installs it the next time the app is closed. The page is
// told, so it can say so; nothing interrupts practice.
const { app } = require('electron');

function startUpdates({ sendToPage, log = () => {} }) {
  if (!app.isPackaged || process.env.SWARALAYA_NO_UPDATES) return;
  let autoUpdater;
  try {
    ({ autoUpdater } = require('electron-updater'));
  } catch (err) {
    log('[updates] unavailable:', err.message);
    return;
  }
  autoUpdater.autoDownload = true;
  autoUpdater.autoInstallOnAppQuit = true;
  autoUpdater.on('error', err => log('[updates]', err && err.message));
  autoUpdater.on('update-downloaded', info => sendToPage('desktop:update-ready', { version: info.version }));

  const check = () => autoUpdater.checkForUpdates().catch(err => log('[updates]', err && err.message));
  setTimeout(check, 15000);                                // not while the app is starting
  setInterval(check, 6 * 3600 * 1000).unref();             // and again on a long session
}

module.exports = { startUpdates };
