#!/usr/bin/env python3
"""Part B step 5 of bench/p3/m1/PLAN.md: cold compile time and peak memory, M1 against rc.4,
with the competitors' headline configurations as anchors. The baseline's method is unchanged:
P-core pinned, interleaved, shuffled per round, warm-up rounds, every run's output hash checked.

  python bench/p3/m1/timed.py --m1 EXE time    [--rounds 7 --warmup 2]
  python bench/p3/m1/timed.py --m1 EXE corpus  [--rounds 5 --warmup 1]
  python bench/p3/m1/timed.py --m1 EXE mem     [--rounds 3]

Run only in a quiet window, with Session 1's builds paused.

Expected hashes:
- rc.4 and M1: the outputs from qualify.py (pass-<tag>/outputs/{rc4,m1}/<cfg>/);
- competitors: pass-A's verify.jsonl.
Cells are labelled `rc4:or`, `m1:or`, `opy` and so on.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import random
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import bench3 as B  # noqa: E402
import common as C  # noqa: E402
import tools3 as T  # noqa: E402
import workloads3 as W  # noqa: E402

OR_CFGS = ["or", "or-size", "or-opy"]
ANCHORS = ["opy", "wk-nc", "ostw"]
CORPUS_OR = ["or-opy", "or-opy-size"]
CORPUS_ANCHORS = ["opy", "wk-nc"]


def cells(m1: Path, pd: Path, wls, or_cfgs, anchors) -> list[tuple]:
    base = {}
    for line in (C.EVIDENCE / "pass-A" / "verify.jsonl").read_text(encoding="utf-8").splitlines():
        r = json.loads(line)
        if r["rc"] == 0:
            base[(r["cfg"], r["wl"])] = r["sha"]
    rows, todo = [], []
    for w in wls:
        for cid in or_cfgs:
            cfg = T.CONFIGS[cid]
            src = w.source(cfg.ext, cfg.variant)
            if src is None:
                continue
            for build, exe in (("rc4", T.OVERRUST), ("m1", m1)):
                out = pd / "outputs" / build / cid / f"{w.name}.ow"
                if not out.exists() or out.stat().st_size == 0:
                    continue
                label = f"{build}:{cid}"
                rows.append({"cfg": label, "wl": w.name, "rc": 0, "sha": hashlib.sha256(out.read_bytes()).hexdigest()})
                todo.append((label, w.name, [str(exe)] + cfg.argv(src)[1:], src.parent, None, (label, w.name)))
        for cid in anchors:
            cfg = T.CONFIGS[cid]
            src = w.source(cfg.ext, cfg.variant)
            if src is None or (cid, w.name) not in base:
                continue
            rows.append({"cfg": cid, "wl": w.name, "rc": 0, "sha": base[(cid, w.name)]})
            todo.append((cid, w.name, cfg.argv(src), src.parent, cfg.environ(), (cid, w.name)))
    return rows, todo


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--m1", required=True, type=Path)
    ap.add_argument("phase", choices=["time", "corpus", "mem"])
    ap.add_argument("--rounds", type=int, default=7)
    ap.add_argument("--warmup", type=int, default=2)
    a = ap.parse_args()
    tag = a.m1.stem.replace("overrust-", "")
    src_pd = C.EVIDENCE / f"pass-{tag}"
    pd = C.EVIDENCE / f"pass-{tag}-time"
    pd.mkdir(parents=True, exist_ok=True)
    (pd / "outputs").exists() or (pd / "outputs").symlink_to(src_pd / "outputs", target_is_directory=True) \
        if False else None
    wls = W.corpus() if a.phase == "corpus" else W.hand_written()
    rows, todo = cells(a.m1, src_pd, wls, CORPUS_OR if a.phase == "corpus" else OR_CFGS,
                       CORPUS_ANCHORS if a.phase == "corpus" else ANCHORS)
    vf = pd / "verify.jsonl"
    old = vf.read_text(encoding="utf-8").splitlines() if vf.exists() else []
    vf.write_text("\n".join(old + [json.dumps(r) for r in rows]) + "\n", encoding="utf-8")
    meta = {"m1": str(a.m1), "m1_sha": C.sha256_file(a.m1), "rc4_sha": C.sha256_file(T.OVERRUST)}
    (pd / f"meta-{a.phase}.json").write_text(json.dumps(meta, indent=1), encoding="utf-8")
    C.pin_to_p_cores()
    if a.phase == "mem":
        sink = C.Sink(pd / "mem.jsonl")
        exp = {(r["cfg"], r["wl"]): r["sha"] for r in rows}
        rng = random.Random(20261213)
        for rnd in range(a.rounds):
            rng.shuffle(todo)
            for label, wl, argv, cwd, env, key in todo:
                r = C.timed(argv, cwd, env=env, memory=True)
                sink.put(kind="mem", round=rnd, cfg=label, wl=wl, rc=r.rc, sha_ok=r.sha == exp.get(key),
                         peak_ws=r.peak_ws, peak_job=r.peak_job, ms=round(r.ms, 3))
            print(f"mem round {rnd}: {len(todo)} cells", flush=True)
        sink.close()
        return 0
    B.interleaved(pd, f"time-{a.phase}", todo, a.rounds, a.warmup, seed=20261213, pinned=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
