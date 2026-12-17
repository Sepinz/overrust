// Syntax highlighting for OverRust source and Workshop text, as HTML.
// The playground's editor uses it as you type; the site's build uses it
// for code in the documentation. The OverRust rules follow the VS Code
// grammar (editors/vscode/syntaxes); a test keeps the word lists equal.

export const CONTROL = ['if', 'else', 'while', 'for', 'in', 'loop', 'break', 'continue', 'return', 'match', 'when', 'step', 'on'];
export const KEYWORDS = ['rule', 'fn', 'let', 'mut', 'const', 'global', 'player', 'enum', 'mod', 'use', 'pub', 'settings', 'as', 'struct', 'impl'];
export const TYPES = ['Any', 'Number', 'Num', 'Bool', 'String', 'Str', 'Vector', 'Vec3', 'Player', 'Team', 'Hero', 'Button', 'Color', 'Map', 'GameMode', 'EntityId', 'TextId', 'DamageModId', 'HealModId', 'DamageOverTimeId', 'DotId', 'HealOverTimeId', 'HotId', 'HealthPoolId', 'Array', 'Option'];
export const LITERALS = ['true', 'false', 'null'];

const set = (a) => new Set(a);
const control = set(CONTROL);
const keywords = set(KEYWORDS);
const types = set(TYPES);
const literals = set(LITERALS);

export function escapeHtml(s) {
  return s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
}

const span = (cls, text) => (cls ? `<span class="t-${cls}">${escapeHtml(text)}</span>` : escapeHtml(text));

// One pass over the text; each rule is tried at the current position.
// Sticky regexes (`y`) match only there.
const OVR_RULES = [
  [/\/\/[/!].*/y, 'doc'],
  [/\/\/.*/y, 'comment'],
  [/\/\*[\s\S]*?(\*\/|$)/y, 'comment'],
  [/#!?\[[^\]\n]*\]?/y, 'attr'],
  [/"(?:[^"\\\n]|\\.)*"?/y, 'string'],
  [/\b\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?\b/y, 'number'],
  [/\b(?:r#)?[A-Za-z_][A-Za-z0-9_]*!?/y, 'word'],
  [/->|=>|==|!=|<=|>=|&&|\|\||\.\.=?|\*\*=?|[-+*/%^]=?|[<>!=]/y, 'op'],
  [/\s+/y, null],
  [/[\s\S]/y, null],
];

function classifyWord(word, rest) {
  if (word.endsWith('!')) return 'macro';
  const w = word.startsWith('r#') ? word.slice(2) : word;
  if (control.has(w)) return 'control';
  if (keywords.has(w)) return 'keyword';
  if (literals.has(w)) return 'literal';
  if (w === 'self' || w === 'Self') return 'keyword';
  // `trait` is a keyword only before the trait's name, as the compiler reads it.
  if (w === 'trait' && /^\s+[A-Za-z_]/.test(rest)) return 'keyword';
  if (w === 'Some' || w === 'None') return 'literal';
  if (types.has(w)) return 'type';
  if (/^\s*\(/.test(rest)) return 'fn';
  if (/^[A-Z][A-Z0-9_]+$/.test(w)) return 'const';
  if (/^[A-Z]/.test(w)) return 'type';
  return null;
}

/** OverRust source to highlighted HTML (no wrapper element). */
export function highlightOvr(text) {
  let out = '';
  let at = 0;
  while (at < text.length) {
    for (const [re, kind] of OVR_RULES) {
      re.lastIndex = at;
      const m = re.exec(text);
      if (!m || m[0].length === 0) continue;
      const tok = m[0];
      let cls = kind;
      if (kind === 'word') cls = classifyWord(tok, text.slice(at + tok.length, at + tok.length + 8));
      if (kind === 'string') {
        out += highlightString(tok);
      } else out += span(cls, tok);
      at += tok.length;
      break;
    }
  }
  return out;
}

// `{name}` and `{}` placeholders inside `format!` strings stand out.
function highlightString(tok) {
  const parts = tok.split(/(\{\{|\}\}|\{[^{}\n]*\}|\\.)/);
  return (
    '<span class="t-string">' +
    parts.map((p, i) => (i % 2 ? `<span class="t-escape">${escapeHtml(p)}</span>` : escapeHtml(p))).join('') +
    '</span>'
  );
}

const WS_KEYWORDS = set(['rule', 'event', 'conditions', 'actions', 'variables', 'subroutines', 'settings', 'global', 'player', 'disabled']);
const WS_RULES = [
  [/\/\/.*/y, 'comment'],
  [/\/\*[\s\S]*?(\*\/|$)/y, 'comment'],
  [/"(?:[^"\\\n]|\\.)*"?/y, 'string'],
  [/\b\d+(?:\.\d+)?\b/y, 'number'],
  [/[A-Za-z_][A-Za-z0-9_]*(?:[ \t]+[A-Z][A-Za-z0-9_]*)*/y, 'word'],
  [/==|!=|<=|>=|&&|\|\||[-+*/%^]=?|[<>!=?]/y, 'op'],
  [/\s+/y, null],
  [/[\s\S]/y, null],
];

/** Workshop text to highlighted HTML. */
export function highlightWorkshop(text) {
  let out = '';
  let at = 0;
  while (at < text.length) {
    for (const [re, kind] of WS_RULES) {
      re.lastIndex = at;
      const m = re.exec(text);
      if (!m || m[0].length === 0) continue;
      const tok = m[0];
      let cls = kind;
      if (kind === 'word') {
        if (WS_KEYWORDS.has(tok)) cls = 'keyword';
        else if (/^\s*\(/.test(text.slice(at + tok.length, at + tok.length + 4))) cls = 'fn';
        else if (/^[A-Z]/.test(tok)) cls = 'const';
        else cls = null;
      }
      out += span(cls, tok);
      at += tok.length;
      break;
    }
  }
  return out;
}
