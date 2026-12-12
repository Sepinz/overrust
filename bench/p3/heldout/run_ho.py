#!/usr/bin/env python3
"""Run the held-out evaluation HO-1 as registered in PREREG.md.

  python bench/p3/heldout/run_ho.py verify            # compile every cell twice, wsstats
  python bench/p3/heldout/run_ho.py equiv             # behaviour against the reference
  python bench/p3/heldout/run_ho.py time [--rounds 7 --warmup 2]
  python bench/p3/heldout/run_ho.py mem

Writes to C:/OverRust-durable/evidence/phase3-heldout/run/. Reuses the baseline harness
(bench3.py, common.py, tools3.py) so the measurements are the baseline's. Diagnostics are
stored only in the evidence folder; nothing here prints program content.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import bench3 as B  # noqa: E402
import common as C  # noqa: E402
import tools3 as T  # noqa: E402

# HO_SET=2 runs HO-2 (PREREG-HO2.md) with the same code; HO_RUN names the run folder (default
# "run"); HO_OVERRUST is the OverRust that compiles (default rc.4). The simulator that judges
# behaviour stays rc.4's (bench3.compare uses tools3.OVERRUST), the fixed oracle of PREREG.md.
import os  # noqa: E402

SET = os.environ.get("HO_SET", "1")
DOCS = HERE if SET == "1" else HERE.parent / "heldout2"
EVID = Path("C:/OverRust-durable/evidence/phase3-heldout" + ("" if SET == "1" else SET))
RUN = EVID / os.environ.get("HO_RUN", "run")
CLONES = Path("C:/OverRust-durable/heldout" + ("" if SET == "1" else SET) + "/clones")
OVERRUST = Path(os.environ.get("HO_OVERRUST", str(T.OVERRUST)))
CLI = T.OVERPY_DIR / "cli.js"

CONFIGS = {
    "O": {"or-opy": lambda src: [str(OVERRUST), "compile", str(src), "-q"], "opy": T.CONFIGS["opy"].argv,
          "wk-nc": T.CONFIGS["wk-nc"].argv},
    "W": {
        "or-ws": lambda src: [str(OVERRUST), "compile", str(src), "-q"],
        "wk-ws": lambda src: [str(T.WRIGHT), "compile", "--kind", "workshop", str(src), "-o", "-", "--force",
                              "--no-cache", "--color", "never"],
        "opy-rt": None,  # decompile, then compile (below)
    },
}
REF = {"O": "opy", "W": None}  # W: the original text is the reference
CODE = re.compile(r"\b(error\[[A-Z]?\d+\]|[A-Z]\d{4}|unknown-[a-z-]+|[a-z]+-[a-z-]+(?= at=)|Error: [A-Za-z ]{3,40})")


def manifest() -> list[dict]:
    m = json.loads((EVID / "manifest.json").read_text(encoding="utf-8"))
    frozen = (DOCS / "FROZEN.md").read_text(encoding="utf-8")
    h = hashlib.sha256((EVID / "manifest.json").read_bytes()).hexdigest()
    if h not in frozen:
        raise SystemExit("manifest.json does not match the hash in FROZEN.md")
    spent = (DOCS / "SPENT.md").read_text(encoding="utf-8") if (DOCS / "SPENT.md").exists() else ""
    progs = m["programs"]
    for p in progs:
        p["src"] = CLONES / p["repo"].replace("/", "__") / p["path"]
        p["spent"] = p["id"] in spent
        if C.sha256_file(p["src"]) != p["sha256"]:
            raise SystemExit(f"{p['id']}: source hash differs from the manifest")
    return progs


def out(cfg: str, pid: str) -> Path:
    p = RUN / "outputs" / cfg / f"{pid}.ow"
    p.parent.mkdir(parents=True, exist_ok=True)
    return p


def decompiled(p: dict) -> Path:
    d = RUN / "decompiled"
    d.mkdir(parents=True, exist_ok=True)
    return d / f"{p['id']}.opy"


def run_to(argv: list[str], cwd: Path, dest: Path) -> dict:
    with open(dest, "wb") as f:
        try:
            r = subprocess.run(argv, cwd=cwd, stdin=subprocess.DEVNULL, stdout=f, stderr=subprocess.PIPE,
                               timeout=C.TIMEOUT_S)
            rc, err = r.returncode, r.stderr.decode("utf-8", "replace")
        except subprocess.TimeoutExpired:
            rc, err = "timeout", ""
    data = dest.read_bytes()
    return {"rc": rc, "bytes": len(data), "sha": hashlib.sha256(data).hexdigest(), "err": err.strip()[-1500:]}


def produce(stratum: str, cfg: str, p: dict) -> dict:
    src, dest = p["src"], out(cfg, p["id"])
    if cfg == "opy-rt":
        dop = decompiled(p)
        r = subprocess.run(["node", str(CLI), "decompile", "-i", str(src), "-o", str(dop)], cwd=src.parent,
                           capture_output=True, timeout=C.TIMEOUT_S)
        if r.returncode != 0 or not dop.exists() or dop.stat().st_size == 0:
            dest.write_bytes(b"")
            return {"rc": r.returncode or 1, "bytes": 0, "sha": hashlib.sha256(b"").hexdigest(),
                    "err": "decompile: " + r.stderr.decode("utf-8", "replace").strip()[-1400:], "stage": "decompile"}
        return {**run_to(["node", str(CLI), "compile", "-i", str(dop)], dop.parent, dest), "stage": "compile"}
    return run_to(CONFIGS[stratum][cfg](src), src.parent, dest)


def first_code(err: str) -> str:
    m = CODE.search(err or "")
    return m.group(1) if m else ("(no message)" if not (err or "").strip() else "(other)")


def phase_verify(progs: list[dict]) -> None:
    sink = C.Sink(RUN / "verify.jsonl")
    for p in progs:
        st = p["stratum"]
        if st == "W":  # the reference itself, counted the same way
            try:
                ws = C.wsstats.summary(C.wsstats.analyse_file(p["src"]))
            except Exception as e:  # report, never hide
                ws = {"parse_error": str(e)[:300]}
            sink.put(cfg="ref", id=p["id"], stratum=st, rc=0, wsstats=ws)
        for cfg in CONFIGS[st]:
            runs = [produce(st, cfg, p) for _ in range(2)]
            r = runs[0]
            rec = {"cfg": cfg, "id": p["id"], "stratum": st, "rc": r["rc"], "bytes": r["bytes"], "sha": r["sha"],
                   "deterministic": len({x["sha"] for x in runs}) == 1, "stage": r.get("stage"),
                   "err": r["err"] if r["rc"] != 0 or r["bytes"] == 0 else "",
                   "code": first_code(r["err"]) if r["rc"] != 0 or r["bytes"] == 0 else None}
            if r["rc"] == 0 and r["bytes"] > 0:
                try:
                    rec["wsstats"] = C.wsstats.summary(C.wsstats.analyse_file(out(cfg, p["id"])))
                except Exception as e:
                    rec["wsstats"] = {"parse_error": str(e)[:300]}
            rec["ok"] = (r["rc"] == 0 and r["bytes"] > 0 and isinstance((rec.get("wsstats") or {}).get("elements"), int))
            sink.put(**rec)
            print(f"{p['id']} {st} {cfg:7} ok={rec['ok']} code={rec['code']}", flush=True)
    sink.close()


def verified() -> dict:
    v = {}
    for line in (RUN / "verify.jsonl").read_text(encoding="utf-8").splitlines():
        r = json.loads(line)
        v[(r["cfg"], r["id"])] = r
    return v


def phase_equiv(progs: list[dict], seconds: int) -> None:
    v = verified()
    sink = C.Sink(RUN / "equiv.jsonl")
    for p in progs:
        st = p["stratum"]
        if st == "W":
            ref = p["src"]
            control = B.compare(ref, ref, seconds)
            sref = B.simulate(ref, seconds)
            usable = control["same"] and sref["rc"] == 0
            sink.put(cfg="control", id=p["id"], stratum=st, compare=control, sim_rc=sref["rc"], usable=usable)
        else:
            r = v.get(("opy", p["id"]))
            usable = bool(r and r["ok"])
            ref = out("opy", p["id"])
            sref = B.simulate(ref, seconds) if usable else None
        for cfg in CONFIGS[st]:
            if cfg == REF[st]:
                continue
            r = v.get((cfg, p["id"]))
            if not (r and r["ok"]):
                continue
            if not usable:
                sink.put(cfg=cfg, id=p["id"], stratum=st, level="not run", reason="reference unusable")
                continue
            w = type("W", (), {"name": p["id"], "tier": "HO"})()
            c = type("Cfg", (), {"id": cfg})()
            rec = B.equiv_record(w, c, ref, out(cfg, p["id"]), sref)
            rec.pop("wl", None)
            rec.pop("tier", None)
            sink.put(id=p["id"], stratum=st, **rec)
            print(f"{p['id']} {st} {cfg:7} {rec['level']}", flush=True)
    sink.close()


def phase_time(progs: list[dict], rounds: int, warmup: int, memory: bool) -> None:
    v = verified()
    todo = []
    for p in progs:
        st = p["stratum"]
        for cfg in CONFIGS[st]:
            r = v.get((cfg, p["id"]))
            if not (r and r["ok"]):
                continue
            if cfg == "opy-rt":
                dop = decompiled(p)
                todo.append(("opy-decompile", p["id"], ["node", str(CLI), "decompile", "-i", str(p["src"]), "-o",
                             str(RUN / "decompiled-timed.opy")], p["src"].parent, None, None))
                todo.append(("opy-rt-compile", p["id"], ["node", str(CLI), "compile", "-i", str(dop)], dop.parent,
                             None, (cfg, p["id"])))
            else:
                todo.append((cfg, p["id"], CONFIGS[st][cfg](p["src"]), p["src"].parent, None, (cfg, p["id"])))
    exp = {k: r["sha"] for k, r in v.items() if r.get("ok")}
    B._expected_sha = lambda pd: exp  # the held-out verify file has its own shape
    C.pin_to_p_cores()
    if memory:
        sink = C.Sink(RUN / "mem.jsonl")
        for label, pid, argv, cwd, env, key in todo:
            r = C.timed(argv, cwd, memory=True)
            sink.put(cfg=label, id=pid, rc=r.rc, ms=round(r.ms, 3), peak_ws=r.peak_ws, peak_job=r.peak_job,
                     sha_ok=None if key is None else r.sha == exp[key])
        sink.close()
        return
    B.interleaved(RUN, "time", todo, rounds, warmup, seed=20261212, pinned=True)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("phase", choices=["verify", "equiv", "time", "mem"])
    ap.add_argument("--seconds", type=int, default=20)
    ap.add_argument("--rounds", type=int, default=7)
    ap.add_argument("--warmup", type=int, default=2)
    a = ap.parse_args()
    RUN.mkdir(parents=True, exist_ok=True)
    progs = manifest()
    if a.phase in ("verify", "equiv", "mem") and (RUN / f"{a.phase}.jsonl").exists():
        raise SystemExit(f"{a.phase}.jsonl exists; refusing to mix runs")
    {"verify": lambda: phase_verify(progs), "equiv": lambda: phase_equiv(progs, a.seconds),
     "time": lambda: phase_time(progs, a.rounds, a.warmup, False),
     "mem": lambda: phase_time(progs, 1, 0, True)}[a.phase]()
    return 0


if __name__ == "__main__":
    sys.exit(main())
