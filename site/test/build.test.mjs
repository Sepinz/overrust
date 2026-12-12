// Builds the site into a temporary folder and checks what a visitor would
// trip over: links and assets that lead nowhere, markdown that was not
// turned into HTML, reference entries or search results that went missing.
//
//   OVERRUST_WASM=path/to/overrust.wasm node --test test/

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, posix, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = join(dirname(fileURLToPath(import.meta.url)), '..');
const root = join(site, '..');
const wasm = process.env.OVERRUST_WASM && resolve(process.env.OVERRUST_WASM);
const skip = wasm ? false : 'set OVERRUST_WASM';
let dist;

before(() => {
  if (skip) return;
  dist = mkdtempSync(join(tmpdir(), 'overrust-site-'));
  const r = spawnSync(process.execPath, ['build.mjs'], {
    cwd: site,
    env: { ...process.env, OVERRUST_WASM: wasm, SITE_DIST: dist },
    encoding: 'utf8',
  });
  assert.equal(r.status, 0, r.stderr || r.stdout);
});
after(() => dist && rmSync(dist, { recursive: true, force: true }));

/** Every file of the build, as paths relative to its root with `/`. */
function files(dir = dist, prefix = '') {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? files(join(dir, e.name), `${prefix}${e.name}/`) : [`${prefix}${e.name}`],
  );
}
const pages = () => files().filter((f) => f.endsWith('.html'));
const read = (f) => readFileSync(join(dist, f), 'utf8');

/** The page or file a relative link from `page` reaches, or null. */
function target(page, href) {
  const path = href.split('#')[0].split('?')[0];
  let to = path === '' ? page : posix.normalize(posix.join(posix.dirname(page), path));
  if (to.startsWith('..')) return null;
  if (to === '.' || to.endsWith('/')) to = posix.join(to, 'index.html');
  const full = join(dist, to);
  if (existsSync(full) && statSync(full).isDirectory()) return posix.join(to, 'index.html');
  return existsSync(full) ? to : null;
}

/** The ids a page declares. */
const ids = (html) => new Set([...html.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]));

test('every page has a title, a description and the same header', { skip }, () => {
  assert.ok(pages().length >= 20, `only ${pages().length} pages`);
  for (const p of pages()) {
    const html = read(p);
    assert.match(html, /<title>[^<]+<\/title>/, p);
    assert.match(html, /<meta name="description" content="[^"]+">/, p);
    assert.match(html, /<meta http-equiv="Content-Security-Policy"/, p);
    assert.match(html, /id="search-open"/, p);
  }
});

test('internal links and assets resolve, anchors included', { skip }, () => {
  const broken = [];
  for (const p of pages()) {
    // The 404 page is served from any depth, so it links from the site root.
    if (p === '404.html') continue;
    const html = read(p);
    for (const [, attr, url] of html.matchAll(/\s(href|src)="([^"]*)"/g)) {
      if (/^(https?:|mailto:|data:|#$)/.test(url)) continue;
      const to = target(p, url);
      if (!to) {
        broken.push(`${p}: ${attr}=${url}`);
        continue;
      }
      const anchor = url.split('#')[1];
      // `#code=` and `#example=` are playground state, not anchors.
      if (anchor && !anchor.includes('=') && to.endsWith('.html') && !ids(read(to)).has(decodeURIComponent(anchor))) {
        broken.push(`${p}: ${url} (no #${anchor})`);
      }
    }
  }
  assert.deepEqual(broken, []);
});

test('no markdown is left unconverted', { skip }, () => {
  for (const p of pages()) {
    // Text outside code: what a reader sees as prose.
    const prose = read(p)
      .replace(/<(pre|code|script|style|textarea)[\s>][\s\S]*?<\/\1>/g, '')
      .replace(/<[^>]*>/g, ' ');
    for (const [what, re] of [
      ['a link', /\]\([^)\s]*\)/],
      ['a code fence', /```/],
      ['bold', /\*\*\w/],
      ['a heading', /(^|\n)\s*#{2,6} \w/],
    ]) {
      assert.doesNotMatch(prose, re, `${p} has ${what} in markdown`);
    }
  }
});

test('every catalog entry is in the reference and the search', { skip }, () => {
  const search = JSON.parse(read('search.json'));
  const searched = new Set(search.map((e) => e.u));
  for (const [kind, page] of [
    ['actions', 'reference/actions/index.html'],
    ['values', 'reference/values/index.html'],
  ]) {
    const md = readFileSync(join(root, 'docs/reference', `${kind}.md`), 'utf8');
    const names = [...md.matchAll(/^### `([^`]+)`/gm)].map((m) => m[1]);
    const count = Number(md.match(/^(\d+) \w+\.$/m)[1]);
    assert.equal(names.length, count, `${kind}.md lists ${names.length} of ${count}`);
    const declared = ids(read(page));
    for (const n of names) {
      assert.ok(declared.has(n), `${page} has no #${n}`);
      assert.ok(searched.has(`reference/${kind}/#${n}`), `the search has no ${kind} ${n}`);
    }
  }
  for (const e of search) {
    assert.ok(e.k && e.t && e.u, JSON.stringify(e));
    assert.ok(target('index.html', e.u), `search result ${e.u} leads nowhere`);
  }
});

test('assets are content-hashed and the compiler ships once', { skip }, () => {
  const all = files();
  const wasmFiles = all.filter((f) => f.endsWith('.wasm'));
  assert.equal(wasmFiles.length, 1, wasmFiles.join());
  assert.deepEqual(readFileSync(join(dist, wasmFiles[0])), readFileSync(wasm));
  for (const f of all.filter((f) => /\.(js|css|wasm)$/.test(f))) {
    assert.match(f, /-[0-9a-f]{10}\.(js|css|wasm)$/, `${f} is not content-hashed`);
  }
  for (const f of ['install.sh', 'install.ps1', 'favicon.svg', '404.html', 'search.json']) {
    assert.ok(all.includes(f), `${f} is missing`);
  }
});

/** Builds again into a new folder with `env`, and gives a reader for it. */
function buildWith(env) {
  const out = mkdtempSync(join(tmpdir(), 'overrust-site-'));
  const r = spawnSync(process.execPath, ['build.mjs'], {
    cwd: site,
    env: { ...process.env, OVERRUST_WASM: wasm, SITE_DIST: out, ...env },
    encoding: 'utf8',
  });
  assert.equal(r.status, 0, r.stderr || r.stdout);
  return { read: (f) => readFileSync(join(out, f), 'utf8'), done: () => rmSync(out, { recursive: true, force: true }) };
}

test('every page says so while the site is ahead of the latest release, and none does once it is out', { skip }, () => {
  const ahead = buildWith({ OVERRUST_RELEASED: 'v0.0.1' });
  const version = ahead.read('index.html').match(/OverRust (\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?) preview/)?.[1];
  try {
    assert.ok(version, 'the home page names the preview');
    for (const p of ['index.html', 'play/index.html', 'install/index.html', 'docs/language/index.html', '404.html']) {
      assert.match(ahead.read(p), /class="preview-note"[^]*the installers give v0\.0\.1/, p);
    }
    assert.match(ahead.read('install/index.html'), /id="which-version"[^]*v0\.0\.1/);
  } finally {
    ahead.done();
  }
  const released = buildWith({ OVERRUST_RELEASED: `v${version}` });
  try {
    for (const p of ['index.html', 'play/index.html', 'install/index.html']) {
      assert.doesNotMatch(released.read(p), /preview-note|which-version/, p);
    }
  } finally {
    released.done();
  }
});

test('the sitemap lists every page but the 404, which is not indexed', { skip }, () => {
  const map = read('sitemap.xml');
  const locs = [...map.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1]);
  const html = pages().filter((p) => p !== '404.html');
  assert.equal(locs.length, html.length);
  for (const p of html) assert.ok(locs.some((l) => l.endsWith('/' + p.replace(/index\.html$/, ''))), p);
  const nf = read('404.html');
  assert.match(nf, /<meta name="robots" content="noindex">/);
  assert.doesNotMatch(nf, /rel="canonical"/);
});

test('docs pages link to the previous and next page in the menu’s order', { skip }, () => {
  const html = read('docs/testing/index.html');
  const prev = html.match(/class="prev" href="([^"]+)"/)?.[1];
  const next = html.match(/class="next" href="([^"]+)"/)?.[1];
  assert.equal(target('docs/testing/index.html', prev), 'docs/publishing/index.html');
  assert.equal(target('docs/testing/index.html', next), 'docs/fidelity/index.html');
  assert.doesNotMatch(read('docs/getting-started/index.html'), /class="prev"/);
});

test('the menu has the guides a test run, a package or a release points to, and not the concluded roadmap', { skip }, () => {
  const page = 'docs/getting-started/index.html';
  const menu = read(page).match(/<nav class="sidebar"[^]*?<\/nav>/)[0];
  for (const doc of ['std', 'packages', 'publishing', 'fidelity', 'ai-assistants', 'optimisation']) {
    const href = menu.match(new RegExp(`href="([^"]*docs/${doc}/)"`))?.[1];
    assert.equal(href && target(page, href), `docs/${doc}/index.html`, doc);
  }
  assert.doesNotMatch(menu, /roadmap/i);
  assert.ok(!existsSync(join(dist, 'docs/roadmap')), 'docs/roadmap/ is not built');
});

test('the playground preloads its modules and the compiler', { skip }, () => {
  const html = read('play/index.html');
  for (const m of ['editor', 'engine', 'highlight', 'site']) {
    const link = html.match(new RegExp(`<link rel="modulepreload" href="([^"]*/${m}-[0-9a-f]{10}\.js)">`));
    assert.ok(link && target('play/index.html', link[1]), m);
  }
  const wasmLink = html.match(/<link rel="preload" href="([^"]+\.wasm)" as="fetch"/);
  assert.ok(wasmLink && target('play/index.html', wasmLink[1]));
  // The page has a top-level heading and a polite region for results.
  assert.match(html, /<h1 class="visually-hidden">/);
  assert.match(html, /id="play-announce" aria-live="polite"/);
});
