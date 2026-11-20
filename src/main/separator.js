'use strict';
// The Stem Separator's API, answered by the app itself. The pages (/separator/
// and Practise Along) were written against the C++ server's StemController;
// this is the same contract, so they work unchanged:
//
//   GET    /api/status                  200 when separation can run here
//   POST   /api/separate                multipart: file, [mode=6stems|2stems] → 202 {job_id, status, mode}
//   GET    /api/job_status/{id}         {job_id, status, progress, error, mode, stems, logs}
//   GET    /api/stems/{id}/{stem}.mp3   one stem (byte ranges for seeking)
//   GET    /api/stems_peaks/{id}        waveform peaks for the multitrack view
//   GET    /api/download/{id}           all stems as a zip
//   DELETE /api/cleanup/{id}            delete the job and its files
//
// Unlike the website's server, which forgets everything after an hour, the
// app keeps finished separations on disk for a week (a Practise Along link
// still works tomorrow) and remembers them across restarts.
const crypto = require('node:crypto');
const fs = require('node:fs');
const fsp = require('node:fs/promises');
const path = require('node:path');
const { pipeline } = require('node:stream/promises');
const { Readable } = require('node:stream');
const { fileResponse, json } = require('./static');
const { killTree, run } = require('./proc');

const ALLOWED_EXT = new Set(['.mp3', '.wav', '.flac', '.aac', '.ogg', '.m4a', '.mp4', '.mkv', '.mov', '.webm', '.avi',
  '.wma', '.aiff', '.alac', '']);
const STEMS = { '6stems': ['vocals', 'drums', 'bass', 'guitar', 'piano', 'other'], '2stems': ['vocals', 'no_vocals'] };
const ALLOWED_STEMS = new Set(['vocals.mp3', 'drums.mp3', 'bass.mp3', 'guitar.mp3', 'piano.mp3', 'other.mp3', 'no_vocals.mp3']);
const JOB_ID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;
const MAX_ACTIVE = 4;
const MAX_UPLOAD = 1024 * 1024 * 1024;           // 1 GB: it is the person's own computer
const KEEP_MS = 7 * 24 * 3600 * 1000;           // finished separations are kept a week
const MAX_LOGS = 200;

const ENGINE_MESSAGE = 'The Stem Separator needs its AI engine (Demucs). Set it up from this page, or from the Engine menu.';

const MILESTONES = [
  [10, () => 'Loading htdemucs_6s model weights...'],
  [20, () => 'Model loaded. Analyzing spectral frequencies...'],
  [35, () => 'Applying Hybrid Transformer layers...'],
  [50, () => 'Separating harmonic and percussive components...'],
  [65, two => (two ? 'Isolating the vocals...' : 'Isolating vocals and drums...')],
  [80, two => (two ? 'Mixing the accompaniment (everything but the vocals)...' : 'Extracting bass, guitar, and piano stems...')],
  [90, () => 'Finalizing audio rendering and saving outputs...'],
];

/** The progress a Demucs (tqdm) line reports, clamped like the C++ server: 10..95, or null. */
function progressFrom(line) {
  const m = /(\d{1,3})%\|/.exec(line);
  if (!m) return null;
  return Math.min(95, Math.max(10, Number(m[1])));
}

function createSeparator({ paths, engine }) {
  const root = paths.separatorData;
  const uploads = path.join(root, 'uploads');
  const stemsDir = path.join(root, 'stems');
  const jobs = new Map();
  const queue = [];
  let running = null;   // { job, child }

  const outDir = id => path.join(stemsDir, `out_${id}`);
  const zipPath = id => path.join(stemsDir, `${id}_stems.zip`);

  const toJson = job => ({
    job_id: job.id,
    status: job.status,
    progress: job.progress,
    error: job.error || '',
    mode: job.mode,
    stems: STEMS[job.mode],
    logs: job.logs,
  });

  function log(job, line) {
    job.logs.push(line);
    if (job.logs.length > MAX_LOGS) job.logs.splice(0, job.logs.length - MAX_LOGS);
  }

  /** A finished job saved by an earlier run of the app. */
  function fromDisk(id) {
    try {
      const saved = JSON.parse(fs.readFileSync(path.join(outDir(id), 'job.json'), 'utf8'));
      if (saved.job_id !== id) return null;
      const job = { id, status: 'completed', progress: 100, error: '', mode: saved.mode, logs: saved.logs || [], createdAt: saved.createdAt };
      jobs.set(id, job);
      return job;
    } catch {
      return null;
    }
  }
  const getJob = id => jobs.get(id) || fromDisk(id);

  async function work() {
    if (running || !queue.length) return;
    const job = queue.shift();
    const python = await engine.pythonFor('separator');
    if (!python) {
      job.status = 'error';
      job.error = ENGINE_MESSAGE;
      await fsp.rm(job.input, { force: true });
      return work();
    }
    job.status = 'processing';
    job.progress = 10;
    log(job, 'Initializing AI Stem Separation engine...');
    const seen = new Set();
    const two = job.mode === '2stems';
    const cmd = [...python, path.join(paths.engine, 'separator_job.py'), '--id', job.id, '--input', job.input,
      '--stems-dir', stemsDir, ...(two ? ['--two-stems'] : [])];
    let result = null;
    const proc = run(cmd, {
      onLine: line => {
        if (line.startsWith('@@DONE ')) {
          try { result = JSON.parse(line.slice(7)); } catch { /* reported below */ }
          return;
        }
        if (line.startsWith('@@ERROR ')) {
          job.error = line.slice(8);
          return;
        }
        const pct = progressFrom(line);
        if (pct === null) {
          if (line.trim()) log(job, line.trim());
          return;
        }
        job.progress = Math.max(job.progress, pct);
        for (const [at, text] of MILESTONES) {
          if (pct >= at && !seen.has(at)) {
            seen.add(at);
            log(job, text(two));
          }
        }
      },
    });
    running = { job, child: proc.child };
    const { code, error } = await proc.done;
    running = null;

    if (job.cancelled) {
      // cleanup() removed it while it ran
    } else if (code === 0 && result) {
      job.status = 'completed';
      job.progress = 100;
      log(job, 'Stem separation and analysis complete!');
      await fsp.writeFile(path.join(outDir(job.id), 'job.json'),
        JSON.stringify({ job_id: job.id, mode: job.mode, logs: job.logs.slice(-20), createdAt: job.createdAt }));
    } else {
      job.status = 'error';
      job.error = job.error || (error ? `Could not start Python: ${error.message}` : `Demucs failed with exit code ${code}`);
    }
    await removeInputs(job.id);
    work();
  }

  async function removeInputs(id) {
    let names = [];
    try { names = await fsp.readdir(uploads); } catch { return; }
    await Promise.all(names.filter(n => n.startsWith(id)).map(n => fsp.rm(path.join(uploads, n), { force: true, recursive: true })));
  }

  async function separate(request) {
    if (Number(request.headers.get('content-length') || 0) > MAX_UPLOAD) {
      return json(413, { error: 'That file is too large (the limit is 1 GB).' });
    }
    if (!(await engine.pythonFor('separator'))) return json(503, { error: ENGINE_MESSAGE, code: 'engine_missing' });
    let form;
    try {
      form = await request.formData();
    } catch {
      return json(400, { error: 'No file uploaded' });
    }
    const file = [...form.values()].find(v => typeof v === 'object' && v && typeof v.arrayBuffer === 'function');
    if (!file) return json(400, { error: 'No file uploaded' });
    const ext = path.extname(file.name || '').toLowerCase();
    if (!ALLOWED_EXT.has(ext)) return json(400, { error: `Unsupported file extension: ${ext}` });
    const mode = form.get('mode') || '6stems';
    if (!STEMS[mode]) return json(400, { error: `Unknown separation mode: ${mode}` });
    const active = [...jobs.values()].filter(j => j.status === 'queued' || j.status === 'processing').length;
    if (active >= MAX_ACTIVE) {
      return json(503, { error: 'The separator is busy right now. Please try again in a few minutes.' });
    }

    const id = crypto.randomUUID();
    await fsp.mkdir(uploads, { recursive: true });
    await fsp.mkdir(stemsDir, { recursive: true });
    const input = path.join(uploads, id + ext);
    try {
      await pipeline(Readable.fromWeb(file.stream()), fs.createWriteStream(input));
    } catch {
      await fsp.rm(input, { force: true });
      return json(500, { error: 'Failed to save uploaded file' });
    }
    const job = { id, status: 'queued', progress: 0, error: '', mode, logs: [], input, createdAt: Date.now() };
    jobs.set(id, job);
    queue.push(job);
    work();
    return json(202, { job_id: id, status: 'queued', mode });
  }

  async function cleanup(id) {
    const job = jobs.get(id);
    if (job) {
      job.cancelled = true;
      const q = queue.indexOf(job);
      if (q >= 0) queue.splice(q, 1);
      if (running && running.job === job) await killTree(running.child);
    }
    await fsp.rm(outDir(id), { recursive: true, force: true });
    await fsp.rm(zipPath(id), { force: true });
    await removeInputs(id);
    jobs.delete(id);
    return json(200, { status: 'cleaned' });
  }

  /** Delete separations older than a week (and anything a crash left behind). */
  async function sweep() {
    let names = [];
    try { names = await fsp.readdir(stemsDir); } catch { return; }
    const cutoff = Date.now() - KEEP_MS;
    for (const name of names) {
      const id = name.replace(/^out_/, '').slice(0, 36);
      if (!JOB_ID.test(id)) continue;
      const job = jobs.get(id);
      if (job && (job.status === 'queued' || job.status === 'processing')) continue;
      try {
        const st = await fsp.stat(path.join(stemsDir, name));
        if (st.mtimeMs < cutoff) {
          await fsp.rm(path.join(stemsDir, name), { recursive: true, force: true });
          jobs.delete(id);
        }
      } catch { /* already gone */ }
    }
  }
  setTimeout(sweep, 10000).unref();
  setInterval(sweep, 3600 * 1000).unref();

  async function handle(request, url) {
    if (request.method === 'OPTIONS') return new Response(null, { status: 204 });
    const parts = url.pathname.split('/').filter(Boolean).slice(1);   // after "api"
    const [op, id, stem] = parts;
    const get = request.method === 'GET' || request.method === 'HEAD';

    if (op === 'status' && get && parts.length === 1) {
      const ready = await engine.pythonFor('separator');
      return ready ? json(200, { status: 'ok', server: 'desktop' })
        : json(503, { error: ENGINE_MESSAGE, code: 'engine_missing' });
    }
    if (op === 'separate' && request.method === 'POST' && parts.length === 1) return separate(request);

    if (!['job_status', 'stems', 'stems_peaks', 'download', 'cleanup'].includes(op)) return json(404, { error: 'Not found' });
    if (!id || !JOB_ID.test(id)) return json(400, { error: 'Invalid job ID format' });

    if (op === 'job_status' && get) {
      const job = getJob(id);
      return job ? json(200, toJson(job)) : json(404, { error: 'Job not found' });
    }
    if (op === 'stems' && get) {
      if (!ALLOWED_STEMS.has(stem || '')) return json(400, { error: 'Invalid stem name' });
      const file = path.join(outDir(id), stem);
      if (!fs.existsSync(file)) return json(404, { error: 'Stem file not found' });
      return fileResponse(file, request, { cache: false, headers: { 'Content-Type': 'audio/mpeg', 'Cache-Control': 'private, max-age=3600' } });
    }
    if (op === 'stems_peaks' && get) {
      const job = getJob(id);
      const file = path.join(outDir(id), 'peaks.json');
      if (!job || job.status !== 'completed') return json(404, { error: 'Job not ready or not found' });
      if (!fs.existsSync(file)) return json(404, { error: 'Peaks not available' });
      return fileResponse(file, request, { cache: false, headers: { 'Cache-Control': 'private, max-age=3600' } });
    }
    if (op === 'download' && get) {
      const file = zipPath(id);
      if (!fs.existsSync(file)) return json(404, { error: 'Zip archive not found' });
      return fileResponse(file, request, {
        cache: false,
        headers: { 'Content-Type': 'application/zip', 'Content-Disposition': `attachment; filename="${id}_stems.zip"` },
      });
    }
    if (op === 'cleanup' && request.method === 'DELETE') return cleanup(id);
    return json(405, { error: 'Method not allowed' });
  }

  async function shutdown() {
    queue.length = 0;
    if (running) await killTree(running.child);
  }

  return { handle, shutdown, sweep, _jobs: jobs };
}

module.exports = { createSeparator, progressFrom };
