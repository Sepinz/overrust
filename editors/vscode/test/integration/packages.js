// A program and a package it uses inside a real VS Code extension host
// (launched by `node test/vscode.js --packages`): `overrust fetch` in the
// integrated terminal clears E0519, and edits of the package's file reach
// the open program, with no key pressed in the program.
'use strict';

const vscode = require('vscode');
const fs = require('fs');
const path = require('path');

const { LIB, PRIVATE } = require('./package-files');

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function steps(ws, check, log) {
  const at = (name) => vscode.Uri.file(path.join(ws, name));
  const main = await vscode.workspace.openTextDocument(at('m/main.ovr'));
  await vscode.window.showTextDocument(main);
  const version = main.version;
  const codes = () =>
    vscode.languages.getDiagnostics(main.uri).map((d) => String(d.code && d.code.value ? d.code.value : d.code));
  /** Waits until the program's codes pass `test`, and stay so for a second. */
  const settles = async (what, test) => {
    const t0 = Date.now();
    let since = 0;
    while (Date.now() - t0 < 30000) {
      since = test(codes()) ? since || Date.now() : 0;
      if (since && Date.now() - since >= 1000) break;
      await sleep(50);
    }
    check(since && test(codes()), `${what} (${since ? since - t0 : '> 30000'} ms; now ${JSON.stringify(codes())})`);
  };
  const clean = (c) => c.length === 0;
  const hidden = (c) => c.includes('E0512');

  await settles('no lockfile: the open program shows E0519', (c) => c.includes('E0519'));
  check(!fs.existsSync(at('m/overrust.lock').fsPath), 'the editor wrote no lockfile');

  const exe = vscode.workspace.getConfiguration('overrust').get('path');
  const win = process.platform === 'win32';
  const terminal = vscode.window.createTerminal({
    name: 'fetch',
    cwd: at('m'),
    shellPath: win ? 'cmd.exe' : '/bin/sh',
  });
  terminal.show(true);
  terminal.sendText(`"${exe}" fetch`);
  await settles('`overrust fetch` in the terminal clears it', clean);
  check(fs.existsSync(at('m/overrust.lock').fsPath), 'the lockfile is there');
  terminal.dispose();

  fs.writeFileSync(at('a/lib.ovr').fsPath, PRIVATE);
  await settles('the package changed on disk: the program shows E0512', hidden);
  fs.writeFileSync(at('a/lib.ovr').fsPath, LIB);
  await settles('changed back on disk: it is gone', clean);

  const lib = await vscode.workspace.openTextDocument(at('a/lib.ovr'));
  await vscode.window.showTextDocument(lib, vscode.ViewColumn.Beside);
  const set = async (text) => {
    const edit = new vscode.WorkspaceEdit();
    edit.replace(lib.uri, new vscode.Range(0, 0, lib.lineCount, 0), text);
    await vscode.workspace.applyEdit(edit);
  };
  await set(PRIVATE);
  check(lib.isDirty, 'the package is edited in the editor and not saved');
  await settles('the program shows E0512', hidden);
  await set(LIB);
  await settles('edited back: it is gone', clean);
  await lib.save();
  await settles('and saved: still gone', clean);
  check(main.version === version && !main.isDirty, 'nothing was typed in the program');
  log(`${vscode.window.terminals.length} terminals left`);
}

async function run() {
  const ws = process.env.OVERRUST_TEST_WORKSPACE;
  const lines = [];
  let failed = 0;
  const log = (s) => {
    lines.push(s);
    console.log(s);
  };
  const check = (cond, what) => {
    log((cond ? 'ok: ' : 'FAIL: ') + what);
    if (!cond) failed++;
  };
  try {
    log(`VS Code ${vscode.version}, workspace ${ws}`);
    await steps(ws, check, log);
  } catch (e) {
    check(false, 'no exception: ' + (e && e.stack ? e.stack : e));
  }
  log(failed ? `${failed} check(s) failed` : 'all checks passed');
  fs.writeFileSync(path.join(ws, '..', 'integration.log'), lines.join('\n') + '\n');
  if (failed) throw new Error(`${failed} check(s) failed`);
}

module.exports = { run };
