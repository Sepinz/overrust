// The site's highlighter follows the VS Code grammar, and highlighting
// never changes the text: removing the markup gives back the input.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { CONTROL, KEYWORDS, LITERALS, TYPES, escapeHtml, highlightOvr, highlightWorkshop } from '../src/highlight.js';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const grammar = JSON.parse(readFileSync(join(root, 'editors/vscode/syntaxes/overrust.tmLanguage.json'), 'utf8'));

/** The words of the grammar pattern named `name`, from its `\b(a|b|c)\b`. */
function words(patterns, name) {
  const p = patterns.find((p) => p.name === name);
  assert.ok(p, `the grammar has no pattern ${name}`);
  const m = p.match.match(/^\\b\(([^)]*)\)\\b$/);
  assert.ok(m, `${name} is not a word list: ${p.match}`);
  return m[1].split('|');
}

test('word lists equal the VS Code grammar', () => {
  const kw = grammar.repository.keywords.patterns;
  assert.deepEqual(CONTROL, words(kw, 'keyword.control.overrust'));
  assert.deepEqual(KEYWORDS, words(kw, 'keyword.other.overrust'));
  assert.deepEqual(TYPES, words(grammar.repository.types.patterns, 'support.type.primitive.overrust'));
  assert.deepEqual(LITERALS, words(grammar.repository.numbers.patterns, 'constant.language.overrust'));
});

const unmark = (html) =>
  html
    .replace(/<[^>]*>/g, '')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, '&');

function sources(dir, ext) {
  const out = [];
  for (const e of readdirSync(join(root, dir), { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) out.push(...sources(p, ext));
    else if (e.name.endsWith(ext)) out.push(p);
  }
  return out;
}

test('highlighting keeps every character of the corpus', () => {
  const ovr = [...sources('examples', '.ovr'), ...sources('crates/overrust-compiler/tests/behaviour', '.ovr')];
  const ow = [...sources('verify', '.ow'), ...sources('crates/overrust-compiler/tests/cases', '.ow')];
  assert.ok(ovr.length > 10 && ow.length > 5, 'the corpus is missing');
  for (const f of ovr) {
    const text = readFileSync(join(root, f), 'utf8');
    assert.equal(unmark(highlightOvr(text)), text, f);
  }
  for (const f of ow) {
    const text = readFileSync(join(root, f), 'utf8');
    assert.equal(unmark(highlightWorkshop(text)), text, f);
  }
});

test('markup characters are escaped', () => {
  assert.equal(escapeHtml('<a href="x">&</a>'), '&lt;a href=&quot;x&quot;&gt;&amp;&lt;/a&gt;');
  const html = highlightOvr('let s = "<script>alert(1)</script>"; // </span><b>');
  assert.ok(!/<script|<b>|<\/span><b>/.test(html), html);
  assert.ok(!/<script/.test(highlightWorkshop('Custom String("<script>")')));
});

test('words are classified as the grammar names them', () => {
  const html = highlightOvr('rule "x" on joined { let n: Number = 1; if true { kill(event_player(), null); } }');
  assert.match(html, /<span class="t-keyword">rule<\/span>/);
  assert.match(html, /<span class="t-control">if<\/span>/);
  assert.match(html, /<span class="t-type">Number<\/span>/);
  assert.match(html, /<span class="t-string">&quot;x&quot;<\/span>/);
});

test('traits and options are highlighted, as in the VS Code grammar', () => {
  const html = highlightOvr('trait Scored { fn f(self) -> Option<Player> { Some(p) } } let trait = None;');
  assert.match(html, /<span class="t-keyword">trait<\/span> <span class="t-type">Scored<\/span>/);
  assert.match(html, /<span class="t-type">Option<\/span>/);
  assert.match(html, /<span class="t-literal">Some<\/span>/);
  assert.match(html, /<span class="t-literal">None<\/span>/);
  // Not before a name, `trait` is an ordinary word.
  assert.doesNotMatch(html, /let <span class="t-keyword">trait<\/span>/);
});
