// Checks which build a debug session gets (resolveDebugConfiguration in
// extension.js), with a small stand-in for the `vscode` module: a program
// is debugged in the build `overrust.goal` names, a test in the build
// tests run in, and a launch configuration's own `goal` wins.
// Usage: node test/launch.js
'use strict';

const assert = require('assert');
const Module = require('module');

let active;
let shown = [];
const settings = { goal: 'size' };
const vscode = {
  window: {
    get activeTextEditor() {
      return active;
    },
    showErrorMessage: (m) => shown.push(m),
  },
  workspace: { getConfiguration: () => ({ get: (key) => settings[key] }) },
};
const load = Module._load;
Module._load = (name, ...rest) => {
  if (name === 'vscode') return vscode;
  if (name === 'vscode-languageclient/node') return { LanguageClient: class {} };
  return load(name, ...rest);
};
const { resolveDebugConfiguration } = require('../extension.js');
Module._load = load;

const resolve = (launch) => resolveDebugConfiguration(undefined, launch);
const base = { type: 'overrust', request: 'launch', name: 'x', program: 'a.ovr' };
const editor = { document: { languageId: 'overrust', uri: { fsPath: 'open.ovr' } } };

function check(what, got, want) {
  assert.deepStrictEqual(got, want, what);
  console.log('ok: ' + what);
}

check('a program takes the overrust.goal setting', resolve(base), { ...base, goal: 'size' });
check('the launch given is not changed', 'goal' in base, false);
check("a launch's own goal wins", resolve({ ...base, goal: 0.5 }).goal, 0.5);
check('a goal of 0 is one', resolve({ ...base, goal: 0 }).goal, 0);
check('a test keeps the build tests run in', 'goal' in resolve({ ...base, test: 'sums' }), false);
check("a test's own goal is kept", resolve({ ...base, test: 'sums', goal: 'speed' }).goal, 'speed');

check('nothing to debug without an open file', resolve({}), undefined);
const { program, ...noProgram } = base;
check('a missing program needs an open file', resolve(noProgram), undefined);
check('and says so', shown.length, 1);
active = editor;
check('F5 debugs the open file, at the goal', resolve({}), {
  type: 'overrust',
  request: 'launch',
  name: 'Debug the current file',
  program: 'open.ovr',
  goal: 'size',
});
