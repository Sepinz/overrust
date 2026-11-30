// The page's side of the worker: `engine.run(args, {files, stdin, read, key})`
// resolves to `{code, stdout, stderr, files, ms}`.
//
// Commands wait in a queue here and go to the worker one at a time, so the
// time limit counts only while a command runs. A command given a `key`
// replaces a queued command with the same key (a compile superseded by
// newer typing never runs). A command that runs too long (a program that
// never stops) ends the worker; the queue goes on in a new one.

const STOPPED = (message) => ({ code: -1, stdout: '', stderr: message, files: {}, ms: 0, stopped: true });

export class Engine {
  constructor(workerUrl, wasmUrl, { timeout = 30000 } = {}) {
    this.workerUrl = workerUrl;
    this.wasmUrl = wasmUrl;
    this.timeout = timeout;
    this.next = 1;
    this.queue = [];
    this.current = null;
    // Settles once: when the first worker has the compiler, or cannot get it.
    this.ready = new Promise((resolve, reject) => {
      this.loaded = { resolve, reject };
    });
    this.start();
  }

  start() {
    const u = new URL(this.workerUrl, location.href);
    u.searchParams.set('wasm', new URL(this.wasmUrl, location.href).href);
    const worker = new Worker(u, { type: 'module' });
    this.worker = worker;
    worker.onmessage = ({ data }) => {
      if ('ready' in data) {
        if (data.ready) this.loaded.resolve();
        else this.loaded.reject(new Error(data.error));
        return;
      }
      const c = this.current;
      if (!c || c.id !== data.id) return;
      this.finish(data);
    };
    worker.onerror = (e) => {
      const message = e.message || 'unknown error';
      this.loaded.reject(new Error(message));
      // The worker is unusable: end what it was running and start again.
      this.restart(`the compiler stopped: ${message}`);
    };
  }

  restart(message) {
    this.worker.terminate();
    if (this.current) this.finish(STOPPED(message));
    this.start();
    this.pump();
  }

  finish(result) {
    const c = this.current;
    this.current = null;
    clearTimeout(c.timer);
    c.resolve(result);
    this.pump();
  }

  pump() {
    if (this.current || !this.queue.length) return;
    const c = this.queue.shift();
    this.current = c;
    c.timer = setTimeout(() => this.restart(`stopped after ${this.timeout / 1000} s: the command took too long`), this.timeout);
    this.worker.postMessage(c.message);
  }

  /** Ends the running command and drops the queued ones. */
  cancel(message = 'stopped') {
    for (const c of this.queue.splice(0)) c.resolve(STOPPED(message));
    this.worker.terminate();
    if (this.current) this.finish(STOPPED(message));
    this.start();
  }

  /** True while a command runs or waits. */
  get busy() {
    return Boolean(this.current || this.queue.length);
  }

  run(args, { files = {}, stdin = '', read = [], key = null } = {}) {
    const id = this.next++;
    return new Promise((resolve) => {
      if (key !== null) {
        const old = this.queue.findIndex((c) => c.key === key);
        if (old >= 0) this.queue.splice(old, 1)[0].resolve(STOPPED('superseded'));
      }
      this.queue.push({ id, key, resolve, message: { id, args, files, stdin, read } });
      this.pump();
    });
  }
}
