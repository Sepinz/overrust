// The Test Explorer inside a real VS Code extension host (launched by
// test/vscode.js). The extension is activated as VS Code activates it,
// discovers the workspace's tests through the real language client and
// `overrust lsp`, and runs them with its real run profile handler and the
// real `overrust test`; the real TestRun's calls are recorded by wrapping
// the controller's createTestRun.
'use strict';

const vscode = require('vscode');
const fs = require('fs');
const path = require('path');

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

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
    const ext = vscode.extensions.getExtension('sepinz.overrust');
    check(!!ext, 'the extension is loaded from the development folder');
    const api = await ext.activate();
    check(api && api.tests && api.tests.ctrl, 'activate() returns the Test Explorer handles');
    const ctrl = api.tests.ctrl;

    // Discovery, through the real language client.
    const file = (name) => {
      let found;
      ctrl.items.forEach((i) => {
        if (i.label === name) found = i;
      });
      return found;
    };
    const kids = (item) => {
      const out = [];
      if (item) item.children.forEach((c) => out.push(c));
      return out;
    };
    const t0 = Date.now();
    while (Date.now() - t0 < 60000 && !(kids(file('main.ovr')).length === 1 && kids(file('util.ovr')).length === 3)) {
      await sleep(250);
    }
    log(`discovery took ${Date.now() - t0} ms`);
    const labels = [];
    ctrl.items.forEach((i) => labels.push(i.label));
    check(JSON.stringify(labels.sort()) === '["main.ovr","util.ovr"]', `files grouped; the file without tests left out (${labels.join(', ')})`);
    check(JSON.stringify(kids(file('main.ovr')).map((c) => c.label)) === '["adds"]', 'main.ovr: adds');
    const util = kids(file('util.ovr'));
    check(JSON.stringify(util.map((c) => c.label)) === '["adds_wrongly","slow","long_wait"]', 'util.ovr: its three tests in order');
    const slow = util.find((c) => c.label === 'slow');
    const long = util.find((c) => c.label === 'long_wait');
    check(slow && slow.description === 'ignored', 'the ignored test is marked');
    check(util[0] && util[0].range && util[0].range.start.line === 8, 'a test item has the range of its name');

    // Record what the real TestRun is told.
    const calls = [];
    const original = ctrl.createTestRun.bind(ctrl);
    ctrl.createTestRun = (...a) => {
      const testRun = original(...a);
      for (const k of ['started', 'passed', 'failed', 'skipped', 'errored']) {
        const f = testRun[k].bind(testRun);
        testRun[k] = (item, ...rest) => {
          calls.push({ k, id: item.label, rest });
          return f(item, ...rest);
        };
      }
      return testRun;
    };
    const last = (id) => calls.filter((c) => c.id === id && c.k !== 'started').pop();

    // Every test but the long one.
    const runAll = new vscode.TestRunRequest(undefined, long ? [long] : undefined);
    const r0 = Date.now();
    await api.tests.runHandler(runAll, new vscode.CancellationTokenSource().token);
    log(`the run of all items took ${Date.now() - r0} ms`);
    check(calls.length > 0, 'the wrapped TestRun recorded the calls');
    check(last('adds') && last('adds').k === 'passed', 'adds passed');
    const bad = last('adds_wrongly');
    check(bad && bad.k === 'failed', 'adds_wrongly failed');
    const msg = bad && bad.rest[0];
    check(msg && /^arithmetic/.test(msg.message), `with the assert's message (${msg && msg.message})`);
    const loc = msg && msg.location;
    check(
      loc && path.normalize(loc.uri.fsPath).toLowerCase() === path.join(ws, 'util.ovr').toLowerCase() && loc.range.start.line === 9,
      `at the assert's line, util.ovr:10 (${loc && loc.uri.fsPath}:${loc && loc.range.start.line + 1})`
    );
    check(typeof (bad && bad.rest[1]) === 'number', 'with a duration');
    check(last('slow') && last('slow').k === 'skipped', 'the ignored test is skipped');
    check(!last('long_wait'), 'the excluded test did not run');

    // The long test, cancelled once it runs.
    if (!long) throw new Error('long_wait was not discovered: the cancellation check cannot run');
    calls.length = 0;
    const cts = new vscode.CancellationTokenSource();
    const c0 = Date.now();
    const running = api.tests.runHandler(new vscode.TestRunRequest([long]), cts.token);
    while (Date.now() - c0 < 30000 && !calls.some((c) => c.id === 'long_wait' && c.k === 'started')) await sleep(50);
    await sleep(1000);
    cts.cancel();
    await running;
    const ms = Date.now() - c0;
    check(last('long_wait') && last('long_wait').k === 'skipped', 'the long test, cancelled, ends as skipped');
    check(ms < 20000, `and the run ends soon after the cancel (${ms} ms; uncancelled it takes about a minute)`);
  } catch (e) {
    check(false, 'no exception: ' + (e && e.stack ? e.stack : e));
  } finally {
    if (ws) fs.writeFileSync(path.join(ws, '..', 'integration.log'), lines.join('\n') + '\n');
  }
  if (failed) throw new Error(`${failed} check(s) failed`);
  log('all checks passed');
  if (ws) fs.writeFileSync(path.join(ws, '..', 'integration.log'), lines.join('\n') + '\n');
}

module.exports = { run };
