'use strict';
// The Stem Separator API (src/main/separator.js) without Demucs: a stand-in
// engine says whether Python is there, and finished jobs are written to disk
// the way a real run leaves them.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { createSeparator, progressFrom } = require('../src/main/separator');

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'sd-sep-'));
const paths = { separatorData: tmp, engine: path.join(__dirname, '..', 'engine') };
let python = null;
const sep = createSeparator({ paths, engine: { pythonFor: async () => python } });
const call = (p, init) => {
  const req = new Request(`http://localhost${p}`, init);
  return sep.handle(req, new URL(req.url));
};
const ID = '0f8fad5b-d9cb-469f-a165-70867728950e';

test.after(async () => {
  await sep.shutdown();
  fs.rmSync(tmp, { recursive: true, force: true });
});

test('progress is read from Demucs’ progress bar like the C++ server does', () => {
  assert.equal(progressFrom(' 45%|████▌     | 26.0/58.5 [00:10<00:12, 2.6seconds/s]'), 45);
  assert.equal(progressFrom('100%|██████████| 58.5/58.5'), 95);
  assert.equal(progressFrom('  2%|▏         | 1/58'), 10);
  assert.equal(progressFrom('Selected model is a bag of 1 models.'), null);
  assert.equal(progressFrom('Separated tracks will be stored in 50% of space'), null);
});

test('without the engine the separator says so (the pages show their own notice)', async () => {
  python = null;
  const res = await call('/api/status');
  assert.equal(res.status, 503);
  assert.equal((await res.json()).code, 'engine_missing');
  const form = new FormData();
  form.append('file', new Blob(['x']), 'song.mp3');
  assert.equal((await call('/api/separate', { method: 'POST', body: form })).status, 503);
});

test('uploads are checked like StemController checks them', async () => {
  python = ['python'];
  assert.equal((await call('/api/status')).status, 200);
  const bad = new FormData();
  bad.append('file', new Blob(['x']), 'song.exe');
  const r1 = await call('/api/separate', { method: 'POST', body: bad });
  assert.equal(r1.status, 400);
  assert.match((await r1.json()).error, /Unsupported file extension: \.exe/);

  const badMode = new FormData();
  badMode.append('file', new Blob(['x']), 'song.mp3');
  badMode.append('mode', '4stems');
  assert.equal((await call('/api/separate', { method: 'POST', body: badMode })).status, 400);

  assert.equal((await call('/api/separate', { method: 'POST', body: new FormData() })).status, 400);
});

test('ids, stem names and unknown jobs', async () => {
  assert.equal((await call('/api/job_status/not-an-id')).status, 400);
  assert.equal((await call(`/api/job_status/${ID}`)).status, 404);
  assert.equal((await call(`/api/stems/${ID}/secret.txt`)).status, 400);
  assert.equal((await call(`/api/stems/${ID}/vocals.mp3`)).status, 404);
  assert.equal((await call(`/api/stems_peaks/${ID}`)).status, 404);
  assert.equal((await call(`/api/download/${ID}`)).status, 404);
  assert.equal((await call('/api/whatever')).status, 404);
  assert.equal((await call('/api/separate', { method: 'OPTIONS' })).status, 204);
});

test('a finished separation is found again after a restart, served, and cleaned up', async () => {
  const out = path.join(tmp, 'stems', `out_${ID}`);
  fs.mkdirSync(out, { recursive: true });
  fs.writeFileSync(path.join(out, 'vocals.mp3'), Buffer.alloc(3000, 1));
  fs.writeFileSync(path.join(out, 'no_vocals.mp3'), Buffer.alloc(3000, 2));
  fs.writeFileSync(path.join(out, 'peaks.json'), '{"vocals":[0.5,1]}');
  fs.writeFileSync(path.join(out, 'job.json'), JSON.stringify({ job_id: ID, mode: '2stems', logs: ['done'] }));
  fs.writeFileSync(path.join(tmp, 'stems', `${ID}_stems.zip`), 'PK');

  const status = await (await call(`/api/job_status/${ID}`)).json();
  assert.equal(status.status, 'completed');
  assert.equal(status.progress, 100);
  assert.deepEqual(status.stems, ['vocals', 'no_vocals']);

  const stem = await call(`/api/stems/${ID}/vocals.mp3`, { headers: { Range: 'bytes=0-99' } });
  assert.equal(stem.status, 206);
  assert.equal(stem.headers.get('content-type'), 'audio/mpeg');
  assert.deepEqual(await (await call(`/api/stems_peaks/${ID}`)).json(), { vocals: [0.5, 1] });
  const zip = await call(`/api/download/${ID}`);
  assert.equal(zip.status, 200);
  assert.match(zip.headers.get('content-disposition'), /attachment/);

  assert.deepEqual(await (await call(`/api/cleanup/${ID}`, { method: 'DELETE' })).json(), { status: 'cleaned' });
  assert.equal(fs.existsSync(out), false);
  assert.equal((await call(`/api/job_status/${ID}`)).status, 404);
});
