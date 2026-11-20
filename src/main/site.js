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
//   /api/master/…            the Audio Lab, proxied to its local Python service
//   /api/status, /api/…      the Stem Separator's API (separator.js), the same
//                            contract as the C++ server's StemController
//   /__desktop/…             the app's own small layer on top of the pages
//   everything else          the website (static.js)
const path = require('node:path');
const { fileResponse, json, notFound, resolveFile, safeJoin } = require('./static');

const ORIGIN = 'http://localhost';
const DESKTOP_PREFIX = '/__desktop/';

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

/** Whether a request comes from the app's own pages (not, say, a sign-in popup). */
function fromOurPages(request) {
  const origin = request.headers.get('origin');
  return !origin || origin === ORIGIN || origin === 'null';
}

function createSite({ web, desktopUi, separator, audioLab, info = {} }) {
  return async function handle(request) {
    const url = new URL(request.url);
    const p = url.pathname;

    if (p === '/health' || p === '/api/health') {
      return json(200, { status: 'ok', server: 'desktop', version: info.version || null });
    }

    if (p === '/api/master' || p.startsWith('/api/master/')) {
      if (!fromOurPages(request)) return json(403, { error: 'Not allowed from this page.' });
      return audioLab.handle(request, url);
    }

    if (p.startsWith('/api/')) {
      if (request.method !== 'GET' && request.method !== 'HEAD' && !fromOurPages(request)) {
        return json(403, { error: 'Not allowed from this page.' });
      }
      return separator.handle(request, url);
    }

    if (request.method !== 'GET' && request.method !== 'HEAD') {
      return new Response('Method not allowed', { status: 405 });
    }

    if (p.startsWith(DESKTOP_PREFIX)) {
      const file = safeJoin(desktopUi, p.slice(DESKTOP_PREFIX.length));
      return file ? fileResponse(file, request, { headers: { 'Cache-Control': 'no-cache' } }) : notFound();
    }

    const file = resolveFile(web, p);
    if (!file) return notFound();
    // The Audio Lab page is opening: start its Python service now rather than on its first request
    if (/^\/audio\/?$/.test(p) && audioLab.warm) audioLab.warm();
    const isHtml = path.extname(file).toLowerCase() === '.html';
    return fileResponse(file, request, isHtml ? { transform: injectDesktopLayer } : {});
  };
}

module.exports = { ORIGIN, createSite, injectDesktopLayer };
