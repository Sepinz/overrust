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

const menu = document.getElementById('menu');
function setMenu(open, refocus = false) {
  document.body.toggleAttribute('data-menu', open);
  menu?.setAttribute('aria-expanded', String(open));
  if (!open && refocus) menu?.focus();
}
menu?.addEventListener('click', () => setMenu(!document.body.hasAttribute('data-menu')));
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && document.body.hasAttribute('data-menu')) setMenu(false, true);
});
// Wide enough for the full layout: the menu is not a menu any more.
matchMedia('(min-width: 861px)').addEventListener('change', (e) => e.matches && setMenu(false));

/** Arrow keys, Home and End move between tabs: the index to select. */
export function tabKey(e, i, n) {
  const to = { ArrowRight: i + 1, ArrowLeft: i - 1 + n, Home: 0, End: n - 1 }[e.key];
  if (to === undefined) return -1;
  e.preventDefault();
  return to % n;
}

// ---- Copy buttons ------------------------------------------------------------

for (const block of document.querySelectorAll('.code-block')) {
  const copy = block.querySelector('.copy');
  copy?.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(block.querySelector('code').innerText);
      copy.textContent = 'Copied';
    } catch {
      copy.textContent = 'Copy failed';
    }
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
    const to = i < 0 ? -1 : tabKey(e, i, buttons.length);
    if (to < 0) return;
    buttons[to].focus();
    select(buttons[to]);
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
const searchStatus = document.getElementById('search-status');
let index = null;
let shown = [];
let active = 0;

// Fetched once, on the first search; a failed fetch is tried again on the
// next one.
function loadIndex() {
  index ??= fetch(base + 'search.json')
    .then((res) => {
      if (!res.ok) throw new Error(`the search index answered ${res.status}`);
      return res.json();
    })
    .then((all) => all.map((e) => ({ ...e, lt: e.t.toLowerCase(), lw: (e.w || '').toLowerCase() })))
    .catch((e) => {
      index = null;
      throw e;
    });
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
  if (shown.length) input.setAttribute('aria-activedescendant', `sr-${active}`);
  else input.removeAttribute('aria-activedescendant');
  input.setAttribute('aria-expanded', String(shown.length > 0));
  results.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
}

const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

async function search() {
  const q = input.value.trim().toLowerCase().replace(/\s+/g, ' ');
  const words = q.split(' ').filter(Boolean);
  let all;
  try {
    all = await loadIndex();
  } catch (e) {
    shown = [];
    render();
    results.innerHTML = `<li class="sr-empty">Search is unavailable: ${esc(e.message)}. Check the connection and try again.</li>`;
    if (searchStatus) searchStatus.textContent = 'Search is unavailable.';
    return;
  }
  if (q !== input.value.trim().toLowerCase().replace(/\s+/g, ' ')) return;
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
  if (!shown.length) results.innerHTML = `<li class="sr-empty">Nothing matches “${esc(input.value.trim())}”.</li>`;
  if (searchStatus) searchStatus.textContent = q ? `${shown.length} result${shown.length === 1 ? '' : 's'}` : '';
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
