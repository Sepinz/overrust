// VS Code's Test Explorer for OverRust: a test controller whose tests come
// from the language server (`overrust/tests`, the same list the "Run test"
// lenses use) and whose runs are `overrust test ROOT --filter NAME --exact
// --message-format json`, one process per test.
'use strict';

const vscode = require('vscode');
const { execFile } = require('child_process');
const path = require('path');
const { parseDiscovery, testArgs, parseReport, outcome } = require('./test-report');

/** Folders a workspace search for `.ovr` files does not enter. */
const EXCLUDE = '**/{node_modules,target,.git}/**';
/** The most `.ovr` files discovery looks at. */
const MAX_FILES = 1000;
/** Quiet time after a keystroke before a file's tests are listed again. */
const CHANGE_DELAY_MS = 500;
/** A test that runs longer is stopped, as for the lens. */
const TIMEOUT_MS = 120000;

/**
 * Creates the controller and keeps it up to date.
 * @param {vscode.ExtensionContext} context
 * @param {{ client: () => any, command: () => string }} deps the running
 *   language client (or undefined), and the overrust executable
 */
function activateTests(context, deps) {
  const ctrl = vscode.tests.createTestController('overrust', 'OverRust');
  /** @type {WeakMap<vscode.TestItem, { root: string, name: string, ignored: boolean }>} */
  const meta = new WeakMap();
  const timers = new Map();

  const isOvr = (uri) => uri.scheme === 'file' && uri.path.toLowerCase().endsWith('.ovr');

  /** Lists the tests of one file again, from the language server. */
  async function refresh(uri) {
    const client = deps.client();
    if (!client || !isOvr(uri)) return;
    let found;
    try {
      found = parseDiscovery(await client.sendRequest('overrust/tests', { textDocument: { uri: uri.toString() } }));
    } catch (_) {
      // The server is restarting or the file vanished: the next event lists it again.
      return;
    }
    const id = uri.toString();
    if (!found || found.tests.length === 0) {
      ctrl.items.delete(id);
      return;
    }
    let file = ctrl.items.get(id);
    if (!file) {
      file = ctrl.createTestItem(id, vscode.workspace.asRelativePath(uri, true), uri);
      ctrl.items.add(file);
    }
    file.children.replace(
      found.tests.map((t) => {
        const item = ctrl.createTestItem(`${id}::${t.name}`, t.name, uri);
        item.range = new vscode.Range(t.range.start.line, t.range.start.character, t.range.end.line, t.range.end.character);
        if (t.ignored) item.description = 'ignored';
        meta.set(item, { root: found.root, name: t.name, ignored: t.ignored });
        return item;
      })
    );
  }

  /** Every `.ovr` file of the workspace. */
  async function discoverAll() {
    const files = await vscode.workspace.findFiles('**/*.ovr', EXCLUDE, MAX_FILES);
    const seen = new Set(files.map((u) => u.toString()));
    ctrl.items.forEach((item) => {
      if (!seen.has(item.id)) ctrl.items.delete(item.id);
    });
    for (const uri of files) await refresh(uri);
  }

  function later(uri) {
    const key = uri.toString();
    clearTimeout(timers.get(key));
    timers.set(
      key,
      setTimeout(() => {
        timers.delete(key);
        refresh(uri);
      }, CHANGE_DELAY_MS)
    );
  }

  ctrl.resolveHandler = async (item) => {
    if (!item) await discoverAll();
    else if (item.uri) await refresh(item.uri);
  };
  ctrl.refreshHandler = () => discoverAll();

  /** The tests a request asks for, each with whether it was named itself. */
  function chosen(request) {
    const out = [];
    const excluded = new Set(request.exclude || []);
    const add = (item, named) => {
      if (excluded.has(item)) return;
      const m = meta.get(item);
      if (m) out.push({ item, m, named });
      else item.children.forEach((c) => add(c, false));
    };
    if (request.include) request.include.forEach((i) => add(i, true));
    else ctrl.items.forEach((i) => add(i, false));
    return out;
  }

  /** The CLI reads the files from disk: save the OverRust ones first. */
  async function saveOvr() {
    for (const doc of vscode.workspace.textDocuments) {
      if (doc.isDirty && isOvr(doc.uri)) await doc.save();
    }
  }

  /** Runs one test in its own process; `token` cancels it by killing it. */
  function runOne(root, name, token) {
    const cwd = path.dirname(root);
    return new Promise((resolve) => {
      if (token.isCancellationRequested) {
        resolve({ stdout: '', stderr: '', error: 'The run was cancelled.', cwd, ms: 0 });
        return;
      }
      const started = Date.now();
      const child = execFile(
        deps.command(),
        testArgs(root, name),
        { cwd, maxBuffer: 64 << 20, timeout: TIMEOUT_MS, killSignal: 'SIGKILL' },
        (err, stdout, stderr) => {
          sub.dispose();
          let error;
          if (token.isCancellationRequested) error = 'The run was cancelled.';
          else if (err && err.killed) error = 'overrust did not finish within two minutes and was stopped.';
          else if (err && err.code === 'ENOENT') error = `Could not run ${deps.command()}: install overrust or set "overrust.path".`;
          resolve({ stdout, stderr, error, cwd, ms: Date.now() - started });
        }
      );
      const sub = token.onCancellationRequested(() => child.kill('SIGKILL'));
    });
  }

  const crlf = (s) => String(s).replace(/\r?\n/g, '\r\n');

  async function runHandler(request, token) {
    const run = ctrl.createTestRun(request);
    const todo = chosen(request);
    try {
      await saveOvr();
      for (const t of todo) run.enqueued(t.item);
      for (const { item, m, named } of todo) {
        if (token.isCancellationRequested) {
          run.skipped(item);
          continue;
        }
        // An `#[ignore]` test runs when it is asked for itself, as on the
        // command line; with its file or the whole workspace it is skipped.
        if (m.ignored && !named) {
          run.skipped(item);
          continue;
        }
        run.started(item);
        const r = await runOne(m.root, m.name, token);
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
  context.subscriptions.push(
    ctrl,
    watcher,
    watcher.onDidCreate((u) => refresh(u)),
    watcher.onDidChange((u) => later(u)),
    watcher.onDidDelete((u) => ctrl.items.delete(u.toString())),
    vscode.workspace.onDidOpenTextDocument((d) => refresh(d.uri)),
    vscode.workspace.onDidChangeTextDocument((e) => {
      if (e.contentChanges.length) later(e.document.uri);
    }),
    vscode.workspace.onDidSaveTextDocument((d) => refresh(d.uri)),
    { dispose: () => timers.forEach((t) => clearTimeout(t)) }
  );
  return { ctrl, discoverAll, refresh, runHandler };
}

module.exports = { activateTests };
