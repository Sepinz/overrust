#!/usr/bin/env python3
"""Optimisation-opportunity study on rc.5 (docs/research/phase3/opportunities-rc5.md).

For every program of a set, with the RELEASED compiler (`--overrust`):

* `stats --json` (elements, variables, subroutines) and `cost --json` (work,
  registered units: action + 0.25 x (value + condition value), on-change-strict,
  summed over skirmish, full and brawl) under several configurations;
* for OverRust sources, `stats --variables --by-function --json` (categories,
  inlined function copies);
* the default build's Workshop text goes through `opt_study census` (counts
  only) and `opt_study proto VARIANT` (the study's prototypes); the released
  tools measure the rewritten text as written, against the unchanged text
  round-tripped the same way, and `simulate --json` in five worlds checks that
  behaviour is the same (effects, stop reason, final variables except the ones
  a prototype removed).

The licensed corpus is a black box: files are passed by path, compiled text
goes to a scratch folder that only the tools read and that is deleted
afterwards, and only numbers are kept. Per-program results go to `--out`
(outside the repository); `report.py` aggregates them.

  python -I measure.py --overrust RC5 --study OPT_STUDY_EXE --out FILE
                       --scratch DIR [--sets public,workloads,corpus] [-j 4]
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
BENCH_HOME = Path(os.environ.get("BENCH_HOME", "C:/Projects/OverRust-bench/bench"))
TIMEOUT = 600
# `--fitted`: also the fitted price table's load (experimental, secondary).
FITTED = False

CONFIGS = {
    "default": [],
    "size": ["--goal", "size"],
    "outline": ["--experimental", "outline"],  # default goal + outline (F7)
    "size-forms": ["--goal", "size", "--experimental", "const-forms,skip-if,pack-strings"],
    "speed": ["--goal", "speed"],
    "cond-order": ["--experimental", "condition-order"],
    "noopt": ["--no-opt"],
    **{f"off-{x}": [f"--no-opt={x}"] for x in ("fold", "long-strings", "inline-locals", "living-players",
                                                 "loop-builtins", "hoist")},
}
PROTOS = ["dead-vars", "dead-vars-chase", "zero-vars", "const-globals", "const-globals-all", "const-settings",
          "dead-vars+zero-vars+const-globals", "inline-subs"]
WORLDS = ["default", "duel", "skirmish", "full", "brawl"]


def public_files() -> dict[str, Path]:
    pats = ["examples/*.ovr", "examples/*/main.ovr", "verify/*.ovr", "verify/*.opy",
            "verify/lib/**/*.ovr", "crates/overrust-compiler/tests/behaviour/*.ovr",
            "crates/overrust-compiler/tests/cases/*.ovr", "crates/overrust-compiler/tests/overpy/*.opy",
            "bench/modes/koth/*.ovr", "bench/size-examples/*.ovr", "docs/rfcs/sketches/*/src/main.ovr",
            "docs/rfcs/sketches/*/main.ovr", "docs/std/*.ovr"]
    out = {}
    for pat in pats:
        for f in sorted(ROOT.glob(pat)):
            out["pub:" + f.relative_to(ROOT).as_posix()] = f
    return out


def workload_files() -> dict[str, Path]:
    src = BENCH_HOME / "p3" / "gen" / "src"
    return {"wl:" + d.name: d / "main.ovr" for d in sorted(src.iterdir())
            if d.is_dir() and d.name != "empty" and (d / "main.ovr").exists()}


def corpus_files() -> dict[str, Path]:
    """As the benchmark harness selects them; names are opaque hashes."""
    sys.path.insert(0, str(BENCH_HOME))
    os.environ.setdefault("OVERRUST_BENCH_HOME", str(BENCH_HOME))
    sys.dont_write_bytecode = True
    import opy_corpus  # noqa: PLC0415
    root = BENCH_HOME / "competitors" / "opy-corpus"
    out, seen = {}, set()
    for proj in sorted(p for p in root.iterdir() if p.is_dir() and p.name != "Zezombye__overpy"):
        for f in opy_corpus.main_files(proj):
            if ".__p3" in f.name:
                continue
            digest = hashlib.sha256(f.read_bytes()).hexdigest()
            if digest in seen:
                continue
            seen.add(digest)
            rel = f.relative_to(root).as_posix()
            out["c" + hashlib.sha1(rel.encode()).hexdigest()[:8]] = f
    return out


def run(argv: list[str], cwd: Path | None = None):
    try:
        r = subprocess.run(argv, capture_output=True, text=True, encoding="utf-8", errors="replace",
                           timeout=TIMEOUT, cwd=cwd)
    except subprocess.TimeoutExpired:
        return None
    return r


def stats(exe: str, f: Path, flags: list[str], extra=()):
    r = run([exe, "stats", str(f), "-q", "--json", *flags, *extra], cwd=f.parent)
    if r is None or r.returncode != 0:
        return None
    try:
        return json.loads(r.stdout)
    except json.JSONDecodeError:
        return None


def work(exe: str, f: Path, flags: list[str]):
    prices = ["--prices", "fitted-2026-12-13"] if FITTED else []
    r = run([exe, "cost", str(f), "-q", "--json", *flags, *prices], cwd=f.parent)
    if r is None or r.returncode != 0:
        return None
    try:
        j = json.loads(r.stdout)
    except json.JSONDecodeError:
        return None
    a = v = cv = cc = calls = load = 0.0
    clipped = False
    for s in j["scenarios"]:
        if (s.get("clipped") or {}).get("clipped"):
            clipped = True
            continue
        w = (s.get("per_second") or {}).get("on-change-strict")
        if not w:
            clipped = True
            continue
        a += w["action"]; v += w["value"]; cv += w["condition_value"]; cc += w["condition_check"]
        calls += w["call_subroutine"]
        if FITTED:
            m = ((s.get("load_estimate") or {}).get("models") or {}).get("on-change-strict") or {}
            load += m.get("load") or 0.0
    return {"fitted_load": load if FITTED else None,"action": a, "value": v, "cond_value": cv, "cond_check": cc, "calls": calls,
            "units": a + 0.25 * (v + cv), "clipped": clipped}


def summary(j):
    if j is None:
        return None
    v = j.get("variables", {})
    sub = j.get("subroutines", {})
    el = j["elements"]
    return {"elements": el["total"] if isinstance(el, dict) else el,
            "globals": v.get("global", {}).get("total"), "players": v.get("player", {}).get("total"),
            "subs": sub.get("used", sub.get("declared"))}


def sim(exe: str, f: Path, world: str):
    argv = [exe, "simulate", str(f), "--json", "-q"]
    if world != "default":
        argv += ["--scenario", world]
    r = run(argv)
    if r is None or r.returncode != 0:
        return None
    try:
        j = json.loads(r.stdout)
    except json.JSONDecodeError:
        return None
    eff = [(e["tick"], e["action"], json.dumps(e["args"], sort_keys=True)) for e in j["effects"]]
    g = {x["name"]: json.dumps(x["value"], sort_keys=True) for x in j["globals"]}
    pv = {(p["player"], x["name"]): json.dumps(x["value"], sort_keys=True)
          for p in j["player_variables"] for x in p["variables"]}
    # The stop's `source` names the file and line, which differ between two
    # texts of one program: compare the reason and the tick.
    st = j["stop"] and [j["stop"].get("reason"), j["stop"].get("tick")]
    return {"stop": json.dumps(st), "effects": eff, "effects_total": j["effects_total"],
            "g": g, "p": pv, "clipped": bool((j.get("clipped") or {}).get("clipped"))}


def same(a, b) -> bool:
    if a is None or b is None:
        return False
    if a["stop"] != b["stop"] or a["effects"] != b["effects"] or a["effects_total"] != b["effects_total"]:
        return False
    # Variables a prototype removed are absent from b: compare the common ones,
    # and b must not gain one.
    if set(b["g"]) - set(a["g"]) or set(b["p"]) - set(a["p"]):
        return False
    return all(a["g"][k] == v for k, v in b["g"].items()) and all(a["p"][k] == v for k, v in b["p"].items())


def one(key: str, f: Path, a, scratch: Path) -> dict:
    exe, study = a.overrust, a.study
    d: dict = {"set": key.split(":")[0] if ":" in key else "corpus"}
    for name, flags in CONFIGS.items():
        if name not in a.configs.split(","):
            continue
        d[name] = {"stats": summary(stats(exe, f, flags)), "work": work(exe, f, flags) if a.work else None}
    if f.suffix == ".ovr":
        j = stats(exe, f, [], ("--variables", "--by-function", "--top", "0"))
        if j:
            d["variables"] = j.get("variables")
            bf = j.get("by_function") or {}
            rows = bf.get("functions") or []
            inl = [r for r in rows if isinstance(r, dict) and r.get("kind") not in ("rule",)]
            d["by_function"] = [{"kind": r.get("kind"), "own": r.get("own"), "total": r.get("total"),
                                 "calls": r.get("calls"), "std": bool(r.get("package"))
                                 or str(r.get("at", "")).startswith("std")}
                                for r in inl]
            d["glue"] = bf.get("glue")
    if not a.protos:
        return d
    tag = hashlib.sha1(key.encode()).hexdigest()[:12]
    w = scratch / tag
    w.mkdir(parents=True, exist_ok=True)
    try:
        ow = w / "default.ow"
        r = run([exe, "compile", str(f), "-q", "-o", str(ow), *CONFIGS[a.base]], cwd=f.parent)
        if r is None or r.returncode != 0 or not ow.exists():
            return d
        c = run([study, "census", str(ow)])
        if c and c.returncode == 0:
            d["census"] = json.loads(c.stdout)
        base = w / "rt.ow"
        if run([study, "proto", "roundtrip", str(ow), str(base)]).returncode != 0:
            return d
        d["roundtrip_identical"] = ow.read_bytes() == base.read_bytes()
        d["proto"] = {"roundtrip": {"stats": summary(stats(exe, base, [])),
                                    "work": work(exe, base, []) if a.work else None}}
        base_sims = None
        for v in (a.only_protos.split(",") if a.only_protos else PROTOS):
            out = w / (v.replace("+", "_") + ".ow")
            r = run([study, "proto", v, str(base), str(out)])
            if r is None or r.returncode != 0:
                d["proto"][v] = None
                continue
            rep = json.loads(r.stdout)
            e = {"rep": rep}
            if rep:
                e["stats"] = summary(stats(exe, out, []))
                e["work"] = work(exe, out, []) if a.work else None
                if a.behaviour:
                    if base_sims is None:
                        base_sims = {x: sim(exe, base, x) for x in WORLDS}
                    res = {x: same(base_sims[x], sim(exe, out, x)) for x in WORLDS}
                    e["same"] = all(res.values())
                    e["differs_in"] = [x for x, ok in res.items() if not ok]
            d["proto"][v] = e
    finally:
        shutil.rmtree(w, ignore_errors=True)
    return d


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--overrust", required=True)
    ap.add_argument("--study", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--scratch", required=True)
    ap.add_argument("--sets", default="public,workloads,corpus")
    ap.add_argument("--fitted", action="store_true", help="add the fitted table's load (secondary)")
    ap.add_argument("--no-work", dest="work", action="store_false")
    ap.add_argument("--no-behaviour", dest="behaviour", action="store_false")
    ap.add_argument("--base", default="default", help="configuration whose output the prototypes rewrite")
    ap.add_argument("--protos", dest="only_protos", default="", help="comma-separated prototype variants")
    ap.add_argument("--no-protos", dest="protos", action="store_false")
    ap.add_argument("--configs", default="default,size,outline,size-forms,speed,cond-order", help="configurations measured from source")
    ap.add_argument("--only", default="", help="substring filter on keys (testing)")
    ap.add_argument("-j", type=int, default=4)
    a = ap.parse_args()
    global FITTED
    FITTED = a.fitted
    a.overrust = str(Path(a.overrust).resolve())
    a.study = str(Path(a.study).resolve())
    progs: dict[str, Path] = {}
    for s in a.sets.split(","):
        progs.update({"public": public_files, "workloads": workload_files, "corpus": corpus_files}[s]())
    progs = {k: v for k, v in progs.items() if a.only in k}
    scratch = Path(a.scratch)
    result = {}
    out = Path(a.out)
    with ThreadPoolExecutor(a.j) as ex:
        futs = {k: ex.submit(one, k, f, a, scratch) for k, f in progs.items()}
        for n, (k, fu) in enumerate(futs.items(), 1):
            try:
                result[k] = fu.result()
            except Exception as e:  # noqa: BLE001
                result[k] = {"error": type(e).__name__}
            if n % 10 == 0:
                out.write_text(json.dumps(result), encoding="utf-8")
                print(f"{n}/{len(progs)}", file=sys.stderr, flush=True)
    out.write_text(json.dumps(result), encoding="utf-8")
    shutil.rmtree(scratch, ignore_errors=True)
    print(f"{len(result)} programs", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
