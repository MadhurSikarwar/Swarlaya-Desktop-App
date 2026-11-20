'use strict';
// The website's files, served the way the site's own servers serve them
// (drogon_server's StaticController and tools/dev_server.py): the page routes
// /lehra, /notation, … get their page, /separator/ the exported Stem
// Separator, /assets and /public their files, and nothing else is public.
//
// Speed matters here more than anywhere: every script, style and lehra goes
// through this. Small files are kept in memory after their first read (the
// app's files never change while it runs) and big ones (the recordings) are
// streamed from disk, with byte ranges for seeking.
const fs = require('node:fs');
const fsp = require('node:fs/promises');
const path = require('node:path');
const { Readable } = require('node:stream');

const SPA_ROUTES = new Set(['lehra', 'hindustani', 'carnatic', 'notation', 'practice', 'games', 'account', 'audio']);
const ROOT_FILES = new Set(['sw.js', 'manifest.json', 'favicon.ico', 'SOURCE.json']);
const TYPES = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.txt': 'text/plain; charset=utf-8',
  '.svg': 'image/svg+xml', '.png': 'image/png', '.ico': 'image/x-icon', '.webmanifest': 'application/manifest+json',
  '.aac': 'audio/aac', '.wav': 'audio/wav', '.mp3': 'audio/mpeg', '.m4a': 'audio/mp4', '.ogg': 'audio/ogg',
  '.woff2': 'font/woff2', '.woff': 'font/woff', '.ttf': 'font/ttf', '.wasm': 'application/wasm',
  '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp', '.gif': 'image/gif', '.zip': 'application/zip',
};
const MEMORY_LIMIT = 512 * 1024;   // files up to this size (scripts, styles, pages) are kept in memory

const contentType = file => TYPES[path.extname(file).toLowerCase()] || 'application/octet-stream';

/** base/rel if it stays inside base (no path traversal), else null. */
function safeJoin(base, rel) {
  const root = path.resolve(base);
  const target = path.resolve(root, rel);
  return target === root || target.startsWith(root + path.sep) ? target : null;
}

/**
 * The file on disk for a URL path, or null (→ 404). `web` is the synced site.
 * Mirrors dev_server.py's resolve() for a static build.
 */
function resolveFile(web, urlPath) {
  let rel;
  try {
    rel = decodeURIComponent(urlPath).replace(/^\/+/, '');
  } catch {
    return null;    // malformed %-escape
  }
  if (rel.includes('\0')) return null;
  const route = rel.replace(/\/+$/, '');
  if (rel === '' || rel === 'index.html' || SPA_ROUTES.has(route)) {
    const page = route && route !== 'index.html' ? path.join(web, route, 'index.html') : path.join(web, 'index.html');
    return fs.existsSync(page) ? page : path.join(web, 'index.html');
  }
  if (ROOT_FILES.has(rel)) return path.join(web, rel);
  const separator = path.join(web, 'separator');
  for (const [prefix, base] of [['assets/', path.join(web, 'assets')], ['public/', path.join(web, 'public')],
    ['_next/', path.join(separator, '_next')]]) {
    if (rel.startsWith(prefix)) return safeJoin(base, rel.slice(prefix.length));
  }
  if (route === 'separator' || rel.startsWith('separator/')) {
    let target = route === 'separator' ? separator : safeJoin(separator, rel.slice('separator/'.length));
    if (target && isDir(target)) target = path.join(target, 'index.html');
    if (!target || !isFile(target)) target = path.join(separator, 'index.html');  // its own 404 handling
    return target;
  }
  return null;
}

function isFile(p) {
  try { return fs.statSync(p).isFile(); } catch { return false; }
}
function isDir(p) {
  try { return fs.statSync(p).isDirectory(); } catch { return false; }
}

/** Parse a single "bytes=a-b" range against `size`: {start, end} | 'invalid' | null (no range). */
function parseRange(header, size) {
  if (!header) return null;
  const m = /^bytes=(\d*)-(\d*)$/.exec(header.trim());
  if (!m || (m[1] === '' && m[2] === '')) return 'invalid';
  let start, end;
  if (m[1] === '') {                       // the last N bytes
    const n = Number(m[2]);
    if (n === 0) return 'invalid';
    start = Math.max(0, size - n);
    end = size - 1;
  } else {
    start = Number(m[1]);
    end = m[2] === '' ? size - 1 : Math.min(Number(m[2]), size - 1);
  }
  if (start >= size || start > end) return 'invalid';
  return { start, end };
}

const memory = new Map();   // file → Buffer (or the transformed body, see `transform`)

/**
 * A Response for `file`: 200, 206 for a byte range, 416 for a bad one, 404 if
 * it is gone. `transform(buffer) → Buffer|string` rewrites small files once
 * (the app's own layer is added to HTML pages this way); its result is cached.
 * `cache: false` for files that change or go away (a separation's results).
 */
async function fileResponse(file, request, { transform = null, headers = {}, cache = true } = {}) {
  let stat;
  try {
    stat = await fsp.stat(file);
  } catch {
    return notFound();
  }
  if (!stat.isFile()) return notFound();
  const type = contentType(file);
  const base = {
    'Content-Type': type,
    'Accept-Ranges': 'bytes',
    'Cache-Control': type.startsWith('text/html') ? 'no-cache' : 'public, max-age=31536000',
    'X-Content-Type-Options': 'nosniff',
    ...headers,
  };
  const head = request.method === 'HEAD';

  if (stat.size <= MEMORY_LIMIT || transform) {
    let body = cache ? memory.get(file) : null;
    if (!body) {
      body = await fsp.readFile(file);
      if (transform) body = Buffer.from(transform(body));
      if (cache) memory.set(file, body);
    }
    return sliceResponse(body, request, base, head);
  }

  const range = parseRange(request.headers.get('range'), stat.size);
  if (range === 'invalid') {
    return new Response(null, { status: 416, headers: { ...base, 'Content-Range': `bytes */${stat.size}` } });
  }
  const { start, end } = range || { start: 0, end: stat.size - 1 };
  const length = end - start + 1;
  const hdrs = { ...base, 'Content-Length': String(length) };
  if (range) hdrs['Content-Range'] = `bytes ${start}-${end}/${stat.size}`;
  const body = head ? null : Readable.toWeb(fs.createReadStream(file, { start, end, highWaterMark: 256 * 1024 }));
  return new Response(body, { status: range ? 206 : 200, headers: hdrs });
}

function sliceResponse(buf, request, base, head) {
  const range = parseRange(request.headers.get('range'), buf.length);
  if (range === 'invalid') {
    return new Response(null, { status: 416, headers: { ...base, 'Content-Range': `bytes */${buf.length}` } });
  }
  const part = range ? buf.subarray(range.start, range.end + 1) : buf;
  const hdrs = { ...base, 'Content-Length': String(part.length) };
  if (range) hdrs['Content-Range'] = `bytes ${range.start}-${range.end}/${buf.length}`;
  return new Response(head ? null : part, { status: range ? 206 : 200, headers: hdrs });
}

const json = (status, obj, headers = {}) => new Response(JSON.stringify(obj), {
  status,
  headers: { 'Content-Type': 'application/json', 'Cache-Control': 'no-store', ...headers },
});

const notFound = () => new Response('Not found', { status: 404, headers: { 'Content-Type': 'text/plain; charset=utf-8' } });

module.exports = { SPA_ROUTES, contentType, fileResponse, json, notFound, parseRange, resolveFile, safeJoin };
