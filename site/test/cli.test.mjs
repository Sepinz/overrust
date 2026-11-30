// The playground runs the real command line, built for WebAssembly, through
// `src/wasi.js`. This test runs both builds on the repository's programs
// and requires the same exit code, standard output and standard error.
//
//   OVERRUST_WASM=path/to/overrust.wasm OVERRUST_BIN=path/to/overrust node --test test/

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { run } from '../src/wasi.js';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const wasmPath = process.env.OVERRUST_WASM;
const bin = process.env.OVERRUST_BIN && resolve(process.env.OVERRUST_BIN);
const skip = !wasmPath || !bin ? 'set OVERRUST_WASM and OVERRUST_BIN' : false;

/** Each program: its file name and the files of its directory. */
function programs() {
  const list = [];
  const dir = (d, filter = (f) => f.endsWith('.ovr')) => {
    const all = readdirSync(join(root, d));
    const files = Object.fromEntries(
      all.filter((f) => /\.(ovr|ow|txt)$/.test(f)).map((f) => [f, readFileSync(join(root, d, f), 'utf8')]),
    );
    for (const f of all.filter(filter)) list.push({ name: `${d}/${f}`, main: f, files });
  };
  dir('examples');
  dir('examples/zone', (f) => f === 'main.ovr');
  dir('bench/modes/koth');
  dir('verify', (f) => f.endsWith('.ovr') || f.endsWith('.ow'));
  dir('crates/overrust-compiler/tests/behaviour');
  dir('crates/overrust-compiler/tests/cases', (f) => f.endsWith('.ovr') || f.endsWith('.ow'));
  return list;
}

// Timings differ from run to run.
const steady = (s) =>
  s.replace(/^time .*$/gm, 'time <t>').replace(/\d+(\.\d+)?\s?(ms|µs|us|ns|s)\b/g, '<t>');

function native(p, args, stdin) {
  const dir = mkdtempSync(join(tmpdir(), 'overrust-'));
  try {
    for (const [f, text] of Object.entries(p.files)) writeFileSync(join(dir, f), text);
    const r = spawnSync(bin, args, { cwd: dir, input: stdin, encoding: 'utf8' });
    return { code: r.status, stdout: r.stdout, stderr: r.stderr };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

const COMMANDS = [
  (f) => ['check', f, '--message-format', 'json'],
  (f) => ['compile', f],
  (f) => ['compile', f, '--no-opt'],
  (f) => ['compile', f, '--goal', 'speed'],
  (f) => ['analyze', f],
  (f) => ['explain', f],
  (f) => ['stats', f],
  (f) => ['simulate', f],
  (f) => ['test', f, '--message-format', 'json'],
  (f) => ['trace', f, '--summary'],
];

test('the WebAssembly build prints what the native build prints', { skip }, () => {
  const module = new WebAssembly.Module(readFileSync(wasmPath));
  let runs = 0;
  for (const p of programs()) {
    const cmds = p.main.endsWith('.ovr') ? COMMANDS : COMMANDS.slice(0, 3);
    for (const make of cmds) {
      const args = make(p.main);
      const w = run(module, { args, files: p.files });
      const n = native(p, args, '');
      const what = `${p.name}: overrust ${args.join(' ')}`;
      assert.equal(w.code, n.code, `${what}: exit code\n${w.stderr}`);
      assert.equal(steady(w.stdout), steady(n.stdout), `${what}: stdout`);
      assert.equal(steady(w.stderr), steady(n.stderr), `${what}: stderr`);
      runs++;
    }
  }
  console.log(`${runs} commands, all equal`);
  assert.ok(runs > 300);
});

test('standard input, written files and decompiling round trip as natively', { skip }, () => {
  const module = new WebAssembly.Module(readFileSync(wasmPath));
  for (const p of programs().filter((p) => p.main.endsWith('.ovr'))) {
    const src = p.files[p.main];
    // `fmt -` formats standard input.
    const wf = run(module, { args: ['fmt', '-'], stdin: src });
    const nf = native(p, ['fmt', '-'], src);
    assert.deepEqual([wf.code, wf.stdout, wf.stderr], [nf.code, nf.stdout, nf.stderr], `${p.name}: fmt -`);
    // `-o` and `--source-map` write files.
    const wc = run(module, { args: ['compile', p.main, '-o', 'out.ow', '--source-map', 'out.map'], files: p.files });
    const nc = native(p, ['compile', p.main], '');
    if (nc.code !== 0) continue;
    assert.equal(new TextDecoder().decode(wc.files.get('out.ow')), nc.stdout, `${p.name}: -o`);
    assert.ok(JSON.parse(new TextDecoder().decode(wc.files.get('out.map'))), `${p.name}: source map`);
    // Decompile what was compiled, from standard input.
    const wd = run(module, { args: ['decompile', '-'], stdin: nc.stdout });
    const nd = native(p, ['decompile', '-'], nc.stdout);
    assert.deepEqual([wd.code, wd.stdout, wd.stderr], [nd.code, nd.stdout, nd.stderr], `${p.name}: decompile -`);
  }
});

test('a missing file and an unknown command are reported, and runs share nothing', { skip }, () => {
  const module = new WebAssembly.Module(readFileSync(wasmPath));
  const missing = run(module, { args: ['compile', 'nothing.ovr'] });
  assert.equal(missing.code, 2);
  assert.match(missing.stderr, /nothing\.ovr/);
  const unknown = run(module, { args: ['frobnicate'] });
  assert.equal(unknown.code, 2);
  // Each run is a new process: nothing is left over from the last.
  const a = run(module, { args: ['compile', 'a.ovr'], files: { 'a.ovr': 'rule "x" on joined { wait(1); }' } });
  const b = run(module, { args: ['compile', 'a.ovr'] });
  assert.equal(a.code, 0);
  assert.notEqual(b.code, 0);
});

/** The memory limits the module declares: `{min, max}` in 64 KiB pages. */
function memoryLimits(bytes) {
  let i = 8;
  const leb = () => {
    let r = 0;
    let shift = 0;
    let b;
    do {
      b = bytes[i++];
      r |= (b & 127) << shift;
      shift += 7;
    } while (b & 128);
    return r >>> 0;
  };
  while (i < bytes.length) {
    const id = bytes[i++];
    const end = leb() + i;
    if (id === 5) {
      leb(); // one memory
      const flags = leb();
      const min = leb();
      return { min, max: flags & 1 ? leb() : null };
    }
    i = end;
  }
  return null;
}

const wasmOnly = wasmPath ? false : 'set OVERRUST_WASM';

test('the browser build cannot grow past 512 MiB, nor write without bound', { skip: wasmOnly }, () => {
  const bytes = readFileSync(wasmPath);
  const limits = memoryLimits(bytes);
  assert.ok(limits && limits.max !== null, 'the memory has a maximum');
  assert.ok(limits.max * 65536 <= 512 * 1024 * 1024, `maximum ${limits.max} pages`);
  const module = new WebAssembly.Module(bytes);
  const files = { 'a.ovr': 'global g: Number = 0;\nrule "x" { g = 1; }\n' };
  const ok = run(module, { args: ['compile', 'a.ovr', '-o', 'a.ow'], files });
  assert.equal(ok.code, 0, ok.stderr);
  const capped = run(module, { args: ['compile', 'a.ovr', '-o', 'a.ow'], files, maxWritten: 64 });
  assert.equal(capped.code, 1);
  assert.match(capped.stderr, /wrote more than 64 bytes/);
});

test('a program nested past the browser stack gets a message, not a crash', { skip: wasmOnly }, () => {
  const module = new WebAssembly.Module(readFileSync(wasmPath));
  // A 600-deep chain of inlined calls fits the module's 16 MiB stack.
  const chain = (n) => {
    let t = 'global g: Number = 0;\n';
    for (let i = 0; i < n; i++) t += `fn f${i}(x: Number) -> Number { f${i + 1}(x) + 1 }\n`;
    return t + `fn f${n}(x: Number) -> Number { x }\nrule "t" { g = f0(g); }\n`;
  };
  const fits = run(module, { args: ['check', 'a.ovr'], files: { 'a.ovr': chain(600) } });
  assert.equal(fits.code, 0, fits.stderr);
  // Far deeper exhausts the engine's stack; the command line compiles it.
  const deep = run(module, { args: ['check', 'a.ovr'], files: { 'a.ovr': chain(5000) } });
  assert.equal(deep.code, 101);
  assert.match(deep.stderr, /nested too deeply for the browser/);
  // The module still runs afterwards.
  const again = run(module, { args: ['check', 'a.ovr'], files: { 'a.ovr': chain(10) } });
  assert.equal(again.code, 0, again.stderr);
});

test('stopped() names browser limits and nothing else', async () => {
  const { stopped } = await import('../src/wasi.js');
  assert.match(stopped(new RangeError('Maximum call stack size exceeded')), /nested too deeply/);
  assert.match(stopped(new WebAssembly.RuntimeError('memory access out of bounds')), /out of bounds/);
  assert.equal(stopped(new TypeError('x')), null);
  assert.equal(stopped(new RangeError('Invalid array length')), null);
});
