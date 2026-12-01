// A WASI (preview 1) host for running the `overrust` command line in a
// browser, or in Node for its tests. It gives the program its arguments,
// standard input and output, a clock, random bytes and an in-memory file
// system with one directory, `/`. That is all the command line uses.
//
// One `run` is one process: a fresh instance of the compiled module, so
// no state carries over from one command to the next.

const ERRNO = { SUCCESS: 0, ACCES: 2, BADF: 8, EXIST: 20, INVAL: 28, ISDIR: 31, NOENT: 44, NOSYS: 52, NOTDIR: 54 };
const FILETYPE = { UNKNOWN: 0, DIRECTORY: 3, REGULAR_FILE: 4 };
const OFLAGS = { CREAT: 1, DIRECTORY: 2, EXCL: 4, TRUNC: 8 };
const RIGHT_FD_WRITE = 1n << 6n;
const PREOPEN = 3;
/** Bytes one run may write, to its output and its files together. */
const MAX_WRITTEN = 16 * 1024 * 1024;

class Exit extends Error {
  constructor(code) {
    super(`exit ${code}`);
    this.code = code;
  }
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Concatenates byte chunks. */
function concat(chunks) {
  const n = chunks.reduce((s, c) => s + c.length, 0);
  const out = new Uint8Array(n);
  let at = 0;
  for (const c of chunks) {
    out.set(c, at);
    at += c.length;
  }
  return out;
}

/** `a/./b/../c` to `a/c`; `null` for a path that climbs out of the root. */
function normalize(path) {
  const parts = [];
  for (const p of path.split('/')) {
    if (p === '' || p === '.') continue;
    if (p === '..') {
      if (parts.length === 0) return null;
      parts.pop();
    } else parts.push(p);
  }
  return parts.join('/');
}

/**
 * What to tell the user when the compiler stops on a limit of the browser,
 * not of the program: its stack (the engine's, or the module's own 16 MiB)
 * or its 512 MiB of memory. `null` for any other error.
 * @param {unknown} e
 * @returns {string|null}
 */
export function stopped(e) {
  const tail =
    ' The browser build has less stack and memory than the command-line tool, which compiles this program: see the install page.\n';
  if (e instanceof RangeError && /call stack/i.test(e.message)) {
    return `error: the program is nested too deeply for the browser.${tail}`;
  }
  if (e instanceof WebAssembly.RuntimeError) {
    return `error: the compiler stopped in the browser (${e.message}).${tail}`;
  }
  return null;
}

/**
 * Runs the program in `module` (a compiled `WebAssembly.Module`).
 *
 * @param {WebAssembly.Module} module
 * @param {{args?: string[], files?: Record<string, string|Uint8Array>, stdin?: string, maxWritten?: number}} opts
 *   `maxWritten` bounds what the run writes, output and files together.
 *   `files` maps a path under `/` (such as `main.ovr`) to its contents.
 * @returns {{code: number, stdout: string, stderr: string, files: Map<string, Uint8Array>}}
 *   `files` holds every file afterwards, including those the program wrote.
 */
export function run(module, { args = [], files = {}, stdin = '', maxWritten = MAX_WRITTEN } = {}) {
  const fs = new Map();
  for (const [k, v] of Object.entries(files)) {
    const key = normalize(k);
    if (key === null || key === '') throw new Error(`bad path: ${k}`);
    fs.set(key, typeof v === 'string' ? encoder.encode(v) : v);
  }
  const argv = ['overrust', ...args].map((a) => encoder.encode(a + '\0'));
  const out = [];
  const err = [];
  let total = 0;
  // Buffers this run allocated, which may hold more than their file.
  const owned = new WeakSet();
  const input = { data: encoder.encode(stdin), pos: 0 };
  // Open files: fd -> { path, pos, write, dir }.
  const open = new Map();
  let next = PREOPEN + 1;
  let memory;

  const view = () => new DataView(memory.buffer);
  const bytes = () => new Uint8Array(memory.buffer);
  const str = (ptr, len) => decoder.decode(bytes().subarray(ptr, ptr + len));

  const isDir = (key) => {
    if (key === '') return true;
    const prefix = key + '/';
    for (const k of fs.keys()) if (k.startsWith(prefix)) return true;
    return false;
  };
  const resolve = (dirfd, ptr, len) => {
    let base;
    if (dirfd === PREOPEN) base = '';
    else {
      const d = open.get(dirfd);
      if (!d || !d.dir) return { errno: ERRNO.BADF };
      base = d.path;
    }
    const key = normalize(base + '/' + str(ptr, len));
    return key === null ? { errno: ERRNO.NOENT } : { key };
  };
  const writeFilestat = (ptr, type, size) => {
    const v = view();
    for (let i = 0; i < 64; i += 8) v.setBigUint64(ptr + i, 0n, true);
    v.setUint8(ptr + 16, type);
    v.setBigUint64(ptr + 24, 1n, true);
    v.setBigUint64(ptr + 32, BigInt(size), true);
  };
  // Calls `f(chunk)` for each buffer of an iovec list; returns bytes done.
  const eachIovec = (iovs, n, f) => {
    const v = view();
    let done = 0;
    for (let i = 0; i < n; i++) {
      const ptr = v.getUint32(iovs + i * 8, true);
      const len = v.getUint32(iovs + i * 8 + 4, true);
      const k = f(bytes().subarray(ptr, ptr + len));
      done += k;
      if (k < len) break;
    }
    return done;
  };
  const writeStrings = (list, ptrs, buf) => {
    const v = view();
    let at = buf;
    list.forEach((s, i) => {
      v.setUint32(ptrs + i * 4, at, true);
      bytes().set(s, at);
      at += s.length;
    });
    return ERRNO.SUCCESS;
  };

  const wasi = {
    args_sizes_get(argc, size) {
      view().setUint32(argc, argv.length, true);
      view().setUint32(size, argv.reduce((s, a) => s + a.length, 0), true);
      return ERRNO.SUCCESS;
    },
    args_get: (ptrs, buf) => writeStrings(argv, ptrs, buf),
    environ_sizes_get(count, size) {
      view().setUint32(count, 0, true);
      view().setUint32(size, 0, true);
      return ERRNO.SUCCESS;
    },
    environ_get: () => ERRNO.SUCCESS,
    clock_time_get(id, _precision, ptr) {
      // 0 is the wall clock; the others are monotonic.
      const ms = id === 0 ? Date.now() : performance.now();
      view().setBigUint64(ptr, BigInt(Math.round(ms * 1e6)), true);
      return ERRNO.SUCCESS;
    },
    random_get(ptr, len) {
      for (let at = 0; at < len; at += 65536) {
        crypto.getRandomValues(bytes().subarray(ptr + at, ptr + Math.min(len, at + 65536)));
      }
      return ERRNO.SUCCESS;
    },
    fd_write(fd, iovs, n, written) {
      let sink;
      if (fd === 1) sink = (c) => (out.push(c.slice()), c.length);
      else if (fd === 2) sink = (c) => (err.push(c.slice()), c.length);
      else {
        const f = open.get(fd);
        if (!f || f.dir) return ERRNO.BADF;
        if (!f.write) return ERRNO.ACCES;
        sink = (c) => {
          const old = fs.get(f.path);
          const end = Math.max(old.length, f.pos + c.length);
          let file;
          if (owned.has(old.buffer) && old.buffer.byteLength >= end) {
            file = new Uint8Array(old.buffer, 0, end);
          } else {
            // Doubling keeps many small writes linear.
            const buffer = new ArrayBuffer(Math.max(end, old.length * 2, 4096));
            owned.add(buffer);
            file = new Uint8Array(buffer, 0, end);
            file.set(old);
          }
          file.set(c, f.pos);
          fs.set(f.path, file);
          f.pos += c.length;
          return c.length;
        };
      }
      const limited = (c) => {
        total += c.length;
        if (total > maxWritten) {
          err.push(encoder.encode(`\nerror: stopped: the command wrote more than ${maxWritten} bytes\n`));
          throw new Exit(1);
        }
        return sink(c);
      };
      view().setUint32(written, eachIovec(iovs, n, limited), true);
      return ERRNO.SUCCESS;
    },
    fd_read(fd, iovs, n, read) {
      let src;
      if (fd === 0) src = input;
      else {
        const f = open.get(fd);
        if (!f) return ERRNO.BADF;
        if (f.dir) return ERRNO.ISDIR;
        src = { data: fs.get(f.path), pos: f.pos, file: f };
      }
      const done = eachIovec(iovs, n, (c) => {
        const k = Math.min(c.length, src.data.length - src.pos);
        c.set(src.data.subarray(src.pos, src.pos + k));
        src.pos += k;
        return k;
      });
      if (src.file) src.file.pos = src.pos;
      view().setUint32(read, done, true);
      return ERRNO.SUCCESS;
    },
    fd_close(fd) {
      if (!open.delete(fd) && fd > 2 && fd !== PREOPEN) return ERRNO.BADF;
      return ERRNO.SUCCESS;
    },
    fd_fdstat_get(fd, ptr) {
      let type;
      if (fd <= 2) type = FILETYPE.UNKNOWN; // not a terminal: no colour
      else if (fd === PREOPEN) type = FILETYPE.DIRECTORY;
      else {
        const f = open.get(fd);
        if (!f) return ERRNO.BADF;
        type = f.dir ? FILETYPE.DIRECTORY : FILETYPE.REGULAR_FILE;
      }
      const v = view();
      v.setUint8(ptr, type);
      v.setUint16(ptr + 2, 0, true);
      v.setBigUint64(ptr + 8, ~0n & 0xffffffffffffffffn, true);
      v.setBigUint64(ptr + 16, ~0n & 0xffffffffffffffffn, true);
      return ERRNO.SUCCESS;
    },
    fd_filestat_get(fd, ptr) {
      if (fd <= 2) return (writeFilestat(ptr, FILETYPE.UNKNOWN, 0), ERRNO.SUCCESS);
      if (fd === PREOPEN) return (writeFilestat(ptr, FILETYPE.DIRECTORY, 0), ERRNO.SUCCESS);
      const f = open.get(fd);
      if (!f) return ERRNO.BADF;
      if (f.dir) writeFilestat(ptr, FILETYPE.DIRECTORY, 0);
      else writeFilestat(ptr, FILETYPE.REGULAR_FILE, fs.get(f.path).length);
      return ERRNO.SUCCESS;
    },
    path_filestat_get(dirfd, _flags, path, len, ptr) {
      const r = resolve(dirfd, path, len);
      if (r.errno) return r.errno;
      if (fs.has(r.key)) writeFilestat(ptr, FILETYPE.REGULAR_FILE, fs.get(r.key).length);
      else if (isDir(r.key)) writeFilestat(ptr, FILETYPE.DIRECTORY, 0);
      else return ERRNO.NOENT;
      return ERRNO.SUCCESS;
    },
    fd_prestat_get(fd, ptr) {
      if (fd !== PREOPEN) return ERRNO.BADF;
      view().setUint8(ptr, 0);
      view().setUint32(ptr + 4, 1, true);
      return ERRNO.SUCCESS;
    },
    fd_prestat_dir_name(fd, ptr, len) {
      if (fd !== PREOPEN) return ERRNO.BADF;
      if (len < 1) return ERRNO.INVAL;
      bytes()[ptr] = 0x2f; // "/"
      return ERRNO.SUCCESS;
    },
    path_open(dirfd, _dirflags, path, len, oflags, rights, _inheriting, _fdflags, fdPtr) {
      const r = resolve(dirfd, path, len);
      if (r.errno) return r.errno;
      const key = r.key;
      const write = (BigInt(rights) & RIGHT_FD_WRITE) !== 0n;
      if (fs.has(key)) {
        if (oflags & OFLAGS.DIRECTORY) return ERRNO.NOTDIR;
        if (oflags & OFLAGS.CREAT && oflags & OFLAGS.EXCL) return ERRNO.EXIST;
        if (oflags & OFLAGS.TRUNC) fs.set(key, new Uint8Array(0));
        open.set(next, { path: key, pos: 0, write, dir: false });
      } else if (isDir(key)) {
        if (write || oflags & OFLAGS.CREAT) return ERRNO.ISDIR;
        open.set(next, { path: key, pos: 0, write: false, dir: true });
      } else if (oflags & OFLAGS.CREAT) {
        fs.set(key, new Uint8Array(0));
        open.set(next, { path: key, pos: 0, write, dir: false });
      } else return ERRNO.NOENT;
      view().setUint32(fdPtr, next++, true);
      return ERRNO.SUCCESS;
    },
    fd_readdir(fd, _buf, _len, _cookie, used) {
      const f = open.get(fd);
      if (fd !== PREOPEN && !(f && f.dir)) return ERRNO.BADF;
      view().setUint32(used, 0, true);
      return ERRNO.SUCCESS;
    },
    path_readlink: () => ERRNO.INVAL,
    path_remove_directory: () => ERRNO.NOSYS,
    path_unlink_file(dirfd, path, len) {
      const r = resolve(dirfd, path, len);
      if (r.errno) return r.errno;
      return fs.delete(r.key) ? ERRNO.SUCCESS : ERRNO.NOENT;
    },
    proc_exit(code) {
      throw new Exit(code);
    },
    sched_yield: () => ERRNO.SUCCESS,
  };

  // Any other function the module asks for reports "not supported".
  const host = new Proxy(wasi, {
    get: (t, name) => (name in t ? t[name] : () => ERRNO.NOSYS),
  });
  const instance = new WebAssembly.Instance(module, { wasi_snapshot_preview1: host });
  memory = instance.exports.memory;
  let code = 0;
  try {
    instance.exports._start();
  } catch (e) {
    if (e instanceof Exit) code = e.code;
    else {
      const why = stopped(e);
      if (why === null) throw e;
      code = 101;
      // A panic aborts (`unreachable`) with its message already on stderr;
      // anything else (the stack or memory running out) would say nothing.
      if (!(e instanceof WebAssembly.RuntimeError && err.length > 0 && /unreachable/.test(e.message))) {
        err.push(encoder.encode(why));
      }
    }
  }
  // Files trimmed to their length, so no spare capacity is sent on.
  for (const [k, v] of fs) if (owned.has(v.buffer)) fs.set(k, v.slice());
  return { code, stdout: decoder.decode(concat(out)), stderr: decoder.decode(concat(err)), files: fs };
}
