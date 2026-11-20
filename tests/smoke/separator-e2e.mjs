// A real separation through the app, the way the Stem Separator page does it:
// upload → poll job_status → stems, peaks, zip → Practise Along opens it → cleanup.
// Needs the Stem Separator engine (Demucs) on this computer; takes a minute or more on a CPU.
//
//   node tests/smoke/separator-e2e.mjs [2stems|6stems]
import { _electron as electron } from 'playwright-core';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const mode = process.argv[2] || '2stems';
const profile = mkdtempSync(join(tmpdir(), 'swaralaya-sep-'));
const app = await electron.launch({ args: [root], cwd: root, env: { ...process.env, SWARALAYA_USER_DATA: profile } });
let ok = false;
try {
  const win = await app.firstWindow();
  await win.goto('http://localhost/separator/');
  const t0 = Date.now();
  const id = await win.evaluate(async m => {
    const blob = await (await fetch('/assets/Harmonium_Teentaal_Kirwani.aac')).blob();
    const form = new FormData();
    form.append('file', blob, 'kirwani.aac');
    form.append('mode', m);
    const res = await fetch('/api/separate', { method: 'POST', body: form });
    const body = await res.json();
    if (res.status !== 202) throw new Error(`${res.status} ${JSON.stringify(body)}`);
    return body.job_id;
  }, mode);
  console.log('job', id);
  let job;
  for (;;) {
    job = await win.evaluate(async j => (await fetch(`/api/job_status/${j}`)).json(), id);
    process.stdout.write(`\r${job.status} ${job.progress}%   `);
    if (job.status === 'completed' || job.status === 'error') break;
    await new Promise(r => setTimeout(r, 1500));
  }
  console.log(`\n${job.status} after ${Math.round((Date.now() - t0) / 1000)} s; last log: ${job.logs.slice(-3).join(' | ')}`);
  if (job.status !== 'completed') throw new Error(job.error);

  const r = await win.evaluate(async ({ j, stems }) => {
    const out = {};
    const peaks = await (await fetch(`/api/stems_peaks/${j}`)).json();
    out.peaks = Object.fromEntries(Object.entries(peaks).map(([k, v]) => [k, v.length]));
    for (const s of stems) {
      const res = await fetch(`/api/stems/${j}/${s}.mp3`, { headers: { Range: 'bytes=0-1023' } });
      out[s] = res.status;
    }
    const zip = await fetch(`/api/download/${j}`);
    out.zip = [zip.status, zip.headers.get('content-type'), (await zip.arrayBuffer()).byteLength];
    return out;
  }, { j: id, stems: job.stems });
  console.log(r);

  await win.goto(`http://localhost/practice?job=${id}`);
  await win.waitForTimeout(4000);
  const practice = await win.evaluate(() => document.getElementById('view-practice')?.innerText.slice(0, 300));
  console.log('practice page:', practice.replace(/\s+/g, ' '));

  const cleaned = await win.evaluate(async j => {
    const c = await (await fetch(`/api/cleanup/${j}`, { method: 'DELETE' })).json();
    const after = (await fetch(`/api/job_status/${j}`)).status;
    return [c.status, after];
  }, id);
  console.log('cleanup', cleaned);
  ok = job.stems.every(s => r[s] === 206) && r.zip[0] === 200 && cleaned[1] === 404 &&
    Object.values(r.peaks).every(n => n > 700);
} finally {
  await app.close();
  rmSync(profile, { recursive: true, force: true });
}
console.log(ok ? 'separator e2e passed' : 'separator e2e FAILED');
process.exit(ok ? 0 : 1);
