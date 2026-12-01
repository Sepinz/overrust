// Runs `overrust` commands off the page's thread. The page sends the
// compiled module first; each command is a new instance of it.

import { run } from './wasi.js';

const decoder = new TextDecoder();
let module = null;

self.onmessage = ({ data }) => {
  if ('module' in data) {
    module = data.module;
    postMessage(module instanceof WebAssembly.Module ? { ready: true } : { ready: false, error: 'no compiler' });
    return;
  }
  const { id, args, files, stdin, read = [] } = data;
  try {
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
