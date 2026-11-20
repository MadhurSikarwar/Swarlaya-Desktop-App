'use strict';
// The Audio Lab: the website's Python service (engine/audio_lab, FastAPI) run
// on this computer and reached at /api/master/… exactly as on the site.
//
// It is started the first time it is needed (the Audio Lab page asks for its
// /health), not with the app, so the app opens just as fast for everyone who
// never mixes a recording; and stopped with the app. It listens on a random
// loopback port that only the app knows.
const fs = require('node:fs');
const net = require('node:net');
const path = require('node:path');
const { json } = require('./static');
const { killTree, run } = require('./proc');

const PREFIX = '/api/master';
const HOP_BY_HOP = new Set(['connection', 'keep-alive', 'proxy-authenticate', 'proxy-authorization', 'te', 'trailers',
  'transfer-encoding', 'upgrade', 'host', 'content-length', 'content-encoding']);
const START_TIMEOUT_MS = 90000;
// The page gives its first /health a few seconds; Python usually needs ~3 s to start
const FIRST_HEALTH_WAIT_MS = 5500;

const UNAVAILABLE = {
  service: 'audio-lab',
  status: 'unavailable',
  code: 'engine_missing',
  error: 'The Audio Lab needs its engine (Python packages). Set it up from this page, or from the Engine menu.',
};

function freePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.unref();
    srv.on('error', reject);
    srv.listen(0, '127.0.0.1', () => {
      const { port } = srv.address();
      srv.close(() => resolve(port));
    });
  });
}

function createAudioLab({ paths, engine, onReady = () => {} }) {
  const healthCache = path.join(paths.audioLabData, 'last-health.json');
  let service = null;      // { child, port, ready: Promise<boolean>, up: boolean }
  let lastError = null;

  async function start() {
    const python = await engine.pythonFor('audiolab');
    if (!python) return null;
    fs.mkdirSync(paths.audioLabData, { recursive: true });
    const port = await freePort();
    const logLines = [];
    const proc = run([...python, '-m', 'uvicorn', 'audio_lab.server:app', '--host', '127.0.0.1', '--port', String(port),
      '--log-level', 'warning', '--no-access-log'], {
      cwd: paths.engine,
      env: {
        AUDIO_LAB_DATA: path.join(paths.audioLabData, 'jobs'),
        AUDIO_LAB_CORS_ORIGINS: 'http://localhost',
        AUDIO_LAB_TANPURA: path.join(paths.web, 'assets', 'tanpura_06_01.wav'),
        // one person on their own computer: no per-visitor limits to speak of
        AUDIO_LAB_MAX_ACTIVE_PER_IP: '4',
        AUDIO_LAB_MAX_UPLOAD_MB: '2000',
        AUDIO_LAB_MAX_SIDE_UPLOAD_MB: '500',
      },
      onLine: line => {
        logLines.push(line);
        if (logLines.length > 60) logLines.shift();
      },
    });
    const svc = { child: proc.child, port, up: false, exited: false, log: logLines };
    proc.done.then(({ code, error }) => {
      svc.exited = true;
      if (service === svc) service = null;
      if (!svc.up || code) {
        lastError = error ? error.message : `The Audio Lab stopped (exit code ${code}). ${logLines.slice(-5).join(' ')}`;
      }
    });
    svc.ready = (async () => {
      const deadline = Date.now() + START_TIMEOUT_MS;
      while (Date.now() < deadline && !svc.exited) {
        try {
          const res = await fetch(`http://127.0.0.1:${port}${PREFIX}/health`, { signal: AbortSignal.timeout(2000) });
          if (res.ok) {
            const body = await res.json();
            svc.up = true;
            try { fs.writeFileSync(healthCache, JSON.stringify(body)); } catch { /* not important */ }
            onReady();
            return true;
          }
        } catch { /* not listening yet */ }
        await new Promise(r => setTimeout(r, 250));
      }
      return false;
    })();
    return svc;
  }

  /** The running service (started if needed, once however many requests ask at the same time), or null. */
  let starting = null;
  function ensure() {
    if (service) return Promise.resolve(service);
    if (!starting) {
      starting = start().then(svc => {
        if (svc && !svc.exited) service = svc;
        return svc;
      }).finally(() => { starting = null; });
    }
    return starting;
  }

  /** Start it in the background (the Audio Lab page is opening). */
  function warm() {
    ensure().catch(() => {});
  }

  async function proxy(request, url, svc) {
    const headers = {};
    request.headers.forEach((v, k) => { if (!HOP_BY_HOP.has(k.toLowerCase())) headers[k] = v; });
    const init = { method: request.method, headers, redirect: 'manual' };
    if (request.method !== 'GET' && request.method !== 'HEAD' && request.body) {
      init.body = request.body;
      init.duplex = 'half';   // stream uploads through instead of buffering them
    }
    let upstream;
    try {
      upstream = await fetch(`http://127.0.0.1:${svc.port}${url.pathname}${url.search}`, init);
    } catch (err) {
      return json(503, { error: `The Audio Lab is not answering: ${err.message}`, code: 'unavailable' });
    }
    const out = new Headers();
    upstream.headers.forEach((v, k) => { if (!HOP_BY_HOP.has(k.toLowerCase())) out.set(k, v); });
    return new Response(request.method === 'HEAD' ? null : upstream.body, { status: upstream.status, headers: out });
  }

  async function handle(request, url) {
    const isHealth = url.pathname === `${PREFIX}/health`;
    const svc = await ensure();
    if (!svc) return json(isHealth ? 200 : 503, UNAVAILABLE);

    if (!svc.up) {
      if (isHealth) {
        // Answer within the page's patience: wait a little, then (if Python has
        // been started before) say what it said last time; requests after this
        // one wait until it is really up.
        const up = await Promise.race([svc.ready, new Promise(r => setTimeout(() => r(false), FIRST_HEALTH_WAIT_MS))]);
        if (!up) {
          try {
            return json(200, JSON.parse(fs.readFileSync(healthCache, 'utf8')));
          } catch {
            return json(503, { error: 'The Audio Lab is starting…', code: 'starting' });
          }
        }
      } else if (!(await svc.ready)) {
        return json(503, { error: lastError || 'The Audio Lab did not start.', code: 'unavailable' });
      }
    }
    return proxy(request, url, svc);
  }

  async function shutdown() {
    const svc = service;
    service = null;
    if (svc) await killTree(svc.child);
  }

  return { handle, warm, shutdown, status: () => ({ running: !!service, up: !!(service && service.up), lastError }) };
}

module.exports = { createAudioLab };
