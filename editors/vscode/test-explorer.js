// VS Code's Test Explorer for OverRust: a test controller whose tests come
// from the language server (`overrust/tests`, the same list the "Run test"
// lenses use) and whose runs are `overrust test ROOT --filter NAME --exact
// --message-format json`, one process per test.
'use strict';

const vscode = require('vscode');
const { execFile } = require('child_process');
const path = require('path');
const {
  parseDiscovery,
  testArgs,
  rejectsExact,
  exitProblem,
  collect,
  filesToList,
  parseReport,
  outcome,
} = require('./test-report');

/** Folders a workspace search for `.ovr` files does not enter. */
const EXCLUDE = '**/{node_modules,target,.git}/**';
/** The most `.ovr` files the workspace search returns. */
const MAX_FILES = 1000;
/** Quiet time after a keystroke before a file's tests are listed again. */
const CHANGE_DELAY_MS = 500;
/** A test that runs longer is stopped, as for the lens. */
const TIMEOUT_MS = 120000;

/**
 * Creates the controller and keeps it up to date.
 * @param {vscode.ExtensionContext} context
 * @param {{ client: () => any, command: () => string, log?: (line: string) => void }} deps
 *   the running language client (or undefined), the overrust executable,
 *   and where to note what the user may want to know
 */
function activateTests(context, deps) {
  const ctrl = vscode.tests.createTestController('overrust', 'OverRust');
  /** @type {WeakMap<vscode.TestItem, { root: string, name: string, ignored: boolean }>} */
  const meta = new WeakMap();
  /** Each listed file's root and test names, to tell when they change. */
  const known = new Map();
  const timers = new Map();
  const log = (line) => deps.log && deps.log(line);
  // Cleared when the binary turns out older than `--exact`.
  let exactOk = true;

  const isOvr = (uri) => uri.scheme === 'file' && uri.path.toLowerCase().endsWith('.ovr');

  function forget(id) {
    ctrl.items.delete(id);
    known.delete(id);
  }

  /**
   * Lists the tests of one file again, from the language server. Items of
   * tests that stay keep their identity. Answers whether the file's root
   * or test names changed.
   */
  async function refresh(uri) {
    const client = deps.client();
    if (!client || !isOvr(uri)) return false;
    let found;
    try {
      found = parseDiscovery(await client.sendRequest('overrust/tests', { textDocument: { uri: uri.toString() } }));
    } catch (_) {
      // The server is restarting or the file vanished: the next event lists it again.
      return false;
    }
    const id = uri.toString();
    const sig = found && found.tests.length ? found.root + '\n' + found.tests.map((t) => t.name).join('\n') : '';
    const changed = (known.get(id) || '') !== sig;
    if (!sig) {
      forget(id);
      return changed;
    }
    known.set(id, sig);
    let file = ctrl.items.get(id);
    if (!file) {
      file = ctrl.createTestItem(id, vscode.workspace.asRelativePath(uri, true), uri);
      ctrl.items.add(file);
    }
    const before = new Map();
    file.children.forEach((c) => before.set(c.id, c));
    file.children.replace(
      found.tests.map((t) => {
        const tid = `${id}::${t.name}`;
        const item = before.get(tid) || ctrl.createTestItem(tid, t.name, uri);
        item.range = new vscode.Range(t.range.start.line, t.range.start.character, t.range.end.line, t.range.end.character);
        item.description = t.ignored ? 'ignored' : undefined;
        meta.set(item, { root: found.root, name: t.name, ignored: t.ignored });
        return item;
      })
    );
    return changed;
  }

  /**
   * Lists a file again and, when its root or tests changed (a `mod` line
   * moved files between programs), the other listed files of its folder.
   */
  async function refreshAround(uri) {
    if (!(await refresh(uri))) return;
    const dir = path.dirname(uri.fsPath);
    const others = [];
    ctrl.items.forEach((item) => {
      if (item.uri && item.id !== uri.toString() && path.dirname(item.uri.fsPath) === dir) others.push(item.uri);
    });
    for (const u of others) await refresh(u);
  }

  /** Every `.ovr` file of the workspace, and every open one. */
  async function discoverAll() {
    const found = await vscode.workspace.findFiles('**/*.ovr', EXCLUDE, MAX_FILES);
    const open = vscode.workspace.textDocuments.map((d) => d.uri).filter(isOvr);
    const byId = new Map([...found, ...open].map((u) => [u.toString(), u]));
    const list = filesToList(
      found.map((u) => u.toString()),
      open.map((u) => u.toString()),
      MAX_FILES
    );
    if (list.truncated) {
      log(`OverRust tests: the workspace has more than ${MAX_FILES} .ovr files; tests are listed for the first ${MAX_FILES} and the open ones.`);
    }
    const seen = new Set(list.files);
    ctrl.items.forEach((item) => {
      if (!seen.has(item.id)) forget(item.id);
    });
    for (const id of list.files) await refresh(byId.get(id));
  }

  /** A file or folder is gone: its items, and those of files under it. */
  function removed(uri) {
    const id = uri.toString();
    const ids = [];
    ctrl.items.forEach((item) => {
      if (item.id === id || item.id.startsWith(id + '/')) ids.push(item.id);
    });
    ids.forEach(forget);
  }

  function later(uri) {
    const key = uri.toString();
    clearTimeout(timers.get(key));
    timers.set(
      key,
      setTimeout(() => {
        timers.delete(key);
        refreshAround(uri);
      }, CHANGE_DELAY_MS)
    );
  }

  ctrl.resolveHandler = async (item) => {
    if (!item) await discoverAll();
    else if (item.uri) await refresh(item.uri);
  };
  ctrl.refreshHandler = () => discoverAll();

  const roots = () => {
    const out = [];
    ctrl.items.forEach((i) => out.push(i));
    return out;
  };
  const chosen = (request) => collect(request.include, request.exclude, roots(), (i) => meta.get(i));
  /** Whether an item is still in the tree (a refresh can drop it). */
  const listed = (item) => {
    const file = item.parent;
    return !!file && ctrl.items.get(file.id) === file && file.children.get(item.id) === item;
  };

  /**
   * The CLI reads the files from disk: saves the OverRust ones first.
   * Answers the URIs of those that could not be saved.
   */
  async function saveOvr() {
    const failed = new Set();
    for (const doc of vscode.workspace.textDocuments) {
      if (doc.isDirty && isOvr(doc.uri) && !(await doc.save())) failed.add(doc.uri.toString());
    }
    return failed;
  }

  /** Runs one test in its own process; `token` cancels it by killing it. */
  function runOne(root, name, token, exact) {
    const cwd = path.dirname(root);
    return new Promise((resolve) => {
      if (token.isCancellationRequested) {
        resolve({ stdout: '', stderr: '', cancelled: true, cwd, ms: 0 });
        return;
      }
      const started = Date.now();
      const child = execFile(
        deps.command(),
        testArgs(root, name, exact),
        { cwd, maxBuffer: 64 << 20, timeout: TIMEOUT_MS, killSignal: 'SIGKILL' },
        (err, stdout, stderr) => {
          sub.dispose();
          const cancelled = token.isCancellationRequested;
          const error = cancelled ? undefined : exitProblem(err, deps.command());
          resolve({ stdout, stderr, error, cancelled, cwd, ms: Date.now() - started });
        }
      );
      const sub = token.onCancellationRequested(() => child.kill('SIGKILL'));
    });
  }

  /** Runs one test with `--exact`, or without it for an older overrust. */
  async function runTest(m, token) {
    let r = await runOne(m.root, m.name, token, exactOk);
    if (exactOk && !r.cancelled && rejectsExact(r.stderr) && parseReport(r.stdout).tests.size === 0) {
      exactOk = false;
      log('OverRust tests: this overrust has no `--exact`; tests run with `--filter` alone, which also runs tests whose names contain the name. Update overrust.');
      r = await runOne(m.root, m.name, token, false);
    }
    return r;
  }

  const crlf = (s) => String(s).replace(/\r?\n/g, '\r\n');

  function report(run, item, m, r) {
    if (r.cancelled) {
      run.skipped(item);
      return;
    }
    if (r.stderr) run.appendOutput(crlf(r.stderr), undefined, item);
    const o = outcome(m.name, parseReport(r.stdout), r);
    switch (o.state) {
      case 'passed':
        if (o.gameSeconds !== undefined) run.appendOutput(`${m.name}: ok after ${o.gameSeconds} game seconds\r\n`, undefined, item);
        run.passed(item, r.ms);
        break;
      case 'skipped':
        run.skipped(item);
        break;
      case 'failed': {
        const msg = new vscode.TestMessage(o.message);
        if (o.file !== undefined) msg.location = new vscode.Location(vscode.Uri.file(o.file), new vscode.Position(o.line, 0));
        run.appendOutput(crlf(`${m.name}: FAILED\n${o.message}\n`), msg.location, item);
        run.failed(item, msg, r.ms);
        break;
      }
      default:
        run.errored(item, new vscode.TestMessage(o.message), r.ms);
    }
  }

  /**
   * The chosen tests after their files are listed again, so a root that
   * another file's `mod` line changed is the one the run uses.
   */
  async function chosenFresh(request) {
    const files = new Map();
    for (const { item } of chosen(request)) if (item.uri) files.set(item.uri.toString(), item.uri);
    for (const uri of files.values()) await refresh(uri);
    return chosen(request);
  }

  async function runHandler(request, token) {
    const run = ctrl.createTestRun(request);
    try {
      const unsaved = await saveOvr();
      const todo = await chosenFresh(request);
      for (const t of todo) run.enqueued(t.item);
      for (const { item, m, named } of todo) {
        // Cancelled, or gone from its file since the run was asked for.
        if (token.isCancellationRequested || !listed(item)) {
          run.skipped(item);
          continue;
        }
        if (item.uri && unsaved.has(item.uri.toString())) {
          run.errored(item, new vscode.TestMessage(`Could not save ${path.basename(item.uri.fsPath)}: the test was not run.`));
          continue;
        }
        // An `#[ignore]` test runs when it is asked for itself, as on the
        // command line; with its file or the whole workspace it is skipped.
        if (m.ignored && !named) {
          run.skipped(item);
          continue;
        }
        run.started(item);
        report(run, item, m, await runTest(m, token));
      }
    } finally {
      run.end();
    }
  }

  async function debugHandler(request, token) {
    const todo = chosen(request).filter((t) => t.named || !t.m.ignored);
    const run = ctrl.createTestRun(request);
    try {
      await saveOvr();
      // The debugger runs one test at a time: the first chosen one.
      const first = todo[0];
      if (!first) return;
      if (todo.length > 1) {
        vscode.window.showInformationMessage(`OverRust: debugging ${first.m.name}; the debugger runs one test at a time.`);
      }
      const folder = first.item.uri && vscode.workspace.getWorkspaceFolder(first.item.uri);
      const ok = await vscode.debug.startDebugging(folder, {
        type: 'overrust',
        request: 'launch',
        name: `Debug test ${first.m.name}`,
        program: first.m.root,
        test: first.m.name,
      });
      if (!ok) run.errored(first.item, new vscode.TestMessage('The debugger did not start.'));
      // The verdict is shown by the debug session, not mapped back here.
    } finally {
      run.end();
    }
    void token;
  }

  ctrl.createRunProfile('Run', vscode.TestRunProfileKind.Run, runHandler, true);
  ctrl.createRunProfile('Debug', vscode.TestRunProfileKind.Debug, debugHandler, true);

  const watcher = vscode.workspace.createFileSystemWatcher('**/*.ovr');
  // A folder deleted or renamed outside VS Code is reported as the folder
  // alone: this watcher sees every deletion.
  const deletions = vscode.workspace.createFileSystemWatcher('**/*', true, true, false);
  context.subscriptions.push(
    ctrl,
    watcher,
    deletions,
    watcher.onDidCreate((u) => refreshAround(u)),
    watcher.onDidChange((u) => later(u)),
    deletions.onDidDelete((u) => removed(u)),
    // A folder renamed inside VS Code: its files have new URIs.
    vscode.workspace.onDidRenameFiles(() => discoverAll()),
    vscode.workspace.onDidOpenTextDocument((d) => refresh(d.uri)),
    vscode.workspace.onDidCloseTextDocument((d) => refresh(d.uri)),
    vscode.workspace.onDidChangeTextDocument((e) => {
      if (e.contentChanges.length) later(e.document.uri);
    }),
    vscode.workspace.onDidSaveTextDocument((d) => refreshAround(d.uri)),
    { dispose: () => timers.forEach((t) => clearTimeout(t)) }
  );
  return { ctrl, discoverAll, refresh, removed, runHandler };
}

module.exports = { activateTests };
