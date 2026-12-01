// The page's side of the worker: `engine.run(args, {files, stdin, read, key})`
// resolves to `{code, stdout, stderr, files, ms}`.
//
// The compiler is fetched and compiled once, here; each worker gets the
// compiled module, so starting a new one costs nothing. Commands wait in a
// queue and go to the worker one at a time, so the time limit counts only
// while a command runs. A command given a `key` replaces a queued command
// with the same key (a compile superseded by newer typing never runs). A
// command that runs too long (a program that never stops) ends the worker;
// the queue goes on in a new one, once that one has the compiler. A worker
// that does not say it is ready within the time limit counts as failed.

const STOPPED = (message) => ({ code: -1, stdout: '', stderr: message, files: {}, ms: 0, stopped: true });

/** Workers that fail one after another, with no command finishing between. */
const MAX_FAILURES = 3;

async function compile(url) {
  try {
    return await WebAssembly.compileStreaming(fetch(url));
  } catch {
    // A server that does not send `application/wasm`.
    const res = await fetch(url);
    if (!res.ok) throw new Error(`${url} answered ${res.status}`);
    return WebAssembly.compile(await res.arrayBuffer());
  }
}

export class Engine {
  constructor(workerUrl, wasmUrl, { timeout = 30000 } = {}) {
    this.workerUrl = new URL(workerUrl, location.href);
    this.timeout = timeout;
    this.next = 1;
    this.queue = [];
    this.current = null;
    // The worker that has the compiler and can take a command, or null.
    this.live = null;
    this.failures = 0;
    this.broken = null;
    // Settles once: when the first worker has the compiler, or cannot get it.
    this.ready = (async () => {
      if (typeof Worker === 'undefined' || typeof WebAssembly === 'undefined') {
        throw new Error('this browser runs neither Web Workers nor WebAssembly');
      }
      this.module = await compile(new URL(wasmUrl, location.href).href);
      await this.start();
    })();
    this.ready.catch((e) => this.fail(e.message));
  }

  /** Starts a worker; resolves once it has the compiler. */
  start() {
    const worker = new Worker(this.workerUrl, { type: 'module' });
    this.worker = worker;
    this.live = null;
    return new Promise((resolve, reject) => {
      const failed = (message) => {
        clearTimeout(starting);
        reject(new Error(message));
        if (this.worker !== worker) return;
        // The worker is unusable: end what it was running and start again,
        // unless workers keep failing (a script that no longer loads).
        if (++this.failures >= MAX_FAILURES) this.fail(message);
        else this.restart(`the compiler stopped: ${message}`);
      };
      const starting = setTimeout(() => failed('the compiler’s worker did not start in time'), this.timeout);
      worker.onmessage = ({ data }) => {
        if ('ready' in data) {
          clearTimeout(starting);
          if (!data.ready) return failed(data.error || 'the compiler’s worker could not start');
          if (this.worker !== worker) return;
          this.live = worker;
          resolve();
          this.pump();
          return;
        }
        const c = this.current;
        if (!c || c.id !== data.id) return;
        this.failures = 0;
        this.finish(data);
      };
      worker.onerror = (e) => {
        e.preventDefault?.();
        failed(e.message || 'the compiler’s worker could not start');
      };
      worker.postMessage({ module: this.module });
    });
  }

  /** Gives up: every queued and later command fails with `message`. */
  fail(message) {
    this.broken = message;
    this.live = null;
    this.worker?.terminate();
    if (this.current) this.finish(STOPPED(message));
    for (const c of this.queue.splice(0)) c.resolve(STOPPED(message));
  }

  restart(message) {
    // Nothing goes to the old worker after this, and the queue waits for the
    // new one to be ready.
    this.live = null;
    this.worker.terminate();
    if (this.current) this.finish(STOPPED(message));
    if (!this.broken) this.start().catch(() => {});
  }

  finish(result) {
    const c = this.current;
    this.current = null;
    clearTimeout(c.timer);
    c.resolve(result);
    this.pump();
  }

  pump() {
    if (this.current || !this.queue.length || !this.live) return;
    const c = this.queue.shift();
    this.current = c;
    c.timer = setTimeout(() => this.restart(`stopped after ${this.timeout / 1000} s: the command took too long`), this.timeout);
    this.live.postMessage(c.message);
  }

  /** Ends the running command and drops the queued ones. */
  cancel(message = 'stopped') {
    for (const c of this.queue.splice(0)) c.resolve(STOPPED(message));
    if (this.broken || !this.module) return;
    this.restart(message);
  }

  /** True while a command runs or waits. */
  get busy() {
    return Boolean(this.current || this.queue.length);
  }

  run(args, { files = {}, stdin = '', read = [], key = null } = {}) {
    const id = this.next++;
    return new Promise((resolve) => {
      if (this.broken) return resolve(STOPPED(this.broken));
      if (key !== null) {
        const old = this.queue.findIndex((c) => c.key === key);
        if (old >= 0) this.queue.splice(old, 1)[0].resolve(STOPPED('superseded'));
      }
      this.queue.push({ id, key, resolve, message: { id, args, files, stdin, read } });
      this.pump();
    });
  }
}
