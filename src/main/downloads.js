'use strict';
// Saving files: the lehra MP3/WAV export, riyaz recordings, Audio Lab masters,
// separated stems, notation JSON. The pages download them the browser way (a
// link with `download`); here that opens a Save dialog pointed at the
// Downloads folder, and when the file is written the page says where it went.
const path = require('node:path');
const { app, ipcMain, shell } = require('electron');

function setupDownloads(ses, { sendToPage }) {
  const saved = new Set();   // only these may be revealed from the page

  ses.on('will-download', (_event, item) => {
    item.setSaveDialogOptions({
      title: 'Save',
      defaultPath: path.join(app.getPath('downloads'), item.getFilename()),
    });
    item.once('done', (_e, state) => {
      if (state === 'completed') {
        const file = item.getSavePath();
        saved.add(file);
        sendToPage('download:done', { file, name: path.basename(file) });
      } else if (state === 'interrupted') {
        sendToPage('download:failed', { name: item.getFilename() });
      }
    });
  });

  ipcMain.handle('download:show', (_e, file) => {
    if (typeof file === 'string' && saved.has(file)) shell.showItemInFolder(file);
  });
}

module.exports = { setupDownloads };
