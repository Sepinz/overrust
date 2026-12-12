"""Warm (in-editor / API) compile paths and developer-experience latency
(METHODOLOGY.md 4.1 (B) and 4.6).

warm: OverRust through `overrust mcp` (overrust_compile requests), OverPy through its
JS API (bench/overpy_inproc.js), OSTW through the harness `bench` mode (in-process
DeltinScript after warm-up). WrightKit's warm path is its cached CLI run (`wk` in the
timing phase).

dx: cold `overrust check`; LSP open-to-diagnostics and edit-to-diagnostics latency.
"""
from __future__ import annotations

import json
import queue
import random
import re
import subprocess
import threading
import time
from pathlib import Path

import common as C
import tools3 as T
import workloads3 as W

WARM_RUNS = int(__import__("os").environ.get("P3_WARM_RUNS", 30))
WARMUP = 10


# ------------------------------------------------------------------ JSON-RPC over stdio

class Rpc:
    """Minimal JSON-RPC client. mode 'lines' (MCP: one JSON per line) or 'lsp' (Content-Length)."""

    def __init__(self, argv: list[str], mode: str, cwd: Path | None = None):
        self.mode = mode
        self.p = subprocess.Popen(argv, cwd=cwd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL)
        self.q: queue.Queue = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self._reader, daemon=True).start()

    def _reader(self):
        f = self.p.stdout
        try:
            while True:
                if self.mode == "lines":
                    line = f.readline()
                    if not line:
                        break
                    self.q.put((time.perf_counter_ns(), json.loads(line)))
                else:
                    n = None
                    while True:
                        h = f.readline()
                        if not h:
                            return
                        h = h.strip()
                        if not h:
                            break
                        if h.lower().startswith(b"content-length:"):
                            n = int(h.split(b":")[1])
                    body = f.read(n)
                    self.q.put((time.perf_counter_ns(), json.loads(body)))
        finally:
            self.q.put((time.perf_counter_ns(), None))

    def send(self, msg: dict) -> int:
        b = json.dumps(msg).encode()
        t = time.perf_counter_ns()
        if self.mode == "lines":
            self.p.stdin.write(b + b"\n")
        else:
            self.p.stdin.write(b"Content-Length: %d\r\n\r\n" % len(b) + b)
        self.p.stdin.flush()
        return t

    def request(self, method: str, params: dict) -> tuple[float, dict]:
        self.next_id += 1
        i = self.next_id
        t0 = self.send({"jsonrpc": "2.0", "id": i, "method": method, "params": params})
        while True:
            t, m = self.q.get(timeout=300)
            if m is None:
                raise RuntimeError("server exited")
            if m.get("id") == i and ("result" in m or "error" in m):
                return (t - t0) / 1e6, m

    def notify(self, method: str, params: dict) -> int:
        return self.send({"jsonrpc": "2.0", "method": method, "params": params})

    def wait_for(self, pred, timeout: float = 120) -> tuple[int, dict]:
        end = time.time() + timeout
        while True:
            t, m = self.q.get(timeout=max(0.01, end - time.time()))
            if m is None:
                raise RuntimeError("server exited")
            if m.get("method") and "id" in m:  # server-to-client request: answer with null
                self.send({"jsonrpc": "2.0", "id": m["id"], "result": None})
                continue
            if pred(m):
                return t, m

    def drain(self) -> None:
        """Drop every message already received (answering server requests)."""
        while True:
            try:
                _, m = self.q.get_nowait()
            except queue.Empty:
                return
            if m is None:
                raise RuntimeError("server exited")
            if m.get("method") and "id" in m:
                self.send({"jsonrpc": "2.0", "id": m["id"], "result": None})

    def close(self):
        try:
            self.p.stdin.close()
        except OSError:
            pass
        try:
            self.p.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.p.kill()
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(self.p.pid)], capture_output=True)


def peak_ws(pid_handle) -> int | None:
    pmc = C.PROCESS_MEMORY_COUNTERS()
    pmc.cb = C.ctypes.sizeof(pmc)
    if C._psapi.GetProcessMemoryInfo(int(pid_handle), C.ctypes.byref(pmc), pmc.cb):
        return pmc.PeakWorkingSetSize
    return None


# ------------------------------------------------------------------ warm compile

OR_INPROC = C.P3 / "gen" / "or-inproc-target" / "release" / "or-inproc.exe"


def warm_overrust(sink: C.Sink, w, src: Path, cli_out: Path | None = None) -> None:
    """rc.4's compiler library in one process (bench/p3/or-inproc); its output is checked
    byte for byte against the published executable's (`cli_out`, from the verify phase)."""
    identical = None
    if cli_out is not None and cli_out.exists():
        tmp = cli_out.parent / f".{w.name}.inproc.tmp"
        e = C.sh([str(OR_INPROC), str(src), "0", "--emit", str(tmp)], cwd=src.parent, timeout=600)
        identical = e.returncode == 0 and tmp.exists() and tmp.read_bytes() == cli_out.read_bytes()
        tmp.unlink(missing_ok=True)
    r = C.sh([str(OR_INPROC), str(src), str(WARMUP + WARM_RUNS)], cwd=src.parent, timeout=1800)
    if r.returncode != 0:
        sink.put(kind="warm", cfg="or-inproc", wl=w.name, ok=False, err=C.redact(r.stderr[-500:]))
        return
    d = json.loads(r.stdout)
    sink.put(kind="warm", cfg="or-inproc", wl=w.name, ok=True, src_ext=src.suffix[1:], identical_to_cli=identical,
             cold_ms=d["cold_ms"],
             warm_ms=d["warm_ms"][WARMUP:], what="rc.4 compiler library in one process (file read included)")


def mcp_latency(sink: C.Sink, w, src: Path, runs: int = 20) -> None:
    """`overrust mcp` overrust_compile round trip (the server runs a CLI process per request)."""
    rpc = Rpc([str(T.OVERRUST), "mcp"], "lines", cwd=src.parent)
    rpc.request("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                               "clientInfo": {"name": "p3-bench", "version": "1"}})
    rpc.notify("notifications/initialized", {})
    samples, errors = [], 0
    for i in range(3 + runs):
        ms, m = rpc.request("tools/call", {"name": "overrust_compile", "arguments": {"path": str(src)}})
        bad = "error" in m or m.get("result", {}).get("isError")
        errors += bool(bad)
        if i >= 3:
            samples.append(ms)
    sink.put(kind="mcp", cfg="or-mcp", wl=w.name, ms=samples, errors=errors, ok=errors == 0,
             what="MCP tools/call overrust_compile round trip; spawns `overrust compile` per call")
    rpc.close()


def warm_overpy(sink: C.Sink, w, src: Path) -> None:
    r = C.sh(["node", str(C.BENCH / "overpy_inproc.js"), str(T.OVERPY_DIR), str(src), str(WARMUP + WARM_RUNS)],
             timeout=1800)
    if r.returncode != 0:
        sink.put(kind="warm", cfg="opy-api", wl=w.name, ok=False, err=C.redact(r.stderr[-500:]))
        return
    d = json.loads(r.stdout)
    sink.put(kind="warm", cfg="opy-api", wl=w.name, ok=True, load_ms=d["load_ms"], cold_ms=d["cold_ms"],
             warm_ms=d["warm_ms"][WARMUP:], self_elements=d["self_reported_elements"],
             what="OverPy compile() in one Node process (source read beforehand)")


def warm_ostw(sink: C.Sink, w, src: Path, env_settings: str | None = None) -> None:
    env = None
    if env_settings:
        import os
        env = dict(os.environ, OSTW_SETTINGS=env_settings)
    r = C.sh([str(T.OSTW_HARNESS), "bench", str(src), str(WARMUP + WARM_RUNS)], timeout=1800, env=env)
    try:
        d = json.loads(r.stdout.strip().splitlines()[-1])
    except Exception:
        sink.put(kind="warm", cfg="ostw-api", wl=w.name, ok=False, err=C.redact((r.stdout + r.stderr)[-500:]))
        return
    sink.put(kind="warm", cfg="ostw-api", wl=w.name, ok=True, load_ms=d["load_ms"], cold_ms=d["cold_ms"],
             warm_ms=d["warm_ms"][WARMUP:], self_elements=d["self_reported_elements"],
             what="new DeltinScript(...) in one .NET process (file read included, data load excluded)")


def _spans(stderr: str) -> list[dict]:
    out = []
    for line in stderr.splitlines():
        if line.startswith("{"):
            try:
                o = json.loads(line)
            except ValueError:
                continue
            if o.get("type") == "span":
                out.append(o)
    return out


def wright_trace(sink: C.Sink, w, src: Path, cache: bool) -> None:
    """WrightKit's own trace per CLI run: the whole `compile` span, the outer `provider.compile`
    span (request to the provider and its answer), and the provider's own compile work (the
    nested `provider.compile`). With the cache off every run must show a provider span
    (METHODOLOGY 4.1, timing integrity); with it on, the runs that hit the cache show none."""
    recs = []
    for _ in range(WARMUP + WARM_RUNS):
        argv = [str(T.WRIGHT), "compile", "--kind", "opy", "--opy-provider", str(T.PROVIDER), str(src),
                "-o", "-", "--force", "--color", "never", "--trace=json"] + ([] if cache else ["--no-cache"])
        r = C.sh(argv, cwd=src.parent)
        sp = _spans(r.stderr)
        top = next((x for x in sp if x["name"] == "compile" and x.get("parent") is None), None)
        outer = next((x for x in sp if x["name"] == "provider.compile" and x.get("parent") == (top or {}).get("id")), None)
        inner = next((x for x in sp if x["name"] == "provider.compile" and outer and x["id"] != outer["id"]), None)
        recs.append({"rc": r.returncode,
                     "compile_ms": top["durationNs"] / 1e6 if top else None,
                     "provider_request_ms": outer["durationNs"] / 1e6 if outer else None,
                     "provider_compile_ms": inner["durationNs"] / 1e6 if inner else None})
    meas = recs[WARMUP:]
    sink.put(kind="wright-trace", cfg="wk" if cache else "wk-nc", wl=w.name,
             all_ok=all(x["rc"] == 0 for x in recs),
             provider_span_every_run=all(x["provider_request_ms"] is not None for x in recs),
             runs_without_provider=sum(x["provider_request_ms"] is None for x in recs),
             compile_ms=[x["compile_ms"] for x in meas],
             provider_request_ms=[x["provider_request_ms"] for x in meas],
             provider_compile_ms=[x["provider_compile_ms"] for x in meas],
             what="wright --trace=json spans: whole compile, provider request, provider's own compile")


def phase_warm(pd: Path, args) -> int:
    C.pin_to_p_cores()
    sink = C.Sink(pd / "warm.jsonl")
    wls = [w for w in W.hand_written() if w.tier in ("T0", "T1", "T3")]
    if args.corpus:
        exp = {}
        for line in (pd / "verify.jsonl").read_text(encoding="utf-8").splitlines():
            r = json.loads(line)
            exp[(r["cfg"], r["wl"])] = r["rc"] == 0
        wls += [w for w in W.corpus() if exp.get(("opy", w.name)) and exp.get(("or-opy", w.name))]
    for w in wls:
        if "ovr" in w.files:
            warm_overrust(sink, w, w.files["ovr"], pd / "outputs" / "or" / f"{w.name}.ow")
        if "opy" in w.files:
            warm_overrust(sink, w, w.files["opy"], pd / "outputs" / "or-opy" / f"{w.name}.ow")
            warm_overpy(sink, w, w.files["opy"])
            if w.tier != "T4":
                wright_trace(sink, w, w.files["opy"], cache=False)
                wright_trace(sink, w, w.files["opy"], cache=True)
        if "del" in w.files:
            warm_ostw(sink, w, w.files["del"])
        print(f"warm {w.name}", flush=True)
    sink.close()
    return 0


# ------------------------------------------------------------------ developer experience

BROKEN = {"overrust": "\nfn @@@ (\n", "opy": "\n@@@ (\n", "ostw": "\n@@@ (\n"}


def _errors(msg: dict) -> int:
    return sum(1 for d in msg["params"].get("diagnostics", []) if d.get("severity", 1) == 1)


def lsp_latency(sink: C.Sink, label: str, argv: list[str], src: Path, lang_id: str, edits: int = 30,
                init_options: dict | None = None, criterion: str = "errors", wl: str | None = None) -> None:
    """didOpen to the first diagnostics; then `edits` full-text changes that alternately add a
    syntax error at the end of the file and remove it again, each timed to the first
    publishDiagnostics for that document whose error count shows the change (so a stale or
    unchanged publish is never taken for the answer)."""
    from urllib.parse import unquote  # noqa: PLC0415
    text = src.read_text(encoding="utf-8-sig")
    uri = src.resolve().as_uri()
    other_docs: set[str] = set()  # publishes for other files (included modules), counted only

    def same_doc(m: dict) -> bool:
        if m.get("method") != "textDocument/publishDiagnostics":
            return False
        if unquote(m["params"]["uri"]).lower() == unquote(uri).lower():
            return True
        other_docs.add(unquote(m["params"]["uri"]).lower())
        return False

    rpc = None
    try:
        t_start = time.perf_counter_ns()
        rpc = Rpc(argv, "lsp", cwd=src.parent)
        rpc.request("initialize", {"processId": None, "rootUri": src.parent.resolve().as_uri(),
                                   "capabilities": {"textDocument": {"publishDiagnostics": {"versionSupport": True}}},
                                   "initializationOptions": init_options or {}})
        rpc.notify("initialized", {})
        t0 = rpc.notify("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": lang_id,
                                                                    "version": 1, "text": text}})
        t1, first = rpc.wait_for(same_doc, timeout=120)
        open_ms, spawn_to_diag = (t1 - t0) / 1e6, (t1 - t_start) / 1e6
        time.sleep(1.0)  # let any follow-up publishes for the open arrive
        rpc.drain()
        base = _errors(first)
        if criterion == "errors" and base > 0:
            # A server may report one syntax error at a time (wright-lsp does), so with an error already in
            # the file the count need not change. Fall back to the first publish for the edited version,
            # which is exact when the server sends versions; without them there is no sound signal.
            if "version" not in first["params"]:
                raise RuntimeError(f"opened file already has {base} error(s) and the server sends no "
                                   "document versions, so an edit's diagnostics cannot be identified")
            criterion = "version"
        broken, fixed = [], []
        for v in range(2, edits + 2):
            bad = v % 2 == 0
            new = text + BROKEN[lang_id] if bad else text
            want = ((lambda n: True) if criterion in ("next", "version")
                    else (lambda n: n > base) if bad else (lambda n: n <= base))
            rpc.drain()
            t0 = rpc.notify("textDocument/didChange", {"textDocument": {"uri": uri, "version": v},
                                                        "contentChanges": [{"text": new}]})
            if criterion == "version":
                def ok(m, v=v):
                    return same_doc(m) and m["params"].get("version", -1) >= v
            else:
                def ok(m, v=v, want=want):
                    return same_doc(m) and m["params"].get("version", v) >= v and want(_errors(m))
            t1, _ = rpc.wait_for(ok, timeout=60)
            (broken if bad else fixed).append((t1 - t0) / 1e6)
            time.sleep(0.3)  # an editor's pause between edits; keeps debounces from merging edits
        sink.put(kind="lsp", cfg=label, wl=wl or src.parent.name, file_bytes=len(text.encode()), ok=True,
                 open_ms=open_ms, spawn_to_first_diag_ms=spawn_to_diag, open_errors=base,
                 edit_ms=broken + fixed, break_ms=broken, fix_ms=fixed,
                 init_options=init_options or {}, criterion=criterion, peak_ws=peak_ws(rpc.p._handle))  # type: ignore[attr-defined]
    except Exception as e:  # "not measured", never a guess
        why = f"{type(e).__name__}: {e}"[:300]
        if other_docs:
            why = (f"no diagnostics for the opened file; diagnostics published for {len(other_docs)} "
                   f"other file(s) of the program ({why})")
        sink.put(kind="lsp", cfg=label, wl=wl or src.parent.name, ok=False, err=why)
    finally:
        if rpc is not None:
            rpc.close()


def phase_dx(pd: Path, args) -> int:
    C.pin_to_p_cores()
    sink = C.Sink(pd / "dx.jsonl")
    hw = {w.name: w for w in W.hand_written()}
    targets = [hw["koth"], hw["rules1000"]]
    biggest = _biggest(pd / "verify.jsonl")
    corpus = {w.name: w for w in W.corpus()}
    # cold `overrust check`
    for w in targets + ([corpus[biggest]] if biggest else []):
        src = w.files.get("ovr") or w.files["opy"]
        for i in range(-3, 25):  # 3 untimed warm-up runs are recorded with i < 0
            r = C.timed([str(T.OVERRUST), "check", str(src), "-q"], src.parent, memory=True)
            sink.put(kind="check", wl=w.name, i=i, ms=r.ms, rc=r.rc, peak_ws=r.peak_ws, peak_job=r.peak_job)
    # MCP request latency (OverRust only)
    for w in targets:
        mcp_latency(sink, w, w.files["ovr"])
    # LSP
    for w in targets:
        lsp_latency(sink, "overrust-lsp", [str(T.OVERRUST), "lsp"], w.files["ovr"], "overrust")
        lsp_latency(sink, "wright-lsp (OverPy language)", [str(T.WRIGHT_LSP)], w.files["opy"], "opy")
        ostw_lsp = T.OSTW_DIR / "Deltinteger.exe"
        lsp_latency(sink, "ostw-langserver", [str(ostw_lsp), "--langserver"], w.files["del"], "ostw", criterion="next")
    if biggest:
        _lsp_big(sink, corpus[biggest])
    sink.close()
    return 0


def _biggest(vf: Path, need: tuple[str, ...] = ("or-opy",)) -> str | None:
    """The largest corpus program (OverPy's elements) that OverPy and every config in `need` compile."""
    if not vf.exists():
        return None
    rows = [json.loads(x) for x in vf.read_text(encoding="utf-8").splitlines()]
    or_ok = set.intersection(*({r["wl"] for r in rows if r["cfg"] == c and r["rc"] == 0} for c in need))
    best, biggest = 0, None
    for r in rows:
        if r["cfg"] == "opy" and r["tier"] == "T4" and r["rc"] == 0 and r["wl"] in or_ok:
            el = (r.get("wsstats") or {}).get("elements") or 0
            if el > best:
                best, biggest = el, r["wl"]
    return biggest


def _lsp_big(sink: C.Sink, w) -> None:
    lsp_latency(sink, "overrust-lsp", [str(T.OVERRUST), "lsp"], w.files["opy"], "opy", wl=w.name)
    lsp_latency(sink, "wright-lsp (OverPy language)", [str(T.WRIGHT_LSP)], w.files["opy"], "opy", wl=w.name)


def phase_dx_lsp(pd: Path, args) -> int:
    """Supplement: the language-server measurement on the largest corpus program only, run after the
    passes once the edit criterion was fixed for files that open with an error (METHODOLOGY 10)."""
    out = pd / "dx-lsp.jsonl"
    if out.exists():
        raise SystemExit(f"{out} exists; raw evidence is never overwritten")
    C.pin_to_p_cores()
    biggest = _biggest(C.EVIDENCE / "pass-A" / "verify.jsonl")
    if not biggest:
        raise SystemExit("pass A's verify.jsonl names no corpus program both compilers compile")
    sink = C.Sink(out)
    sink.put(kind="meta", what="dx-lsp supplement", program=biggest)
    _lsp_big(sink, {w.name: w for w in W.corpus()}[biggest])
    sink.close()
    return 0


def phase_dx_lsp_common(pd: Path, args) -> int:
    """Supplement: both OverPy-language servers on the largest corpus program that OverRust, OverPy
    and WrightKit all compile (baseline section 7), so neither server is timed on a file its
    compiler rejects."""
    out = pd / "dx-lsp-common.jsonl"
    if out.exists():
        raise SystemExit(f"{out} exists; raw evidence is never overwritten")
    C.pin_to_p_cores()
    biggest = _biggest(C.EVIDENCE / "pass-A" / "verify.jsonl", need=("or-opy", "wk-nc"))
    if not biggest:
        raise SystemExit("pass A's verify.jsonl names no corpus program all three compile")
    sink = C.Sink(out)
    sink.put(kind="meta", what="dx-lsp-common supplement", program=biggest)
    _lsp_big(sink, {w.name: w for w in W.corpus()}[biggest])
    sink.close()
    return 0


def phase_dx_lsp_p8(pd: Path, args) -> int:
    """Supplement: the language servers again, after OverRust's incremental-diagnostics change (P8),
    with the published rc.4 and the development build side by side in one run so the two differ
    only in the binary. Same edit method as dx (lsp_latency). Two rounds, the second in reverse
    server order, on the two hand-written workloads and the largest corpus program all three
    compilers compile."""
    out = pd / "dx-lsp-p8.jsonl"
    if out.exists():
        raise SystemExit(f"{out} exists; raw evidence is never overwritten")
    C.pin_to_p_cores()
    biggest = _biggest(C.EVIDENCE / "pass-A" / "verify.jsonl", need=("or-opy", "wk-nc"))
    if not biggest:
        raise SystemExit("pass A's verify.jsonl names no corpus program all three compile")
    sink = C.Sink(out)
    sink.put(kind="meta", what="dx-lsp-p8 supplement", program=biggest,
             overrust_rc4=str(T.OVERRUST), overrust_rc4_sha256=C.sha256_file(T.OVERRUST),
             overrust_dev=str(T.OVERRUST_DEV), overrust_dev_sha256=C.sha256_file(T.OVERRUST_DEV),
             overrust_dev_commit="30f8531")
    hw = {w.name: w for w in W.hand_written()}
    big = {w.name: w for w in W.corpus()}[biggest]
    ostw = [str(T.OSTW_DIR / "Deltinteger.exe"), "--langserver"]
    jobs = []
    for w in (hw["koth"], hw["rules1000"]):
        jobs += [("overrust-lsp rc.4", [str(T.OVERRUST), "lsp"], w.files["ovr"], "overrust", "errors", w.name),
                 ("overrust-lsp P8", [str(T.OVERRUST_DEV), "lsp"], w.files["ovr"], "overrust", "errors", w.name),
                 ("wright-lsp (OverPy language)", [str(T.WRIGHT_LSP)], w.files["opy"], "opy", "errors", w.name),
                 ("ostw-langserver", ostw, w.files["del"], "ostw", "next", w.name)]
    jobs += [("overrust-lsp rc.4", [str(T.OVERRUST), "lsp"], big.files["opy"], "opy", "errors", big.name),
             ("overrust-lsp P8", [str(T.OVERRUST_DEV), "lsp"], big.files["opy"], "opy", "errors", big.name),
             ("wright-lsp (OverPy language)", [str(T.WRIGHT_LSP)], big.files["opy"], "opy", "errors", big.name)]
    for rnd, order in enumerate((jobs, list(reversed(jobs)))):
        sink.put(kind="meta", what="round", round=rnd)
        for label, argv, src, lang, crit, wl in order:
            lsp_latency(sink, label, argv, src, lang, criterion=crit, wl=wl)
            print(f"round {rnd}: {label} on {wl}", flush=True)
    sink.close()
    return 0


def main(pd: Path, args) -> int:
    return {"warm": phase_warm, "dx": phase_dx, "dx-lsp": phase_dx_lsp,
            "dx-lsp-common": phase_dx_lsp_common, "dx-lsp-p8": phase_dx_lsp_p8}[args.phase](pd, args)
