// The playground: an editor and the `overrust` command line, run in the
// browser. Every panel shows what a command prints; the status bar shows
// the command, so what works here works the same from a terminal.

import { Editor } from './editor.js';
import { Engine } from './engine.js';
import { escapeHtml, highlightWorkshop } from './highlight.js';
import { tabKey } from './site.js';

const FILE = 'main.ovr';
const cfg = JSON.parse(document.getElementById('play-config').textContent);
const $ = (s) => document.querySelector(s);
const engine = new Engine(cfg.worker, cfg.wasm);
const GOALS = ['balanced', 'size', 'speed'];
const MAX_SHARED = 1 << 20;

// Storage may be blocked (private windows, policies): the playground works
// without it.
const store = {
  get(k) {
    try {
      return localStorage.getItem(k);
    } catch {
      return null;
    }
  },
  set(k, v) {
    try {
      localStorage.setItem(k, v);
    } catch {
      // Not saved; nothing else depends on it.
    }
  },
};
const SAVED = 'overrust.play.source';

const state = {
  optimize: true,
  goal: 'balanced',
  tab: 'output',
  generation: 0,
  // Source opened from a link or an example link: not saved over the
  // user's own draft until it is edited.
  opened: null,
  output: '',
  map: null,
  diagnostics: [],
  stale: new Set(['explain', 'tests', 'simulate', 'analyze']),
};

// ---- Sharing and restoring source --------------------------------------

function b64url(bytes) {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}
const unb64url = (s) => Uint8Array.from(atob(s.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));

async function pack(text) {
  const stream = new Blob([text]).stream().pipeThrough(new CompressionStream('deflate-raw'));
  return b64url(new Uint8Array(await new Response(stream).arrayBuffer()));
}

async function unpack(s) {
  // A link inflates to at most 1 MiB: a small hash must not freeze the tab.
  const reader = new Blob([unb64url(s)]).stream().pipeThrough(new DecompressionStream('deflate-raw')).getReader();
  const parts = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    if (size > MAX_SHARED) {
      reader.cancel();
      throw new Error('too large');
    }
    parts.push(value);
  }
  return new TextDecoder().decode(await new Blob(parts).arrayBuffer());
}

async function initialSource() {
  const params = new URLSearchParams(location.hash.slice(1));
  state.goal = GOALS.includes(params.get('goal')) ? params.get('goal') : 'balanced';
  state.optimize = params.get('opt') !== '0';
  if (params.get('code')) {
    try {
      return (state.opened = await unpack(params.get('code')));
    } catch {
      toast('That link’s code could not be read.');
    }
  }
  if (params.get('example')) {
    const ex = cfg.examples.find((e) => e.id === params.get('example'));
    if (ex) return (state.opened = ex.code);
  }
  return store.get(SAVED) || cfg.examples[0].code;
}

// ---- Running commands -------------------------------------------------

const buildFlags = () => [...(state.optimize ? [] : ['--no-opt']), ...(state.goal !== 'balanced' ? ['--goal', state.goal] : [])];

function showCommand(args) {
  $('#play-cmd').textContent = 'overrust ' + args.map((a) => (/\s/.test(a) ? `'${a}'` : a)).join(' ');
}

function parseDiagnostics(stderr) {
  const list = [];
  for (const line of stderr.split('\n')) {
    if (!line.startsWith('{')) continue;
    try {
      const d = JSON.parse(line);
      if (d.severity) list.push(d);
    } catch {
      /* not JSON */
    }
  }
  return list;
}

/** Runs a command, keeping the busy mark while any command runs or waits. */
async function exec(args, options) {
  setBusy(true);
  const r = await engine.run(args, options);
  setBusy(engine.busy);
  return r;
}

async function compile() {
  const gen = ++state.generation;
  const source = editor.value;
  const args = ['compile', FILE, '-o', 'main.ow', '--source-map', 'main.map', '--message-format', 'json', ...buildFlags()];
  const r = await exec(args, { files: { [FILE]: source }, read: ['main.ow', 'main.map'], key: 'compile' });
  if (gen !== state.generation) return;
  if (r.stopped) {
    const status = $('#play-status');
    status.dataset.state = engine.broken ? 'error' : 'warning';
    status.textContent = engine.broken
      ? `The compiler could not run: ${engine.broken}. Reload the page to try again.`
      : r.stderr === 'stopped'
        ? 'Stopped'
        : r.stderr;
    return;
  }
  showCommand(['compile', FILE, ...buildFlags()]);
  const diags = parseDiagnostics(r.stderr);
  // Anything on stderr that is not a diagnostic (a crash) is shown as one.
  const other = r.stderr
    .split('\n')
    .filter((l) => l.trim() && !l.startsWith('{'))
    .join('\n');
  if (other && r.code !== 0 && !diags.length) {
    diags.push({ severity: 'error', code: 'internal', message: other.trim(), file: FILE, line: 0 });
  }
  state.diagnostics = diags;
  editor.setDiagnostics(diags.filter((d) => d.file === FILE));
  renderProblems();
  const ok = r.code === 0 && r.files['main.ow'] !== undefined;
  if (ok) {
    state.output = r.files['main.ow'];
    try {
      state.map = r.files['main.map'] ? JSON.parse(r.files['main.map']) : null;
    } catch {
      // Output without links to the source is still output.
      state.map = null;
    }
    renderOutput();
  }
  $('#play-output').classList.toggle('is-stale', !ok);
  const errors = diags.filter((d) => d.severity === 'error').length;
  const warnings = diags.filter((d) => d.severity === 'warning').length;
  const status = $('#play-status');
  status.dataset.state = errors ? 'error' : warnings ? 'warning' : 'ok';
  status.textContent = errors
    ? `${errors} error${errors > 1 ? 's' : ''}`
    : `Compiled in ${Math.max(1, Math.round(r.ms))} ms` + (warnings ? ` · ${warnings} warning${warnings > 1 ? 's' : ''}` : '');
  const heard = `${errors}/${warnings}`;
  if (heard !== state.heard) {
    state.heard = heard;
    announce(
      errors
        ? `${errors} error${errors > 1 ? 's' : ''}` + (warnings ? `, ${warnings} warning${warnings > 1 ? 's' : ''}` : '')
        : warnings
          ? `Compiled with ${warnings} warning${warnings > 1 ? 's' : ''}`
          : 'Compiled with no problems',
    );
  }
  if (ok) counts(source, gen);
  for (const k of ['explain', 'tests', 'simulate', 'analyze']) state.stale.add(k);
  if (state.tab !== 'output' && state.tab !== 'problems') runTab(state.tab);
  // Opened from a link and not edited: the user's own draft stays saved.
  if (source !== state.opened) store.set(SAVED, source);
}

// Element and variable counts from `stats`, for the status bar.
async function counts(source, gen) {
  const r = await exec(['stats', FILE, ...buildFlags()], { files: { [FILE]: source }, key: 'stats' });
  if (gen !== state.generation || r.code !== 0) return;
  const el = r.stdout.match(/^elements\s+(\d+)/m);
  const rules = r.stdout.match(/^rules\s+(\d+)/m);
  $('#play-counts').textContent = el ? `${Number(el[1]).toLocaleString()} elements · ${rules ? (rules[1] === '1' ? '1 rule' : `${rules[1]} rules`) : '? rules'}` : '';
}

const TABS = {
  explain: async (src) => {
    const [ex, st] = await Promise.all([
      exec(['explain', FILE, ...buildFlags()], { files: { [FILE]: src } }),
      exec(['stats', FILE, ...buildFlags()], { files: { [FILE]: src } }),
    ]);
    showCommand(['explain', FILE, ...buildFlags()]);
    if (ex.stopped) return stoppedPanel(ex, 'explain');
    return textPanel(st.stdout + '\n' + ex.stdout, ex.stderr);
  },
  tests: async (src) => {
    const r = await exec(['test', FILE, '--message-format', 'json', ...buildFlags()], { files: { [FILE]: src } });
    showCommand(['test', FILE, ...buildFlags()]);
    return r.stopped ? stoppedPanel(r, 'tests') : testsPanel(r);
  },
  simulate: async (src) => {
    const r = await exec(['simulate', FILE, ...buildFlags()], { files: { [FILE]: src } });
    showCommand(['simulate', FILE, ...buildFlags()]);
    return r.stopped ? stoppedPanel(r, 'simulate') : textPanel(r.stdout, r.stderr);
  },
  analyze: async (src) => {
    const r = await exec(['analyze', FILE, '--all', ...buildFlags()], { files: { [FILE]: src } });
    showCommand(['analyze', FILE, '--all', ...buildFlags()]);
    return r.stopped ? stoppedPanel(r, 'analyze') : textPanel(r.stdout, r.stderr);
  },
};

async function runTab(tab) {
  if (!TABS[tab] || !state.stale.has(tab)) return;
  state.stale.delete(tab);
  const gen = state.generation;
  const panel = $(`#panel-${tab}`);
  panel.dataset.runs = String(Number(panel.dataset.runs || 0) + 1);
  panel.setAttribute('aria-busy', 'true');
  let html;
  try {
    html = await TABS[tab](editor.value);
  } catch (e) {
    html = `<p class="panel-empty">${escapeHtml(String(e))}</p>`;
  }
  panel.dataset.runs = String(Number(panel.dataset.runs) - 1);
  if (panel.dataset.runs === '0') panel.removeAttribute('aria-busy');
  if (gen !== state.generation) return;
  panel.innerHTML = html;
}

// ---- Rendering ----------------------------------------------------------

// `main.ovr:12` and `main.ovr:12:5` in text become links to the line.
function linkLines(html) {
  return html.replace(
    /\bmain\.ovr:(\d+)(?::(\d+))?/g,
    (m, l, c) => `<a href="#" class="src-link" data-line="${l}" data-col="${c || 1}">${m}</a>`,
  );
}

// A run that was stopped: the tab runs again when shown again.
function stoppedPanel(r, tab) {
  state.stale.add(tab);
  return `<p class="panel-empty">${escapeHtml(r.stderr === 'stopped' ? 'Stopped.' : r.stderr)}</p>`;
}

function textPanel(stdout, stderr) {
  const text = (stdout + (stderr ? '\n' + stderr : '')).trim();
  if (!text) return '<p class="panel-empty">Nothing to show.</p>';
  return `<pre class="panel-text">${linkLines(escapeHtml(text))}</pre>`;
}

function testsPanel(r) {
  const rows = [];
  let summary = null;
  for (const line of r.stdout.split('\n')) {
    if (!line.startsWith('{')) continue;
    let o;
    try {
      o = JSON.parse(line);
    } catch {
      continue;
    }
    if (o.type === 'test') rows.push(o);
    else if (o.type === 'summary') summary = o;
  }
  if (!rows.length) {
    const why = r.stderr.trim() || 'This program has no #[test] functions.';
    return `<p class="panel-empty">${linkLines(escapeHtml(why))}</p>
      <p class="panel-hint">A test is a function marked <code>#[test]</code>; see <a href="${cfg.testingDoc}">Testing</a>.</p>`;
  }
  const items = rows
    .map((t) => {
      const extra = Object.entries(t)
        .filter(([k]) => !['type', 'name', 'result', 'seconds'].includes(k))
        .map(([k, v]) => `<div class="test-detail"><span>${escapeHtml(k)}</span> ${linkLines(escapeHtml(typeof v === 'string' ? v : JSON.stringify(v)))}</div>`)
        .join('');
      return `<li class="test is-${escapeHtml(t.result)}"><span class="test-mark" aria-hidden="true"></span>
        <span class="test-name">${escapeHtml(t.name)}</span><span class="test-time">${escapeHtml(String(t.seconds))} s simulated</span>${extra}</li>`;
    })
    .join('');
  const s = summary
    ? `<p class="test-summary is-${summary.failed ? 'failed' : 'passed'}">${Number(summary.passed)} passed, ${Number(summary.failed)} failed${
        summary.ignored ? `, ${Number(summary.ignored)} ignored` : ''
      }</p>`
    : '';
  const err = r.stderr.trim() ? `<pre class="panel-text">${linkLines(escapeHtml(r.stderr.trim()))}</pre>` : '';
  return s + `<ul class="tests">${items}</ul>` + err;
}

function renderProblems() {
  const list = state.diagnostics;
  $('#tab-problems .count').textContent = list.length || '';
  const panel = $('#panel-problems');
  if (!list.length) {
    panel.innerHTML = '<p class="panel-empty">No problems.</p>';
    return;
  }
  panel.innerHTML = `<ul class="problems">${list
    .map(
      (d, i) => `<li><button class="problem is-${d.severity === 'error' ? 'error' : 'warning'}" data-i="${i}">
        <span class="problem-code">${escapeHtml(d.code || d.severity)}</span>
        <span class="problem-msg">${escapeHtml(d.message)}</span>
        <span class="problem-at">${d.line ? `${escapeHtml(d.file || FILE)}:${Number(d.line)}:${Number(d.column)}` : ''}</span>
        ${d.label ? `<span class="problem-more">${escapeHtml(d.label)}</span>` : ''}
        ${[...(d.notes || []).map((n) => 'note: ' + n), ...(d.help || []).map((h) => 'help: ' + h)]
          .map((t) => `<span class="problem-more">${escapeHtml(t)}</span>`)
          .join('')}
      </button>${
        /^[EW]\d{4}$/.test(d.code || '')
          ? `<a class="problem-doc" href="${cfg.diagnosticsDoc}#${d.code}" target="_blank" rel="noopener">About ${d.code}</a>`
          : ''
      }</li>`,
    )
    .join('')}</ul>`;
}

// The source lines (1-based) an output line came from: the statement and
// the calls it was inlined into.
function sourceOf(outLine) {
  const m = state.map;
  if (!m) return [];
  const entry = m.lines.find(([l]) => l === outLine);
  if (!entry) return [];
  const lines = [];
  for (let o = entry[1]; o >= 0; o = m.origins[o][3]) if (m.origins[o][0] === 0) lines.push(m.origins[o][1]);
  return lines;
}

function outputOf(srcLine) {
  const m = state.map;
  if (!m) return [];
  const hits = new Set();
  m.origins.forEach((o, i) => {
    if (o[0] === 0 && o[1] === srcLine) hits.add(i);
  });
  const inChain = (o) => {
    for (; o >= 0; o = m.origins[o][3]) if (hits.has(o)) return true;
    return false;
  };
  return m.lines.filter(([, o]) => inChain(o)).map(([l]) => l);
}

function renderOutput() {
  const lines = state.output.split('\n');
  if (lines.at(-1) === '') lines.pop();
  const mapped = new Set(state.map ? state.map.lines.map(([l]) => l) : []);
  $('#play-output').innerHTML =
    `<pre class="cv-gutter" aria-hidden="true">${lines.map((_, i) => i + 1).join('\n')}</pre>` +
    `<pre class="cv-code"><code>${lines
      .map((l, i) => `<span class="ol${mapped.has(i + 1) ? ' is-mapped' : ''}" data-l="${i + 1}">${highlightWorkshop(l) || ' '}</span>`)
      .join('\n')}</code></pre>`;
  markOutput(outputOf(editor.cursorLine()));
}

function markOutput(lines) {
  const set = new Set(lines);
  for (const n of $('#play-output').querySelectorAll('.ol.is-marked')) n.classList.remove('is-marked');
  let first = null;
  for (const n of $('#play-output').querySelectorAll('.ol')) {
    if (set.has(Number(n.dataset.l))) {
      n.classList.add('is-marked');
      first ||= n;
    }
  }
  return first;
}

// ---- Interaction --------------------------------------------------------

function setBusy(busy) {
  $('#play').toggleAttribute('data-busy', busy);
}

function toast(text) {
  const t = $('#play-toast');
  t.textContent = text;
  t.hidden = false;
  announce(text);
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => (t.hidden = true), 2600);
}

/** Says `text` to screen readers, through a polite region always present. */
function announce(text) {
  const a = $('#play-announce');
  a.textContent = '';
  // A change after a moment empty is read even when the text repeats.
  clearTimeout(announce.timer);
  announce.timer = setTimeout(() => (a.textContent = text), 60);
}

/**
 * Copies text, or the text a promise gives. Safari allows a copy only in
 * the click itself, so a promise goes through a `ClipboardItem` made then.
 */
async function copy(text, done) {
  try {
    if (typeof text === 'string') await navigator.clipboard.writeText(text);
    else if (typeof ClipboardItem !== 'undefined' && navigator.clipboard.write) {
      const blob = text.then((t) => new Blob([t], { type: 'text/plain' }));
      await navigator.clipboard.write([new ClipboardItem({ 'text/plain': blob })]);
    } else await navigator.clipboard.writeText(await text);
    toast(done);
  } catch {
    toast('The browser did not allow copying. Select the text and copy it by hand.');
  }
}

function selectTab(tab) {
  state.tab = tab;
  for (const b of document.querySelectorAll('[role="tab"]')) {
    const on = b.id === `tab-${tab}`;
    b.setAttribute('aria-selected', on);
    b.tabIndex = on ? 0 : -1;
  }
  for (const p of document.querySelectorAll('[role="tabpanel"]')) p.hidden = p.id !== `panel-${tab}`;
  if (tab === 'output') showCommand(['compile', FILE, ...buildFlags()]);
  runTab(tab);
}

let timer;
const editor = new Editor($('#play-editor'), {
  label: 'OverRust source (main.ovr)',
  onChange: () => {
    clearTimeout(timer);
    timer = setTimeout(compile, 220);
  },
  onCursor: (line) => {
    const first = markOutput(outputOf(line));
    if (first) first.scrollIntoView({ block: 'nearest' });
  },
});

async function setSource(text, { keepUndo = true } = {}) {
  if (keepUndo) {
    editor.ta.focus();
    editor.ta.select();
    if (!document.execCommand('insertText', false, text)) editor.value = text;
  } else editor.value = text;
}

document.addEventListener('click', (e) => {
  const link = e.target.closest('.src-link');
  if (link) {
    e.preventDefault();
    editor.goto(Number(link.dataset.line), Number(link.dataset.col));
    return;
  }
  const p = e.target.closest('.problem');
  if (p) {
    const d = state.diagnostics[Number(p.dataset.i)];
    if (d && d.line) editor.goto(d.line, d.column);
  }
});

$('#play-output').addEventListener('click', (e) => {
  const l = e.target.closest('.ol');
  if (!l) return;
  const src = sourceOf(Number(l.dataset.l));
  markOutput([Number(l.dataset.l)]);
  editor.setMarked(src, true);
});

$('#play-tabs').addEventListener('click', (e) => {
  const b = e.target.closest('[role="tab"]');
  if (b) selectTab(b.id.slice(4));
});

$('#play-tabs').addEventListener('keydown', (e) => {
  const tabs = [...document.querySelectorAll('#play-tabs [role="tab"]')];
  const i = tabs.findIndex((t) => t.getAttribute('aria-selected') === 'true');
  const j = tabKey(e, i, tabs.length);
  if (j < 0) return;
  tabs[j].focus();
  selectTab(tabs[j].id.slice(4));
});

for (const [btn, tab] of [
  ['#btn-test', 'tests'],
  ['#btn-simulate', 'simulate'],
]) {
  $(btn).addEventListener('click', () => {
    state.stale.add(tab);
    selectTab(tab);
  });
}

$('#opt-optimize').addEventListener('change', (e) => {
  state.optimize = e.target.checked;
  compile();
});
$('#opt-goal').addEventListener('change', (e) => {
  state.goal = e.target.value;
  compile();
});

$('#btn-copy').addEventListener('click', async () => {
  if (!state.output) return;
  copy(state.output, 'Copied. In the game: Workshop → Paste Rule Set.');
});

$('#btn-format').addEventListener('click', async () => {
  const r = await exec(['fmt', '-'], { stdin: editor.value });
  if (r.code !== 0) return toast('Fix the errors first: only a program that parses can be formatted.');
  if (r.stdout !== editor.value) setSource(r.stdout);
  else toast('Already formatted.');
});

$('#btn-share').addEventListener('click', () => {
  const link = (async () => {
    const p = new URLSearchParams();
    p.set('code', await pack(editor.value));
    if (state.goal !== 'balanced') p.set('goal', state.goal);
    if (!state.optimize) p.set('opt', '0');
    history.replaceState(null, '', '#' + p.toString());
    return location.href;
  })();
  copy(link, 'Link copied. It holds the code itself: nothing is uploaded.');
});

$('#play-examples').addEventListener('change', (e) => {
  const ex = cfg.examples.find((x) => x.id === e.target.value);
  if (ex) setSource(ex.code);
  e.target.value = '';
});

const dialog = $('#import-dialog');
$('#btn-import').addEventListener('click', () => {
  dialog.showModal();
  $('#import-text').focus();
});
$('#import-cancel').addEventListener('click', () => dialog.close());
$('#import-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const r = await exec(['decompile', '-'], { stdin: $('#import-text').value });
  if (r.code !== 0) {
    $('#import-error').textContent = r.stderr.replace(/^.*"message":"([^"]*)".*$/m, '$1').trim() || 'This is not Workshop text.';
    return;
  }
  dialog.close();
  $('#import-text').value = '';
  $('#import-error').textContent = '';
  setSource(r.stdout);
  toast('Turned into OverRust. The game’s own text is in the Workshop panel.');
});

// A shared link or an example link opened in a tab that already shows the
// playground changes only the hash: load it as if the page had opened.
window.addEventListener('hashchange', async () => {
  const p = new URLSearchParams(location.hash.slice(1));
  if (!p.has('code') && !p.has('example')) return;
  const text = await initialSource();
  $('#opt-optimize').checked = state.optimize;
  $('#opt-goal').value = state.goal;
  setSource(text);
});

$('#btn-stop').addEventListener('click', () => engine.cancel('stopped'));

document.addEventListener('keydown', (e) => {
  const mod = e.ctrlKey || e.metaKey;
  if (mod && e.key === 'Enter') {
    e.preventDefault();
    clearTimeout(timer);
    compile();
  } else if (mod && e.key === 's') {
    e.preventDefault();
    $('#btn-share').click();
  } else if (e.altKey && e.shiftKey && e.key.toLowerCase() === 'f') {
    e.preventDefault();
    $('#btn-format').click();
  }
});

// ---- Start ---------------------------------------------------------------

(async () => {
  const text = await initialSource();
  $('#opt-optimize').checked = state.optimize;
  $('#opt-goal').value = state.goal;
  editor.value = text;
  selectTab('output');
  $('#play-status').textContent = 'Loading the compiler…';
  try {
    await engine.ready;
  } catch (e) {
    $('#play-status').dataset.state = 'error';
    $('#play-status').textContent = `The compiler could not load: ${e.message}. Reload the page to try again.`;
    announce($('#play-status').textContent);
    return;
  }
  $('#play').removeAttribute('data-loading');
  compile();
})();
