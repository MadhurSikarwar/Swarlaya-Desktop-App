'use strict';
// Choosing a Python (src/main/engine.js): what each feature needs.
const test = require('node:test');
const assert = require('node:assert/strict');
const { FEATURES, missingFor, venvPython } = require('../src/main/engine');

const probe = (mods, ffmpeg = null) => ({ modules: Object.fromEntries(mods.map(m => [m, true])), ffmpeg });
const ALL_LAB = ['numpy', 'scipy', 'soundfile', 'librosa', 'pedalboard', 'pyloudnorm', 'noisereduce', 'fastapi', 'uvicorn'];

test('the Audio Lab needs its packages, python-multipart under either name, and an ffmpeg', () => {
  assert.deepEqual(missingFor('audiolab', probe([...ALL_LAB, 'multipart'], '/usr/bin/ffmpeg')), []);
  assert.deepEqual(missingFor('audiolab', probe([...ALL_LAB, 'python_multipart', 'imageio_ffmpeg'])), []);
  assert.deepEqual(missingFor('audiolab', probe([...ALL_LAB, 'multipart'])), ['ffmpeg']);
  assert.deepEqual(missingFor('audiolab', probe(['numpy', 'multipart'], 'ffmpeg')),
    ['scipy', 'soundfile', 'librosa', 'pedalboard', 'pyloudnorm', 'noisereduce', 'fastapi', 'uvicorn']);
});

test('the separator needs demucs, torch and an mp3 encoder', () => {
  assert.deepEqual(missingFor('separator', probe(['demucs', 'torch', 'torchaudio', 'soundfile', 'lameenc'])), []);
  assert.deepEqual(missingFor('separator', probe(['demucs', 'soundfile'])), ['torch', 'torchaudio', 'lameenc']);
});

test('every feature names a requirements file that exists', () => {
  const fs = require('node:fs');
  const path = require('node:path');
  for (const f of Object.values(FEATURES)) {
    assert.ok(fs.existsSync(path.join(__dirname, '..', 'engine', f.requirements)), f.requirements);
  }
});

test('the app’s own environment lives where the platform puts a venv’s python', () => {
  const p = venvPython('/data/python-engine');
  assert.match(p, process.platform === 'win32' ? /Scripts[\\/]python\.exe$/ : /bin[\\/]python3$/);
});
