// Hammer the app's request path for leaks and crashes: thousands of page-file,
// audio and proxied Audio Lab requests, reporting memory before and after.
//   node tests/smoke/stress.mjs [rounds] [profile dir with the Audio Lab set up]
import { _electron as electron } from 'playwright-core';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const rounds = Number(process.argv[2] || 1500);
const profile = resolve(process.argv[3] || join(root, '.cache', 'e2e-profile'));
const app = await electron.launch({ args: [root], cwd: root, env: { ...process.env, SWARALAYA_USER_DATA: profile } });
let crashed = false;
const metrics = async () => {
  const m = await app.evaluate(({ app: a }) => a.getAppMetrics().map(p => ({ type: p.type, mb: Math.round(p.memory.workingSetSize / 1024) })));
  return m.reduce((acc, p) => { acc[p.type] = (acc[p.type] || 0) + p.mb; return acc; }, {});
};
try {
  const win = await app.firstWindow();
  win.on('crash', () => { crashed = true; console.log('!! renderer crashed'); });
  await win.goto('http://localhost/audio');
  await win.waitForFunction(() => document.getElementById('alabServer')?.hidden, null, { timeout: 60000 }).catch(() => {});
  console.log('before', await metrics());
  const t = Date.now();
  const r = await win.evaluate(async n => {
    let errors = 0, bytes = 0;
    for (let i = 0; i < n; i++) {
      const urls = ['/public/js/main.js', '/assets/Sitar_Neel Taal_Bageshree_Double.aac', '/api/master/health', '/lehra'];
      const res = await Promise.all(urls.map(u => fetch(u, { cache: 'no-store' })));
      for (const x of res) {
        if (!x.ok) errors++;
        bytes += (await x.arrayBuffer()).byteLength;
      }
    }
    return { errors, mb: Math.round(bytes / 1048576) };
  }, rounds);
  console.log(`${rounds * 4} requests in ${Math.round((Date.now() - t) / 1000)} s, ${r.mb} MB moved, ${r.errors} errors`);
  await win.waitForTimeout(3000);
  console.log('after ', await metrics());
} finally {
  await app.close();
}
process.exit(crashed ? 1 : 0);
