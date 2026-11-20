'use strict';
// The request router and file serving (src/main/site.js, static.js), run in
// plain Node against a small fake site in a temporary folder.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { parseRange, resolveFile } = require('../src/main/static');
const { createSite, injectDesktopLayer } = require('../src/main/site');

const web = fs.mkdtempSync(path.join(os.tmpdir(), 'sd-web-'));
const ui = fs.mkdtempSync(path.join(os.tmpdir(), 'sd-ui-'));
const write = (rel, data) => {
  const f = path.join(web, rel);
  fs.mkdirSync(path.dirname(f), { recursive: true });
  fs.writeFileSync(f, data);
};
write('index.html', '<!doctype html><html><head><title>Home</title></head><body>home</body></html>');
write('lehra/index.html', '<!doctype html><html><head lang="en"><title>Lehra</title></head><body>lehra</body></html>');
write('public/js/main.js', 'export {}');
write('assets/big.aac', Buffer.alloc(600 * 1024, 7));
write('assets/small.wav', Buffer.from('0123456789'));
write('separator/index.html', '<html><head></head><body>sep</body></html>');
write('separator/_next/static/a.js', 'x');
write('SOURCE.json', '{"commit":"abc"}');
fs.writeFileSync(path.join(web, '..', 'secret.txt'), 'nope');
fs.writeFileSync(path.join(ui, 'boot.js'), '/* boot */');

const calls = [];
const site = createSite({
  web,
  desktopUi: ui,
  separator: { handle: async (req, url) => { calls.push(['sep', req.method, url.pathname]); return new Response('sep'); } },
  audioLab: {
    handle: async (req, url) => { calls.push(['lab', req.method, url.pathname]); return new Response('lab'); },
    warm: () => calls.push(['warm']),
  },
  info: { version: '9.9.9' },
});
const get = (p, init) => site(new Request(`http://localhost${p}`, init));

test.after(() => {
  fs.rmSync(web, { recursive: true, force: true });
  fs.rmSync(ui, { recursive: true, force: true });
  fs.rmSync(path.join(web, '..', 'secret.txt'), { force: true });
});

test('byte ranges', () => {
  assert.equal(parseRange(null, 100), null);
  assert.deepEqual(parseRange('bytes=0-9', 100), { start: 0, end: 9 });
  assert.deepEqual(parseRange('bytes=90-', 100), { start: 90, end: 99 });
  assert.deepEqual(parseRange('bytes=-10', 100), { start: 90, end: 99 });
  assert.deepEqual(parseRange('bytes=50-500', 100), { start: 50, end: 99 });
  assert.equal(parseRange('bytes=100-', 100), 'invalid');
  assert.equal(parseRange('bytes=5-2', 100), 'invalid');
  assert.equal(parseRange('items=0-1', 100), 'invalid');
});

test('page routes resolve like the website servers', () => {
  assert.equal(resolveFile(web, '/'), path.join(web, 'index.html'));
  assert.equal(resolveFile(web, '/lehra'), path.join(web, 'lehra', 'index.html'));
  assert.equal(resolveFile(web, '/lehra/'), path.join(web, 'lehra', 'index.html'));
  assert.equal(resolveFile(web, '/notation'), path.join(web, 'index.html'));   // no page of its own: the main one
  assert.equal(resolveFile(web, '/separator'), path.join(web, 'separator', 'index.html'));
  assert.equal(resolveFile(web, '/separator/nope'), path.join(web, 'separator', 'index.html'));
  assert.equal(resolveFile(web, '/_next/static/a.js'), path.join(web, 'separator', '_next', 'static', 'a.js'));
  assert.equal(resolveFile(web, '/random'), null);
  assert.equal(resolveFile(web, '/assets/../../secret.txt'), null);
  assert.equal(resolveFile(web, '/assets/%2e%2e/%2e%2e/secret.txt'), null);
  assert.equal(resolveFile(web, '/assets/%E0%A4'), null);   // malformed escape
});

test('pages get the desktop layer at the top of <head>', async () => {
  const res = await get('/lehra');
  assert.equal(res.status, 200);
  assert.match(res.headers.get('content-type'), /text\/html/);
  const html = await res.text();
  assert.match(html, /^<!doctype html><html><head lang="en"><script src="\/__desktop\/boot.js"><\/script>/);
  assert.equal((html.match(/__desktop\/boot\.js/g) || []).length, 1);
  assert.match(injectDesktopLayer(Buffer.from('<p>no head</p>')), /^<script src="\/__desktop\/boot.js">/);
});

test('scripts, ranges, 404s and the app layer', async () => {
  const js = await get('/public/js/main.js');
  assert.equal(js.status, 200);
  assert.match(js.headers.get('content-type'), /javascript/);

  const whole = await get('/assets/big.aac');
  assert.equal(whole.status, 200);
  assert.equal(whole.headers.get('content-length'), String(600 * 1024));
  assert.equal((await whole.arrayBuffer()).byteLength, 600 * 1024);

  const part = await get('/assets/big.aac', { headers: { Range: 'bytes=10-19' } });
  assert.equal(part.status, 206);
  assert.equal(part.headers.get('content-range'), `bytes 10-19/${600 * 1024}`);
  assert.equal((await part.arrayBuffer()).byteLength, 10);

  const small = await get('/assets/small.wav', { headers: { Range: 'bytes=2-4' } });
  assert.equal(small.status, 206);
  assert.equal(await small.text(), '234');

  assert.equal((await get('/assets/small.wav', { headers: { Range: 'bytes=50-' } })).status, 416);
  assert.equal((await get('/nothing-here')).status, 404);
  assert.equal((await get('/SOURCE.json')).status, 200);
  assert.equal((await get('/__desktop/boot.js')).status, 200);
  assert.equal((await get('/__desktop/../../etc/passwd')).status, 404);
  assert.equal((await get('/assets/small.wav', { method: 'HEAD' })).status, 200);
  assert.equal((await get('/', { method: 'POST' })).status, 405);
});

test('APIs go to the separator and the Audio Lab; others are refused', async () => {
  calls.length = 0;
  assert.equal(await (await get('/api/status')).text(), 'sep');
  assert.equal(await (await get('/api/master/health')).text(), 'lab');
  assert.equal(await (await get('/api/separate', { method: 'POST', body: 'x', headers: { Origin: 'http://localhost' } })).text(), 'sep');
  assert.deepEqual(calls, [['sep', 'GET', '/api/status'], ['lab', 'GET', '/api/master/health'], ['sep', 'POST', '/api/separate']]);

  // a page from anywhere else may not start work here
  assert.equal((await get('/api/separate', { method: 'POST', body: 'x', headers: { Origin: 'https://evil.example' } })).status, 403);
  assert.equal((await get('/api/master/jobs', { method: 'POST', body: 'x', headers: { Origin: 'https://evil.example' } })).status, 403);

  const health = await (await get('/health')).json();
  assert.deepEqual(health, { status: 'ok', server: 'desktop', version: '9.9.9' });
});

test('opening the Audio Lab page starts its service early', async () => {
  calls.length = 0;
  await get('/audio');
  assert.deepEqual(calls, [['warm']]);
});
