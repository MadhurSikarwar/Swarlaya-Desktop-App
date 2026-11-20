// Start the real app and walk through it with the internet switched off:
// every page loads without errors, the audio engine's building blocks are
// there, the files are served the way the players need (byte ranges), and the
// libraries the website fetches from a CDN (MP3 export, PDF export, the tours)
// load from inside the app.
//
//   npm run smoke                 the app from this checkout
//   npm run smoke -- <exe>        a packaged or installed build (release/win-unpacked/Swaralaya.exe …)
//
// Uses a throwaway profile, so it never touches your own riyaz log or settings.
import { _electron as electron } from 'playwright-core';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.argv[2] ? resolve(process.argv[2]) : null;
const shots = process.env.SMOKE_SHOTS || null;
const profile = mkdtempSync(join(tmpdir(), 'swaralaya-smoke-'));

const ROUTES = ['/', '/lehra', '/hindustani', '/carnatic', '/notation', '/games', '/account'];
// Google sign-in is online by nature; nothing else may go out
const ONLINE_ONLY = /gstatic\.com\/firebasejs|googleapis\.com|firebaseapp\.com/;
let failures = 0;
const check = (ok, what, extra = '') => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${extra ? `  (${extra})` : ''}`);
  if (!ok) failures++;
};

const t0 = Date.now();
const app = await electron.launch({
  ...(exe ? { executablePath: exe, args: [] } : { args: [root] }),
  cwd: root,
  env: { ...process.env, SWARALAYA_USER_DATA: profile, SWARALAYA_NO_UPDATES: '1' },
});
try {
  const win = await app.firstWindow();
  // Offline: anything that isn't the app itself is refused, and noted
  const outside = [];
  await win.context().route(url => !url.href.startsWith('http://localhost/'), route => {
    outside.push(route.request().url());
    return route.abort('internetdisconnected');
  });
  const errors = [];
  win.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });
  win.on('pageerror', e => errors.push(String(e)));
  await win.waitForLoadState('load');
  const tLoad = Date.now() - t0;
  check(true, 'app started and the home page loaded', `${tLoad} ms from launch`);
  check(/Swaralaya/i.test(await win.title()), 'window title', await win.title());

  for (const route of ROUTES) {
    errors.length = 0;
    const t = Date.now();
    await win.goto(`http://localhost${route}`);
    await win.waitForLoadState('load');
    await win.waitForTimeout(400);
    // (with requests intercepted, Playwright gives no response object: the page reports its own status)
    const status = await win.evaluate(() => performance.getEntriesByType('navigation')[0]?.responseStatus);
    check(status === 200, `GET ${route}`, `${status}, ${Date.now() - t} ms`);
    // a refused sign-in script is expected offline; the check at the end makes sure that is all that was refused
    const own = errors.filter(e => !/ERR_INTERNET_DISCONNECTED/.test(e));
    check(own.length === 0, `no errors on ${route}`, own.slice(0, 3).join(' | '));
    if (shots) await win.screenshot({ path: join(shots, `${route.replace(/\W+/g, '_') || 'home'}.png`) });
  }

  await win.goto('http://localhost/lehra');
  const probe = await win.evaluate(async () => {
    const out = {};
    out.secure = window.isSecureContext;
    out.worklet = typeof AudioWorkletNode === 'function';
    out.desktopLayer = document.documentElement.classList.contains('is-desktop-app') && !!window.swaralayaDesktop;
    out.sw = navigator.serviceWorker ? (await navigator.serviceWorker.getRegistrations()).length : -1;
    // offline: the same worklet and decoder, without needing a sound card (CI machines have none)
    const ctx = new OfflineAudioContext(2, 48000, 48000);
    await ctx.audioWorklet.addModule('/public/js/lehra/engine.worklet.js');
    out.workletLoaded = true;
    const full = await fetch('/assets/Sitar_Neel Taal_Bageshree_Double.aac');
    out.fullStatus = full.status;
    out.fullLength = Number(full.headers.get('content-length'));
    const part = await fetch('/assets/Sitar_Neel Taal_Bageshree_Double.aac', { headers: { Range: 'bytes=100-199' } });
    out.rangeStatus = part.status;
    out.rangeBytes = (await part.arrayBuffer()).byteLength;
    const small = await fetch('/assets/tanpura_06_01.wav', { headers: { Range: 'bytes=0-9' } });
    out.smallRange = small.status === 206 && (await small.arrayBuffer()).byteLength === 10;
    const aac = await fetch('/assets/Sitar_Teentaal_Basant.aac');
    const decoded = await ctx.decodeAudioData(await aac.arrayBuffer());
    out.decodedSeconds = Math.round(decoded.duration);
    out.health = await (await fetch('/health')).json();
    out.api = (await fetch('/api/status')).status;
    out.removed = (await fetch('/separator/', { redirect: 'manual' })).type;
    out.notFound = (await fetch('/no-such-file')).status;
    out.traversal = (await fetch('/assets/..%2f..%2fpackage.json')).status;
    out.storage = (() => { localStorage.setItem('smoke', '1'); return localStorage.getItem('smoke'); })();
    // MP3 export: the worker loads LAME from the app and checks its hash
    out.mp3 = await new Promise(resolve => {
      const w = new Worker('/public/js/lehra/mp3.worker.js');
      w.onmessage = e => { resolve(e.data.type === 'error' ? e.data.message : e.data.type); w.terminate(); };
      w.postMessage({ type: 'start', channels: 2, sr: 44100, kbps: 192 });
      setTimeout(() => resolve('timeout'), 15000);
    });
    // PDF export (Notation Editor)
    out.pdf = await new Promise(resolve => {
      const s = document.createElement('script');
      s.src = '/public/vendor/html2pdf.bundle.min.js';
      s.onload = () => resolve(typeof window.html2pdf);
      s.onerror = () => resolve('failed');
      document.head.append(s);
    });
    // the tours' library, with its integrity hash
    out.tour = await new Promise(resolve => {
      const s = document.createElement('script');
      s.src = '/public/vendor/driver.js.iife.js';
      s.integrity = 'sha384-ZD4UAn12lO2plEJ4lonOHO0fRSCgq0VAuoDx6/rglijDjzDYIXgCexIVu3PFJpJf';
      s.onload = () => resolve(typeof (window.driver && window.driver.js && window.driver.js.driver));
      s.onerror = () => resolve('failed');
      document.head.append(s);
    });
    return out;
  });
  check(probe.secure, 'secure context (needed for the microphone and AudioWorklet)');
  check(probe.worklet && probe.workletLoaded, 'the lehra AudioWorklet loads');
  check(probe.desktopLayer, 'the desktop layer is on the page');
  check(probe.sw === 0, 'no service worker inside the app', String(probe.sw));
  check(probe.fullStatus === 200 && probe.fullLength > 524288, 'big files stream whole', `${probe.fullLength} bytes`);
  check(probe.rangeStatus === 206 && probe.rangeBytes === 100, 'byte ranges on streamed files', `${probe.rangeStatus}, ${probe.rangeBytes} bytes`);
  check(probe.smallRange, 'byte ranges on cached files');
  check(probe.decodedSeconds > 0, 'a lehra recording decodes', `${probe.decodedSeconds} s`);
  check(probe.health.status === 'ok', '/health');
  check(probe.api === 404, 'no server API in the app', String(probe.api));
  check(probe.removed === 'opaqueredirect', 'the AI tools’ pages are gone (they lead home)', probe.removed);
  check(probe.notFound === 404, 'unknown paths are 404');
  check(probe.traversal === 404, 'no way out of the site folder', String(probe.traversal));
  check(probe.storage === '1', 'localStorage works');
  check(probe.mp3 === 'ready', 'MP3 export: LAME loads from the app and passes its hash check', probe.mp3);
  check(probe.pdf === 'function', 'PDF export library loads from the app', probe.pdf);
  check(probe.tour === 'function', 'the tours’ library loads from the app (integrity-checked)', probe.tour);
  const needed = [...new Set(outside.filter(u => !ONLINE_ONLY.test(u)))];
  check(needed.length === 0, 'nothing was needed from the internet', needed.slice(0, 3).join(' '));
} finally {
  await app.close();
  rmSync(profile, { recursive: true, force: true });
}
console.log(failures ? `\n${failures} check(s) failed` : '\nall checks passed');
process.exit(failures ? 1 : 0);
