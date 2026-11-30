// What every page shares: search (press / or Ctrl+K), the colour theme,
// the docs menu on small screens and copy buttons on code.

const root = document.documentElement;
const base = root.dataset.root || './';

// ---- Theme ---------------------------------------------------------------

const themeButton = document.getElementById('theme');
function applyTheme(t) {
  if (t) root.dataset.theme = t;
  else delete root.dataset.theme;
  if (themeButton) {
    const dark = t ? t === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches;
    themeButton.setAttribute('aria-pressed', String(dark));
  }
}
function storedTheme() {
  try {
    return localStorage.getItem('overrust.theme');
  } catch {
    return null;
  }
}
applyTheme(storedTheme());
themeButton?.addEventListener('click', () => {
  const dark = themeButton.getAttribute('aria-pressed') === 'true';
  const next = dark ? 'light' : 'dark';
  try {
    localStorage.setItem('overrust.theme', next);
  } catch {
    // Not remembered; the theme still changes.
  }
  applyTheme(next);
});

// ---- Docs menu -------------------------------------------------------------

document.getElementById('menu')?.addEventListener('click', (e) => {
  const open = document.body.toggleAttribute('data-menu');
  e.currentTarget.setAttribute('aria-expanded', String(open));
});

// ---- Copy buttons ------------------------------------------------------------

for (const block of document.querySelectorAll('.code-block')) {
  const copy = block.querySelector('.copy');
  copy?.addEventListener('click', async () => {
    await navigator.clipboard.writeText(block.querySelector('code').innerText);
    copy.textContent = 'Copied';
    setTimeout(() => (copy.textContent = 'Copy'), 1500);
  });
}

// ---- System tabs (install page) ------------------------------------------------

for (const list of document.querySelectorAll('.os-tabs')) {
  const buttons = [...list.querySelectorAll('[role="tab"]')];
  const select = (b) => {
    for (const x of buttons) {
      const on = x === b;
      x.setAttribute('aria-selected', String(on));
      x.tabIndex = on ? 0 : -1;
      document.getElementById(x.getAttribute('aria-controls')).hidden = !on;
    }
  };
  if (/Windows/.test(navigator.userAgent)) select(buttons[1]);
  list.addEventListener('click', (e) => {
    const b = e.target.closest('[role="tab"]');
    if (b) select(b);
  });
  list.addEventListener('keydown', (e) => {
    const i = buttons.indexOf(document.activeElement);
    if (i < 0 || !['ArrowLeft', 'ArrowRight'].includes(e.key)) return;
    const b = buttons[(i + 1) % buttons.length];
    b.focus();
    select(b);
  });
}

// ---- Reference filter --------------------------------------------------------

const filter = document.getElementById('ref-q');
if (filter) {
  const entries = [...document.querySelectorAll('#ref-list > .ref-entry')];
  const count = document.getElementById('ref-count');
  const apply = () => {
    const words = filter.value.toLowerCase().replace(/\s+/g, ' ').trim().split(' ').filter(Boolean);
    // "set ability" matches set_ability_1 and "Set Ability 1".
    const hit = (s) => words.every((w) => s.includes(w) || s.replace(/_/g, ' ').includes(w));
    let shown = 0;
    for (const e of entries) {
      const rows = [...e.querySelectorAll('tr[data-s]')];
      const all = hit(e.dataset.s);
      let any = all;
      if (rows.length && words.length && !hit(e.id.toLowerCase())) {
        // In a table of constants, show only the matching rows.
        for (const r of rows) {
          const m = hit(r.dataset.s);
          r.hidden = !m;
          any ||= m;
        }
      } else rows.forEach((r) => (r.hidden = false));
      e.hidden = !any;
      if (any) shown++;
    }
    count.textContent = words.length ? `${shown} of ${entries.length}` : `${entries.length} in all`;
    const q = filter.value.trim();
    history.replaceState(null, '', q ? `?q=${encodeURIComponent(q)}${location.hash}` : location.pathname + location.hash);
  };
  filter.value = new URLSearchParams(location.search).get('q') || '';
  filter.addEventListener('input', apply);
  apply();
}

// ---- Search ----------------------------------------------------------------

const dialog = document.getElementById('search');
const input = document.getElementById('search-input');
const results = document.getElementById('search-results');
let index = null;
let shown = [];
let active = 0;

async function loadIndex() {
  if (!index) {
    const res = await fetch(base + 'search.json');
    index = (await res.json()).map((e) => ({ ...e, lt: e.t.toLowerCase(), lw: (e.w || '').toLowerCase() }));
  }
  return index;
}

// Ranks an entry for the words typed: whole name, then prefix, then
// substring; names beat Workshop names beat body text.
function score(e, q, words) {
  let s = 0;
  if (e.lt === q || e.lw === q) s += 100;
  else if (e.lt.startsWith(q) || e.lw.startsWith(q)) s += 60;
  else if (e.lt.includes(q) || e.lw.includes(q)) s += 35;
  for (const w of words) {
    if (e.lt.includes(w) || e.lw.includes(w)) s += 10;
    else if ((e.x || '').toLowerCase().includes(w)) s += 2;
    else return 0;
  }
  return s + (e.k === 'page' ? 6 : e.k === 'section' ? 3 : 0);
}

function render() {
  results.innerHTML = shown
    .map(
      (e, i) => `<li role="option" id="sr-${i}" aria-selected="${i === active}">
        <a href="${base + e.u}"><span class="sr-kind">${e.k}</span><span class="sr-title">${esc(e.t)}</span>
        ${e.w ? `<span class="sr-workshop">${esc(e.w)}</span>` : ''}
        ${e.p ? `<span class="sr-page">${esc(e.p)}</span>` : ''}
        ${e.x ? `<span class="sr-text">${esc(e.x)}</span>` : ''}</a></li>`,
    )
    .join('');
  input.setAttribute('aria-activedescendant', shown.length ? `sr-${active}` : '');
  results.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
}

const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

async function search() {
  const q = input.value.trim().toLowerCase().replace(/\s+/g, ' ');
  const words = q.split(' ').filter(Boolean);
  const all = await loadIndex();
  if (!q) {
    shown = all.filter((e) => e.k === 'page').slice(0, 12);
  } else {
    // Snake case and Workshop names: "set ability" finds set_ability_1.
    const q2 = q.replace(/ /g, '_');
    shown = all
      .map((e) => [Math.max(score(e, q, words), score(e, q2, [q2])), e])
      .filter(([s]) => s > 0)
      .sort((a, b) => b[0] - a[0] || a[1].t.length - b[1].t.length)
      .slice(0, 40)
      .map(([, e]) => e);
  }
  active = 0;
  render();
}

function openSearch() {
  if (!dialog.open) dialog.showModal();
  input.select();
  search();
}

document.getElementById('search-open')?.addEventListener('click', openSearch);
input?.addEventListener('input', search);
input?.addEventListener('keydown', (e) => {
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    if (!shown.length) return;
    active = (active + (e.key === 'ArrowDown' ? 1 : shown.length - 1)) % shown.length;
    render();
  } else if (e.key === 'Enter' && shown[active]) {
    e.preventDefault();
    location.href = base + shown[active].u;
    dialog.close();
  }
});
dialog?.addEventListener('click', (e) => {
  if (e.target === dialog) dialog.close();
});
document.addEventListener('keydown', (e) => {
  const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName);
  if ((e.key === 'k' && (e.ctrlKey || e.metaKey)) || (e.key === '/' && !typing)) {
    e.preventDefault();
    openSearch();
  }
});
