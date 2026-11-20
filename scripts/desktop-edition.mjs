// Turns the synced website (web/) into the desktop edition:
//
//   * no AI tools. The Stem Separator, Practise Along and the Audio Lab need
//     servers (Demucs, Python); the app is the practice tools only, complete in
//     the installer. Their pages and scripts are left out and every link, card
//     and menu entry to them is taken off the pages. (The Practise Along view's
//     markup stays, hidden: main.js sets it up at start, but nothing leads there.)
//   * no CDN. The libraries the site fetches on first use (MP3 export, PDF
//     export, the tours) come from vendor/ in the app, checked with the same
//     integrity hashes.
//
// Every edit must find exactly what it expects; if the website's markup has
// changed, the sync stops and says which edit no longer fits, so nothing is
// left half-removed.
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { LIBS } from './vendor-libs.mjs';

/** Apply `edits` ([pattern, replacement, what, count]) to `text`; each must match `count` times (default ≥ 1). */
function edit(text, file, edits) {
  let out = text;
  for (const [pattern, replacement, what, count = null] of edits) {
    let n = 0;
    out = out.replace(pattern, (...args) => {
      n++;
      return typeof replacement === 'function' ? replacement(...args) : replacement;
    });
    if (count === null ? n === 0 : n !== count) {
      throw new Error(`desktop edition: ${what} — expected ${count ?? 'at least one'} in ${file}, found ${n}`);
    }
  }
  return out;
}

const AI_HREF = '\\/(?:separator\\/|practice|audio)';

const PAGE_EDITS = [
  // header: the AI Studio menu
  [/\n {6}<div class="nav-menu">[\s\S]*?\n {6}<\/div>(?=\n {4}<\/nav>)/g, '', 'the AI Studio menu', 1],
  // cards on the home page and the Hindustani page
  [new RegExp(`\\n\\s*<a class="dashboard-card[^"]*" href="${AI_HREF}"[\\s\\S]*?<\\/a>`, 'g'), '', 'AI tool cards', 4],
  // the "All tools" sheet
  [new RegExp(`\\n\\s*<a class="sheet-item[^"]*"(?: aria-current="page")? href="${AI_HREF}"[\\s\\S]*?<\\/a>`, 'g'), '', 'AI tools in the tools sheet', 3],
  // the footer's AI Studio column
  [/\n\s*<nav class="footer-group" aria-labelledby="footStudio">[\s\S]*?<\/nav>/g, '', 'the footer AI Studio column', 1],
  // the AI Studio switcher on the Practise Along and Audio Lab views (never shown now)
  [/\n\s*<nav class="studio-switch" aria-label="AI Studio">[\s\S]*?<\/nav>/g, '', 'the AI Studio switcher', 2],
  // words that promised them
  [/\n\s*<li><strong>AI Stem Separator<\/strong>[^\n]*<\/li>/g, '', 'the AI Stem Separator feature line', 1],
  [/ and AI song accompaniment —/g, ' —', 'the Hindustani page subtitle', 1],
  [/<h2 class="tool-group-title" id="homeCreateTitle">Compose &amp; produce<\/h2>/g,
    '<h2 class="tool-group-title" id="homeCreateTitle">Compose</h2>', 'the Compose heading', 1],
  [/<p class="tool-group-sub">Write it down, learn from recordings, polish your own<\/p>/g,
    '<p class="tool-group-sub">Write your compositions down, hear them, share them</p>', 'the Compose subtitle', 1],
  [/<p class="sheet-group-title">Compose &amp; produce<\/p>/g, '<p class="sheet-group-title">Compose</p>', 'the sheet group title', 1],
  // it is an app now, not a browser tab
  [/, free and in your browser\./g, ', free and offline on your computer.', 'the home page subtitle', 1],
  [/ — all in your browser\./g, ' — all offline on your computer.', 'the Hindustani page subtitle ending', 1],
];

const vendor = file => `/public/vendor/${file}`;
const lib = file => LIBS.find(l => l.file === file);

const SCRIPT_EDITS = {
  'public/js/lehra/mp3.worker.js': [
    [new RegExp(`'${lib('lame.min.js').url.replace(/[.*+?^${}()|[\]\\/]/g, '\\$&')}'`, 'g'), `'${vendor('lame.min.js')}'`, 'the LAME address', 1],
  ],
  'public/js/notation/notation.js': [
    [new RegExp(`'${lib('html2pdf.bundle.min.js').url.replace(/[.*+?^${}()|[\]\\/]/g, '\\$&')}'`, 'g'), `'${vendor('html2pdf.bundle.min.js')}'`, 'the html2pdf address', 1],
  ],
  'public/js/core/tour.js': [
    [new RegExp(`'${lib('driver.js.iife.js').url.replace(/[.*+?^${}()|[\]\\/]/g, '\\$&')}'`, 'g'), `'${vendor('driver.js.iife.js')}'`, 'the driver.js address', 1],
    [new RegExp(`'${lib('driver.css').url.replace(/[.*+?^${}()|[\]\\/]/g, '\\$&')}'`, 'g'), `'${vendor('driver.css')}'`, 'the driver.css address', 1],
    [/ — and AI Studio for the Stem Separator, Practise Along and the Audio Lab\./g, '.', 'the tour’s AI Studio mention', 1],
    [/; below them, writing compositions and the AI tools\./g, '; below them, the Notation Editor.', 'the tour’s AI tools mention', 1],
  ],
};

function walk(dir, fn) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p, fn);
    else fn(p);
  }
}

export function makeDesktopEdition(web, vendorDir) {
  // the AI tools' own pages and scripts
  for (const rel of ['separator', 'audio', 'practice', 'public/js/audiolab', 'public/js/vendor/vercel-blob-client.js']) {
    rmSync(join(web, rel), { recursive: true, force: true });
  }
  let pages = 0;
  walk(web, file => {
    if (!file.endsWith('index.html')) return;
    writeFileSync(file, edit(readFileSync(file, 'utf8'), relative(web, file), PAGE_EDITS));
    pages++;
  });
  for (const [rel, edits] of Object.entries(SCRIPT_EDITS)) {
    const file = join(web, rel);
    writeFileSync(file, edit(readFileSync(file, 'utf8'), rel, edits));
  }
  const out = join(web, 'public', 'vendor');
  mkdirSync(out, { recursive: true });
  for (const { file } of LIBS) {
    const src = join(vendorDir, file);
    if (!existsSync(src)) throw new Error(`vendor/${file} is missing: run node scripts/vendor-libs.mjs`);
    cpSync(src, join(out, file));
  }
  return { pages, libs: LIBS.length };
}
