// Pull the website into the desktop app.
//
// The website (github.com/MadhurSikarwar/Swarlaya-Music) stays the one place
// the pages are written. This script builds it with its own static build
// (tools/build-static.mjs, the same build Vercel runs) and copies the result
// into web/, and the Audio Lab's Python code into engine/. Nothing in web/ or
// engine/audio_lab/ is edited by hand: desktop-only behaviour lives in src/
// and is added at runtime, so a sync never loses anything.
//
//   npm run sync-web                       uses ../webapp (the usual checkout)
//   npm run sync-web -- path/to/webapp     any other checkout
//   SWARALAYA_WEB=path npm run sync-web
//
// web/SOURCE.json records which website commit the app was built from.
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const site = resolve(process.argv[2] || process.env.SWARALAYA_WEB || join(here, '..', 'webapp'));
const webOut = join(here, 'web');
const engineOut = join(here, 'engine', 'audio_lab');
const buildDir = join(here, '.cache', 'web-build');

if (!existsSync(join(site, 'tools', 'build-static.mjs'))) {
  console.error(`No website checkout at ${site}`);
  console.error('Pass its folder: npm run sync-web -- path/to/Swarlaya-Music');
  process.exit(1);
}

const git = (...args) => {
  try {
    return execFileSync('git', ['-C', site, ...args], { encoding: 'utf8' }).trim();
  } catch {
    return '';
  }
};
const commit = git('rev-parse', 'HEAD');
const dirty = git('status', '--porcelain', '--untracked-files=no');
if (dirty) {
  console.warn('Note: the website checkout has uncommitted changes; they are included in this sync.');
}

// 1. The website, built exactly as for Vercel (a page per route, modulepreload hints).
//    SITE_URL is left unset on purpose: no canonical URLs or sitemap inside an app.
rmSync(buildDir, { recursive: true, force: true });
mkdirSync(dirname(buildDir), { recursive: true });
const env = { ...process.env };
delete env.SITE_URL;
delete env.VERCEL_PROJECT_PRODUCTION_URL;
execFileSync(process.execPath, [join(site, 'tools', 'build-static.mjs'), buildDir], { cwd: site, env, stdio: 'inherit' });

// Files a desktop app has no use for: search-engine verification and robots.
const skip = name => /^google[a-z0-9]+\.html$/i.test(name) || name === 'robots.txt' || name === 'sitemap.xml';
rmSync(webOut, { recursive: true, force: true });
cpSync(buildDir, webOut, {
  recursive: true,
  filter: src => !skip(src.split(sep).pop()) || dirname(src) !== buildDir,
});
rmSync(buildDir, { recursive: true, force: true });

// 2. The Audio Lab's Python service, without its tests, job data or Vercel-only parts.
const labSrc = join(site, 'audio_lab');
const labSkip = new Set(['tests', 'data', '__pycache__', 'Dockerfile', 'requirements-dev.txt']);
rmSync(engineOut, { recursive: true, force: true });
cpSync(labSrc, engineOut, {
  recursive: true,
  filter: src => !relative(labSrc, src).split(sep).some(part => labSkip.has(part)),
});

writeFileSync(join(webOut, 'SOURCE.json'), JSON.stringify({
  repository: 'https://github.com/MadhurSikarwar/Swarlaya-Music',
  commit: commit || null,
  uncommittedChanges: Boolean(dirty),
  syncedAt: new Date().toISOString(),
}, null, 2) + '\n');

let files = 0, bytes = 0;
(function walk(dir) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    const s = statSync(p);
    if (s.isDirectory()) walk(p);
    else { files++; bytes += s.size; }
  }
})(webOut);
console.log(`web/ now holds the website at ${commit ? commit.slice(0, 7) : 'an unknown commit'}: ${files} files, ${(bytes / 1048576).toFixed(1)} MB`);
console.log(`engine/audio_lab/ copied from ${relative(here, labSrc) || labSrc}`);
