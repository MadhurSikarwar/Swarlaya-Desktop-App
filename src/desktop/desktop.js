// The app's own layer on top of the website's pages (added by src/main/site.js).
//
// The pages are the website, unchanged. This adds only what a desktop app
// needs and a website can't do: setting up the AI engine for the Stem
// Separator and the Audio Lab (their Python services run on this computer),
// saying where a saved file went, and an About box.
const desk = window.swaralayaDesktop;

const FEATURE_INFO = {
  separator: {
    title: 'Stem Separator',
    what: 'Splits a song into vocals, drums, bass, guitar, piano and the rest with Demucs, on this computer. Practise Along uses it too.',
  },
  audiolab: {
    title: 'Audio Lab',
    what: 'Cleans up, mixes and masters a tabla recording (with a lehra) for Reels, Shorts and YouTube.',
  },
};

let status = null;
let installing = null;
const logLines = [];

const el = (tag, attrs = {}, ...kids) => {
  const n = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === 'class') n.className = v;
    else if (k.startsWith('on')) n.addEventListener(k.slice(2), v);
    else if (v !== false && v != null) n.setAttribute(k, v === true ? '' : v);
  }
  for (const kid of kids.flat()) if (kid != null) n.append(kid.nodeType ? kid : String(kid));
  return n;
};

// ── Toasts ───────────────────────────────────────────────────────────────────
function toast(text, { action = null, type = '', duration = 6000 } = {}) {
  let stack = document.querySelector('.sd-toasts');
  if (!stack) {
    stack = el('div', { class: 'sd-toasts', role: 'status', 'aria-live': 'polite' });
    document.body.append(stack);
  }
  const t = el('div', { class: `sd-toast ${type}` }, el('span', {}, text));
  if (action) t.append(el('button', { type: 'button', onclick: () => { action.run(); t.remove(); } }, action.label));
  t.append(el('button', { type: 'button', class: 'sd-x', 'aria-label': 'Close', onclick: () => t.remove() }, '×'));
  stack.append(t);
  setTimeout(() => t.remove(), duration);
}

// ── The engine panel ─────────────────────────────────────────────────────────
function panel() {
  let d = document.getElementById('sdEngine');
  if (d) return d;
  d = el('dialog', { id: 'sdEngine', class: 'sd-dialog', 'aria-labelledby': 'sdEngineTitle' },
    el('h2', { id: 'sdEngineTitle' }, 'AI engine'),
    el('p', { class: 'sd-sub' },
      'The Stem Separator and the Audio Lab are Python programs that run on this computer, so nothing you load leaves it. ',
      'Everything else in Swaralaya works without them.'),
    el('div', { class: 'sd-features' }),
    el('div', { class: 'sd-progress', hidden: true },
      el('p', { class: 'sd-stage' }),
      el('pre', { class: 'sd-log', 'aria-label': 'Set-up output' })),
    el('p', { class: 'sd-python' }),
    el('div', { class: 'sd-actions' },
      el('button', { type: 'button', class: 'sd-btn sd-ghost', onclick: () => refresh(true) }, 'Check again'),
      el('button', { type: 'button', class: 'sd-btn', onclick: () => d.close() }, 'Close')));
  d.addEventListener('click', e => { if (e.target === d) d.close(); });
  document.body.append(d);
  return d;
}

function renderPanel() {
  const d = document.getElementById('sdEngine');
  if (!d || !status) return;
  const list = d.querySelector('.sd-features');
  list.replaceChildren(...['separator', 'audiolab'].map(name => {
    const f = status.features[name];
    const busy = installing === name;
    const pill = f.ready ? el('span', { class: 'sd-pill ok' }, 'Ready')
      : busy ? el('span', { class: 'sd-pill busy' }, 'Setting up…') : el('span', { class: 'sd-pill' }, 'Not set up');
    const row = el('div', { class: 'sd-feature' },
      el('div', {}, el('h3', {}, FEATURE_INFO[name].title, ' ', pill), el('p', {}, FEATURE_INFO[name].what),
        !f.ready && f.missing.length ? el('p', { class: 'sd-missing' }, `Needs: ${f.missing.join(', ')}`) : null,
        f.ready ? el('p', { class: 'sd-missing' }, f.managed ? 'Using the app’s own Python.' : `Using ${f.python}`) : null));
    if (!f.ready) {
      if (busy) {
        row.append(el('button', { type: 'button', class: 'sd-btn sd-ghost', onclick: () => desk.cancelInstall() }, 'Cancel'));
      } else if (status.canSetUp) {
        row.append(el('button', { type: 'button', class: 'sd-btn', disabled: !!installing, onclick: () => install(name) },
          `Set up (${f.size})`));
      }
    }
    return row;
  }));
  const py = d.querySelector('.sd-python');
  if (!status.canSetUp) {
    py.replaceChildren('Setting these up needs Python 3.10–3.13 on this computer (python.org, free). ',
      el('button', { type: 'button', class: 'sd-link', onclick: () => desk.openPythonDownload() }, 'Get Python'),
      ' — tick “Add python.exe to PATH” while installing, then choose Check again.');
  } else {
    py.textContent = status.basePython ? `Set-up uses Python ${status.basePython.version}. It goes into the app’s own folder and changes nothing else.` : '';
  }
}

async function refresh(force = false) {
  status = await desk.engineStatus(force);
  if (status.installing) installing = status.installing;
  renderPanel();
  updateCards();
  return status;
}

export async function openPanel() {
  const d = panel();
  if (!d.open) d.showModal();
  await refresh(false);
}

async function install(feature) {
  installing = feature;
  logLines.length = 0;
  const d = panel();
  if (!d.open) d.showModal();
  d.querySelector('.sd-progress').hidden = false;
  d.querySelector('.sd-stage').textContent = 'Starting…';
  d.querySelector('.sd-log').textContent = '';
  renderPanel();
  updateCards();
  try {
    await desk.installEngine(feature);
  } catch { /* the progress event carries the message */ }
}

desk?.on('engine:progress', p => {
  const d = document.getElementById('sdEngine');
  if (p.stage && d) d.querySelector('.sd-stage').textContent = `${p.stage}…`;
  if (p.line) {
    logLines.push(p.line);
    if (logLines.length > 400) logLines.splice(0, logLines.length - 400);
    if (d) {
      const log = d.querySelector('.sd-log');
      log.textContent = logLines.join('\n');
      log.scrollTop = log.scrollHeight;
    }
  }
  if (p.done || p.error) {
    installing = null;
    if (p.status) status = p.status;
    if (d) {
      d.querySelector('.sd-stage').textContent = p.done ? `${FEATURE_INFO[p.feature].title} is ready.` : `Set-up stopped: ${p.error}`;
    }
    renderPanel();
    updateCards();
    if (p.done) {
      toast(`${FEATURE_INFO[p.feature].title} is ready.`, { type: 'ok', action: { label: 'Open it', run: () => openFeature(p.feature) } });
    }
  }
});

function openFeature(feature) {
  const target = feature === 'separator' ? '/separator/' : '/audio';
  if (location.pathname === target) location.reload();
  else location.assign(target);
}

// ── Cards on the pages that need the engine ──────────────────────────────────
const route = () => location.pathname.replace(/\/+$/, '') || '/';
const featureForRoute = () => ({ '/separator': 'separator', '/practice': 'separator', '/audio': 'audiolab' })[route()] || null;

function updateCards() {
  const feature = featureForRoute();
  const show = feature && status && !status.features[feature].ready;
  let card = document.getElementById('sdCard');
  if (!show) {
    card?.remove();
    return;
  }
  const f = status.features[feature];
  const busy = installing === feature;
  const body = [
    el('strong', {}, `${FEATURE_INFO[feature].title}: one-time set-up`),
    el('span', {}, busy ? 'Setting it up — this takes a few minutes, it keeps going in the background.'
      : status.canSetUp ? `It needs its AI engine on this computer (${f.size} download, once).`
        : 'It needs Python 3.10–3.13 on this computer first.'),
  ];
  const btn = el('button', { type: 'button', class: 'sd-btn', onclick: () => (status.canSetUp && !busy ? install(feature) : openPanel()) },
    busy ? 'Show progress' : status.canSetUp ? 'Set up' : 'How to');
  if (!card) {
    card = el('aside', { id: 'sdCard', class: 'sd-card', role: 'region', 'aria-label': 'Set-up needed' });
    // On the Audio Lab page it replaces the website's "start the service" note; elsewhere it floats
    const host = feature === 'audiolab' ? document.getElementById('alabServer') : null;
    if (host) {
      card.classList.add('sd-inline');
      host.prepend(card);
    } else {
      document.body.append(card);
    }
  }
  card.replaceChildren(...[el('div', { class: 'sd-card-text' }, ...body), btn,
    feature === 'audiolab' ? null : el('button', { type: 'button', class: 'sd-x', 'aria-label': 'Hide', onclick: () => card.remove() }, '×')]
    .filter(Boolean));
}

/** The Audio Lab page tells a website visitor to start a command in a terminal: not here. */
let noteAdapted = false;
function adaptAudioLabNote() {
  const box = document.getElementById('alabServer');
  if (!box || noteAdapted) return;
  noteAdapted = true;
  const fix = () => {
    const text = document.getElementById('alabServerText');
    const cmd = document.getElementById('alabServerCmd');
    if (text && /not running on this computer/i.test(text.textContent)) {
      text.textContent = 'The Audio Lab’s engine isn’t set up on this computer yet.';
      if (cmd) cmd.hidden = true;
    }
  };
  new MutationObserver(fix).observe(box, { subtree: true, childList: true, characterData: true });
  fix();
}

desk?.on('audiolab:ready', () => {
  const retry = document.getElementById('alabServerRetry');
  if (retry && !retry.hidden) retry.click();
});

// ── Saved files, the tour, About ─────────────────────────────────────────────
desk?.on('download:done', ({ file, name }) => {
  toast(`Saved ${name}`, { type: 'ok', action: { label: 'Show in folder', run: () => desk.showDownload(file) } });
});
desk?.on('download:failed', ({ name }) => toast(`Couldn’t save ${name}.`, { type: 'err' }));
desk?.on('engine:open-panel', () => openPanel());
desk?.on('desktop:update-ready', ({ version }) => {
  toast(`Swaralaya ${version} is ready — it installs when you close the app.`, { type: 'ok', duration: 12000 });
});
desk?.on('desktop:tour', () => {
  const btn = document.getElementById('tourBtn');
  if (btn) { btn.hidden = false; btn.click(); } else toast('This page has no tour.');
});
desk?.on('desktop:about', async () => {
  const info = await desk.info();
  let source = null;
  try { source = await (await fetch('/SOURCE.json', { cache: 'no-store' })).json(); } catch { /* not there */ }
  let d = document.getElementById('sdAbout');
  if (!d) {
    d = el('dialog', { id: 'sdAbout', class: 'sd-dialog sd-small' });
    d.addEventListener('click', e => { if (e.target === d) d.close(); });
    document.body.append(d);
  }
  d.replaceChildren(...[el('h2', {}, 'Swaralaya'),
    el('p', { class: 'sd-sub' }, `Desktop app ${info.version} · ${info.platform} ${info.arch} · Electron ${info.electron}`),
    source && source.commit ? el('p', { class: 'sd-sub' }, `Website version ${source.commit.slice(0, 7)}`) : null,
    el('div', { class: 'sd-actions' }, el('button', { type: 'button', class: 'sd-btn', onclick: () => d.close() }, 'Close'))]
    .filter(Boolean));
  d.showModal();
});

// ── Following the page's own navigation (it moves between sections without reloading) ──
function onRoute() {
  if (route() === '/audio') adaptAudioLabNote();
  if (featureForRoute() && !status) refresh(false).catch(() => {});
  else updateCards();
}
for (const fn of ['pushState', 'replaceState']) {
  const orig = history[fn];
  history[fn] = function (...args) {
    const r = orig.apply(this, args);
    queueMicrotask(onRoute);
    return r;
  };
}
window.addEventListener('popstate', onRoute);

if (desk) {
  const startUp = () => onRoute();
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', startUp, { once: true });
  else startUp();
  // Pages that need the engine get the card as soon as the app knows (the first scan runs at start-up)
  setTimeout(() => { if (featureForRoute()) refresh(false).catch(() => {}); }, 2500);
}
