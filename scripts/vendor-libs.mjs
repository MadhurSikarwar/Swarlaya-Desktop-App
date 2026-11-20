// The few libraries the website loads from a CDN on first use: the app ships
// them instead, so the whole app works with no internet connection.
//
//   lamejs 1.2.1     MP3 export in the Lehra Player       (cdnjs)
//   html2pdf 0.10.1  PDF export in the Notation Editor    (cdnjs)
//   driver.js 1.8.0  the guided tours                     (jsDelivr)
//
// Each file is checked against a pinned hash (the same ones the website uses
// for its Subresource Integrity checks, where it has them) and kept in vendor/.
// Run this only to change a version; sync-web.mjs copies vendor/ into the app.
//
//   node scripts/vendor-libs.mjs
import { createHash } from 'node:crypto';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = resolve(dirname(fileURLToPath(import.meta.url)), '..');

export const LIBS = [
  {
    file: 'lame.min.js',
    url: 'https://cdnjs.cloudflare.com/ajax/libs/lamejs/1.2.1/lame.min.js',
    sha512: 'xT0S/xXvkrfkRXGBPlzZPCAncnMK5c1N7slRkToUbv8Z901aUEuKO84tLy8dWU+3ew4InFEN7TebPaVMy2npZw==',
  },
  {
    file: 'html2pdf.bundle.min.js',
    url: 'https://cdnjs.cloudflare.com/ajax/libs/html2pdf.js/0.10.1/html2pdf.bundle.min.js',
    // cdnjs' published SRI hash for this file
    sha512: 'GsLlZN/3F2ErC5ifS5QtgpiJtWd43JWSuIgh7mbzZ8zBps+dvLusV+eNQATqgA/HdeKFVgA5v3S/cIrLF7QnIg==',
  },
  {
    file: 'driver.js.iife.js',
    url: 'https://cdn.jsdelivr.net/npm/driver.js@1.8.0/dist/driver.js.iife.js',
    sha384: 'ZD4UAn12lO2plEJ4lonOHO0fRSCgq0VAuoDx6/rglijDjzDYIXgCexIVu3PFJpJf',
  },
  {
    file: 'driver.css',
    url: 'https://cdn.jsdelivr.net/npm/driver.js@1.8.0/dist/driver.css',
    sha384: 'XUGWln86d3kDvw/W1Qbii8QQyeWs2LcFYfGhYrmSZ0ZiXxowttKpfdhPdLE+WMFx',
  },
];

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const out = join(here, 'vendor');
  mkdirSync(out, { recursive: true });
  for (const lib of LIBS) {
    const res = await fetch(lib.url);
    if (!res.ok) throw new Error(`${lib.url}: HTTP ${res.status}`);
    const body = Buffer.from(await res.arrayBuffer());
    const algo = lib.sha512 ? 'sha512' : 'sha384';
    const got = createHash(algo).update(body).digest('base64');
    if (got !== lib[algo]) throw new Error(`${lib.file}: ${algo} is ${got}, expected ${lib[algo]}`);
    writeFileSync(join(out, lib.file), body);
    console.log(`vendor/${lib.file}  ${(body.length / 1024).toFixed(0)} KB  ${algo} ok`);
  }
}
