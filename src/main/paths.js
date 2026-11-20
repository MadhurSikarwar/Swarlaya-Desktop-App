'use strict';
// Where things live, in development (the repository) and in an installed app.
//
//   web/      the website, as synced by scripts/sync-web.mjs
//   engine/   the Python side: the Audio Lab service and the separator job
//   src/desktop/  the small layer the app adds to the pages (/__desktop/…)
//
// In an installed app web/ and engine/ are plain folders next to app.asar
// (electron-builder extraResources): Python needs real files, and the audio
// streams straight from disk without going through the asar archive.
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..', '..');

function resourcesRoot(app) {
  return app && app.isPackaged ? process.resourcesPath : repoRoot;
}

function appPaths(app) {
  const res = resourcesRoot(app);
  const userData = app ? app.getPath('userData') : path.join(repoRoot, '.cache', 'user-data');
  return {
    web: path.join(res, 'web'),
    engine: path.join(res, 'engine'),
    desktopUi: path.join(repoRoot, 'src', 'desktop'),
    userData,
    // The managed Python environment the app can set up for the AI features
    venv: path.join(userData, 'python-engine'),
    separatorData: path.join(userData, 'separator'),
    audioLabData: path.join(userData, 'audio-lab'),
    windowState: path.join(userData, 'window-state.json'),
    settings: path.join(userData, 'settings.json'),
  };
}

module.exports = { appPaths, repoRoot };
