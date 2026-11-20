'use strict';
// Remember where the window was and how big, so the app reopens the way it was
// left (and never off-screen when a monitor has been unplugged since).
const fs = require('node:fs');
const { screen } = require('electron');

const DEFAULTS = { width: 1280, height: 820 };

function load(file) {
  let saved = {};
  try {
    saved = JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch { /* first launch, or an unreadable file: defaults */ }
  const state = { ...DEFAULTS, ...pick(saved) };
  if (state.x !== undefined && state.y !== undefined) {
    const area = screen.getDisplayMatching({ x: state.x, y: state.y, width: state.width, height: state.height }).workArea;
    const visible = state.x < area.x + area.width - 80 && state.x + state.width > area.x + 80 &&
      state.y >= area.y - 10 && state.y < area.y + area.height - 80;
    if (!visible) {
      delete state.x;
      delete state.y;
    }
    state.width = Math.min(state.width, area.width);
    state.height = Math.min(state.height, area.height);
  }
  return state;
}

function pick(s) {
  const out = {};
  for (const k of ['x', 'y', 'width', 'height']) if (Number.isFinite(s[k])) out[k] = Math.round(s[k]);
  if (s.maximized === true) out.maximized = true;
  if (out.width !== undefined && out.width < 400) delete out.width;
  if (out.height !== undefined && out.height < 300) delete out.height;
  return out;
}

/** Keep `file` up to date with `win`'s position (written when it moves, debounced, and on close). */
function track(win, file) {
  let timer = null;
  const save = () => {
    clearTimeout(timer);
    if (win.isDestroyed() || win.isMinimized()) return;
    const maximized = win.isMaximized() || win.isFullScreen();
    const bounds = maximized ? win.getNormalBounds() : win.getBounds();
    try {
      fs.writeFileSync(file, JSON.stringify({ ...bounds, maximized }));
    } catch { /* read-only profile: nothing to do */ }
  };
  const later = () => {
    clearTimeout(timer);
    timer = setTimeout(save, 600);
  };
  for (const ev of ['resize', 'move', 'maximize', 'unmaximize']) win.on(ev, later);
  win.on('close', save);
}

module.exports = { load, track };
