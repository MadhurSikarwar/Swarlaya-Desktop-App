'use strict';
// The app menu. Kept small: the pages have their own navigation and their own
// keyboard shortcuts (Space, S, T, ↑ ↓ … in the Lehra player), so nothing here
// takes a plain key. Ctrl/Cmd+1…9 jump between the sections.
const { app, Menu, shell } = require('electron');

const PAGES = [
  ['Home', '/'],
  ['Lehra Player', '/lehra'],
  ['Hindustani', '/hindustani'],
  ['Carnatic', '/carnatic'],
  ['Notation Editor', '/notation'],
  ['Riyaz Games', '/games'],
  ['Stem Separator', '/separator/'],
  ['Audio Lab', '/audio'],
  ['Your Progress', '/account'],
];

function buildMenu({ getWindow, dev, origin }) {
  const go = route => () => {
    const win = getWindow();
    if (win) win.loadURL(origin + route);
  };
  const send = (channel, payload) => () => {
    const win = getWindow();
    if (win) win.webContents.send(channel, payload);
  };
  const mac = process.platform === 'darwin';

  const template = [
    ...(mac ? [{ role: 'appMenu' }] : []),
    {
      label: 'Go',
      submenu: [
        ...PAGES.map(([label, route], i) => ({ label, accelerator: `CmdOrCtrl+${i + 1}`, click: go(route) })),
        { type: 'separator' },
        { label: 'Back', accelerator: mac ? 'Cmd+[' : 'Alt+Left', click: () => getWindow()?.webContents.navigationHistory.goBack() },
        { label: 'Forward', accelerator: mac ? 'Cmd+]' : 'Alt+Right', click: () => getWindow()?.webContents.navigationHistory.goForward() },
        ...(mac ? [] : [{ type: 'separator' }, { role: 'quit', label: 'Exit' }]),
      ],
    },
    {
      label: 'View',
      submenu: [
        { role: 'reload' },
        { role: 'forceReload' },
        { type: 'separator' },
        { role: 'resetZoom' },
        { role: 'zoomIn' },
        { role: 'zoomOut' },
        { type: 'separator' },
        { role: 'togglefullscreen' },
        ...(dev ? [{ type: 'separator' }, { role: 'toggleDevTools' }] : []),
      ],
    },
    {
      label: 'Engine',
      submenu: [
        { label: 'AI engine (Separator, Audio Lab)…', click: send('engine:open-panel') },
        { label: 'Open data folder', click: () => shell.openPath(app.getPath('userData')) },
      ],
    },
    { role: 'windowMenu' },
    {
      role: 'help',
      submenu: [
        { label: 'Take a tour of this page', click: send('desktop:tour') },
        { type: 'separator' },
        { label: 'Swaralaya on the web', click: () => shell.openExternal('https://github.com/MadhurSikarwar/Swarlaya-Music') },
        { label: 'Desktop app on GitHub', click: () => shell.openExternal('https://github.com/MadhurSikarwar/Swarlaya-Desktop-App') },
        { label: 'Report a problem', click: () => shell.openExternal('https://github.com/MadhurSikarwar/Swarlaya-Desktop-App/issues') },
        ...(mac ? [] : [{ type: 'separator' }, { label: `About Swaralaya ${app.getVersion()}`, click: send('desktop:about') }]),
        ...(dev ? [] : [{ type: 'separator' }, { label: 'Developer tools', accelerator: 'CmdOrCtrl+Shift+I', click: () => getWindow()?.webContents.toggleDevTools() }]),
      ],
    },
  ];
  return Menu.buildFromTemplate(template);
}

module.exports = { buildMenu, PAGES };
