// Runs `overrust` commands off the page's thread. The module is fetched
// and compiled once; each command is a new instance of it.

import { run } from './wasi.js';

const url = new URL(self.location.href).searchParams.get('wasm');

async function load() {
  const res = fetch(url);
  try {
    return await WebAssembly.compileStreaming(res);
  } catch {
    // A server that does not send `application/wasm`.
    return WebAssembly.compile(await (await fetch(url)).arrayBuffer());
  }
}

const ready = load();
ready.then(
  () => postMessage({ ready: true }),
  (e) => postMessage({ ready: false, error: String(e) }),
);

const decoder = new TextDecoder();

self.onmessage = async ({ data }) => {
  const { id, args, files, stdin, read = [] } = data;
  try {
    const module = await ready;
    const t = performance.now();
    const r = run(module, { args, files, stdin });
    const ms = performance.now() - t;
    const out = {};
    for (const f of read) if (r.files.has(f)) out[f] = decoder.decode(r.files.get(f));
    postMessage({ id, code: r.code, stdout: r.stdout, stderr: r.stderr, files: out, ms });
  } catch (e) {
    postMessage({ id, code: -1, stdout: '', stderr: String(e), files: {}, ms: 0 });
  }
};
