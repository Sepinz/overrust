#!/usr/bin/env python3
"""Part B steps 2-4 of bench/p3/m1/PLAN.md: the M1 build against rc.4 (untimed).

  python bench/p3/m1/qualify.py --m1 C:/OverRust-durable/bench-tools/overrust-m1-<commit>.exe

For the hand-written workloads and the development corpus (black box), and for every OverRust
configuration, the script compiles each program with rc.4 and with M1. It then records:
- the exit codes;
- whether the two outputs are byte-identical;
- the elements (rc.4's `stats` on each output, the baseline's wsstats measure);
- for outputs that differ, `compare RC4_OUT M1_OUT` with rc.4's simulator.

Per-program rows go to evidence. Only aggregates and diagnostic codes are printed.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import common as C  # noqa: E402
import tools3 as T  # noqa: E402
import workloads3 as W  # noqa: E402

RC4 = T.OVERRUST
OR_CFGS = ["or", "or-size", "or-port", "or-opy", "or-opy-size", "or-noopt", "or-opy-noopt"]
CODE = re.compile(r"\b(?:error|warning)\[([A-Z]?\d+)\]|\b([EW]\d{4})\b")


def run(argv: list[str], cwd: Path, dest: Path) -> tuple[object, str]:
    with open(dest, "wb") as f:
        try:
            r = subprocess.run(argv, cwd=cwd, stdin=subprocess.DEVNULL, stdout=f, stderr=subprocess.PIPE,
                               timeout=600)
            return r.returncode, r.stderr.decode("utf-8", "replace")
        except subprocess.TimeoutExpired:
            return "timeout", ""


def elements(ow: Path) -> int | None:
    r = subprocess.run([str(RC4), "stats", str(ow), "-q"], capture_output=True, text=True, encoding="utf-8",
                       errors="replace", timeout=600)
    m = re.search(r"^elements\s+(\d+)", r.stdout, re.M)
    return int(m.group(1)) if (r.returncode == 0 and m) else None


def compare(a: Path, b: Path) -> tuple[bool, str]:
    r = subprocess.run([str(RC4), "compare", str(a), str(b), "--seconds", "20"], capture_output=True, text=True,
                       encoding="utf-8", errors="replace", timeout=1800)
    first = ((r.stdout + r.stderr).strip().splitlines() or [""])[0]
    return r.returncode == 0 and first.startswith("same behaviour"), C.redact(first)[:200]


def codes(err: str) -> list[str]:
    return sorted({a or b for a, b in CODE.findall(err)})


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--m1", required=True, type=Path)
    a = ap.parse_args()
    tag = a.m1.stem.replace("overrust-", "")
    ev = C.EVIDENCE / f"pass-{tag}"
    if (ev / "qual.jsonl").exists():
        raise SystemExit("qual.jsonl exists; refusing to mix runs")
    wls = [(w, "hand") for w in W.hand_written()] + [(w, "corpus") for w in W.corpus()]
    rows = []
    for w, kind in wls:
        for cid in OR_CFGS:
            cfg = {**T.CONFIGS, **T.NOOPT}[cid]
            src = w.source(cfg.ext, cfg.variant)
            if src is None:
                continue
            outs = {}
            for build, exe in (("rc4", RC4), ("m1", a.m1)):
                dest = ev / "outputs" / build / cid / f"{w.name}.ow"
                dest.parent.mkdir(parents=True, exist_ok=True)
                argv = [str(exe)] + cfg.argv(src)[1:]
                rc, err = run(argv, src.parent, dest)
                outs[build] = {"rc": rc, "path": dest, "codes": codes(err),
                               "sha": hashlib.sha256(dest.read_bytes()).hexdigest()}
            r4, m1 = outs["rc4"], outs["m1"]
            row = {"wl": w.name, "kind": kind, "cfg": cid, "rc_rc4": r4["rc"], "rc_m1": m1["rc"],
                   "codes_rc4": r4["codes"], "codes_m1": m1["codes"]}
            if r4["rc"] == 0 and m1["rc"] == 0:
                row["identical"] = r4["sha"] == m1["sha"]
                row["el_rc4"], row["el_m1"] = elements(r4["path"]), elements(m1["path"])
                if not row["identical"]:
                    row["same"], row["cmp"] = compare(r4["path"], m1["path"])
            rows.append(row)
            print(json.dumps({k: row.get(k) for k in ("wl", "cfg", "rc_rc4", "rc_m1", "identical", "same")}),
                  flush=True) if kind == "hand" else None
    (ev / "qual.jsonl").write_text("\n".join(json.dumps(r) for r in rows) + "\n", encoding="utf-8")
    summary = {}
    for kind in ("hand", "corpus"):
        for cid in OR_CFGS:
            rs = [r for r in rows if r["kind"] == kind and r["cfg"] == cid]
            if not rs:
                continue
            both = [r for r in rs if r["rc_rc4"] == 0 and r["rc_m1"] == 0]
            el = [r for r in both if r.get("el_rc4") and r.get("el_m1")]
            summary[f"{kind}/{cid}"] = {
                "programs": len(rs), "both_ok": len(both),
                "rc4_only": sum(1 for r in rs if r["rc_rc4"] == 0 and r["rc_m1"] != 0),
                "m1_only": sum(1 for r in rs if r["rc_m1"] == 0 and r["rc_rc4"] != 0),
                "identical": sum(1 for r in both if r["identical"]),
                "differ_same": sum(1 for r in both if not r["identical"] and r.get("same")),
                "differ_differs": sum(1 for r in both if not r["identical"] and not r.get("same")),
                "elements_rc4": sum(r["el_rc4"] for r in el), "elements_m1": sum(r["el_m1"] for r in el),
                "m1_codes_where_rc4_ok": dict(Counter(c for r in rs if r["rc_rc4"] == 0 and r["rc_m1"] != 0
                                                      for c in r["codes_m1"])),
            }
    (ev / "qual-summary.json").write_text(json.dumps(summary, indent=1), encoding="utf-8")
    print(json.dumps(summary, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
