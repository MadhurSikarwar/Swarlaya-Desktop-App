// Start the real app and walk through it: every page loads without errors,
// the audio engine's building blocks are there, the files are served the way
// the players need (byte ranges), and the APIs answer.
//
//   npm run smoke                 the app from this checkout
//   npm run smoke -- <exe>        a packaged build (release/win-unpacked/Swaralaya.exe …)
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

const ROUTES = ['/', '/lehra', '/hindustani', '/carnatic', '/notation', '/games', '/practice', '/account', '/audio', '/separator/'];
let failures = 0;
const check = (ok, what, extra = '') => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${extra ? `  (${extra})` : ''}`);
  if (!ok) failures++;
};

const t0 = Date.now();
const app = await electron.launch({
  ...(exe ? { executablePath: exe, args: [] } : { args: [root] }),
  cwd: root,
  env: { ...process.env, SWARALAYA_USER_DATA: profile },
});
try {
  const win = await app.firstWindow();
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
    const res = await win.goto(`http://localhost${route}`);
    await win.waitForLoadState('load');
    await win.waitForTimeout(400);
    const own = errors.filter(e => !/Failed to load resource: the server responded with a status of 503/.test(e));
    check(res && res.ok(), `GET ${route}`, `${res && res.status()}, ${Date.now() - t} ms`);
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
    const buf = await aac.arrayBuffer();
    const decoded = await ctx.decodeAudioData(buf);
    out.decodedSeconds = Math.round(decoded.duration);
    out.health = await (await fetch('/health')).json();
    out.status = (await fetch('/api/status')).status;
    out.notFound = (await fetch('/no-such-file')).status;
    out.traversal = (await fetch('/assets/..%2f..%2fpackage.json')).status;
    out.labHealth = await (await fetch('/api/master/health')).json().catch(() => null);
    out.storage = (() => { localStorage.setItem('smoke', '1'); return localStorage.getItem('smoke'); })();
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
  check([200, 503].includes(probe.status), '/api/status answers', String(probe.status));
  check(probe.notFound === 404, 'unknown paths are 404');
  check(probe.traversal === 404, 'no way out of the site folder', String(probe.traversal));
  check(probe.labHealth && probe.labHealth.service === 'audio-lab', '/api/master/health answers as the Audio Lab',
    probe.labHealth ? probe.labHealth.status : 'no answer');
  check(probe.storage === '1', 'localStorage works');
  console.log(`\nstatus: separator ${probe.status === 200 ? 'ready' : 'not set up'}, audio lab ${probe.labHealth && probe.labHealth.status}`);
} finally {
  await app.close();
  rmSync(profile, { recursive: true, force: true });
}
console.log(failures ? `\n${failures} check(s) failed` : '\nall checks passed');
process.exit(failures ? 1 : 0);
