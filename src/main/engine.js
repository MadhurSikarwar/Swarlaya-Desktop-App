'use strict';
// The Python side of the app: which Python runs the Audio Lab and which runs
// the Stem Separator (Demucs), and setting one up when the computer has none.
//
// Everything else in the app is JavaScript in the window and needs nothing.
// These two features are the website's Python services, so they need a Python
// with their packages. In order of preference the app uses:
//   1. its own environment (made by "Set up" below, in the app's data folder)
//   2. SWARALAYA_PYTHON, if set
//   3. a Python already on the computer that happens to have the packages
// "Set up" makes (1) from any Python 3.10–3.13 on the computer and installs
// the packages with pip; nothing outside the app's data folder is changed.
const fs = require('node:fs');
const path = require('node:path');
const { capture, killTree, run } = require('./proc');

const FEATURES = {
  audiolab: {
    label: 'Audio Lab',
    modules: ['numpy', 'scipy', 'soundfile', 'librosa', 'pedalboard', 'pyloudnorm', 'noisereduce', 'fastapi',
      'uvicorn', ['multipart', 'python_multipart']],
    ffmpeg: true,
    requirements: 'requirements-audiolab.txt',
    size: 'about 350 MB',
  },
  separator: {
    label: 'Stem Separator',
    modules: ['demucs', 'torch', 'torchaudio', 'soundfile', 'lameenc'],
    ffmpeg: false,
    requirements: 'requirements-separator.txt',
    size: 'about 1 GB',
  },
};

// torch for Demucs: CPU builds (a tenth of the size of the CUDA ones). 2.8 still
// lets torchaudio load audio without torchcodec, which Demucs 4.0.1 relies on.
const TORCH = ['torch==2.8.*', 'torchaudio==2.8.*'];
const TORCH_INDEX = process.platform === 'darwin' ? [] : ['--index-url', 'https://download.pytorch.org/whl/cpu'];

function venvPython(dir) {
  return process.platform === 'win32' ? path.join(dir, 'Scripts', 'python.exe') : path.join(dir, 'bin', 'python3');
}

function systemCandidates() {
  if (process.platform === 'win32') {
    return [['py', '-3.12'], ['py', '-3.13'], ['py', '-3.11'], ['py', '-3.10'], ['py', '-3'], ['python'], ['python3']];
  }
  const list = [['python3.12'], ['python3.13'], ['python3.11'], ['python3'], ['python']];
  // Apps started from the Dock or a launcher don't see Homebrew's PATH
  for (const dir of ['/opt/homebrew/bin', '/usr/local/bin']) {
    for (const v of ['python3.12', 'python3.13', 'python3.11', 'python3']) list.push([path.join(dir, v)]);
  }
  return list;
}

function missingFor(feature, probe) {
  const spec = FEATURES[feature];
  const missing = spec.modules.filter(m => (Array.isArray(m) ? !m.some(x => probe.modules[x]) : !probe.modules[m]))
    .map(m => (Array.isArray(m) ? m[0] : m));
  if (spec.ffmpeg && !probe.ffmpeg && !probe.modules.imageio_ffmpeg) missing.push('ffmpeg');
  return missing;
}

const supportedForSetup = p => p.version[0] === 3 && p.version[1] >= 10 && p.version[1] <= 13 &&
  p.modules.venv && p.modules.ensurepip && !p.venv;

function createEngine({ paths, log = () => {} }) {
  const probeScript = path.join(paths.engine, 'probe.py');
  const listeners = new Set();
  let cached = null;          // the last status() result
  let pending = null;         // a status() in progress
  let installing = null;      // { feature, child, cancelled }

  const emit = p => { for (const fn of listeners) fn(p); };

  async function probe(cmd) {
    const res = await capture([...cmd, probeScript], { timeout: 20000 });
    if (!res.ok) return null;
    try {
      const line = res.stdout.trim().split(/\r?\n/).pop();
      return { cmd, ...JSON.parse(line) };
    } catch {
      return null;
    }
  }

  async function scan() {
    const list = [];
    const own = venvPython(paths.venv);
    if (fs.existsSync(own)) list.push({ cmd: [own], managed: true });
    if (process.env.SWARALAYA_PYTHON) list.push({ cmd: [process.env.SWARALAYA_PYTHON], fromEnv: true });
    for (const cmd of systemCandidates()) list.push({ cmd });

    const probes = await Promise.all(list.map(async c => {
      const p = await probe(c.cmd);
      return p && { ...p, managed: !!c.managed, fromEnv: !!c.fromEnv };
    }));
    const seen = new Set();
    const pythons = probes.filter(p => {
      if (!p) return false;
      const key = path.normalize(p.executable).toLowerCase();
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });

    const features = {};
    for (const name of Object.keys(FEATURES)) {
      const ready = pythons.find(p => missingFor(name, p).length === 0);
      const best = pythons.find(p => p.managed) || pythons[0];
      features[name] = {
        label: FEATURES[name].label,
        ready: !!ready,
        python: ready ? ready.executable : null,
        managed: !!(ready && ready.managed),
        missing: ready ? [] : (best ? missingFor(name, best) : FEATURES[name].modules.map(m => [].concat(m)[0])),
        size: FEATURES[name].size,
      };
      if (ready) features[name].cmd = ready.cmd;
    }
    const base = pythons.find(supportedForSetup) || null;
    return {
      pythons: pythons.map(p => ({ executable: p.executable, version: p.version.join('.'), managed: p.managed })),
      features,
      canSetUp: !!(base || pythons.some(p => p.managed)),
      basePython: base ? { executable: base.executable, version: base.version.join('.') } : null,
      installing: installing ? installing.feature : null,
      checkedAt: Date.now(),
    };
  }

  /** What can run now. Cached; `refresh` scans again (after a setup, or when asked). */
  async function status({ refresh = false } = {}) {
    if (cached && !refresh) return { ...cached, installing: installing ? installing.feature : null };
    if (!pending) {
      pending = scan().then(s => {
        cached = s;
        log('[engine]', JSON.stringify({ audiolab: s.features.audiolab.ready, separator: s.features.separator.ready }));
        return s;
      }).finally(() => { pending = null; });
    }
    return pending;
  }

  /** The command that runs Python for `feature`, or null if nothing can. */
  async function pythonFor(feature) {
    const s = await status();
    return s.features[feature].ready ? s.features[feature].cmd : null;
  }

  async function step(feature, label, cmd) {
    emit({ feature, stage: label });
    log('[engine]', cmd.join(' '));
    const job = run(cmd, { onLine: line => emit({ feature, line }) });
    installing.child = job.child;
    const { code, error } = await job.done;
    installing.child = null;
    if (installing.cancelled) throw new Error('Set-up was cancelled.');
    if (code !== 0) throw new Error(error ? error.message : `${label} failed (exit code ${code}).`);
  }

  /** Make the app's own Python environment (if needed) and install what `feature` needs. */
  async function install(feature) {
    if (!FEATURES[feature]) throw new Error(`Unknown feature: ${feature}`);
    if (installing) throw new Error(`${FEATURES[installing.feature].label} is being set up already.`);
    installing = { feature, child: null, cancelled: false };
    try {
      const s = await status({ refresh: true });
      const own = venvPython(paths.venv);
      if (!fs.existsSync(own)) {
        const base = s.basePython;
        if (!base) {
          throw Object.assign(new Error('Python 3.10–3.13 is needed to set this up, and none was found on this computer.'),
            { code: 'no_python' });
        }
        fs.mkdirSync(path.dirname(paths.venv), { recursive: true });
        await step(feature, `Creating the app's Python environment (Python ${base.version})`, [base.executable, '-m', 'venv', paths.venv]);
      }
      await step(feature, 'Updating pip', [own, '-m', 'pip', 'install', '--upgrade', 'pip', '--progress-bar', 'off']);
      if (feature === 'separator') {
        await step(feature, 'Installing PyTorch (CPU)', [own, '-m', 'pip', 'install', ...TORCH, ...TORCH_INDEX, '--progress-bar', 'off']);
      }
      await step(feature, `Installing the ${FEATURES[feature].label} packages`,
        [own, '-m', 'pip', 'install', '-r', path.join(paths.engine, FEATURES[feature].requirements), '--progress-bar', 'off']);
      const after = await status({ refresh: true });
      if (!after.features[feature].ready) {
        throw new Error(`Installed, but still missing: ${after.features[feature].missing.join(', ')}`);
      }
      emit({ feature, done: true, status: after });
      return after;
    } catch (err) {
      emit({ feature, error: err.message, code: err.code || null });
      throw err;
    } finally {
      installing = null;
    }
  }

  async function cancelInstall() {
    if (!installing) return;
    installing.cancelled = true;
    await killTree(installing.child);
  }

  return {
    status,
    pythonFor,
    install,
    cancelInstall,
    onProgress: fn => { listeners.add(fn); return () => listeners.delete(fn); },
    shutdown: cancelInstall,
  };
}

module.exports = { FEATURES, createEngine, missingFor, venvPython };
