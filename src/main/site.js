'use strict';
// Every request the app's window makes to http://localhost/ ends up here.
//
// The site is served without any network server: Electron hands the request
// to this function (protocol.handle in main.js) and the response goes straight
// back to the page. So nothing is listening on a port (no clash with another
// program, nothing else on the computer can reach it), and the page always has
// the same origin, http://localhost, which keeps its saved riyaz log, settings
// and scores from one launch to the next. Google sign-in accepts it too:
// localhost is one of a Firebase project's authorised domains.
//
//   /__desktop/…   the app's own small layer on top of the pages
//   /api/…         nothing: the app has no server features
//   everything else  the website's practice tools (static.js)
//
// The desktop edition has no AI tools (scripts/desktop-edition.mjs); an old
// link or bookmark to one of their pages lands on the home page instead.
const path = require('node:path');
const { fileResponse, json, notFound, resolveFile, safeJoin } = require('./static');

const ORIGIN = 'http://localhost';
const DESKTOP_PREFIX = '/__desktop/';
const REMOVED = /^\/(?:separator|audio|practice)(?:\/.*)?$/;

/**
 * The app's layer, added to the top of every page's <head>: boot.js must run
 * before the page's own scripts (it switches the service worker off: in the app
 * every file is already on disk, and a cached old copy after an update is the
 * last thing wanted), the rest loads alongside.
 */
const INJECT = [
  `<script src="${DESKTOP_PREFIX}boot.js"></script>`,
  `<link rel="stylesheet" href="${DESKTOP_PREFIX}desktop.css">`,
  `<script type="module" src="${DESKTOP_PREFIX}desktop.js"></script>`,
].join('');

function injectDesktopLayer(html) {
  const text = html.toString('utf8');
  const m = /<head(\s[^>]*)?>/i.exec(text);
  if (!m) return INJECT + text;
  const at = m.index + m[0].length;
  return text.slice(0, at) + INJECT + text.slice(at);
}

function createSite({ web, desktopUi, info = {} }) {
  return async function handle(request) {
    const url = new URL(request.url);
    const p = url.pathname;

    if (p === '/health') return json(200, { status: 'ok', server: 'desktop', version: info.version || null });
    if (p.startsWith('/api/')) return json(404, { error: 'Not available in the desktop app.' });
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      return new Response('Method not allowed', { status: 405 });
    }
    if (REMOVED.test(p)) return new Response(null, { status: 302, headers: { Location: '/' } });

    if (p.startsWith(DESKTOP_PREFIX)) {
      const file = safeJoin(desktopUi, p.slice(DESKTOP_PREFIX.length));
      return file ? fileResponse(file, request, { headers: { 'Cache-Control': 'no-cache' } }) : notFound();
    }

    const file = resolveFile(web, p);
    if (!file) return notFound();
    const isHtml = path.extname(file).toLowerCase() === '.html';
    return fileResponse(file, request, isHtml ? { transform: injectDesktopLayer } : {});
  };
}

module.exports = { ORIGIN, createSite, injectDesktopLayer };
