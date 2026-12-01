// Drives `overrust lsp` with Microsoft's JSON-RPC implementation (the one
// VS Code uses), so framing and encoding are checked by a client that
// shares no code with the server.
// Usage: node test/server.js [path/to/overrust]
'use strict';

const cp = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const rpc = require('vscode-jsonrpc/node');

const exe = process.argv[2] || path.join(__dirname, '../../../target/release/overrust' + (process.platform === 'win32' ? '.exe' : ''));
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'overrust-client-'));
const file = path.join(dir, 'main.ovr');
// A non-ASCII string before the names checks UTF-16 columns.
const text = 'global score: Number = 0;\nrule "😀 R" { scor = 1; score += 1; }\n';
fs.writeFileSync(file, text);
const uri = 'file://' + (process.platform === 'win32' ? '/' : '') + file.replace(/\\/g, '/');

function check(cond, what) {
  if (!cond) {
    console.error('FAIL: ' + what);
    process.exit(1);
  }
  console.log('ok: ' + what);
}

(async () => {
  const child = cp.spawn(exe, ['lsp']);
  const conn = rpc.createMessageConnection(
    new rpc.StreamMessageReader(child.stdout),
    new rpc.StreamMessageWriter(child.stdin)
  );
  const diags = new Promise((resolve) =>
    conn.onNotification('textDocument/publishDiagnostics', (p) => {
      if (p.uri.toLowerCase() === uri.toLowerCase()) resolve(p.diagnostics);
    })
  );
  conn.listen();
  const init = await conn.sendRequest('initialize', { processId: process.pid, rootUri: null, capabilities: {} });
  check(init.capabilities.positionEncoding === 'utf-16', 'defaults to UTF-16 positions');
  conn.sendNotification('initialized', {});
  conn.sendNotification('textDocument/didOpen', {
    textDocument: { uri, languageId: 'overrust', version: 1, text },
  });
  const d = await diags;
  check(d.length === 1 && d[0].code === 'E0410', 'reports the misspelt name');
  // `scor` sits after the emoji (two UTF-16 units) on line 1.
  const col = text.split('\n')[1].indexOf('scor = 1');
  check(d[0].range.start.line === 1 && d[0].range.start.character === col, `column counts UTF-16 units (got ${d[0].range.start.character}, want ${col})`);
  const hover = await conn.sendRequest('textDocument/hover', {
    textDocument: { uri },
    position: { line: 1, character: col + 12 },
  });
  check(hover && hover.contents.value.includes('global score: Number'), 'hover shows the declaration');
  const fixes = await conn.sendRequest('textDocument/codeAction', {
    textDocument: { uri },
    range: d[0].range,
    context: { diagnostics: d },
  });
  check(fixes.length === 1 && fixes[0].title === 'Change to `score`', 'offers the suggested fix');
  // With the fix applied, each line shows its elements at its end.
  const fixed = text.replace('scor = 1', 'score = 1');
  conn.sendNotification('textDocument/didChange', {
    textDocument: { uri, version: 2 },
    contentChanges: [{ text: fixed }],
  });
  const hints = await conn.sendRequest('textDocument/inlayHint', {
    textDocument: { uri },
    range: { start: { line: 0, character: 0 }, end: { line: 2, character: 0 } },
  });
  const line1 = fixed.split('\n')[1];
  check(
    hints.length === 1 && hints[0].position.line === 1 && hints[0].position.character === line1.length &&
      /^\d+ elements/.test(hints[0].label),
    `shows the rule line's elements at its end (got ${JSON.stringify(hints)})`
  );
  await conn.sendRequest('shutdown');
  const code = new Promise((resolve) => child.on('exit', resolve));
  conn.sendNotification('exit');
  check((await code) === 0, 'exits cleanly after shutdown');
  fs.rmSync(dir, { recursive: true, force: true });
  process.exit(0);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
