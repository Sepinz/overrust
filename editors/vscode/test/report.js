// The Test Explorer's pure parts (test-report.js): reading the server's
// list of tests and `overrust test --message-format json` back. The last
// check runs the real binary on a program whose test names prefix each
// other, so the command line and the report format are checked as they are.
// Usage: node test/report.js [path/to/overrust]
'use strict';

const cp = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { parseDiscovery, testArgs, rejectsExact, exitProblem, collect, filesToList, parseReport, outcome } = require('../test-report');

let failed = 0;
function check(cond, what) {
  if (cond) console.log('ok: ' + what);
  else {
    console.error('FAIL: ' + what);
    failed++;
  }
}

const range = (l, a, b) => ({ start: { line: l, character: a }, end: { line: l, character: b } });

// Discovery.
check(parseDiscovery(null) === null, 'no program: no tests');
check(parseDiscovery({ tests: [] }) === null, 'an answer without a root is refused');
check(parseDiscovery({ root: '/p/main.ovr', tests: 'x' }) === null, 'tests must be a list');
const d = parseDiscovery({
  root: '/p/main.ovr',
  tests: [
    { name: 'adds', range: range(1, 3, 7), ignored: false },
    { name: 'slow', range: range(5, 3, 7), ignored: true },
    { name: 'adds', range: range(9, 3, 7) },
    { name: '', range: range(1, 0, 1) },
    { name: 'norange' },
    { name: 'badrange', range: { start: { line: -1, character: 0 }, end: { line: 0, character: 1 } } },
    { name: 'noflag', range: range(12, 3, 9) },
  ],
});
check(d.root === '/p/main.ovr', 'the root is kept');
check(JSON.stringify(d.tests.map((t) => t.name)) === '["adds","slow","noflag"]', 'malformed and repeated entries are dropped');
check(d.tests[1].ignored === true && d.tests[0].ignored === false && d.tests[2].ignored === false, 'ignored only when the server says so');
check(d.tests[0].range.start.line === 1 && d.tests[0].range.end.character === 7, 'ranges are kept');

// The command line.
const args = testArgs('/p/main.ovr', 'add');
check(args.includes('--exact') && args[args.indexOf('--filter') + 1] === 'add', 'one test, by its exact name');
check(args.join(' ').includes('--message-format json'), 'the JSON report');
check(!testArgs('/p/main.ovr', 'add', false).includes('--exact'), 'without --exact for an older overrust');
check(rejectsExact('error: unknown option `--exact`\n'), 'an older overrust refusing --exact is recognised');
check(!rejectsExact('error: no test is named `x`\n') && !rejectsExact('') && !rejectsExact(undefined), 'other errors are not');

// Why a run gave no report.
check(exitProblem(null, 'o') === undefined && exitProblem({ code: 1 }, 'o') === undefined, 'an ordinary exit is no problem');
check(/output/.test(exitProblem({ code: 'ERR_CHILD_PROCESS_STDIO_MAXBUFFER', killed: true }, 'o')), 'the output limit is told apart from the time limit');
check(/two minutes/.test(exitProblem({ killed: true, signal: 'SIGKILL' }, 'o')), 'the time limit');
check(/Could not run o/.test(exitProblem({ code: 'ENOENT' }, 'o')), 'a missing binary');

// Choosing the tests of a request.
function tree() {
  const mk = (id, parent, meta) => {
    const item = { id, parent, meta, kids: [], children: { forEach: (f) => item.kids.forEach(f) } };
    if (parent) parent.kids.push(item);
    return item;
  };
  const f1 = mk('f1');
  const a = mk('a', f1, { name: 'a' });
  const b = mk('b', f1, { name: 'b' });
  const f2 = mk('f2');
  const c = mk('c', f2, { name: 'c' });
  return { f1, a, b, f2, c, roots: [f1, f2], metaOf: (i) => i.meta };
}
const T = tree();
const names = (list) => list.map((x) => x.m.name + (x.named ? '!' : '')).join(',');
check(names(collect(undefined, undefined, T.roots, T.metaOf)) === 'a,b,c', 'everything when nothing is included');
check(names(collect([T.f1, T.a], [], T.roots, T.metaOf)) === 'a!,b', 'a file and one of its own tests: each test once, named when included itself');
check(names(collect([T.a, T.f1], [], T.roots, T.metaOf)) === 'a!,b', 'in either order');
check(names(collect([T.a, T.c], [T.f1], T.roots, T.metaOf)) === 'c!', 'an excluded file excludes its included test');
check(names(collect(undefined, [T.b], T.roots, T.metaOf)) === 'a,c', 'an excluded test');

// The files discovery lists.
let l = filesToList(['u1', 'u2'], ['u2', 'u3'], 1000);
check(l.files.join() === 'u1,u2,u3' && !l.truncated, 'open documents are listed with the search, once');
l = filesToList(['u1', 'u2'], ['u9'], 2);
check(l.files.includes('u9') && l.truncated, 'an open document past the cap is kept, and the cap is told');

// The report.
const stdout = [
  '{"type":"test","name":"add","result":"passed","seconds":1.040}',
  'not json',
  '{"type":"test","name":"bad","result":"failed","message":"1 != 2","file":"m.ovr","line":9,"location":"m.ovr:9 via main.ovr:3","trace":["set x = 1"]}',
  '{"type":"test","name":"abs","result":"failed","message":"nope","file":"' + JSON.stringify(path.resolve('/q/a.ovr')).slice(1, -1) + '","line":2,"location":"a.ovr:2","trace":[]}',
  '{"type":"test","name":"nowhere","result":"failed","message":"does not compile","trace":[]}',
  '{"type":"test","name":"slow","result":"ignored"}',
  '{"type":"test","name":"odd","result":"weird"}',
  '{"type":"summary","passed":1,"failed":3,"ignored":1,"filtered":0}',
].join('\r\n');
const rep = parseReport(stdout);
check(rep.tests.size === 6 && rep.summary && rep.summary.failed === 3, 'reads each test and the summary, skips other lines');
const cwd = path.resolve('/p');
const passed = outcome('add', rep, { cwd });
check(passed.state === 'passed' && passed.gameSeconds === 1.04, 'passed, with its game seconds');
const bad = outcome('bad', rep, { cwd });
check(bad.state === 'failed' && bad.message.startsWith('1 != 2'), 'failed, with the message');
check(bad.file === path.join(cwd, 'm.ovr') && bad.line === 8, 'a relative file is resolved against the run folder; lines are 0-based');
check(bad.message.includes('set x = 1') && bad.message.includes('via main.ovr:3'), 'the trace and the call chain are in the message');
const abs = outcome('abs', rep, { cwd });
check(abs.file === path.resolve('/q/a.ovr') && abs.line === 1, 'an absolute file is kept');
const nowhere = outcome('nowhere', rep, { cwd });
check(nowhere.state === 'failed' && nowhere.file === undefined, 'a failure without a place has no location');
check(outcome('slow', rep, { cwd }).state === 'skipped', 'ignored is skipped');
check(outcome('odd', rep, { cwd }).state === 'errored', 'an unknown result is an error');
const missing = outcome('gone', rep, { cwd, stderr: 'error[E0410]: no `x`\n', error: undefined });
check(missing.state === 'errored' && missing.message.includes('E0410'), 'a test the report does not name is an error, with what overrust said');
check(outcome('gone', parseReport(''), { cwd }).message.includes('gone'), 'and names the test when overrust said nothing');

// The real binary: `add` must not run `add_more`.
const exe = process.argv[2] || path.join(__dirname, '../../../target/release/overrust' + (process.platform === 'win32' ? '.exe' : ''));
if (!fs.existsSync(exe)) {
  console.error('FAIL: no overrust binary at ' + exe + ' (build it, or pass its path)');
  process.exit(1);
}
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'overrust-report-'));
const root = path.join(dir, 'main.ovr');
fs.writeFileSync(root, 'mod util;\n#[test]\nfn add() {\n    assert_eq(1 + 1, 2);\n}\n');
fs.writeFileSync(path.join(dir, 'util.ovr'), '#[test]\nfn add_more() {\n    assert(1 == 2, "nope");\n}\n#[test]\n#[ignore]\nfn slow() {}\n');
function real(name) {
  const r = cp.spawnSync(exe, testArgs(root, name), { cwd: dir, encoding: 'utf8' });
  return { r, rep: parseReport(r.stdout) };
}
let x = real('add');
check(x.r.status === 0 && x.rep.tests.size === 1 && outcome('add', x.rep, { cwd: dir }).state === 'passed', 'the binary runs `add` alone, and it passes');
x = real('add_more');
const o = outcome('add_more', x.rep, { cwd: dir });
check(x.r.status === 1 && o.state === 'failed' && o.message === 'nope', 'a failing test in a module fails with its message');
check(o.file === path.join(dir, 'util.ovr') && o.line === 2, `at the assert's line of its own file (got ${o.file}:${o.line})`);
x = real('slow');
check(outcome('slow', x.rep, { cwd: dir }).state === 'passed', 'an ignored test asked for by name runs');
x = real('ad');
check(x.r.status === 2 && outcome('ad', x.rep, { cwd: dir, stderr: x.r.stderr }).message.includes('no test is named'), 'a part of a name runs nothing and says so');
const noFilter = cp.spawnSync(exe, ['test', root, '--exact'], { cwd: dir, encoding: 'utf8' });
check(noFilter.status === 2 && noFilter.stderr.includes('`--exact` needs `--filter`'), '--exact without --filter is an error');
fs.rmSync(dir, { recursive: true, force: true });

if (failed) {
  console.error(`${failed} check(s) failed`);
  process.exit(1);
}
console.log('all checks passed');
