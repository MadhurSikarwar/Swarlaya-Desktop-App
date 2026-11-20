// The Audio Lab through the app: set its engine up the way a user would (the
// "Set up" button: a private Python environment + pip) if it isn't ready, then
// open the page and run a real job (analyse, then master) on a recording.
//
//   node tests/smoke/audiolab-e2e.mjs <tabla.wav> [profile dir]
//
// The profile dir is kept (default .cache/e2e-profile) so the ~350 MB set-up
// happens once; delete it to test the set-up again from scratch.
import { _electron as electron } from 'playwright-core';
import { readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const tabla = process.argv[2];
if (!tabla) {
  console.error('usage: node tests/smoke/audiolab-e2e.mjs <tabla.wav> [profile dir]');
  process.exit(2);
}
const profile = resolve(process.argv[3] || join(root, '.cache', 'e2e-profile'));
const app = await electron.launch({ args: [root], cwd: root, env: { ...process.env, SWARALAYA_USER_DATA: profile } });
let ok = false;
try {
  const win = await app.firstWindow();
  await win.waitForLoadState('load');
  win.on('crash', () => console.log('!! renderer crashed'));
  win.on('console', m => { if (m.type() === 'error') console.log('console error:', m.text()); });
  app.process().stderr.on('data', d => process.stderr.write(`[app] ${d}`));

  let status = await win.evaluate(() => window.swaralayaDesktop.engineStatus(true));
  console.log('audio lab ready:', status.features.audiolab.ready, status.features.audiolab.missing.join(', '));
  if (!status.features.audiolab.ready) {
    console.log(`setting it up with Python ${status.basePython && status.basePython.version}…`);
    const t = Date.now();
    await win.evaluate(() => {
      window.__setupLog = [];
      window.swaralayaDesktop.on('engine:progress', p => window.__setupLog.push(p.stage || p.line || p.error || (p.done && 'done')));
    });
    status = await win.evaluate(() => window.swaralayaDesktop.installEngine('audiolab'));
    const log = await win.evaluate(() => window.__setupLog);
    console.log(log.filter(l => l && !/^\s/.test(l)).slice(-8).join('\n'));
    console.log(`set up in ${Math.round((Date.now() - t) / 1000)} s; ready: ${status.features.audiolab.ready}`);
  }

  // The page finds the service the way it does on the website
  const t1 = Date.now();
  await win.goto('http://localhost/audio');
  await win.waitForFunction(() => {
    const box = document.getElementById('alabServer');
    return box && (box.hidden || /not set up|isn.t set up|not running/i.test(box.innerText));
  }, null, { timeout: 120000 });
  const found = await win.evaluate(() => document.getElementById('alabServer').hidden);
  console.log(`page found the service: ${found} (${Date.now() - t1} ms)`);

  const b64 = readFileSync(tabla).toString('base64');
  const result = await win.evaluate(async data => {
    const bytes = Uint8Array.from(atob(data), c => c.charCodeAt(0));
    const form = new FormData();
    form.append('tabla', new Blob([bytes], { type: 'audio/wav' }), 'tabla.wav');
    form.append('options', '{}');
    form.append('mode', 'analyse');
    const res = await fetch('/api/master/jobs', { method: 'POST', body: form });
    const created = await res.json();
    if (!res.ok) return { error: created };
    const id = created.id || created.job_id;
    const wait = async jobId => {
      for (let i = 0; i < 300; i++) {
        const j = await (await fetch(`/api/master/jobs/${jobId}`)).json();
        if (['done', 'error', 'failed'].includes(j.status)) return j;
        await new Promise(r => setTimeout(r, 1000));
      }
      return { status: 'timeout' };
    };
    const analysed = await wait(id);
    const m = await fetch(`/api/master/jobs/${id}/master`, { method: 'POST', body: (() => { const f = new FormData(); f.append('options', '{}'); return f; })() });
    // mastering an analysed upload is a new job of its own
    const mBody = await m.json().catch(() => null);
    const masterId = m.ok && mBody ? (mBody.id || mBody.job_id) : null;
    const mastered = masterId ? await wait(masterId) : { status: `master ${m.status}`, body: mBody };
    // the report lists each version's files (report.variants.<name>.files)
    const variants = (mastered.report && mastered.report.variants) || {};
    const files = Object.values(variants).flatMap(v => Object.values(v.files || {}));
    let fileStatus = null;
    if (files.length) {
      const res = await fetch(`/api/master/jobs/${masterId}/files/${encodeURIComponent(files[0])}`, { headers: { Range: 'bytes=0-1023' } });
      fileStatus = res.ok ? 200 : res.status;
    }
    const del = [(await fetch(`/api/master/jobs/${id}`, { method: 'DELETE' })).status,
      masterId && (await fetch(`/api/master/jobs/${masterId}`, { method: 'DELETE' })).status];
    return { id, reportKeys: Object.keys(mastered.report || {}).slice(0, 12), analysed: analysed.status, mastered: mastered.status, error: mastered.error, versions: Object.keys(variants), files, fileStatus, del };
  }, b64);
  console.log(result);
  ok = found && !result.error && result.files && result.files.length > 0 && result.fileStatus === 200;
} finally {
  await app.close();
}
console.log(ok ? 'audio lab e2e passed' : 'audio lab e2e FAILED');
process.exit(ok ? 0 : 1);
