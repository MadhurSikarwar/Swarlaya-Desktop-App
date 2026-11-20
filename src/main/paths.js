'use strict';
// Where things live, in development (the repository) and in an installed app.
//
//   web/      the website's practice tools, as synced by scripts/sync-web.mjs
//   src/desktop/  the small layer the app adds to the pages (/__desktop/…)
//
// In an installed app web/ is a plain folder next to app.asar (electron-builder
// extraResources), so the recordings stream straight from disk.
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
    desktopUi: path.join(repoRoot, 'src', 'desktop'),
    userData,
    windowState: path.join(userData, 'window-state.json'),
    settings: path.join(userData, 'settings.json'),
  };
}

module.exports = { appPaths, repoRoot };
