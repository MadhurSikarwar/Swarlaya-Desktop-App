'use strict';
// Swaralaya for desktop: the website in its own window, with the parts that
// need a server (the Stem Separator, the Audio Lab) running on this computer.
const path = require('node:path');
const { app, BrowserWindow, Menu, ipcMain, net, session, shell, systemPreferences } = require('electron');
const { appPaths } = require('./paths');
const { ORIGIN, createSite } = require('./site');
const windowState = require('./window-state');
const { buildMenu } = require('./menu');
const { createSeparator } = require('./separator');
const { createAudioLab } = require('./audiolab');
const { createEngine } = require('./engine');
const { setupDownloads } = require('./downloads');
const { startUpdates } = require('./updater');

const DEV = process.argv.includes('--dev') || !app.isPackaged;
const BACKGROUND = '#090806';   // the site's --bg-deep: no white flash while the first page paints

// A separate profile for tests (must be set before anything reads userData)
if (process.env.SWARALAYA_USER_DATA) app.setPath('userData', path.resolve(process.env.SWARALAYA_USER_DATA));

// One window, one app: a second launch brings the first one forward instead.
if (!app.requestSingleInstanceLock()) {
  app.quit();
} else {
  start();
}

function start() {
  // Lehras and drones may start before a click (a share link, the mini player);
  // the website asks for a tap first only because browsers insist on it.
  app.commandLine.appendSwitch('autoplay-policy', 'no-user-gesture-required');
  // A plain Chrome user agent: Google's sign-in refuses windows that call themselves Electron.
  app.userAgentFallback = app.userAgentFallback
    .replace(/\sElectron\/\S+/i, '')
    .replace(new RegExp(`\\s${app.getName()}\\/\\S+`, 'i'), '');

  const paths = appPaths(app);
  let win = null;
  const sendToPage = (channel, payload) => {
    if (win && !win.isDestroyed()) win.webContents.send(channel, payload);
  };
  const engine = createEngine({ paths, log: DEV ? console.log : () => {} });
  const separator = createSeparator({ paths, engine });
  const audioLab = createAudioLab({ paths, engine, onReady: () => sendToPage('audiolab:ready') });
  const site = createSite({
    web: paths.web,
    desktopUi: paths.desktopUi,
    separator,
    audioLab,
    info: { version: app.getVersion() },
  });

  engine.onProgress(p => sendToPage('engine:progress', p));

  app.on('second-instance', () => {
    if (!win) return;
    if (win.isMinimized()) win.restore();
    win.focus();
  });

  app.whenReady().then(() => {
    // http://localhost/ is the app itself (site.js); any other http address goes out as usual.
    session.defaultSession.protocol.handle('http', async request => {
      const url = new URL(request.url);
      if (url.hostname === 'localhost' && url.port === '8100' && url.pathname === '/api/master/health') {
        // The Audio Lab page first looks for a developer's own service on :8100. Tell it,
        // without an error in the console, to use the app's (/api/master) instead.
        return new Response(JSON.stringify({ service: 'audio-lab', status: 'elsewhere' }), {
          headers: { 'Content-Type': 'application/json', 'Access-Control-Allow-Origin': ORIGIN, 'Cache-Control': 'no-store' },
        });
      }
      if (url.hostname !== 'localhost' || url.port !== '') {
        try {
          return await net.fetch(request, { bypassCustomProtocolHandlers: true });
        } catch {
          return Response.error();
        }
      }
      try {
        return await site(request);
      } catch (err) {
        console.error('[site]', request.method, url.pathname, err);
        return new Response(JSON.stringify({ error: 'Something went wrong inside the app.' }),
          { status: 500, headers: { 'Content-Type': 'application/json' } });
      }
    });

    setupPermissions(session.defaultSession);
    setupDownloads(session.defaultSession, { sendToPage });
    registerIpc({ engine, sendToPage });

    win = createWindow(paths);
    startUpdates({ sendToPage, log: console.log });
    Menu.setApplicationMenu(buildMenu({ getWindow: () => win, dev: DEV, origin: ORIGIN }));

    // Find Python and what it has in the background, once the page is up:
    // the separator and Audio Lab pages then know at once whether they can run.
    win.webContents.once('did-finish-load', () => setTimeout(() => engine.status().catch(() => {}), 1500));

    app.on('activate', () => {
      if (BrowserWindow.getAllWindows().length === 0) win = createWindow(paths);
    });
  });

  app.on('window-all-closed', () => {
    if (process.platform !== 'darwin') app.quit();
  });

  let quitting = false;
  app.on('before-quit', event => {
    if (quitting) return;
    quitting = true;
    event.preventDefault();
    // Stop the Python helpers (and anything they started) before leaving.
    Promise.allSettled([separator.shutdown(), audioLab.shutdown(), engine.shutdown()])
      .finally(() => app.exit(0));
  });
}

function createWindow(paths) {
  const state = windowState.load(paths.windowState);
  const win = new BrowserWindow({
    x: state.x,
    y: state.y,
    width: state.width,
    height: state.height,
    minWidth: 380,
    minHeight: 480,
    show: false,
    backgroundColor: BACKGROUND,
    title: 'Swaralaya',
    icon: path.join(__dirname, '..', '..', 'build', 'icon.png'),
    autoHideMenuBar: true,
    webPreferences: {
      preload: path.join(__dirname, '..', 'preload', 'preload.js'),
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
      spellcheck: false,
      // Keep timers running when the window is hidden behind others: a lehra
      // playing in the background drives the beat display and the riyaz timer.
      backgroundThrottling: false,
    },
  });
  if (state.maximized) win.maximize();
  windowState.track(win, paths.windowState);

  // Show as soon as the first paint is ready (or after a moment regardless).
  let shown = false;
  const show = () => {
    if (shown || win.isDestroyed()) return;
    shown = true;
    win.show();
  };
  win.once('ready-to-show', show);
  setTimeout(show, 2500);

  guardNavigation(win);
  win.loadURL(`${ORIGIN}/`);
  return win;
}

/** Hosts a Google sign-in popup goes through (Firebase Authentication). */
const SIGN_IN_HOSTS = [/^accounts\.google\.com$/, /\.firebaseapp\.com$/, /^apis\.google\.com$/, /\.web\.app$/,
  /^accounts\.youtube\.com$/, /^www\.google\.com$/];

function isOurs(url) {
  try {
    const u = new URL(url);
    return u.protocol === 'http:' && u.hostname === 'localhost' && u.port === '';
  } catch {
    return false;
  }
}

function openOutside(url) {
  try {
    const u = new URL(url);
    if (['https:', 'http:', 'mailto:'].includes(u.protocol)) shell.openExternal(u.toString());
  } catch { /* not a URL */ }
}

function guardNavigation(win) {
  const wc = win.webContents;
  // Links to other sites open in the person's browser; the app window stays the app.
  wc.on('will-navigate', (event, url) => {
    if (isOurs(url)) return;
    event.preventDefault();
    openOutside(url);
  });
  wc.setWindowOpenHandler(({ url }) => {
    let host = '';
    try { host = new URL(url).hostname; } catch { /* about:blank and the like */ }
    if (url === 'about:blank' || SIGN_IN_HOSTS.some(re => re.test(host))) {
      return {
        action: 'allow',
        overrideBrowserWindowOptions: {
          width: 520, height: 680, autoHideMenuBar: true, backgroundColor: '#ffffff',
          webPreferences: { contextIsolation: true, sandbox: true, nodeIntegration: false },
        },
      };
    }
    if (isOurs(url)) {
      win.loadURL(url);
      return { action: 'deny' };
    }
    openOutside(url);
    return { action: 'deny' };
  });
}

const ALLOWED_PERMISSIONS = new Set(['media', 'notifications', 'fullscreen', 'clipboard-sanitized-write',
  'clipboard-read', 'speaker-selection', 'idle-detection', 'window-management', 'pointerLock', 'screen-wake-lock']);

function setupPermissions(ses) {
  // The microphone (tuner, riyaz recorder, Audio Lab recording) and the other
  // things the pages ask for, granted to the app's own pages only.
  ses.setPermissionRequestHandler((wc, permission, callback, details) => {
    const ok = ALLOWED_PERMISSIONS.has(permission) && isOurs(details.requestingUrl || wc.getURL());
    if (ok && permission === 'media' && process.platform === 'darwin') {
      systemPreferences.askForMediaAccess('microphone').then(callback, () => callback(false));
      return;
    }
    callback(ok);
  });
  ses.setPermissionCheckHandler((wc, permission, requestingOrigin) =>
    ALLOWED_PERMISSIONS.has(permission) && (requestingOrigin === ORIGIN || requestingOrigin === `${ORIGIN}/`));
}

function registerIpc({ engine }) {
  ipcMain.handle('desktop:info', () => ({
    version: app.getVersion(),
    platform: process.platform,
    arch: process.arch,
    electron: process.versions.electron,
  }));
  ipcMain.handle('engine:status', (_e, opts) => engine.status(opts));
  ipcMain.handle('engine:install', (_e, feature) => engine.install(feature));
  ipcMain.handle('engine:cancel', () => engine.cancelInstall());
  ipcMain.handle('shell:open-python-download', () => shell.openExternal('https://www.python.org/downloads/'));
}
