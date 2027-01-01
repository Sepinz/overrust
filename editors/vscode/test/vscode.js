// Runs test/integration/index.js inside a real VS Code extension host: the
// installed VS Code (nothing is downloaded), with a throwaway profile
// (user data and extensions in a temporary folder, never the user's), the
// extension loaded from this folder, and a temporary workspace of demo
// .ovr files whose settings point overrust.path at the release binary.
// With --packages it runs test/integration/packages.js instead, on a mode and
// a package it uses.
// Usage: node test/vscode.js [--packages] [path/to/Code.exe] [path/to/overrust]
// (or set OVERRUST_VSCODE / OVERRUST_EXE). Exits with VS Code's status.
'use strict';

const cp = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const packages = process.argv.includes('--packages');
const given = process.argv.slice(2).filter((a) => a !== '--packages');
const code =
  given[0] ||
  process.env.OVERRUST_VSCODE ||
  (process.platform === 'win32'
    ? path.join(process.env.LOCALAPPDATA || '', 'Programs', 'Microsoft VS Code', 'Code.exe')
    : 'code');
const exe = path.resolve(
  given[1] ||
    process.env.OVERRUST_EXE ||
    path.join(__dirname, '../../../target/release/overrust' + (process.platform === 'win32' ? '.exe' : ''))
);
if (process.platform === 'win32' && !fs.existsSync(code)) {
  console.error('FAIL: no VS Code at ' + code + ' (pass its path or set OVERRUST_VSCODE)');
  process.exit(1);
}
// A background update that waits for the running VS Code to close holds a
// lock that stops every other VS Code from starting, this one included.
if (fs.existsSync(path.join(path.dirname(code), 'updating_version'))) {
  console.warn('warning: VS Code is installing an update; it refuses to start until the update is done (close VS Code to let it finish).');
}
if (!fs.existsSync(exe)) {
  console.error('FAIL: no overrust binary at ' + exe + ' (build it, or pass its path)');
  process.exit(1);
}

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'overrust-vscode-'));
const profile = path.join(tmp, 'profile');
const extensions = path.join(tmp, 'ext');
const ws = path.join(tmp, 'workspace');
fs.mkdirSync(path.join(ws, '.vscode'), { recursive: true });
fs.mkdirSync(extensions);
// The installed VS Code must not update itself because a test started it.
fs.mkdirSync(path.join(profile, 'User'), { recursive: true });
fs.writeFileSync(path.join(profile, 'User', 'settings.json'), JSON.stringify({ 'update.mode': 'none' }));
fs.writeFileSync(path.join(ws, '.vscode', 'settings.json'), JSON.stringify({ 'overrust.path': exe }, null, 2));
/**
 * A program with a passing test, and a module with a failing, an ignored
 * and a long one (about a minute in the simulator, for cancelling); a file
 * with no tests.
 */
function writeTests() {
  fs.writeFileSync(path.join(ws, 'main.ovr'), 'mod util;\n#[test]\nfn adds() {\n    assert_eq(1 + 1, 2);\n}\n');
  fs.writeFileSync(
    path.join(ws, 'util.ovr'),
    [
      'global n: Number = 0;',
      'rule "spin" on each_player {',
      '    while true {',
      '        n += 1;',
      '        wait(0.016);',
      '    }',
      '}',
      '#[test]',
      'fn adds_wrongly() {',
      '    assert(1 + 1 == 3, "arithmetic");',
      '}',
      '#[test]',
      '#[ignore]',
      'fn slow() {}',
      '#[test(players: 24, events: 1, seconds: 200000)]',
      'fn long_wait() {',
      '    while true {',
      '        wait(0.016);',
      '    }',
      '}',
      '',
    ].join('\n')
  );
  fs.writeFileSync(path.join(ws, 'lone.ovr'), 'rule "R" { wait(1); }\n');
}
if (packages) require('./integration/package-files').write(ws);
else writeTests();

const args = [
  `--user-data-dir=${profile}`,
  `--extensions-dir=${extensions}`,
  '--disable-workspace-trust',
  '--disable-extensions',
  '--skip-welcome',
  '--skip-release-notes',
  '--new-window',
  `--extensionDevelopmentPath=${path.resolve(__dirname, '..')}`,
  `--extensionTestsPath=${path.resolve(__dirname, 'integration', packages ? 'packages.js' : 'index.js')}`,
  ws,
];
console.log(`${code}\n  ${args.join('\n  ')}`);
const env = { ...process.env, OVERRUST_TEST_WORKSPACE: ws };
// Inherited, this would make Code.exe run as plain node.
delete env.ELECTRON_RUN_AS_NODE;
const r = cp.spawnSync(code, args, { stdio: 'inherit', env, timeout: 600000 });
// The suite's own record, in case the host's console did not reach us.
const logFile = path.join(tmp, 'integration.log');
console.log('--- integration.log ---');
console.log(fs.existsSync(logFile) ? fs.readFileSync(logFile, 'utf8') : '(none: the suite did not run)');
try {
  fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
} catch (e) {
  // A process of VS Code may hold a file a little longer.
  console.warn(`warning: could not delete ${tmp}: ${e.message}`);
}
if (r.error) {
  console.error('FAIL: ' + r.error.message);
  process.exit(1);
}
console.log(`VS Code exited with status ${r.status}`);
process.exit(r.status === 0 ? 0 : 1);
