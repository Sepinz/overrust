// Builds the OverRust website into site/dist.
//
//   npm run wasm    # cargo build --profile web --target wasm32-wasip1 -p overrust-cli
//   npm run build   # this file
//
// Everything the site says about programs comes from the compiler itself:
// the examples' Workshop text, the diagnostics shown on the home page and
// which code in the documentation opens in the playground are produced by
// running the same WebAssembly module the playground ships, at build time.

import { Marked, Renderer } from 'marked';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, posix, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateRawSync } from 'node:zlib';
import { escapeHtml, highlightOvr, highlightWorkshop } from './src/highlight.js';
import { run } from './src/wasi.js';

const SITE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(SITE, '..');
const DIST = process.env.SITE_DIST || join(SITE, 'dist');
const SITE_URL = (process.env.SITE_URL || 'https://sepinz.github.io/overrust/').replace(/\/?$/, '/');
const REPO = 'https://github.com/Sepinz/overrust';
const WASM = process.env.OVERRUST_WASM || join(ROOT, 'target/wasm32-wasip1/web/overrust.wasm');

if (!existsSync(WASM)) {
  console.error(`No compiler at ${WASM}. Run \`npm run wasm\` first, or set OVERRUST_WASM.`);
  process.exit(1);
}
const wasmBytes = readFileSync(WASM);
const module = new WebAssembly.Module(wasmBytes);
const cli = (args, files = {}, stdin = '') => run(module, { args, files, stdin });
const VERSION = cli(['--version']).stdout.trim().replace(/^overrust\s+/, '');
// The newest release tag (`OVERRUST_RELEASED`, else the newest `v*` git tag;
// `versionsort.suffix=-` ranks v1.0.0 above v1.0.0-rc.1).
// While the compiler built here is newer, every page says so: the installers
// give the release, not this build.
const RELEASED = (() => {
  if (process.env.OVERRUST_RELEASED) return process.env.OVERRUST_RELEASED.replace(/^v/, '');
  try {
    const tags = execFileSync('git', ['-c', 'versionsort.suffix=-', 'tag', '--list', 'v*', '--sort=-v:refname'], { cwd: ROOT, encoding: 'utf8' });
    return tags.split('\n')[0].trim().replace(/^v/, '') || null;
  } catch {
    return null;
  }
})();
const PREVIEW = RELEASED !== null && RELEASED !== VERSION;
const read = (p) => readFileSync(join(ROOT, p), 'utf8').replace(/\r\n/g, '\n');
const hash = (data) => createHash('sha256').update(data).digest('hex').slice(0, 10);

// ---- Routes ------------------------------------------------------------------

/** Documentation pages: route, source, title in the menu. */
const DOCS = [
  {
    group: 'Start',
    pages: [
      ['docs/getting-started/', 'docs/getting-started.md', 'Getting started'],
      ['docs/tutorial/', 'docs/tutorial.md', 'Tutorial'],
      ['docs/language/', 'docs/language.md', 'Language guide'],
      ['docs/std/', 'docs/std.md', 'Standard library'],
      ['docs/packages/', 'docs/packages.md', 'Packages'],
      ['docs/publishing/', 'docs/publishing.md', 'Publishing'],
    ],
  },
  {
    group: 'Tools',
    pages: [
      ['docs/testing/', 'docs/testing.md', 'Testing'],
      ['docs/fidelity/', 'docs/fidelity.md', 'Simulator fidelity'],
      ['docs/debugging/', 'docs/debugging.md', 'Debugging'],
      ['docs/ai-assistants/', 'docs/ai-assistants.md', 'AI assistants'],
      ['docs/diagnostics/', 'docs/diagnostics.md', 'Diagnostics'],
      ['docs/optimisation/', 'docs/optimisation.md', 'Optimisations'],
      ['docs/source-maps/', 'docs/source-maps.md', 'Source maps'],
      ['docs/overpy/', 'docs/overpy.md', 'Coming from OverPy'],
    ],
  },
  {
    group: 'Reference',
    pages: [
      ['reference/', 'docs/reference/README.md', 'Overview'],
      ['reference/actions/', 'docs/reference/actions.md', 'Actions'],
      ['reference/values/', 'docs/reference/values.md', 'Values'],
      ['reference/constants/', 'docs/reference/constants.md', 'Constants'],
      ['reference/events/', 'docs/reference/events.md', 'Events'],
    ],
  },
  {
    group: 'Project',
    pages: [
      ['docs/status/', 'docs/STATUS.md', 'Status'],
      ['docs/architecture/', 'docs/ARCHITECTURE.md', 'Architecture'],
      ['docs/changelog/', 'CHANGELOG.md', 'Changelog'],
    ],
  },
];
const ROUTE_OF = new Map(DOCS.flatMap((g) => g.pages.map(([route, src]) => [src, route])));

/** The relative path from page `from` (a route such as `docs/x/`) to route `to`. */
function rel(from, to) {
  const depth = from.split('/').filter(Boolean).length;
  return '../'.repeat(depth) + to || './';
}

/** Where a Markdown link from repository file `src` goes on the site. */
function linkTarget(route, src, href) {
  if (/^[a-z]+:/i.test(href) || href.startsWith('//')) return href;
  if (href.startsWith('#')) return href;
  const [p, frag = ''] = href.split('#');
  const target = posix.normalize(posix.join(posix.dirname(src), decodeURI(p)));
  const anchor = frag ? '#' + frag : '';
  const dirReadme = ROUTE_OF.get(posix.join(target, 'README.md'));
  if (ROUTE_OF.has(target)) return rel(route, ROUTE_OF.get(target)) + anchor;
  if (dirReadme) return rel(route, dirReadme) + anchor;
  if (target === 'README.md') return rel(route, '') + anchor;
  // Anything else lives in the repository.
  const isDir = existsSync(join(ROOT, target)) && !/\.[a-z0-9]+$/i.test(target);
  return `${REPO}/${isDir ? 'tree' : 'blob'}/main/${target}${anchor}`;
}

// ---- Code ----------------------------------------------------------------------

const pack = (text) =>
  deflateRawSync(Buffer.from(text, 'utf8'), { level: 9 }).toString('base64url');

const runnableCache = new Map();
/** The program to open in the playground for a snippet, or null. */
function runnable(text, always = false) {
  const key = (always ? '!' : '') + text;
  if (runnableCache.has(key)) return runnableCache.get(key);
  const compiles = (src) => cli(['check', 'main.ovr', '--no-analysis'], { 'main.ovr': src }).code === 0;
  const program = text.endsWith('\n') ? text : text + '\n';
  const wrapped = `rule "Example" {\n${program.replace(/^(?=.)/gm, '    ')}}\n`;
  let result = null;
  if (compiles(program)) result = program;
  else if (compiles(wrapped)) result = wrapped;
  else if (always) result = /^\s*(rule|fn|global|player|enum|struct|const|#)/m.test(program) ? program : wrapped;
  runnableCache.set(key, result);
  return result;
}

const stats = { blocks: 0, runnable: 0 };

function guessKind(text) {
  const first = text.trimStart();
  if (/^(\$ |overrust |cargo |npm |git |code |curl |irm |cd |# )/.test(first)) return 'plain';
  if (/^(rule\s*\(|variables\s*$|settings\s*$|actions\s*$|subroutines\s*$)/m.test(first)) return 'ow';
  if (/^(error|warning)(\[|:)/m.test(first)) return 'plain';
  if (/[;{}]\s*$|^\s*(rule|fn|let|global|player|enum|struct|#\[)/m.test(text)) return 'ovr';
  return 'plain';
}

function codeBlock(route, text, lang, { label = '', alwaysRun = false } = {}) {
  lang = (lang || '').trim().toLowerCase();
  const kind = ['rust', 'ovr', 'overrust'].includes(lang)
    ? 'ovr'
    : ['ow', 'workshop'].includes(lang)
      ? 'ow'
      : lang === ''
        ? guessKind(text)
        : 'plain';
  const html = kind === 'ovr' ? highlightOvr(text) : kind === 'ow' ? highlightWorkshop(text) : escapeHtml(text);
  let runLink = '';
  stats.blocks++;
  if (kind === 'ovr') {
    const program = runnable(text, alwaysRun);
    if (program) {
      stats.runnable++;
      runLink = `<a class="run" href="${rel(route, 'play/')}#code=${pack(program)}">Open in playground</a>`;
    }
  }
  return `<div class="code-block">${label ? `<span class="code-label">${escapeHtml(label)}</span>` : ''}<div class="code-tools">${runLink}<button class="copy" type="button">Copy</button></div><pre><code>${html}</code></pre></div>`;
}

// ---- Markdown ------------------------------------------------------------------

/** GitHub's heading anchors, so links written for GitHub still work. */
function slugger() {
  const seen = new Map();
  return (text) => {
    const base = text
      .toLowerCase()
      .replace(/<[^>]+>/g, '')
      .replace(/[^\p{L}\p{N}\- _]/gu, '')
      .replace(/ /g, '-');
    const n = seen.get(base) || 0;
    seen.set(base, n + 1);
    return n ? `${base}-${n}` : base;
  };
}

const plain = (s) =>
  s
    .replace(/<[^>]+>/g, '')
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'");

/** Renders Markdown for a page; collects its headings. */
function renderMarkdown(route, src, md, { alwaysRun = false } = {}) {
  const slug = slugger();
  const headings = [];
  const marked = new Marked({ gfm: true });
  marked.use({
    renderer: {
      heading({ tokens, depth }) {
        const inner = this.parser.parseInline(tokens);
        const id = slug(plain(inner));
        headings.push({ depth, id, text: plain(inner) });
        const anchor = depth > 1 ? `<a class="anchor" href="#${id}" aria-label="Link to this section">#</a>` : '';
        return `<h${depth} id="${id}">${inner}${anchor}</h${depth}>\n`;
      },
      code({ text, lang }) {
        return codeBlock(route, text, lang, { alwaysRun });
      },
      link({ href, title, tokens }) {
        const inner = this.parser.parseInline(tokens);
        const to = linkTarget(route, src, href);
        const ext = /^https?:/.test(to) && !to.startsWith(SITE_URL) ? ' rel="noopener"' : '';
        return `<a href="${escapeHtml(to)}"${title ? ` title="${escapeHtml(title)}"` : ''}${ext}>${inner}</a>`;
      },
      table(token) {
        // The default table, scrollable on small screens.
        const html = Renderer.prototype.table.call(this, token);
        return `<div class="table-wrap">${html}</div>`;
      },
      html({ text }) {
        // Comments such as "generated, do not edit" are for the repository.
        return text.replace(/<!--[\s\S]*?-->/g, '');
      },
    },
  });
  const html = marked.parse(md);
  return { html, headings, tokens: marked.lexer(md) };
}

/** The first paragraph of Markdown, as plain text. */
function firstParagraph(md) {
  const m = md
    .replace(/<!--[\s\S]*?-->/g, '')
    .split(/\n\n+/)
    .find((b) => b.trim() && !/^(#|>|\||```|\*|-|\d+\.)/.test(b.trim()));
  return m ? plainMd(m) : '';
}

function plainMd(s) {
  return s
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/[`*_]/g, '')
    .replace(/\s+/g, ' ')
    .trim();
}

// ---- Pages -----------------------------------------------------------------------

const ASSETS = {};
/** The modules each script imports, directly or not. */
const DEPS = {};

function head({ route, title, description, noindex = false, preload = [] }) {
  const r = (p) => rel(route, p);
  const where = noindex
    ? '<meta name="robots" content="noindex">'
    : `<meta property="og:url" content="${SITE_URL}${route}">\n<link rel="canonical" href="${SITE_URL}${route}">`;
  return `<!doctype html>
<html lang="en" data-root="${rel(route, '')}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escapeHtml(title)}</title>
<meta name="description" content="${escapeHtml(description)}">
<meta http-equiv="Content-Security-Policy" content="${CSP}">
<meta name="color-scheme" content="light dark">
<meta name="theme-color" content="#f8f6f1" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#16181f" media="(prefers-color-scheme: dark)">
<meta property="og:title" content="${escapeHtml(title)}">
<meta property="og:description" content="${escapeHtml(description)}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="OverRust">
<meta name="twitter:card" content="summary">
${where}
<link rel="icon" href="${r('favicon.svg')}" type="image/svg+xml">
<link rel="stylesheet" href="${r(ASSETS['site.css'])}">
${preload.join('\n')}
<script>${THEME_SCRIPT}</script>
</head>`;
}

// Applied before the first paint, so a chosen theme never flashes.
const THEME_SCRIPT = `try{var t=localStorage.getItem('overrust.theme');if(t)document.documentElement.dataset.theme=t}catch(e){}`;
const CSP = [
  "default-src 'self'",
  `script-src 'self' 'wasm-unsafe-eval' 'sha256-${createHash('sha256').update(THEME_SCRIPT).digest('base64')}'`,
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data:",
  "connect-src 'self'",
  "worker-src 'self'",
  "object-src 'none'",
  "base-uri 'self'",
  "form-action 'none'",
].join('; ');

const ICON = {
  search: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>',
  sun: '<svg class="sun" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg>',
  moon: '<svg class="moon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z"/></svg>',
  menu: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16"/></svg>',
  github: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 .5a11.5 11.5 0 0 0-3.64 22.41c.58.1.79-.25.79-.56v-2c-3.2.7-3.88-1.37-3.88-1.37-.52-1.33-1.28-1.69-1.28-1.69-1.05-.71.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.7 1.26 3.36.96.1-.75.4-1.26.73-1.55-2.55-.29-5.24-1.28-5.24-5.69 0-1.26.45-2.29 1.19-3.1-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.77 0c2.2-1.49 3.17-1.18 3.17-1.18.63 1.59.23 2.76.11 3.05.74.81 1.19 1.84 1.19 3.1 0 4.42-2.7 5.39-5.26 5.68.41.36.78 1.06.78 2.14v3.17c0 .31.21.67.8.56A11.5 11.5 0 0 0 12 .5Z"/></svg>',
  play: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L8.5 3.64A1 1 0 0 0 7 4.5Z"/></svg>',
};
const MARK = `<svg class="brand-mark" viewBox="0 0 32 32" aria-hidden="true"><rect width="32" height="32" rx="8" fill="oklch(67% 0.19 44)"/><circle cx="16" cy="16" r="8.2" fill="none" stroke="#1d1410" stroke-width="3.4"/><path d="M16 16 25.5 25.5" stroke="#1d1410" stroke-width="3.4" stroke-linecap="round"/></svg>`;

function header(route, section) {
  const r = (p) => rel(route, p);
  const nav = [
    ['docs', 'docs/getting-started/', 'Docs'],
    ['reference', 'reference/', 'Reference'],
    ['play', 'play/', 'Playground'],
    ['install', 'install/', 'Install'],
  ]
    .map(([k, to, label]) => `<a href="${r(to)}"${k === section ? ' aria-current="true"' : ''}>${label}</a>`)
    .join('');
  return `<a class="skip" href="#main">Skip to content</a>
<header class="top">
  <button class="icon-button" id="menu" type="button" aria-label="Menu" aria-expanded="false" aria-controls="site-nav${['docs', 'reference', 'install'].includes(section) ? ' sidebar' : ''}">${ICON.menu}</button>
  <a class="brand" href="${r('')}">${MARK}<span>OverRust</span><span class="brand-version">${escapeHtml(VERSION)}</span></a>
  <nav class="nav" id="site-nav" aria-label="Site">${nav}</nav>
  <div class="top-tools">
    <button class="search-button" id="search-open" type="button" aria-keyshortcuts="/">${ICON.search}<span>Search docs and API</span><kbd>/</kbd></button>
    <button class="icon-button" id="theme" type="button" aria-label="Dark theme" aria-pressed="false">${ICON.sun}${ICON.moon}</button>
    <a class="icon-button" href="${REPO}" aria-label="OverRust on GitHub" rel="noopener">${ICON.github}</a>
  </div>
</header>
<dialog id="search" aria-label="Search">
  <div class="search-field">${ICON.search}<input id="search-input" type="search" placeholder="Search actions, values, constants and docs" autocomplete="off" spellcheck="false" role="combobox" aria-expanded="false" aria-controls="search-results" aria-label="Search the docs and the Workshop reference"></div>
  <ul id="search-results" role="listbox" aria-label="Results"></ul>
  <p id="search-status" class="visually-hidden" aria-live="polite"></p>
  <div class="search-foot"><span><kbd>↑</kbd> <kbd>↓</kbd> to move</span><span><kbd>Enter</kbd> to open</span><span><kbd>Esc</kbd> to close</span></div>
</dialog>${PREVIEW ? previewNote(route) : ''}`;
}

/** Says, on every page, that the site is ahead of the latest release. */
function previewNote(route) {
  const v = escapeHtml(VERSION);
  const rv = escapeHtml(RELEASED);
  return `<p class="preview-note"><strong>Preview of OverRust ${v}</strong><span class="long">, which is not released yet. The playground runs ${v}; the installers give v${rv}, the latest release, which lacks some of what these pages describe.</span><span class="short">: the installers give v${rv}.</span> <a href="${rel(route, 'install/')}#which-version">Which version?</a></p>`;
}

function footer(route) {
  const r = (p) => rel(route, p);
  return `<footer class="foot"><div class="foot-inner">
  <span>OverRust ${escapeHtml(VERSION)} · MIT or Apache-2.0 · <a href="${REPO}" rel="noopener">GitHub</a> · <a href="${r('docs/changelog/')}">Changelog</a></span>
  <span>Overwatch is a trademark of Blizzard Entertainment. OverRust is an independent project, not affiliated with Blizzard.</span>
</div></footer>`;
}

const scripts = (route, extra = []) =>
  ['site.js', ...extra].map((s) => `<script type="module" src="${rel(route, ASSETS[s])}"></script>`).join('\n');

// The modules a page's scripts import, fetched at once rather than one
// import at a time.
const preloads = (route, extra) =>
  [...new Set(extra.flatMap((s) => DEPS[s] || []))].map((d) => `<link rel="modulepreload" href="${rel(route, ASSETS[d])}">`);

function page({ route, title, description, section, body, extraScripts = [], bodyClass = '', noindex = false, preload = [] }) {
  return `${head({ route, title, description, noindex, preload: [...preloads(route, extraScripts), ...preload] })}
<body${bodyClass ? ` class="${bodyClass}"` : ''}>
${header(route, section)}
${body}
${scripts(route, extraScripts)}
</body>
</html>
`;
}

function sidebar(route) {
  return `<nav class="sidebar" id="sidebar" aria-label="Documentation">${DOCS.map(
    (g) =>
      `<h2>${g.group}</h2><ul>${g.pages
        .map(([to, , label]) => `<li><a href="${rel(route, to)}"${to === route ? ' aria-current="page"' : ''}>${label}</a></li>`)
        .join('')}</ul>`,
  ).join('')}</nav>`;
}

/** Links to the previous and next pages, in the menu's order. */
function pager(route) {
  const all = DOCS.flatMap((g) => g.pages);
  const i = all.findIndex(([to]) => to === route);
  const link = (k, cls, label) =>
    all[k] ? `<a class="${cls}" href="${rel(route, all[k][0])}" rel="${cls}"><span>${label}</span>${escapeHtml(all[k][2])}</a>` : '';
  if (i < 0) return '';
  return `<nav class="pager" aria-label="Previous and next page">${link(i - 1, 'prev', 'Previous')}${link(i + 1, 'next', 'Next')}</nav>`;
}

function toc(headings) {
  const items = headings.filter((h) => h.depth === 2);
  if (items.length < 3) return '<div class="toc"></div>';
  return `<aside class="toc" aria-label="On this page"><h2>On this page</h2><ul>${items
    .map((h) => `<li><a href="#${h.id}">${escapeHtml(h.text)}</a></li>`)
    .join('')}</ul></aside>`;
}

// ---- Output ------------------------------------------------------------------------

const out = new Map();
const emit = (path, content) => out.set(path, content);
const search = [];

function docsPage(route, src, menuTitle) {
  const md = read(src);
  const rendered = renderMarkdown(route, src, md, { alwaysRun: src === 'docs/diagnostics.md' });
  const { headings } = rendered;
  // Each diagnostic code is an anchor: the playground links its problems here.
  const html =
    src === 'docs/diagnostics.md'
      ? rendered.html.replace(/<td>([EW]\d{4})<\/td>/g, '<td id="$1"><a href="#$1">$1</a></td>')
      : rendered.html;
  const h1 = headings.find((h) => h.depth === 1)?.text || menuTitle;
  const description = firstParagraph(md).slice(0, 180) || `${h1}: OverRust documentation.`;
  search.push({ k: 'page', t: menuTitle, u: route, x: description.slice(0, 110) });
  // One entry per section, with the text that starts it.
  const sections = md.split(/^(?=#{2,3} )/m).slice(1);
  const ids = headings.filter((h) => h.depth === 2 || h.depth === 3);
  sections.forEach((s, i) => {
    if (!ids[i]) return;
    search.push({ k: 'section', t: ids[i].text, p: menuTitle, u: `${route}#${ids[i].id}`, x: firstParagraph(s.replace(/^.*\n/, '')).slice(0, 110) });
  });
  const section = route.startsWith('reference') ? 'reference' : 'docs';
  emit(
    route + 'index.html',
    page({
      route,
      title: `${h1} · OverRust`,
      description,
      section,
      body: `<div class="docs">${sidebar(route)}<main class="prose" id="main">${html}<a class="edit-link" href="${REPO}/blob/main/${src}" rel="noopener">Edit this page on GitHub</a>${pager(route)}</main>${toc(headings)}</div>${footer(route)}`,
    }),
  );
}

/** Actions and values: one entry per function, filterable. */
function functionsPage(route, src, kind) {
  const md = read(src);
  const [intro, ...chunks] = md.split(/^### /m);
  const introHtml = renderMarkdown(route, src, intro).html;
  const entries = chunks.map((c) => {
    const name = c.match(/^`([^`]+)`/)[1];
    const sig = (c.match(/```\n([\s\S]*?)\n```/) || [, ''])[1];
    const workshop = (c.match(/^Workshop: (.+)$/m) || [, ''])[1];
    const [body, defaults = ''] = c.split(/^Defaults, as the game inserts them:$/m);
    const notes = [...body.matchAll(/^\* (.+)$/gm)].map((m) => m[1]);
    const defs = [...defaults.matchAll(/^\* `([^`]+)`: `([^`]*)`$/gm)].map((m) => [m[1], m[2]]);
    return { name, sig, workshop, notes, defs };
  });
  const inline = new Marked({ gfm: true });
  const html = entries
    .map((e) => {
      search.push({ k: kind, t: e.name, w: e.workshop, u: `${route}#${e.name}`, x: e.sig.replace(/\s+/g, ' ').slice(0, 110) });
      const tags = e.notes.some((n) => n.startsWith('deprecated')) ? ' <span class="tag">deprecated</span>' : '';
      return `<article class="ref-entry" id="${e.name}" data-s="${escapeHtml((e.name + ' ' + e.workshop).toLowerCase())}">
<h3><a href="#${e.name}">${escapeHtml(e.name)}</a>${tags}<span class="ws">${escapeHtml(e.workshop)}</span></h3>
<pre class="sig"><code>${highlightOvr(e.sig)}</code></pre>
${e.notes.length ? `<ul>${e.notes.map((n) => `<li>${inline.parseInline(n)}</li>`).join('')}</ul>` : ''}
${e.defs.length ? `<div class="defaults">Defaults: ${e.defs.map(([p, v]) => `<code>${escapeHtml(p)}</code> = <code>${escapeHtml(v)}</code>`).join(', ')}</div>` : ''}
</article>`;
    })
    .join('\n');
  const title = kind === 'action' ? 'Actions' : 'Values';
  emit(
    route + 'index.html',
    page({
      route,
      title: `${title} · OverRust reference`,
      description: `Every Workshop ${kind} OverRust can call: its name, parameters, types, Workshop name and defaults.`,
      section: 'reference',
      body: `<div class="docs">${sidebar(route)}<main class="prose" id="main">${introHtml}
<div class="ref-filter"><label class="visually-hidden" for="ref-q">Filter ${title.toLowerCase()}</label>
<input id="ref-q" type="search" placeholder="Filter ${entries.length} ${title.toLowerCase()} by OverRust or Workshop name" autocomplete="off" spellcheck="false">
<p class="ref-count" id="ref-count" aria-live="polite"></p></div>
<div id="ref-list">${html}</div></main><div class="toc"></div></div>${footer(route)}`,
    }),
  );
  return entries.length;
}

/** Constants: one section per enum, filterable by enum, variant or Workshop name. */
function constantsPage(route, src) {
  const md = read(src);
  const [intro, ...chunks] = md.split(/^## /m);
  const introHtml = renderMarkdown(route, src, intro).html;
  let variants = 0;
  const html = chunks
    .map((c) => {
      const name = c.match(/^`([^`]+)`/)[1];
      const rows = [...c.matchAll(/^\| `([^`]+)` \| ([^|]*) \| ([^|]*) \|$/gm)].map((m) => [m[1], m[2].trim(), m[3].trim()]);
      variants += rows.length;
      search.push({ k: 'enum', t: name, u: `${route}#${name}`, x: rows.map((r) => r[0]).join(', ').slice(0, 110) });
      for (const [v, ws] of rows) search.push({ k: 'constant', t: `${name}::${v}`, w: ws, u: `${route}#${name}` });
      const s = [name, ...rows.flat()].join(' ').toLowerCase();
      return `<section class="ref-entry" id="${name}" data-s="${escapeHtml(s)}">
<h3><a href="#${name}">${escapeHtml(name)}</a><span class="ws">${rows.length} variants</span></h3>
<div class="table-wrap"><table><thead><tr><th>Variant</th><th>Workshop</th>${rows.some((r) => r[2]) ? '<th>Extension</th>' : ''}</tr></thead><tbody>${rows
        .map(
          ([v, ws, ext]) =>
            `<tr data-s="${escapeHtml((v + ' ' + ws).toLowerCase())}"><td><code>${escapeHtml(v)}</code></td><td>${escapeHtml(ws)}</td>${
              rows.some((r) => r[2]) ? `<td>${escapeHtml(ext)}</td>` : ''
            }</tr>`,
        )
        .join('')}</tbody></table></div></section>`;
    })
    .join('\n');
  emit(
    route + 'index.html',
    page({
      route,
      title: 'Constants · OverRust reference',
      description: 'Every Workshop constant OverRust names: heroes, maps, colours, buttons and the rest, with their Workshop names.',
      section: 'reference',
      body: `<div class="docs">${sidebar(route)}<main class="prose" id="main">${introHtml}
<div class="ref-filter"><label class="visually-hidden" for="ref-q">Filter constants</label>
<input id="ref-q" type="search" placeholder="Filter ${chunks.length} enums and ${variants} constants" autocomplete="off" spellcheck="false">
<p class="ref-count" id="ref-count" aria-live="polite"></p></div>
<div id="ref-list">${html}</div></main><div class="toc"></div></div>${footer(route)}`,
    }),
  );
}

function eventsSearch(src, route) {
  for (const m of read(src).matchAll(/^\| `([^`]+)` \| ([^|]*) \| ([^|]*) \|/gm)) {
    search.push({ k: 'event', t: m[1], w: m[3].trim(), u: route, x: m[2].replace(/`/g, '').trim() });
  }
}

// ---- Home ---------------------------------------------------------------------------

const EXAMPLES = [
  { id: 'hello', title: 'Hello', file: 'examples/hello.ovr', blurb: 'A greeting and a HUD counter.' },
  { id: 'streaks', title: 'Kill streaks', file: 'examples/streaks.ovr', blurb: 'Enums, functions and #[test]s.' },
  { id: 'koth', title: 'King of the hill', file: 'bench/modes/koth/koth.ovr', blurb: 'A whole game mode.' },
];

function compileExample(ex) {
  const code = read(ex.file);
  const c = cli(['compile', 'main.ovr'], { 'main.ovr': code });
  if (c.code !== 0) throw new Error(`${ex.file} does not compile:\n${c.stderr}`);
  const s = cli(['stats', 'main.ovr'], { 'main.ovr': code }).stdout;
  const elements = Number((s.match(/^elements\s+(\d+)/m) || [, 0])[1]);
  return { ...ex, code, output: c.stdout, elements };
}

function home(examples) {
  const route = '';
  const r = (p) => rel(route, p);
  const DIAG = `global score: Number = 0;

rule "Award points" on final_blow {
    score += 10;
    big_mesage(all_players(), format!("{} points", score));
}
`;
  const diag = cli(['check', 'main.ovr', '--color', 'never'], { 'main.ovr': DIAG });
  if (diag.code === 0) throw new Error('the diagnostics example should fail to compile');
  const exhibit = examples
    .map(
      (e, i) => `<div class="exhibit-panes" id="ex-${e.id}" role="tabpanel" aria-labelledby="ex-tab-${e.id}"${i ? ' hidden' : ''}>
  <div class="exhibit-pane"><p class="pane-title">main.ovr<span>${escapeHtml(e.blurb)}</span></p><pre tabindex="0"><code>${highlightOvr(e.code)}</code></pre></div>
  <div class="exhibit-pane"><p class="pane-title">Workshop text<span>${e.elements.toLocaleString('en')} elements</span></p><pre tabindex="0"><code>${highlightWorkshop(e.output)}</code></pre></div>
</div>`,
    )
    .join('');
  const tabs = examples
    .map(
      (e, i) =>
        `<button role="tab" id="ex-tab-${e.id}" aria-controls="ex-${e.id}" aria-selected="${i === 0}" tabindex="${i ? -1 : 0}" data-play="${r('play/')}#example=${e.id}">${escapeHtml(e.title)}</button>`,
    )
    .join('');
  const body = `<main id="main">
<section class="hero">
  <div class="hero-inner">
    <div>
      <p class="eyebrow"><b>${VERSION.includes('-rc') ? 'Release candidate' : 'Release'}</b> OverRust ${escapeHtml(VERSION)}${PREVIEW ? ` preview · latest release v${escapeHtml(RELEASED)}` : ''}</p>
      <h1>Workshop modes, written in a <em>real language</em>.</h1>
      <p class="lede">OverRust is a typed, Rust-inspired language for the Overwatch Workshop. One small compiler checks your code, makes it smaller, tests it in a simulator and turns it into Workshop text you paste into the game.</p>
      <div class="hero-actions">
        <a class="button is-primary" href="${r('play/')}">${ICON.play} Open the playground</a>
        <a class="button" href="${r('docs/getting-started/')}">Get started</a>
      </div>
      <div class="install-tabs" role="tablist" aria-label="Install command">
        <button role="tab" aria-selected="true" aria-controls="install-cmd" data-cmd="curl -fsSL ${SITE_URL}install.sh | sh">macOS and Linux</button>
        <button role="tab" aria-selected="false" aria-controls="install-cmd" tabindex="-1" data-cmd="irm ${SITE_URL}install.ps1 | iex">Windows</button>
      </div>
      <div class="install-line"><span class="prompt" aria-hidden="true">$</span><code id="install-cmd" role="tabpanel" aria-label="Install command">curl -fsSL ${SITE_URL}install.sh | sh</code><button type="button" id="install-copy">Copy</button></div>
    </div>
    <div class="exhibit">
      <div class="exhibit-bar" role="tablist" aria-label="Examples">${tabs}<a id="ex-open" href="${r('play/')}#example=${examples[0].id}">Open in playground →</a></div>
      ${exhibit}
    </div>
  </div>
</section>

<section class="section">
  <div class="section-head"><span class="kicker">One binary</span><h2>From an idea to the game, with the whole workflow in one tool.</h2>
  <p>The compiler, simulator, test runner, profiler, debugger, decompiler, formatter and language server are one program, with no runtime to install. The playground runs that same program, compiled to WebAssembly.</p></div>
  <div class="bento">
    <div class="cell wide ink">
      <h3>Typed, with diagnostics that say what to do</h3>
      <p>Numbers, vectors, players, arrays, structs, enums with payloads, generics and traits, and the Workshop’s handle and constant types are checked before the game sees them. The Workshop’s limits are errors, not surprises at paste time.</p>
      <pre><code>${escapeHtml(diag.stderr.trim())}</code></pre>
    </div>
    <div class="cell tall">
      <span class="figure">32<small>ms</small></span>
      <h3>To build a 1,000-rule program</h3>
      <p>From the command line, with 19 MB of memory (Phase II, median of 30 runs on a desktop PC, 2026-12-11). Edits in the playground compile as you type.</p>
      <span class="cmd">overrust compile main.ovr</span>
    </div>
    <div class="cell">
      <h3>Tested before it reaches the game</h3>
      <p>Write <code>#[test]</code> functions; they run in a simulated game and name the line of each failed assert.</p>
      <span class="cmd">overrust test main.ovr</span>
    </div>
    <div class="cell">
      <h3>See every element saved</h3>
      <p>Constant folding, inlining and pooled variables keep output small. <code>explain</code> shows what each pass did, line by line.</p>
      <span class="cmd">overrust explain main.ovr</span>
    </div>
    <div class="cell">
      <h3>Debug in the simulator</h3>
      <p>Breakpoints, stepping into inlined functions, stepping back, watchpoints, in a terminal or VS Code.</p>
      <span class="cmd">overrust debug main.ovr</span>
    </div>
    <div class="cell wide">
      <h3>Bring what you have</h3>
      <p>Paste Workshop text copied from the game and get OverRust back, or build an OverPy project directly. In the playground: <em>Import from game</em>.</p>
      <span class="cmd">overrust decompile game.ow -o game.ovr</span>
    </div>
    <div class="cell">
      <h3>Your editor, and your agent</h3>
      <p>The VS Code extension answers from the compiler itself; <code>overrust mcp</code> serves the same tools to AI agents.</p>
      <span class="cmd">overrust lsp</span>
    </div>
  </div>
</section>

<section class="section" style="padding-top:0">
  <div class="paths">
    <a class="path" href="${r('docs/getting-started/')}"><span>01</span><strong>Getting started</strong><p>Install, start a project with <code>overrust new</code> and run it in the game.</p></a>
    <a class="path" href="${r('docs/language/')}"><span>02</span><strong>Language guide</strong><p>Rules, types, functions, loops, structs, enums, generics, traits and modules.</p></a>
    <a class="path" href="${r('reference/')}"><span>03</span><strong>Workshop reference</strong><p>Every action, value, constant and event, searchable.</p></a>
  </div>
</section>
</main>
${footer(route)}`;
  emit(
    'index.html',
    page({
      route,
      title: 'OverRust: a language for the Overwatch Workshop',
      description: 'A typed, Rust-inspired language and compiler for the Overwatch Workshop, with a simulator, tests, a debugger and a browser playground.',
      section: '',
      body,
      extraScripts: ['home.js'],
    }),
  );
}

// ---- Playground ---------------------------------------------------------------------

function playground(examples) {
  const route = 'play/';
  const r = (p) => rel(route, p);
  const config = {
    wasm: r(ASSETS['overrust.wasm']),
    worker: r(ASSETS['worker.js']),
    testingDoc: r('docs/testing/'),
    diagnosticsDoc: r('docs/diagnostics/'),
    examples: examples.map(({ id, title, code }) => ({ id, title, code })),
  };
  const body = `<div id="play" data-loading>
  <div class="play-bar">
    <label class="visually-hidden" for="play-examples">Open an example</label>
    <select id="play-examples"><option value="">Examples…</option>${examples
      .map((e) => `<option value="${e.id}">${escapeHtml(e.title)}</option>`)
      .join('')}</select>
    <button class="button" id="btn-import" type="button">Import from game</button>
    <span class="sep" aria-hidden="true"></span>
    <button class="button is-primary" id="btn-test" type="button" title="Run the #[test] functions in the simulator">Run tests</button>
    <button class="button" id="btn-simulate" type="button" title="Play the program in a simulated game">Simulate</button>
    <span class="sep optional" aria-hidden="true"></span>
    <label class="optional"><input type="checkbox" id="opt-optimize" checked> Optimise</label>
    <label class="optional" for="opt-goal">Goal</label>
    <select id="opt-goal" class="optional" title="What optimisations may trade elements for">
      <option value="balanced">Balanced</option><option value="size">Size</option><option value="speed">Speed</option>
    </select>
    <span class="grow"></span>
    <button class="button" id="btn-format" type="button" title="Format (Shift+Alt+F)">Format</button>
    <button class="button" id="btn-share" type="button" title="Copy a link with this code (Ctrl+S)">Share</button>
  </div>
  <noscript><p class="play-noscript">The playground runs the compiler in your browser and needs JavaScript. The <a href="${r('docs/getting-started/')}">documentation</a> reads without it.</p></noscript>
  <main class="play-main" id="main">
    <h1 class="visually-hidden">OverRust playground</h1>
    <section class="play-pane" aria-label="Source">
      <div class="pane-head"><span class="file">main.ovr</span></div>
      <div class="ed" id="play-editor"></div>
    </section>
    <section class="play-pane" aria-label="Results">
      <div class="pane-head">
        <div role="tablist" id="play-tabs" aria-label="Results">
          <button role="tab" id="tab-output" aria-controls="panel-output">Workshop</button>
          <button role="tab" id="tab-problems" aria-controls="panel-problems">Problems <span class="count"></span></button>
          <button role="tab" id="tab-explain" aria-controls="panel-explain">Optimisation</button>
          <button role="tab" id="tab-tests" aria-controls="panel-tests">Tests</button>
          <button role="tab" id="tab-simulate" aria-controls="panel-simulate">Simulation</button>
          <button role="tab" id="tab-analyze" aria-controls="panel-analyze">Analysis</button>
        </div>
        <div class="tools"><button id="btn-copy" type="button" title="Copy the Workshop text">Copy for the game</button></div>
      </div>
      <div class="pane-body">
        <div role="tabpanel" id="panel-output" aria-labelledby="tab-output" tabindex="0"><div id="play-output" class="cv"></div></div>
        <div role="tabpanel" id="panel-problems" aria-labelledby="tab-problems" hidden></div>
        <div role="tabpanel" id="panel-explain" aria-labelledby="tab-explain" hidden></div>
        <div role="tabpanel" id="panel-tests" aria-labelledby="tab-tests" hidden></div>
        <div role="tabpanel" id="panel-simulate" aria-labelledby="tab-simulate" hidden></div>
        <div role="tabpanel" id="panel-analyze" aria-labelledby="tab-analyze" hidden></div>
      </div>
    </section>
  </main>
  <div class="play-status">
    <span id="play-status">Loading…</span>
    <span id="play-counts"></span>
    <button id="btn-stop" type="button">Stop</button>
    <span id="play-cmd" title="The same command, from a terminal"></span>
  </div>
</div>
<div class="toast" id="play-toast" aria-hidden="true" hidden></div>
<p class="visually-hidden" id="play-announce" aria-live="polite"></p>
<dialog id="import-dialog" aria-labelledby="import-title">
  <form id="import-form" method="dialog">
    <h2 id="import-title">Import from the game</h2>
    <p>In the Workshop, use <b>Copy Settings</b> (or select rules and copy), then paste here. The text stays in your browser.</p>
    <label class="visually-hidden" for="import-text">Workshop text</label>
    <textarea id="import-text" spellcheck="false" placeholder="settings&#10;{&#10;    ...&#10;}&#10;&#10;rule(&quot;...&quot;)&#10;{&#10;    ...&#10;}" required></textarea>
    <p id="import-error" role="alert"></p>
    <div class="dialog-actions"><button class="button" type="button" id="import-cancel">Cancel</button><button class="button is-primary" type="submit">Turn into OverRust</button></div>
  </form>
</dialog>
<script type="application/json" id="play-config">${JSON.stringify(config).replace(/</g, '\\u003c')}</script>`;
  emit(
    'play/index.html',
    page({
      route,
      title: 'Playground · OverRust',
      description: 'Write OverRust in the browser: compile to Workshop text, see diagnostics, optimisation and analysis, run tests and simulate. Nothing is uploaded.',
      section: 'play',
      body,
      bodyClass: 'play-page',
      extraScripts: ['play.js'],
      // The compiler, fetched while the page's scripts load.
      preload: [`<link rel="preload" href="${r(ASSETS['overrust.wasm'])}" as="fetch" type="application/wasm" crossorigin>`],
    }),
  );
}

// ---- Install ----------------------------------------------------------------------------

function installPage() {
  const route = 'install/';
  const r = (p) => rel(route, p);
  const block = (text) => codeBlock(route, text, 'sh');
  const body = `<div class="docs">${sidebar(route)}<main class="prose" id="main">
<h1>Install OverRust</h1>
<p class="page-lede">One command installs the <code>overrust</code> binary for your system from the latest release, checks it against the release’s SHA-256 checksums and puts it on your <code>PATH</code>.</p>
${PREVIEW ? `<p class="callout-note" id="which-version">The latest release is <strong>v${escapeHtml(RELEASED)}</strong>, and these commands install it. This site already describes OverRust ${escapeHtml(VERSION)}, which is not released yet: some of what it describes is not in v${escapeHtml(RELEASED)}. To use them now, build from source (below); the playground runs ${escapeHtml(VERSION)} already.</p>` : ''}
<ol class="steps">
<li><h2>Install the command line</h2>
  <div class="os-tabs" role="tablist" aria-label="System">
    <button role="tab" aria-selected="true" aria-controls="os-unix" id="os-tab-unix">macOS and Linux</button>
    <button role="tab" aria-selected="false" aria-controls="os-win" id="os-tab-win" tabindex="-1">Windows</button>
  </div>
  <div role="tabpanel" id="os-unix" aria-labelledby="os-tab-unix">${block(`curl -fsSL ${SITE_URL}install.sh | sh`)}
  <p>Installs into <code>~/.overrust/bin</code> and adds it to your shell’s <code>PATH</code>. Supports Linux on x86-64 and macOS on Apple silicon and Intel.</p></div>
  <div role="tabpanel" id="os-win" aria-labelledby="os-tab-win" hidden>${block(`irm ${SITE_URL}install.ps1 | iex`)}
  <p>In PowerShell. Installs into <code>%USERPROFILE%\\.overrust\\bin</code> and adds it to your user <code>PATH</code>.</p></div>
</li>
<li><h2>Check it</h2>${block('overrust --version')}<p>Open a new terminal first if the command is not found: the <code>PATH</code> change applies to new shells.</p></li>
<li><h2>Add the editor</h2><p>Each release has the VS Code extension for each platform, with the binary inside: errors as you type, completion, hover, formatting, the debugger and one-command export to the game. Download <code>overrust-&lt;platform&gt;.vsix</code> from the <a href="${REPO}/releases" rel="noopener">releases page</a>, then:</p>${block('code --install-extension overrust-linux-x64.vsix')}</li>
<li><h2>Write a program</h2><p><a href="${r('docs/getting-started/')}">Getting started</a> goes from a first program to running it in the game. Or try the language first in the <a href="${r('play/')}">playground</a>, with nothing installed.</p></li>
</ol>
<h2 id="options">Options</h2>
<p>The scripts read these environment variables:</p>
<div class="table-wrap"><table><thead><tr><th>Variable</th><th>Meaning</th></tr></thead><tbody>
<tr><td><code>OVERRUST_VERSION</code></td><td>A release tag such as <code>v1.0.0-rc.4</code>. Default: the newest release.</td></tr>
<tr><td><code>OVERRUST_HOME</code></td><td>Where to install. Default: <code>~/.overrust</code>; the binary goes in its <code>bin</code> folder.</td></tr>
<tr><td><code>OVERRUST_NO_MODIFY_PATH</code></td><td>Set to <code>1</code> to leave <code>PATH</code> and shell profiles alone.</td></tr>
</tbody></table></div>
<p>Through a pipe, the variable goes to the shell that runs the script: <code>curl -fsSL ${SITE_URL}install.sh | OVERRUST_VERSION=v1.0.0-rc.4 sh</code>. In PowerShell, set it first: <code>$env:OVERRUST_VERSION = 'v1.0.0-rc.4'</code>.</p>
<p>To read a script before running it: <a href="${r('install.sh')}">install.sh</a>, <a href="${r('install.ps1')}">install.ps1</a>.</p>
<h2 id="manual">By hand</h2>
<p>Download the archive for your platform from the <a href="${REPO}/releases" rel="noopener">releases page</a>, check it against <code>SHA256SUMS.txt</code>, unpack it and put <code>overrust</code> (<code>overrust.exe</code> on Windows) on your <code>PATH</code>.</p>
<h2 id="source">From source</h2>
<p>With Rust 1.88 or newer:</p>${block(`cargo install --git ${REPO} overrust-cli`)}
<h2 id="uninstall">Uninstall</h2>
<p>Delete <code>~/.overrust</code> (<code>%USERPROFILE%\\.overrust</code> on Windows). On Linux and macOS, also delete the line marked <code># overrust</code> from each of <code>~/.profile</code>, <code>~/.bash_profile</code>, <code>~/.bashrc</code> and <code>~/.zshrc</code> that has it; in fish, run <code>set -U fish_user_paths (string match -v ~/.overrust/bin $fish_user_paths)</code>. On Windows, remove the folder from your user <code>PATH</code> in the system settings.</p>
</main><div class="toc"></div></div>${footer(route)}`;
  emit(
    'install/index.html',
    page({
      route,
      title: 'Install · OverRust',
      description: 'Install the OverRust compiler on macOS, Linux or Windows with one command, or by hand.',
      section: 'install',
      body,
    }),
  );
}

function notFound() {
  // Served at any depth, so its links are absolute to the site.
  const route = '';
  const body = `<main class="prose" id="main" style="margin:0 auto;padding-top:96px">
<h1>Not found</h1><p class="page-lede">There is no page here. Try the search (<kbd>/</kbd>), or one of these:</p>
<ul class="not-found-links"><li><a class="button" href="${SITE_URL}">Home</a></li><li><a class="button" href="${SITE_URL}docs/getting-started/">Getting started</a></li><li><a class="button" href="${SITE_URL}play/">Playground</a></li><li><a class="button" href="${SITE_URL}reference/">Workshop reference</a></li></ul></main>${footer(route)}`;
  emit('404.html', page({ route, title: 'Not found · OverRust', description: 'Page not found.', section: '', body, noindex: true }).replaceAll(
    /(href|src|data-root)="(?!https?:|#|data:)([^"]*)"/g,
    (m, a, p) => `${a}="${new URL(p, SITE_URL).pathname}"`,
  ));
}

// ---- Build ------------------------------------------------------------------------------

function assets() {
  mkdirSync(join(DIST, 'assets'), { recursive: true });
  const wasmName = `assets/overrust-${hash(wasmBytes)}.wasm`;
  writeFileSync(join(DIST, wasmName), wasmBytes);
  ASSETS['overrust.wasm'] = wasmName;
  // Scripts import each other; each import names the imported file's hash.
  const files = ['highlight.js', 'wasi.js', 'editor.js', 'engine.js', 'worker.js', 'site.js', 'home.js', 'play.js', 'site.css'];
  const text = Object.fromEntries(files.map((f) => [f, readFileSync(join(SITE, 'src', f), 'utf8')]));
  const versioned = {};
  const resolve = (f) => {
    if (versioned[f]) return versioned[f];
    DEPS[f] = [];
    const body = text[f].replace(/from '\.\/([a-z]+\.js)'/g, (m, dep) => {
      const name = resolve(dep);
      DEPS[f].push(dep, ...DEPS[dep]);
      return `from './${name.split('/').pop()}'`;
    });
    const name = `assets/${f.replace(/\.(js|css)$/, '')}-${hash(body)}.${f.split('.').pop()}`;
    writeFileSync(join(DIST, name), body);
    versioned[f] = name;
    return name;
  };
  for (const f of files) ASSETS[f] = resolve(f);
}

function main() {
  rmSync(DIST, { recursive: true, force: true });
  mkdirSync(DIST, { recursive: true });
  assets();
  const examples = EXAMPLES.map(compileExample);
  home(examples);
  playground(examples);
  installPage();
  for (const g of DOCS) {
    for (const [route, src, title] of g.pages) {
      if (route === 'reference/actions/') functionsPage(route, src, 'action');
      else if (route === 'reference/values/') functionsPage(route, src, 'value');
      else if (route === 'reference/constants/') constantsPage(route, src);
      else {
        if (route === 'reference/events/') eventsSearch(src, route);
        docsPage(route, src, title);
      }
    }
  }
  notFound();
  for (const [p, content] of out) {
    mkdirSync(dirname(join(DIST, p)), { recursive: true });
    writeFileSync(join(DIST, p), content);
  }
  writeFileSync(join(DIST, 'search.json'), JSON.stringify(search));
  const urls = [...out.keys()]
    .filter((p) => p.endsWith('index.html'))
    .map((p) => `  <url><loc>${SITE_URL}${p.replace(/index\.html$/, '')}</loc></url>`);
  writeFileSync(
    join(DIST, 'sitemap.xml'),
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.join('\n')}\n</urlset>\n`,
  );
  cpSync(join(SITE, 'static'), DIST, { recursive: true });
  writeFileSync(join(DIST, '.nojekyll'), '');
  const kb = (n) => `${(n / 1024).toFixed(0)} KB`;
  console.log(
    `built ${out.size} pages into ${relative(ROOT, DIST)}: ${search.length} search entries, ` +
      `${stats.runnable} of ${stats.blocks} code blocks open in the playground, compiler ${kb(wasmBytes.length)} (OverRust ${VERSION}` +
      `${PREVIEW ? `, a preview: the latest release is v${RELEASED}` : ''})`,
  );
}

main();
