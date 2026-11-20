'use strict';
// The synced site is the desktop edition (scripts/desktop-edition.mjs): no AI
// tools anywhere a person can reach, and nothing fetched from a CDN.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const web = path.join(__dirname, '..', 'web');
const pages = fs.readdirSync(web, { recursive: true }).filter(f => f.endsWith('index.html')).map(f => path.join(web, f));
const scripts = fs.readdirSync(path.join(web, 'public', 'js'), { recursive: true })
  .filter(f => f.endsWith('.js')).map(f => path.join(web, 'public', 'js', f));

test('the AI tools are not in the app', () => {
  for (const dir of ['separator', 'audio', 'practice', 'public/js/audiolab']) {
    assert.ok(!fs.existsSync(path.join(web, dir)), `${dir} is left out`);
  }
  assert.ok(pages.length >= 7, 'every page is there');
  for (const file of pages) {
    const html = fs.readFileSync(file, 'utf8');
    // the only one left is inside the hidden Practise Along view, which nothing links to
    const links = html.match(/href="\/(separator\/|audio|practice)"/g) || [];
    assert.ok(links.length <= 1, `${path.relative(web, file)}: ${links.join(' ')}`);
    assert.ok(!/class="nav-menu"|AI Studio|Stem Separator<\/strong>|Audio Lab<\/h3>/.test(html), path.relative(web, file));
  }
});

test('nothing is loaded from a CDN: the libraries are in the app and still integrity-checked', () => {
  for (const file of scripts) {
    const src = fs.readFileSync(file, 'utf8');
    assert.ok(!/https:\/\/(cdn\.jsdelivr\.net|cdnjs\.cloudflare\.com|unpkg\.com)/.test(src), path.relative(web, file));
  }
  for (const lib of ['lame.min.js', 'html2pdf.bundle.min.js', 'driver.js.iife.js', 'driver.css']) {
    assert.ok(fs.statSync(path.join(web, 'public', 'vendor', lib)).size > 1000, lib);
  }
  const tour = fs.readFileSync(path.join(web, 'public/js/core/tour.js'), 'utf8');
  assert.match(tour, /'\/public\/vendor\/driver\.js\.iife\.js'/);
  assert.match(tour, /DRIVER_JS_HASH = 'sha384-/);
  assert.match(fs.readFileSync(path.join(web, 'public/js/lehra/mp3.worker.js'), 'utf8'), /'\/public\/vendor\/lame\.min\.js'/);
});
