// The OverRust extension: starts `overrust lsp` and adds commands that run
// the compiler on the current file.
'use strict';

const vscode = require('vscode');
const { execFile } = require('child_process');
const fs = require('fs');
const path = require('path');
const { LanguageClient } = require('vscode-languageclient/node');
const { activateTests } = require('./test-explorer');
const { rejectsExact, exitProblem } = require('./test-report');

let client;
let output;
let extensionPath;
let tests;

function config() {
  return vscode.workspace.getConfiguration('overrust');
}

/**
 * The overrust executable: `overrust.path` when the user set it, else the
 * binary bundled in the extension (`bin/`), else `overrust` on PATH.
 * @returns {string}
 */
function command() {
  const set = config().get('path');
  if (set && set !== 'overrust') return set;
  const exe = process.platform === 'win32' ? 'overrust.exe' : 'overrust';
  const bundled = extensionPath && path.join(extensionPath, 'bin', exe);
  if (!bundled || !fs.existsSync(bundled)) return 'overrust';
  ensureExecutable(bundled);
  return bundled;
}

/**
 * The bundled binary is packed executable, but an unpacker that drops file
 * modes would leave it unrunnable on Linux and macOS: restore the bit.
 * @param {string} file
 */
function ensureExecutable(file) {
  if (process.platform === 'win32') return;
  try {
    const mode = fs.statSync(file).mode;
    if ((mode & 0o111) === 0) fs.chmodSync(file, mode | 0o755);
  } catch (_) {
    // Starting the server reports the real problem if this did not help.
  }
}

function startClient(context) {
  const exe = command();
  const server = { command: exe, args: ['lsp'] };
  client = new LanguageClient(
    'overrust',
    'OverRust',
    { run: server, debug: server },
    {
      documentSelector: [
        { language: 'overrust' },
        ...(config().get('overpy') ? [{ language: 'overpy' }] : []),
      ],
      outputChannel: output,
      // .ovr files changed on disk (another tool, a branch switch): the
      // server forgets which program each file belongs to, so a `mod` line
      // added or removed outside the editor is seen. The manifest and the
      // lockfile: the packages of an open program may be ready now.
      synchronize: {
        fileEvents: vscode.workspace.createFileSystemWatcher(
          '**/{*.ovr,overrust.toml,overrust.lock}'
        ),
      },
      middleware: {
        // Element costs at the end of each line, unless turned off. They
        // are the hints with no kind; the type and parameter-name hints
        // (kinds 1 and 2) follow VS Code's own `editor.inlayHints` setting.
        provideInlayHints: async (document, range, token, next) => {
          const hints = (await next(document, range, token)) || [];
          return config().get('elementHints') ? hints : hints.filter((h) => h.kind !== undefined);
        },
      },
    }
  );
  return client.start().catch((e) => {
    vscode.window.showErrorMessage(
      `Could not start the OverRust language server (${exe} lsp): ${e.message}. ` +
        'Install overrust or set "overrust.path".'
    );
  });
}

/** Runs `overrust <args...> <file>` on the active document after saving it. */
async function runOnActive(args) {
  const editor = vscode.window.activeTextEditor;
  if (!editor || !['overrust', 'overpy'].includes(editor.document.languageId)) {
    vscode.window.showWarningMessage('Open an OverRust (.ovr) or OverPy (.opy) file first.');
    return null;
  }
  await editor.document.save();
  const file = editor.document.uri.fsPath;
  return new Promise((resolve) => {
    execFile(
      command(),
      [...args, file],
      // A hung or runaway run is stopped after two minutes.
      { cwd: path.dirname(file), maxBuffer: 64 << 20, timeout: 120000, killSignal: 'SIGKILL' },
      (err, stdout, stderr) => {
        if (err && err.killed) stderr = `overrust did not finish within two minutes and was stopped.
${stderr}`;
        resolve({ err, stdout, stderr, file });
      }
    );
  });
}

async function copyWorkshop() {
  const r = await runOnActive(['compile', '--color', 'never', '--goal', config().get('goal')]);
  if (!r) return;
  if (r.err) {
    output.appendLine(r.stderr || String(r.err));
    output.show(true);
    vscode.window.showErrorMessage('OverRust: the program has errors; see the Problems panel.');
    return;
  }
  await vscode.env.clipboard.writeText(r.stdout);
  vscode.window.showInformationMessage(
    `OverRust: Workshop code for ${path.basename(r.file)} copied. In the game, open Workshop and use "Paste Rule Set".`
  );
}

/**
 * Runs a report command on the active file and shows its output.
 * @param {string} cmd
 * @param {string | null} setting the setting that gives `--seconds`, if the
 *   command takes it; an empty setting leaves it to the command's default
 */
async function report(cmd, setting = null) {
  const s = setting ? config().get(setting) : null;
  const seconds = typeof s === 'number' && s > 0 ? ['--seconds', String(s)] : [];
  const r = await runOnActive([cmd, '--color', 'never', ...seconds]);
  if (!r) return;
  output.clear();
  output.append(r.stdout);
  if (r.stderr) output.append(r.stderr);
  output.show(true);
}

/**
 * The "Run test" lens above a `#[test]` function: runs `overrust test` for
 * that test and shows the report in the OverRust output channel.
 * @param {string} root the program's root file
 * @param {string} name the test's name
 */
async function runTest(root, name) {
  const editor = vscode.window.activeTextEditor;
  if (editor) await editor.document.save();
  output.clear();
  output.show(true);
  const run = (exact) =>
    new Promise((resolve) => {
      const args = ['test', root, '--color', 'never', '--filter', name, ...(exact ? ['--exact'] : [])];
      execFile(
        command(),
        args,
        { cwd: path.dirname(root), maxBuffer: 64 << 20, timeout: 120000, killSignal: 'SIGKILL' },
        (err, stdout, stderr) => resolve({ err, stdout, stderr })
      );
    });
  let exact = true;
  let r = await run(exact);
  // An overrust older than `--exact` refuses it: run with `--filter` alone.
  if (rejectsExact(r.stderr)) {
    exact = false;
    r = await run(exact);
  }
  output.appendLine(`overrust test ${path.basename(root)} --filter ${name}${exact ? ' --exact' : ''}`);
  output.append(r.stdout);
  if (r.stderr) output.append(r.stderr);
  const problem = exitProblem(r.err, command());
  if (problem) output.appendLine(problem);
}

async function activate(context) {
  extensionPath = context.extensionPath;
  output = vscode.window.createOutputChannel('OverRust');
  context.subscriptions.push(
    output,
    vscode.commands.registerCommand('overrust.copyWorkshop', copyWorkshop),
    vscode.commands.registerCommand('overrust.cost', () => report('cost', 'costSeconds')),
    vscode.commands.registerCommand('overrust.simulate', () => report('simulate', 'simulateSeconds')),
    vscode.commands.registerCommand('overrust.test', () => report('test')),
    vscode.commands.registerCommand('overrust.explain', () => report('explain')),
    vscode.commands.registerCommand('overrust.analyze', async () => {
      // Every finding, simulated games included: the language server
      // already shows the static ones as they are typed.
      const r = await runOnActive(['analyze', '--color', 'never', '--all', '--simulate']);
      if (!r) return;
      output.clear();
      if (r.stderr) output.append(r.stderr);
      output.append(r.stdout);
      output.show(true);
    }),
    vscode.commands.registerCommand('overrust.debugTest', debugTest),
    vscode.commands.registerCommand('overrust.runTest', runTest),
    vscode.debug.registerDebugAdapterDescriptorFactory('overrust', {
      createDebugAdapterDescriptor: () => new vscode.DebugAdapterExecutable(command(), ['dap']),
    }),
    vscode.debug.registerDebugConfigurationProvider('overrust', { resolveDebugConfiguration }),
    vscode.commands.registerCommand('overrust.restart', async () => {
      if (client) await client.stop();
      await startAndDiscover(context);
    }),
    vscode.workspace.onDidChangeConfiguration(async (e) => {
      if (e.affectsConfiguration('overrust.path')) {
        if (client) await client.stop();
        await startAndDiscover(context);
      }
    })
  );
  // The Test Explorer: tests listed by the language server, run by `overrust test`.
  tests = activateTests(context, {
    client: () => (client && client.isRunning() ? client : undefined),
    command,
    log: (line) => output.appendLine(line),
  });
  await startAndDiscover(context);
  // For the integration test (test/integration): the Test Explorer's handles.
  return { tests };
}

/**
 * Starts the language server, then lists the workspace's tests with it in
 * the background (activation does not wait for the list).
 */
async function startAndDiscover(context) {
  await startClient(context);
  if (tests) tests.discoverAll().catch(() => undefined);
}

/**
 * F5 with no launch.json, or a configuration missing its program: debug
 * the active OverRust file.
 */
function resolveDebugConfiguration(_folder, launch) {
  const editor = vscode.window.activeTextEditor;
  const active = editor && editor.document.languageId === 'overrust' ? editor.document : undefined;
  if (!launch.type && !launch.request && !launch.name) {
    if (!active) return undefined;
    launch = { type: 'overrust', request: 'launch', name: 'Debug the current file' };
  }
  if (!launch.program) {
    if (!active) {
      vscode.window.showErrorMessage('OverRust: open a .ovr file to debug, or set "program".');
      return undefined;
    }
    launch.program = active.uri.fsPath;
  }
  // The build that is pasted. A test keeps the build tests run in.
  if (launch.goal === undefined && !launch.test) launch = { ...launch, goal: config().get('goal') };
  return launch;
}

/** Asks which #[test] of the active file to debug, then starts it. */
async function debugTest() {
  const editor = vscode.window.activeTextEditor;
  if (!editor || editor.document.languageId !== 'overrust') {
    vscode.window.showErrorMessage('OverRust: open a .ovr file with #[test] functions.');
    return;
  }
  await editor.document.save();
  const names = [];
  const re = /#\[test\][\s\S]*?\bfn\s+([A-Za-z_][A-Za-z0-9_]*)/g;
  for (let m; (m = re.exec(editor.document.getText())); ) names.push(m[1]);
  if (names.length === 0) {
    vscode.window.showInformationMessage('OverRust: this file has no #[test] functions.');
    return;
  }
  const test = names.length === 1 ? names[0] : await vscode.window.showQuickPick(names, { placeHolder: 'Test to debug' });
  if (!test) return;
  const folder = vscode.workspace.getWorkspaceFolder(editor.document.uri);
  await vscode.debug.startDebugging(folder, {
    type: 'overrust',
    request: 'launch',
    name: `Debug test ${test}`,
    program: editor.document.uri.fsPath,
    test,
  });
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate, resolveDebugConfiguration };
