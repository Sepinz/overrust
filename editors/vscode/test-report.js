// The parts of the Test Explorer support that do not need VS Code: reading
// the language server's list of tests, the command line that runs one
// test, and reading `overrust test --message-format json` back into a state
// per test. Kept apart so plain node tests (test/report.js) can check them.
'use strict';

const path = require('path');

/**
 * @typedef {{ line: number, character: number }} Pos
 * @typedef {{ name: string, ignored: boolean, range: { start: Pos, end: Pos } }} Discovered
 */

function isPos(p) {
  return p && Number.isInteger(p.line) && p.line >= 0 && Number.isInteger(p.character) && p.character >= 0;
}

/**
 * Reads the answer to `overrust/tests`: `{ root, tests: [{ name, range,
 * ignored }] }`, or null for a file that is not part of a program. Entries
 * that do not have that shape are dropped, and a name is kept once.
 * @param {unknown} answer
 * @returns {{ root: string, tests: Discovered[] } | null}
 */
function parseDiscovery(answer) {
  if (!answer || typeof answer !== 'object') return null;
  const { root, tests } = /** @type {any} */ (answer);
  if (typeof root !== 'string' || root === '' || !Array.isArray(tests)) return null;
  const seen = new Set();
  const out = [];
  for (const t of tests) {
    if (!t || typeof t.name !== 'string' || t.name === '' || seen.has(t.name)) continue;
    if (!t.range || !isPos(t.range.start) || !isPos(t.range.end)) continue;
    seen.add(t.name);
    out.push({
      name: t.name,
      ignored: t.ignored === true,
      range: {
        start: { line: t.range.start.line, character: t.range.start.character },
        end: { line: t.range.end.line, character: t.range.end.character },
      },
    });
  }
  return { root, tests: out };
}

/**
 * The arguments that run exactly one test of the program rooted at `root`:
 * `--exact`, so that `add` does not also run `add_more`. Without `exact`
 * (an overrust older than `--exact`), `--filter` alone: the run may hold
 * other tests whose names contain `name`, and only `name`'s line is read.
 * @param {string} root
 * @param {string} name
 * @param {boolean} [exact]
 * @returns {string[]}
 */
function testArgs(root, name, exact = true) {
  return ['test', root, '--color', 'never', '--filter', name, ...(exact ? ['--exact'] : []), '--message-format', 'json'];
}

/**
 * Whether overrust refused `--exact` as an option it does not know: a
 * binary older than the option. Then the run is made again without it.
 * @param {string} stderr
 * @returns {boolean}
 */
function rejectsExact(stderr) {
  return /(unknown|unexpected|unrecognized)[^\n]*--exact/i.test(String(stderr || ''));
}

/**
 * Why a run of overrust gave no report, from the error `execFile` passed
 * its callback, or undefined when it ended by itself.
 * @param {any} err
 * @param {string} command the executable, for a missing one
 * @returns {string | undefined}
 */
function exitProblem(err, command) {
  if (!err) return undefined;
  if (err.code === 'ERR_CHILD_PROCESS_STDIO_MAXBUFFER') return 'overrust wrote more output than the extension reads (64 MB) and was stopped.';
  if (err.code === 'ENOENT') return `Could not run ${command}: install overrust or set "overrust.path".`;
  if (err.killed) return 'overrust did not finish within two minutes and was stopped.';
  return undefined;
}

/**
 * The tests a run request asks for, once each, in tree order: the test
 * items under `include` (every root when it is undefined), less those
 * under `exclude`. An excluded item excludes its children even when one of
 * them is included itself, as VS Code's API says. `named` is whether the
 * test was included itself, not through its file.
 * Items need `children.forEach` and `parent`; `metaOf` gives a test
 * item's data, or undefined for a file item.
 * @template T
 * @param {any[] | undefined} include
 * @param {any[] | undefined} exclude
 * @param {any[]} roots
 * @param {(item: any) => T | undefined} metaOf
 * @returns {{ item: any, m: T, named: boolean }[]}
 */
function collect(include, exclude, roots, metaOf) {
  const excluded = new Set(exclude || []);
  const isExcluded = (item) => {
    for (let i = item; i; i = i.parent) if (excluded.has(i)) return true;
    return false;
  };
  const out = new Map();
  const add = (item, named) => {
    if (isExcluded(item)) return;
    const m = metaOf(item);
    if (m === undefined) {
      item.children.forEach((c) => add(c, false));
      return;
    }
    const had = out.get(item);
    if (had) had.named = had.named || named;
    else out.set(item, { item, m, named });
  };
  (include || roots).forEach((i) => add(i, include !== undefined));
  return [...out.values()];
}

/**
 * The files discovery lists: the workspace search's, and the open
 * documents' even when the search stopped at its cap, each once.
 * @param {string[]} found the search's files (as URI strings)
 * @param {string[]} open the open `.ovr` documents (as URI strings)
 * @param {number} cap the most files the search returns
 * @returns {{ files: string[], truncated: boolean }}
 */
function filesToList(found, open, cap) {
  const files = [...new Set([...found, ...open])];
  return { files, truncated: found.length >= cap };
}

/**
 * Reads the JSON lines of `overrust test --message-format json`: one
 * object per test (`type: "test"`), then a summary. Lines that are not
 * JSON objects are skipped.
 * @param {string} stdout
 * @returns {{ tests: Map<string, any>, summary: any }}
 */
function parseReport(stdout) {
  const tests = new Map();
  let summary = null;
  for (const line of String(stdout).split(/\r?\n/)) {
    const text = line.trim();
    if (!text.startsWith('{')) continue;
    let v;
    try {
      v = JSON.parse(text);
    } catch (_) {
      continue;
    }
    if (v && v.type === 'test' && typeof v.name === 'string') tests.set(v.name, v);
    else if (v && v.type === 'summary') summary = v;
  }
  return { tests, summary };
}

/**
 * @typedef {{
 *   state: 'passed' | 'failed' | 'skipped' | 'errored',
 *   message?: string,
 *   file?: string,
 *   line?: number,
 *   gameSeconds?: number,
 * }} Outcome
 */

/**
 * The state of the test `name` after a run: from its line of the report,
 * else (the program did not compile, the binary is missing, the run was
 * stopped) an error with what the process said. `file` is made absolute
 * against `cwd`, the folder the run started in; `line` is 0-based.
 * @param {string} name
 * @param {{ tests: Map<string, any> }} report
 * @param {{ cwd: string, stderr?: string, error?: string }} run
 * @returns {Outcome}
 */
function outcome(name, report, run) {
  const r = report.tests.get(name);
  if (!r) {
    const said = [run.error, run.stderr].filter((s) => s && String(s).trim()).join('\n').trim();
    return { state: 'errored', message: said || `overrust test did not report \`${name}\`.` };
  }
  switch (r.result) {
    case 'passed':
      return { state: 'passed', gameSeconds: typeof r.seconds === 'number' ? r.seconds : undefined };
    case 'ignored':
      return { state: 'skipped' };
    case 'failed': {
      const lines = [typeof r.message === 'string' ? r.message : 'failed'];
      const trace = Array.isArray(r.trace) ? r.trace.filter((t) => typeof t === 'string') : [];
      if (trace.length) lines.push('', 'Last actions on the game:', ...trace.map((t) => '  ' + t));
      if (typeof r.location === 'string' && r.location.includes(' via ')) lines.push('', 'At ' + r.location);
      const out = { state: 'failed', message: lines.join('\n') };
      if (typeof r.file === 'string' && r.file !== '' && Number.isInteger(r.line) && r.line >= 1) {
        out.file = path.isAbsolute(r.file) ? r.file : path.resolve(run.cwd, r.file);
        out.line = r.line - 1;
      }
      return /** @type {Outcome} */ (out);
    }
    default:
      return { state: 'errored', message: `overrust test reported \`${name}\` as ${JSON.stringify(r.result)}.` };
  }
}

module.exports = { parseDiscovery, testArgs, rejectsExact, exitProblem, collect, filesToList, parseReport, outcome };
