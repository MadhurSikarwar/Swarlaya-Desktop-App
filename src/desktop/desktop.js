// The app's own layer on top of the website's pages (added by src/main/site.js).
//
// The pages are the website's practice tools, unchanged. This adds only what a
// desktop app needs and a website can't do: saying where a saved file went (with
// "Show in folder"), the menu's tour and About items, and a note when an update
// is ready to install.
const desk = window.swaralayaDesktop;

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

if (desk) {
  desk.on('download:done', ({ file, name }) => {
    toast(`Saved ${name}`, { type: 'ok', action: { label: 'Show in folder', run: () => desk.showDownload(file) } });
  });
  desk.on('download:failed', ({ name }) => toast(`Couldn’t save ${name}.`, { type: 'err' }));
  desk.on('desktop:update-ready', ({ version }) => {
    toast(`Swaralaya ${version} is ready — it installs when you close the app.`, { type: 'ok', duration: 12000 });
  });
  desk.on('desktop:tour', () => {
    const btn = document.getElementById('tourBtn');
    if (btn) {
      btn.hidden = false;
      btn.click();
    } else {
      toast('This page has no tour.');
    }
  });
  desk.on('desktop:about', async () => {
    const info = await desk.info();
    let source = null;
    try { source = await (await fetch('/SOURCE.json', { cache: 'no-store' })).json(); } catch { /* not there */ }
    let d = document.getElementById('sdAbout');
    if (!d) {
      d = el('dialog', { id: 'sdAbout', class: 'sd-dialog' });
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
}
