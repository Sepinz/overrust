// Drives the Test Explorer controller (test-explorer.js) without VS Code:
// a small stand-in for the `vscode` module records what the controller
// does, while the tests come from the real `overrust lsp` (over Microsoft's
// JSON-RPC, as the language client sends them) and runs use the real
// `overrust test`. It checks discovery, grouping by file, the run states,
// failure locations, skipping ignored tests and cancellation. It does not
// check VS Code's own rendering of the Testing view.
// Usage: node test/explorer.js [path/to/overrust]
'use strict';

const cp = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const Module = require('module');
const rpc = require('vscode-jsonrpc/node');

const exe = process.argv[2] || path.join(__dirname, '../../../target/release/overrust' + (process.platform === 'win32' ? '.exe' : ''));

let failed = 0;
function check(cond, what) {
  if (cond) console.log('ok: ' + what);
  else {
    console.error('FAIL: ' + what);
    failed++;
  }
}

// ---- A stand-in for the parts of `vscode` the controller uses. ----

class Uri {
  constructor(fsPath) {
    this.fsPath = fsPath;
    this.scheme = 'file';
    this.path = '/' + fsPath.replace(/\\/g, '/').replace(/^\/+/, '');
  }
  static file(p) {
    return new Uri(path.resolve(p));
  }
  toString() {
    return 'file://' + this.path;
  }
}
class Position {
  constructor(line, character) {
    Object.assign(this, { line, character });
  }
}
class Range {
  constructor(a, b, c, d) {
    Object.assign(this, { start: new Position(a, b), end: new Position(c, d) });
  }
}
class Location {
  constructor(uri, pos) {
    Object.assign(this, { uri, range: pos });
  }
}
class TestMessage {
  constructor(message) {
    this.message = message;
  }
}
class Collection {
  // VS Code sets an item's parent when it is added under another.
  constructor(owner) {
    this.owner = owner;
    this.map = new Map();
  }
  get(id) {
    return this.map.get(id);
  }
  add(item) {
    item.parent = this.owner;
    this.map.set(item.id, item);
  }
  delete(id) {
    this.map.delete(id);
  }
  replace(items) {
    items.forEach((i) => (i.parent = this.owner));
    this.map = new Map(items.map((i) => [i.id, i]));
  }
  forEach(f) {
    [...this.map.values()].forEach(f);
  }
  get size() {
    return this.map.size;
  }
}
class Token {
  constructor() {
    this.isCancellationRequested = false;
    this.subs = [];
  }
  onCancellationRequested(f) {
    this.subs.push(f);
    return { dispose: () => (this.subs = this.subs.filter((s) => s !== f)) };
  }
  cancel() {
    this.isCancellationRequested = true;
    this.subs.forEach((f) => f());
  }
}

const events = [];
const profiles = [];
let controller;
let files = [];
const noEvent = () => ({ dispose() {} });
const watchers = [];
const on = (w, name) => (f) => {
  w[name + 'Handler'] = f;
  return { dispose() {} };
};
const fake = {
  Uri,
  Position,
  Range,
  Location,
  TestMessage,
  TestRunProfileKind: { Run: 1, Debug: 2 },
  tests: {
    createTestController(id, label) {
      controller = {
        id,
        label,
        items: new Collection(undefined),
        createTestItem(id, label, uri) {
          const item = { id, label, uri };
          item.children = new Collection(item);
          return item;
        },
        createRunProfile(label, kind, handler, isDefault) {
          profiles.push({ label, kind, handler, isDefault });
        },
        createTestRun() {
          const log = (state) => (item, ...rest) => events.push({ state, id: item.label, rest });
          return {
            enqueued: log('enqueued'),
            started: log('started'),
            passed: log('passed'),
            failed: log('failed'),
            errored: log('errored'),
            skipped: log('skipped'),
            appendOutput() {},
            end: () => events.push({ state: 'end' }),
          };
        },
        dispose() {},
      };
      return controller;
    },
  },
  workspace: {
    findFiles: async () => files,
    // As VS Code does for one workspace folder: `includeWorkspaceFolder`
    // left out, the path within the folder; `true` puts the folder's name
    // first (the cause of wrong labels found in the real VS Code run).
    asRelativePath: (u, includeWorkspaceFolder) =>
      (includeWorkspaceFolder === true ? path.basename(path.dirname(u.fsPath)) + '/' : '') + path.basename(u.fsPath),
    textDocuments: [],
    getWorkspaceFolder: () => undefined,
    createFileSystemWatcher(glob) {
      const w = { glob, dispose() {} };
      w.onDidCreate = on(w, 'create');
      w.onDidChange = on(w, 'change');
      w.onDidDelete = on(w, 'delete');
      watchers.push(w);
      return w;
    },
    onDidRenameFiles: noEvent,
    onDidOpenTextDocument: noEvent,
    onDidCloseTextDocument: noEvent,
    onDidChangeTextDocument: noEvent,
    onDidSaveTextDocument: noEvent,
  },
  window: { showInformationMessage() {} },
  debug: {
    started: [],
    async startDebugging(_folder, config) {
      this.started.push(config);
      return true;
    },
  },
};
const load = Module._load;
Module._load = function (request, ...rest) {
  return request === 'vscode' ? fake : load.call(this, request, ...rest);
};
const { activateTests } = require('../test-explorer');

// ---- A program: a root with one test, a module with three. ----

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'overrust-explorer-'));
const main = path.join(dir, 'main.ovr');
const util = path.join(dir, 'util.ovr');
const lone = path.join(dir, 'lone.ovr');
fs.writeFileSync(main, 'mod util;\n#[test]\nfn add() {\n    assert_eq(1 + 1, 2);\n}\n');
fs.writeFileSync(
  util,
  '#[test]\nfn add_more() {\n    assert(1 == 2, "nope");\n}\n#[test]\n#[ignore]\nfn slow() {\n    assert(false);\n}\n');
fs.writeFileSync(lone, 'rule "R" { wait(1); }\n');
// A program of its own in a folder, deleted later; and a file that is its
// own program until main.ovr takes it in with `mod extra;`.
const sub = path.join(dir, 'sub');
fs.mkdirSync(sub);
const inSub = path.join(sub, 'x.ovr');
fs.writeFileSync(inSub, '#[test]\nfn in_sub() {}\n');
const extra = path.join(dir, 'extra.ovr');
fs.writeFileSync(extra, '#[test]\nfn in_extra() {}\n');
files = [main, util, lone, inSub, extra].map((f) => Uri.file(f));

(async () => {
  if (!fs.existsSync(exe)) {
    console.error('FAIL: no overrust binary at ' + exe);
    process.exit(1);
  }
  const child = cp.spawn(exe, ['lsp']);
  const conn = rpc.createMessageConnection(new rpc.StreamMessageReader(child.stdout), new rpc.StreamMessageWriter(child.stdin));
  conn.listen();
  await conn.sendRequest('initialize', { processId: process.pid, rootUri: null, capabilities: {} });
  conn.sendNotification('initialized', {});
  const client = { sendRequest: (m, p) => conn.sendRequest(m, p) };
  const context = { subscriptions: [] };
  // Some checks need overrust to behave otherwise: `node` stands in for it
  // and runs the script `test` in the program's folder (`test` is the
  // first argument a run passes, and the run starts in that folder). The
  // file `mode` says what it does: `wait` (60 s), `old` (an overrust
  // without --exact) or `echo` (fails, naming the root it was given).
  let cmd = exe;
  const mode = (m) => fs.writeFileSync(path.join(dir, 'mode'), m);
  fs.writeFileSync(
    path.join(dir, 'test'),
    [
      "const fs = require('fs'), path = require('path');",
      "const mode = fs.readFileSync(path.join(__dirname, 'mode'), 'utf8');",
      'const a = process.argv.slice(2);',
      "const name = a[a.indexOf('--filter') + 1];",
      "const fail = (message) => { console.log(JSON.stringify({ type: 'test', name, result: 'failed', message, trace: [] })); process.exit(1); };",
      "if (mode === 'wait') setTimeout(() => {}, 60000);",
      "else if (mode === 'old' && a.includes('--exact')) { process.stderr.write('error: unknown option `--exact`\\n'); process.exit(2); }",
      "else if (mode === 'old') fail('ran without --exact');",
      "else fail('root ' + path.basename(a[0]));",
    ].join('\n')
  );
  const logged = [];
  const api = activateTests(context, { client: () => client, command: () => cmd, log: (l) => logged.push(l) });

  check(profiles.length === 2 && profiles[0].kind === 1 && profiles[1].kind === 2, 'a Run and a Debug profile');

  // Discovery.
  await api.discoverAll();
  const ids = [];
  controller.items.forEach((i) => ids.push(i.label));
  check(JSON.stringify(ids.sort()) === '["extra.ovr","main.ovr","util.ovr","x.ovr"]', 'one item per file with tests; a file without tests is left out');
  const file = (name) => controller.items.get(Uri.file(path.join(dir, name)).toString());
  const kids = (name) => {
    const out = [];
    file(name).children.forEach((c) => out.push(c));
    return out;
  };
  check(JSON.stringify(kids('util.ovr').map((c) => c.label)) === '["add_more","slow"]', "a file's tests, in source order");
  const slow = kids('util.ovr')[1];
  check(slow.description === 'ignored', 'an ignored test is marked');
  check(kids('util.ovr')[0].range.start.line === 1 && kids('util.ovr')[0].range.start.character === 3, 'the range is the name');
  check(kids('util.ovr')[0].parent === file('util.ovr'), 'a test sits under its file');

  // Deleting a folder (reported as the folder alone) removes the items of its files.
  const deletions = watchers.find((w) => w.glob === '**/*' && w.deleteHandler);
  fs.rmSync(sub, { recursive: true, force: true });
  deletions.deleteHandler(Uri.file(sub));
  check(!controller.items.get(Uri.file(inSub).toString()), 'a deleted folder takes its files out of the tree');
  check(!!file('main.ovr') && !!file('util.ovr'), 'and only them');

  // A refresh keeps the items of the tests that stay.
  const before = kids('util.ovr')[0];
  await api.refresh(Uri.file(util));
  check(kids('util.ovr')[0] === before, 'a refresh keeps the items of unchanged tests');

  // Running the module's file: add_more fails, slow is skipped (not named).
  const pick = (id) => events.filter((e) => e.id === id && e.state !== 'enqueued' && e.state !== 'started');
  events.length = 0;
  await profiles[0].handler({ include: [file('util.ovr')], exclude: [] }, new Token());
  const fail = pick('add_more')[0];
  check(fail && fail.state === 'failed', 'a failing test fails');
  const msg = fail && fail.rest[0];
  check(msg && msg.message.startsWith('nope'), 'with its message');
  check(msg && msg.location && msg.location.uri.fsPath === util && msg.location.range.line === 2, "at the assert's line (util.ovr:3)");
  check(typeof fail.rest[1] === 'number', 'with a duration');
  check(pick('slow')[0] && pick('slow')[0].state === 'skipped', 'an ignored test is skipped when its file runs');
  check(events[events.length - 1].state === 'end', 'the run is ended');

  // Cancelling while a test runs kills its process; it and the tests after it are skipped.
  events.length = 0;
  cmd = process.execPath;
  mode('wait');
  const tok = new Token();
  const watch = setInterval(() => {
    if (events.some((e) => e.state === 'started')) {
      clearInterval(watch);
      setTimeout(() => tok.cancel(), 500);
    }
  }, 20);
  const t0 = Date.now();
  await profiles[0].handler({ include: [kids('main.ovr')[0], kids('util.ovr')[0]], exclude: [] }, tok);
  clearInterval(watch);
  cmd = exe;
  const ms = Date.now() - t0;
  const stopped = pick('add')[0];
  check(stopped && stopped.state === 'skipped', 'cancelling kills the running test, which is skipped, not errored');
  check(ms < 20000, `and the run ends promptly (${ms} ms; the stand-in waits 60 s)`);
  check(pick('add_more')[0] && pick('add_more')[0].state === 'skipped', 'the tests after it are skipped');

  // Running one test by itself: the exact name, and an ignored one runs when named.
  events.length = 0;
  await profiles[0].handler({ include: [kids('main.ovr')[0], slow], exclude: [] }, new Token());
  check(pick('add')[0] && pick('add')[0].state === 'passed', '`add` passes');
  check(!events.some((e) => e.id === 'add_more'), '`add` does not run `add_more`');
  check(pick('slow')[0] && pick('slow')[0].state === 'failed', 'an ignored test asked for by itself runs');

  // A file and one of its own tests: each test once. An excluded file wins over its included test.
  events.length = 0;
  await profiles[0].handler({ include: [file('util.ovr'), slow], exclude: [] }, new Token());
  check(events.filter((e) => e.id === 'add_more' && e.state === 'started').length === 1, 'a test included twice runs once');
  check(pick('slow')[0] && pick('slow')[0].state === 'failed', 'and an ignored one included itself still runs');
  events.length = 0;
  await profiles[0].handler({ include: [slow], exclude: [file('util.ovr')] }, new Token());
  check(!events.some((e) => e.id === 'slow' && e.state !== 'end'), 'an excluded file excludes its included test');

  // A document that cannot be saved: its tests are not run.
  events.length = 0;
  fake.workspace.textDocuments = [{ uri: Uri.file(main), isDirty: true, save: async () => false }];
  await profiles[0].handler({ include: [file('main.ovr')], exclude: [] }, new Token());
  fake.workspace.textDocuments = [];
  check(pick('add')[0] && pick('add')[0].state === 'errored' && /Could not save/.test(pick('add')[0].rest[0].message), 'a test whose file could not be saved is errored');

  // The root is listed again before a run: main.ovr takes extra.ovr in.
  const inExtra = kids('extra.ovr')[0];
  fs.writeFileSync(main, 'mod util;\nmod extra;\n#[test]\nfn add() {\n    assert_eq(1 + 1, 2);\n}\n');
  // The language client tells the server of a change on disk (`synchronize.fileEvents` in extension.js).
  conn.sendNotification('workspace/didChangeWatchedFiles', { changes: [{ uri: Uri.file(main).toString(), type: 2 }] });
  events.length = 0;
  cmd = process.execPath;
  mode('echo');
  await profiles[0].handler({ include: [inExtra], exclude: [] }, new Token());
  const echoed = pick('in_extra')[0];
  check(echoed && /root main\.ovr/.test(echoed.rest[0].message), `a run uses the root as it is now (${echoed && echoed.rest[0].message})`);

  // An overrust without --exact: the run is made again with --filter alone, and noted.
  events.length = 0;
  mode('old');
  await profiles[0].handler({ include: [kids('main.ovr')[0]], exclude: [] }, new Token());
  const old = pick('add')[0];
  check(old && old.state === 'failed' && /ran without --exact/.test(old.rest[0].message), 'an overrust that refuses --exact is run without it');
  check(logged.some((l) => /no `--exact`/.test(l)), 'and the fallback is logged');
  cmd = exe;

  // Everything, excluding the module's file.
  events.length = 0;
  await profiles[0].handler({ include: undefined, exclude: [file('util.ovr')] }, new Token());
  check(JSON.stringify(events.filter((e) => e.state === 'passed').map((e) => e.id)) === '["add","in_extra"]', 'a run of everything honours exclusions');

  // The Debug profile starts the debugger on the test, in its program.
  await profiles[1].handler({ include: [kids('util.ovr')[0]], exclude: [] }, new Token());
  const dbg = fake.debug.started[0];
  check(dbg && dbg.type === 'overrust' && String(dbg.program).toLowerCase() === main.toLowerCase() && dbg.test === 'add_more', 'Debug launches the test with its root file as the program');

  // An edit that removes the tests of a file removes its item.
  fs.writeFileSync(util, 'pub fn helper() {}\n');
  await api.refresh(Uri.file(util));
  check(!file('util.ovr'), 'a file whose tests are gone leaves the tree');

  await conn.sendRequest('shutdown');
  conn.sendNotification('exit');
  child.kill();
  fs.rmSync(dir, { recursive: true, force: true });
  if (failed) {
    console.error(`${failed} check(s) failed`);
    process.exit(1);
  }
  console.log('all checks passed');
  process.exit(0);
})().catch((e) => {
  console.error('FAIL: ' + (e && e.stack ? e.stack : e));
  process.exit(1);
});
