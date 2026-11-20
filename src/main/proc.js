'use strict';
// Running helper programs (Python) without console windows, line by line, and
// stopping them together with everything they started.
const { spawn, execFile } = require('node:child_process');

const PY_ENV = { PYTHONUTF8: '1', PYTHONIOENCODING: 'utf-8', PYTHONUNBUFFERED: '1', PIP_NO_INPUT: '1',
  PIP_DISABLE_PIP_VERSION_CHECK: '1' };

/**
 * Start `cmd` (an argument list) and call onLine for every line it writes to
 * stdout or stderr. Progress bars rewrite their line with \r, so \r ends a
 * line too. Resolves {code, signal}; `child` is available right away.
 */
function run(cmd, { cwd, env = {}, onLine = () => {}, onStdoutLine = null } = {}) {
  const child = spawn(cmd[0], cmd.slice(1), {
    cwd,
    env: { ...process.env, ...PY_ENV, ...env },
    windowsHide: true,
    detached: process.platform !== 'win32',   // its own process group, so the whole group can be stopped
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  const split = (stream, cb) => {
    let rest = '';
    stream.setEncoding('utf8');
    stream.on('data', chunk => {
      const parts = (rest + chunk).split(/\r\n|\r|\n/);
      rest = parts.pop();
      for (const line of parts) if (line) cb(line);
    });
    stream.on('end', () => { if (rest) cb(rest); });
  };
  split(child.stdout, onStdoutLine || onLine);
  split(child.stderr, onLine);
  const done = new Promise(resolve => {
    child.on('error', err => resolve({ code: -1, signal: null, error: err }));
    child.on('close', (code, signal) => resolve({ code, signal }));
  });
  return { child, done };
}

/** Run and collect stdout (for short questions such as the probe). */
function capture(cmd, { timeout = 20000, env = {} } = {}) {
  return new Promise(resolve => {
    execFile(cmd[0], cmd.slice(1), {
      timeout, windowsHide: true, maxBuffer: 1024 * 1024, env: { ...process.env, ...PY_ENV, ...env },
    }, (err, stdout, stderr) => resolve({ ok: !err, stdout: String(stdout || ''), stderr: String(stderr || ''), err }));
  });
}

/** Stop a process and its children (a Demucs run, uvicorn and its job workers). */
function killTree(child) {
  if (!child || child.exitCode !== null || child.killed) return Promise.resolve();
  return new Promise(resolve => {
    child.once('close', () => resolve());
    if (process.platform === 'win32') {
      execFile('taskkill', ['/pid', String(child.pid), '/T', '/F'], { windowsHide: true }, () => {});
    } else {
      try { process.kill(-child.pid, 'SIGTERM'); } catch { try { child.kill('SIGTERM'); } catch { /* gone */ } }
      setTimeout(() => {
        try { process.kill(-child.pid, 'SIGKILL'); } catch { /* gone */ }
      }, 3000).unref();
    }
    setTimeout(resolve, 5000).unref();   // never hold the app's exit for long
  });
}

module.exports = { PY_ENV, capture, killTree, run };
