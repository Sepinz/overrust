// Drives `overrust dap` as VS Code's debugger drives it, with framing
// written here (it shares no code with the adapter), and checks that the
// launch attributes package.json offers are the ones the adapter reads.
// Usage: node test/debug.js [path/to/overrust]
'use strict';

const cp = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const exe = process.argv[2] || path.join(__dirname, '../../../target/release/overrust' + (process.platform === 'win32' ? '.exe' : ''));
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'overrust-dap-'));
const file = path.join(dir, 'sums.ovr');
fs.writeFileSync(
  file,
  [
    'global total: Number = 0;',
    '',
    'fn add(n: Number) {',
    '    total += n;',
    '}',
    '',
    '#[test]',
    'fn sums() {',
    '    for i in 0..3 {',
    '        add(i);',
    '    }',
    '    assert_eq(total, 3);',
    '}',
    '',
  ].join('\n')
);

function check(cond, what) {
  if (!cond) {
    console.error('FAIL: ' + what);
    process.exit(1);
  }
  console.log('ok: ' + what);
}

// The attributes package.json documents are the adapter's launch arguments.
const pkg = require('../package.json');
const dbg = pkg.contributes.debuggers.find((d) => d.type === 'overrust');
check(dbg, 'package.json contributes the overrust debugger');
const attrs = Object.keys(dbg.configurationAttributes.launch.properties).sort();
check(
  JSON.stringify(attrs) === JSON.stringify(['goal', 'optimize', 'program', 'seconds', 'seed', 'stopOnEntry', 'test']),
  'launch attributes: ' + attrs.join(', ')
);
check(pkg.contributes.breakpoints.some((b) => b.language === 'overrust'), 'breakpoints are allowed in .ovr files');

const child = cp.spawn(exe, ['dap']);
let seq = 0;
let buf = Buffer.alloc(0);
const waiting = [];
const inbox = [];

child.stdout.on('data', (chunk) => {
  buf = Buffer.concat([buf, chunk]);
  for (;;) {
    const end = buf.indexOf('\r\n\r\n');
    if (end < 0) return;
    const m = /Content-Length: (\d+)/i.exec(buf.slice(0, end).toString('ascii'));
    const len = Number(m[1]);
    if (buf.length < end + 4 + len) return;
    const msg = JSON.parse(buf.slice(end + 4, end + 4 + len).toString('utf8'));
    buf = buf.slice(end + 4 + len);
    const i = waiting.findIndex((w) => w.match(msg));
    if (i >= 0) waiting.splice(i, 1)[0].resolve(msg);
    else inbox.push(msg);
  }
});

function wait(match) {
  const i = inbox.findIndex(match);
  if (i >= 0) return Promise.resolve(inbox.splice(i, 1)[0]);
  return new Promise((resolve) => waiting.push({ match, resolve }));
}

async function request(command, args) {
  const s = ++seq;
  const body = Buffer.from(JSON.stringify({ seq: s, type: 'request', command, arguments: args }), 'utf8');
  child.stdin.write(`Content-Length: ${body.length}\r\n\r\n`);
  child.stdin.write(body);
  const r = await wait((m) => m.type === 'response' && m.request_seq === s);
  check(r.success, `${command} succeeds${r.success ? '' : ': ' + r.message}`);
  return r.body || {};
}

const event = (name) => wait((m) => m.type === 'event' && m.event === name).then((m) => m.body || {});

const timer = setTimeout(() => {
  console.error('FAIL: the adapter did not answer within 30 s');
  child.kill();
  process.exit(1);
}, 30000);

(async () => {
  const caps = await request('initialize', { adapterID: 'overrust', linesStartAt1: true, columnsStartAt1: true });
  check(caps.supportsStepBack && caps.supportsConditionalBreakpoints, 'step back and conditional breakpoints');
  await request('launch', { program: file, test: 'sums' });
  await event('initialized');
  const bps = await request('setBreakpoints', {
    source: { path: file },
    breakpoints: [{ line: 4, condition: 'n == 2' }],
  });
  check(bps.breakpoints[0].verified, 'the breakpoint is verified');
  await request('configurationDone', {});
  const stop = await event('stopped');
  check(stop.reason === 'breakpoint', 'stopped at the breakpoint');
  const st = await request('stackTrace', { threadId: stop.threadId });
  const top = st.stackFrames[0];
  check(top.name === 'add' && top.line === 4 && st.stackFrames[1].line === 10, 'the stack is add:4 in sums:10');
  const n = await request('evaluate', { expression: 'n', frameId: top.id, context: 'hover' });
  check(n.result === '2', 'n is 2 (' + n.result + ')');
  await request('stepBack', { threadId: stop.threadId });
  await event('stopped');
  const n1 = await request('evaluate', { expression: 'n', frameId: (await request('stackTrace', { threadId: stop.threadId })).stackFrames[0].id });
  check(n1.result === '1', 'one step back, n is 1 (' + n1.result + ')');
  await request('setBreakpoints', { source: { path: file }, breakpoints: [] });
  await request('continue', { threadId: stop.threadId });
  await event('terminated');
  await request('disconnect', {});
  clearTimeout(timer);
  child.stdin.end();
})().catch((e) => {
  console.error('FAIL: ' + e.stack);
  process.exit(1);
});
