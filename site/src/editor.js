// A small code editor: a native textarea over a highlighted copy of its
// text. The browser does the editing, selection, undo and accessibility;
// this adds highlighting, line numbers, indentation, diagnostics and
// marked lines. No library, so the playground starts at once.

import { escapeHtml, highlightOvr } from './highlight.js';

/** Longer text is shown without colours: highlighting it on every key would lag. */
const MAX_HIGHLIGHTED = 200_000;

const INDENT = '    ';

/** Replaces the selection with `text`, keeping the browser's undo history. */
function insert(ta, text) {
  ta.focus();
  if (!document.execCommand('insertText', false, text)) {
    ta.setRangeText(text, ta.selectionStart, ta.selectionEnd, 'end');
    ta.dispatchEvent(new Event('input'));
  }
}

/** The visual column of `col` (0-based) in `line`, tabs counted to 4. */
function visualCol(line, col) {
  let v = 0;
  for (let i = 0; i < col && i < line.length; i++) v = line[i] === '\t' ? v + 4 - (v % 4) : v + 1;
  return v + Math.max(0, col - line.length);
}

export class Editor {
  /**
   * @param {HTMLElement} host
   * @param {{value?: string, label?: string, onChange?: (text: string) => void,
   *          onCursor?: (line: number) => void, highlight?: (text: string) => string,
   *          readOnly?: boolean}} opts
   */
  constructor(host, opts = {}) {
    this.highlight = opts.highlight || highlightOvr;
    this.onChange = opts.onChange || (() => {});
    this.onCursor = opts.onCursor || (() => {});
    this.diagnostics = [];
    this.marked = [];
    host.classList.add('ed');
    host.innerHTML = `
      <div class="ed-scroll">
        <pre class="ed-gutter" aria-hidden="true"></pre>
        <div class="ed-code">
          <div class="ed-bands" aria-hidden="true"></div>
          <pre class="ed-hl" aria-hidden="true"><code></code></pre>
          <div class="ed-marks" aria-hidden="true"></div>
          <textarea class="ed-input" spellcheck="false" autocapitalize="off" autocomplete="off"
            autocorrect="off" wrap="off"></textarea>
        </div>
      </div>
      <div class="ed-tip" role="tooltip" hidden></div>`;
    this.scroll = host.querySelector('.ed-scroll');
    this.gutter = host.querySelector('.ed-gutter');
    this.code = host.querySelector('.ed-hl code');
    this.marks = host.querySelector('.ed-marks');
    this.bands = host.querySelector('.ed-bands');
    this.tip = host.querySelector('.ed-tip');
    this.ta = host.querySelector('textarea');
    this.ta.setAttribute('aria-label', opts.label || 'Source code');
    // How to leave an editor where Tab indents, read with its name.
    const hint = document.createElement('p');
    hint.id = `${host.id || 'ed'}-hint`;
    hint.className = 'visually-hidden';
    hint.textContent = 'Tab indents. To leave the editor, press Escape, then Tab.';
    host.append(hint);
    this.ta.setAttribute('aria-describedby', hint.id);
    this.ta.addEventListener('focus', () => (this.escaped = false));
    if (opts.readOnly) this.ta.readOnly = true;
    this.ta.value = opts.value || '';
    this.ta.addEventListener('input', () => this.changed());
    this.ta.addEventListener('keydown', (e) => this.key(e));
    this.ta.addEventListener('mousemove', (e) => this.hover(e));
    this.ta.addEventListener('mouseleave', () => (this.tip.hidden = true));
    const cursor = () => this.onCursor(this.cursorLine());
    this.ta.addEventListener('click', cursor);
    this.ta.addEventListener('keyup', (e) => {
      cursor();
      if (!e.key.startsWith('Shift')) this.keepCaretInView();
    });
    this.render();
  }

  get value() {
    return this.ta.value;
  }

  set value(text) {
    this.ta.value = text;
    this.changed();
  }

  focus() {
    this.ta.focus();
  }

  changed() {
    if (!this.pending) {
      this.pending = true;
      requestAnimationFrame(() => {
        this.pending = false;
        this.render();
        if (document.activeElement === this.ta) this.keepCaretInView();
      });
    }
    this.onChange(this.ta.value);
  }

  render() {
    const text = this.ta.value;
    // A trailing newline needs a line of its own to be seen.
    this.code.innerHTML = (text.length > MAX_HIGHLIGHTED ? escapeHtml(text) : this.highlight(text)) + '\n';
    const lines = text.split('\n').length;
    if (lines !== this.lineCount) {
      this.lineCount = lines;
      let g = '';
      for (let i = 1; i <= lines; i++) g += i + '\n';
      this.gutter.textContent = g;
    }
    this.drawMarks();
  }

  /** Character width and line height, measured once fonts are in. */
  metrics() {
    if (!this.m) {
      const probe = document.createElement('span');
      probe.textContent = 'M'.repeat(100);
      this.code.parentElement.appendChild(probe);
      const r = probe.getBoundingClientRect();
      probe.remove();
      const cs = getComputedStyle(this.code.parentElement);
      this.m = {
        ch: r.width / 100,
        lh: parseFloat(cs.lineHeight),
        top: parseFloat(cs.paddingTop),
        left: parseFloat(cs.paddingLeft),
      };
    }
    return this.m;
  }

  /**
   * Shows diagnostics: `{line, column, end_line, end_column, severity, message, code}`,
   * lines and columns 1-based, as `--message-format json` gives them.
   */
  setDiagnostics(list) {
    this.diagnostics = list;
    this.drawMarks();
  }

  /** Marks whole lines (1-based), such as the source of an output line. */
  setMarked(lines, reveal = false) {
    this.marked = lines;
    this.drawMarks();
    if (reveal && lines.length) this.reveal(lines[0]);
  }

  drawMarks() {
    const m = this.metrics();
    const src = this.ta.value.split('\n');
    let html = '';
    for (const d of this.diagnostics) {
      if (!d.line) continue;
      const endLine = d.end_line || d.line;
      for (let l = d.line; l <= endLine && l <= src.length; l++) {
        const text = src[l - 1] || '';
        const a = l === d.line ? visualCol(text, d.column - 1) : 0;
        let b = l === endLine ? visualCol(text, (d.end_column || d.column) - 1) : visualCol(text, text.length);
        if (b <= a) b = a + 1;
        html += `<span class="ed-squiggle is-${d.severity === 'error' ? 'error' : 'warning'}" style="top:${m.top + (l - 1) * m.lh}px;left:${
          m.left + a * m.ch
        }px;width:${(b - a) * m.ch}px;height:${m.lh}px"></span>`;
      }
    }
    this.marks.innerHTML = html;
    this.bands.innerHTML = this.marked
      .map((l) => `<span class="ed-band" style="top:${m.top + (l - 1) * m.lh}px;height:${m.lh}px"></span>`)
      .join('');
    const worst = new Map();
    for (const d of this.diagnostics) {
      if (!d.line) continue;
      const rank = { error: 3, warning: 2 }[d.severity] || 1;
      if ((worst.get(d.line) || 0) < rank) worst.set(d.line, rank);
    }
    this.gutter.querySelectorAll('.ed-dot').forEach((n) => n.remove());
    for (const [line, rank] of worst) {
      const dot = document.createElement('span');
      dot.className = `ed-dot is-${['', 'note', 'warning', 'error'][rank]}`;
      dot.style.top = `${m.top + (line - 1) * m.lh}px`;
      this.gutter.appendChild(dot);
    }
  }

  /** The 1-based line and column under a mouse event. */
  at(e) {
    const m = this.metrics();
    const r = this.ta.getBoundingClientRect();
    const line = Math.floor((e.clientY - r.top - m.top) / m.lh) + 1;
    const col = Math.floor((e.clientX - r.left - m.left) / m.ch) + 1;
    return { line, col };
  }

  hover(e) {
    const { line, col } = this.at(e);
    const hits = this.diagnostics.filter((d) => {
      const endLine = d.end_line || d.line;
      if (line < d.line || line > endLine) return false;
      if (line === d.line && col < d.column) return false;
      if (line === endLine && col > Math.max(d.end_column || d.column, d.column + 1)) return false;
      return true;
    });
    if (!hits.length) {
      this.tip.hidden = true;
      return;
    }
    this.tip.innerHTML = hits
      .map(
        (d) =>
          `<div class="ed-tip-row is-${d.severity}"><b>${escapeHtml(d.code || d.severity)}</b> ${escapeHtml(d.message)}${
            d.help && d.help.length ? `<div class="ed-tip-help">help: ${escapeHtml(d.help.join(' '))}</div>` : ''
          }</div>`,
      )
      .join('');
    this.tip.hidden = false;
    const host = this.tip.parentElement.getBoundingClientRect();
    // Inside the editor, however narrow it is.
    const room = Math.max(0, host.width - this.tip.offsetWidth - 8);
    this.tip.style.left = `${Math.max(8, Math.min(e.clientX - host.left + 12, room))}px`;
    this.tip.style.top = `${e.clientY - host.top + 18}px`;
  }

  /** Scrolls so that `line` is in view. */
  reveal(line) {
    const m = this.metrics();
    const y = m.top + (line - 1) * m.lh;
    const view = this.scroll;
    if (y < view.scrollTop || y + m.lh > view.scrollTop + view.clientHeight) {
      view.scrollTop = Math.max(0, y - view.clientHeight / 3);
    }
  }

  /** The textarea does not scroll; its container does. Follow the caret. */
  keepCaretInView() {
    const m = this.metrics();
    const before = this.ta.value.slice(0, this.ta.selectionEnd).split('\n');
    const line = before.length;
    const x = m.left + visualCol(before.at(-1), before.at(-1).length) * m.ch;
    const y = m.top + (line - 1) * m.lh;
    const view = this.scroll;
    const gutter = this.gutter.offsetWidth;
    if (y < view.scrollTop) view.scrollTop = y - m.top;
    else if (y + m.lh > view.scrollTop + view.clientHeight) view.scrollTop = y + m.lh - view.clientHeight + m.top;
    if (x < view.scrollLeft) view.scrollLeft = Math.max(0, x - 4 * m.ch);
    else if (x + gutter + 2 * m.ch > view.scrollLeft + view.clientWidth)
      view.scrollLeft = x + gutter + 4 * m.ch - view.clientWidth;
  }

  /** Puts the cursor at the start of `line` and column `col` (1-based). */
  goto(line, col = 1) {
    const lines = this.ta.value.split('\n');
    let at = 0;
    for (let i = 0; i < line - 1 && i < lines.length; i++) at += lines[i].length + 1;
    at += Math.min(col - 1, (lines[line - 1] || '').length);
    this.ta.focus({ preventScroll: true });
    this.ta.setSelectionRange(at, at);
    this.reveal(line);
    this.onCursor(line);
  }

  cursorLine() {
    return this.ta.value.slice(0, this.ta.selectionStart).split('\n').length;
  }

  key(e) {
    const ta = this.ta;
    if (ta.readOnly) return;
    const { selectionStart: s, selectionEnd: t, value: v } = ta;
    const lineStart = v.lastIndexOf('\n', s - 1) + 1;
    if (e.key === 'Tab' && !e.ctrlKey && !e.metaKey && !e.altKey) {
      // Escape then Tab leaves the editor, so the keyboard is never trapped.
      if (this.escaped) {
        this.escaped = false;
        return;
      }
      e.preventDefault();
      const multi = v.slice(s, t).includes('\n');
      if (!multi && !e.shiftKey) return insert(ta, INDENT.slice((s - lineStart) % 4));
      this.indentLines(e.shiftKey ? -1 : 1);
    } else if (e.key === 'Escape') {
      this.escaped = true;
      this.tip.hidden = true;
      return;
    } else if (e.key === 'Enter' && !e.ctrlKey && !e.metaKey && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      const line = v.slice(lineStart, s);
      let indent = line.match(/^\s*/)[0];
      const before = line.trimEnd();
      if (/[{([]$/.test(before)) {
        const close = { '{': '}', '(': ')', '[': ']' }[before.at(-1)];
        // Between a pair: open a line inside it.
        if (v[t] === close) {
          insert(ta, '\n' + indent + INDENT + '\n' + indent);
          const at = s + 1 + indent.length + INDENT.length;
          ta.setSelectionRange(at, at);
          return;
        }
        indent += INDENT;
      }
      insert(ta, '\n' + indent);
    } else if (e.key === '}' && /^\s+$/.test(v.slice(lineStart, s)) && s === t) {
      // A closing brace on an indented blank line goes one level out.
      e.preventDefault();
      const ws = v.slice(lineStart, s);
      ta.setSelectionRange(lineStart, s);
      insert(ta, ws.slice(0, Math.max(0, ws.length - 4)) + '}');
    } else if ((e.ctrlKey || e.metaKey) && e.key === '/') {
      e.preventDefault();
      this.toggleComment();
    }
    this.escaped = false;
  }

  /** The start and end of the lines the selection touches. */
  selectedLines() {
    const { selectionStart: s, selectionEnd: t, value: v } = this.ta;
    const a = v.lastIndexOf('\n', s - 1) + 1;
    let b = v.indexOf('\n', t > s && v[t - 1] === '\n' ? t - 1 : t);
    if (b < 0) b = v.length;
    return [a, b];
  }

  replaceLines(f) {
    const [a, b] = this.selectedLines();
    const block = this.ta.value.slice(a, b);
    const next = f(block.split('\n')).join('\n');
    this.ta.setSelectionRange(a, b);
    insert(this.ta, next);
    this.ta.setSelectionRange(a, a + next.length);
  }

  indentLines(dir) {
    this.replaceLines((ls) =>
      ls.map((l) => (dir > 0 ? (l.trim() ? INDENT + l : l) : l.replace(/^( {1,4}|\t)/, ''))),
    );
  }

  toggleComment() {
    this.replaceLines((ls) => {
      const code = ls.filter((l) => l.trim());
      const all = code.length && code.every((l) => /^\s*\/\//.test(l));
      if (all) return ls.map((l) => l.replace(/^(\s*)\/\/ ?/, '$1'));
      const pad = Math.min(...code.map((l) => l.match(/^\s*/)[0].length));
      return ls.map((l) => (l.trim() ? l.slice(0, pad) + '// ' + l.slice(pad) : l));
    });
  }
}

/** A read-only view with line numbers, for output. */
export function codeView(host, text, highlight) {
  const lines = text.split('\n');
  if (lines.at(-1) === '') lines.pop();
  host.classList.add('cv');
  host.innerHTML =
    `<pre class="cv-gutter" aria-hidden="true">${lines.map((_, i) => i + 1).join('\n')}</pre>` +
    `<pre class="cv-code"><code>${highlight(lines.join('\n'))}</code></pre>`;
  return host;
}
