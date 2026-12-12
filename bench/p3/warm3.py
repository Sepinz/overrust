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

    def close(self):
        try:
            self.p.stdin.close()
        except OSError:
            pass
        try:
            self.p.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.p.kill()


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
    samples = [rpc.request("tools/call", {"name": "overrust_compile", "arguments": {"path": str(src)}})[0]
               for _ in range(runs)]
    sink.put(kind="mcp", cfg="or-mcp", wl=w.name, ms=samples,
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
        top = next((x for x in sp if x["name"] == "compile" and x["parent"] is None), None)
        outer = next((x for x in sp if x["name"] == "provider.compile" and x["parent"] == (top or {}).get("id")), None)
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

def lsp_latency(sink: C.Sink, label: str, argv: list[str], src: Path, lang_id: str, edits: int = 30,
                init_options: dict | None = None) -> None:
    text = src.read_text(encoding="utf-8-sig")
    m = re.search(r"(?<![\w.])(\d+)(?![\w.])", text[len(text) // 2:])
    if not m:
        sink.put(kind="lsp", cfg=label, wl=src.parent.name, ok=False, err="no numeric literal to edit")
        return
    pos = len(text) // 2 + m.start(1)
    uri = src.resolve().as_uri()
    try:
        t_start = time.perf_counter_ns()
        rpc = Rpc(argv, "lsp", cwd=src.parent)
        _, init = rpc.request("initialize", {"processId": None, "rootUri": src.parent.resolve().as_uri(),
                                             "capabilities": {"textDocument": {"publishDiagnostics": {}}},
                                             "initializationOptions": init_options or {}})
        rpc.notify("initialized", {})
        t0 = rpc.notify("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": lang_id,
                                                                    "version": 1, "text": text}})
        diag = lambda msg: msg.get("method") == "textDocument/publishDiagnostics" and \
            msg["params"]["uri"].lower() == uri.lower()  # noqa: E731
        t1, _ = rpc.wait_for(diag)
        open_ms, spawn_to_diag = (t1 - t0) / 1e6, (t1 - t_start) / 1e6
        samples = []
        rng = random.Random(1)
        for v in range(2, edits + 2):
            new = text[:pos] + str(rng.randint(10, 99)) + text[pos + len(m.group(1)):]
            t0 = rpc.notify("textDocument/didChange", {"textDocument": {"uri": uri, "version": v},
                                                        "contentChanges": [{"text": new}]})
            t1, _ = rpc.wait_for(diag)
            samples.append((t1 - t0) / 1e6)
        sink.put(kind="lsp", cfg=label, wl=src.parent.name, file_bytes=len(text.encode()), ok=True,
                 open_ms=open_ms, spawn_to_first_diag_ms=spawn_to_diag, edit_ms=samples,
                 peak_ws=peak_ws(rpc.p._handle))  # type: ignore[attr-defined]
        rpc.close()
    except Exception as e:  # "not measured", never a guess
        sink.put(kind="lsp", cfg=label, wl=src.parent.name, ok=False, err=str(e)[:300])


def phase_dx(pd: Path, args) -> int:
    C.pin_to_p_cores()
    sink = C.Sink(pd / "dx.jsonl")
    hw = {w.name: w for w in W.hand_written()}
    targets = [hw["koth"], hw["rules1000"]]
    biggest = None
    vf = pd / "verify.jsonl"
    if vf.exists():
        best = 0
        for line in vf.read_text(encoding="utf-8").splitlines():
            r = json.loads(line)
            if r["cfg"] == "opy" and r["tier"] == "T4" and r["rc"] == 0:
                el = (r.get("wsstats") or {}).get("elements") or 0
                if el > best:
                    best, biggest = el, r["wl"]
    corpus = {w.name: w for w in W.corpus()}
    # cold `overrust check`
    for w in targets + ([corpus[biggest]] if biggest else []):
        src = w.files.get("ovr") or w.files["opy"]
        for i in range(25):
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
        lsp_latency(sink, "ostw-langserver", [str(ostw_lsp), "--langserver"], w.files["del"], "ostw")
    if biggest:
        w = corpus[biggest]
        lsp_latency(sink, "overrust-lsp", [str(T.OVERRUST), "lsp"], w.files["opy"], "opy")
        lsp_latency(sink, "wright-lsp (OverPy language)", [str(T.WRIGHT_LSP)], w.files["opy"], "opy")
    sink.close()
    return 0


def main(pd: Path, args) -> int:
    return phase_warm(pd, args) if args.phase == "warm" else phase_dx(pd, args)
