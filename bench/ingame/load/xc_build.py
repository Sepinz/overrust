"""Build and check the cross-compiler (XC) load pastes for the next sitting.

    python bench/ingame/load/xc_build.py --workloads p05_arrays,c01_identities --copies 4 -o bench/ingame/load/xc

For each hand-written workload (bench/p3/gen/src, our own sources; never corpus programs) and
each pair below, this:
1. compiles both builds with the pinned tools of bench/p3/tools3.py (stdout, saved under out/);
2. merges them with xc.py (renamed, gated, --tick, K copies), keeping each transformed build
   as a standalone part (parts/);
3. checks that the two parts behave the same (`overrust compare`), and stops if not;
4. sizes each part with `overrust cost --json` (work units a second, clipped flag) and stops on
   a clipped run;
5. checks the merged paste (`overrust check`);
6. writes MANIFEST.tsv: every file's sha256 and the checks' results.

Pairs. OverRust against each competitor, from the same source language where one exists:
`or-opy`/`opy` (OverPy), `or-opy`/`wk-nc` (WrightKit, no run cache), `or`/`ostw` (OSTW reads
.del, so OverRust reads its own .ovr port; their equivalence is checked, not assumed), and the
null control `or-opy`/`or-opy` (A/A: identical builds under two labels).

The program list is deliberately small (XC is a pilot): a paste is about 4 minutes in game.
The work figures are the simulator's; the sitting's harness measures the real difference.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
BENCH = HERE.parents[1]
sys.path.insert(0, str(BENCH / "p3"))
import tools3 as T  # noqa: E402

SRC = BENCH / "p3" / "gen" / "src"
PAIRS = [("or-opy", "opy"), ("or-opy", "wk-nc"), ("or", "ostw"), ("or-opy", "or-opy")]
LABEL = {"or-opy": "or", "or": "or", "opy": "opy", "wk-nc": "wk", "ostw": "ostw"}


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def run(argv: list[str], env: dict | None = None, timeout: int = 900) -> subprocess.CompletedProcess:
    return subprocess.run(argv, capture_output=True, text=True, encoding="utf-8", errors="replace",
                          timeout=timeout, env=env)


def compile_with(cfg_id: str, wl: str, out: Path) -> Path:
    cfg = T.CONFIGS[cfg_id]
    src = SRC / wl / f"main.{cfg.ext}"
    if not src.exists():
        raise SystemExit(f"{wl}: no .{cfg.ext} source for {cfg_id}")
    r = run(cfg.argv(src), env=cfg.environ())
    if r.returncode != 0 or "rule" not in r.stdout:
        raise SystemExit(f"{wl}/{cfg_id}: compile failed ({r.returncode}): {r.stderr.strip()[:300]}")
    dst = out / f"{cfg_id}.ow"
    dst.write_text(r.stdout, encoding="utf-8", newline="\n")
    return dst


def work(part: Path) -> dict:
    r = run([str(T.OVERRUST), "cost", str(part), "-q", "--json"])
    if r.returncode != 0:
        raise SystemExit(f"cost failed on {part}: {r.stderr.strip()[:300]}")
    d = json.loads(r.stdout)
    clipped = d.get("clipped")
    if clipped:
        raise SystemExit(f"{part}: the simulator clipped this run; its work is only a lower bound")
    units = 0.0
    for s in d["scenarios"]:
        p = s["per_second"]["on-change-strict"]
        units += p["action"] + 0.25 * (p["value"] + p["condition_value"])
    return {"units_per_s": round(units, 1), "clipped": clipped}


def pair(wl: str, a: str, b: str, copies: int, root: Path, rows: list[dict]) -> None:
    d = root / wl
    out, parts = d / "out", d / "parts"
    out.mkdir(parents=True, exist_ok=True)
    pa, pb = compile_with(a, wl, out), compile_with(b, wl, out)
    la, lb = LABEL[a], LABEL[b] + ("2" if a == b else "")
    name = f"{wl}-{la}-{lb}"
    merged = d / f"XC-{name}.ow"
    r = run([sys.executable, "-I", str(HERE / "xc.py"), "--name", name, "--a", f"{la}={pa}", "--b", f"{lb}={pb}",
             "--copies", str(copies), "--tick", "--emit-parts", str(parts / name), "-o", str(merged)])
    if r.returncode != 0:
        raise SystemExit(f"{name}: xc.py refused: {(r.stderr or r.stdout).strip()[:400]}")
    part_a, part_b = parts / name / f"{la}.ow", parts / name / f"{lb}.ow"
    cmp_ = run([str(T.OVERRUST), "compare", str(part_a), str(part_b), "--seconds", "20"], timeout=1800)
    verdict = ((cmp_.stdout + cmp_.stderr).strip().splitlines() or [""])[0]
    if cmp_.returncode != 0 or not verdict.startswith("same behaviour"):
        raise SystemExit(f"{name}: the two parts do not behave the same: {verdict[:200]}")
    chk = run([str(T.OVERRUST), "check", str(merged)])
    if chk.returncode != 0:
        raise SystemExit(f"{name}: overrust check failed: {(chk.stderr or chk.stdout).strip()[:300]}")
    wa, wb = work(part_a), work(part_b)
    rows.append({"paste": str(merged.relative_to(root)), "sha256": sha(merged), "a": a, "b": b,
                 "out_a_sha256": sha(pa), "out_b_sha256": sha(pb), "copies": copies, "compare": verdict[:80],
                 "a_units_per_s": wa["units_per_s"], "b_units_per_s": wb["units_per_s"],
                 "sim_change": round(wb["units_per_s"] / wa["units_per_s"] - 1, 4) if wa["units_per_s"] else None})
    print(f"{name}: same behaviour; work A {wa['units_per_s']}/s, B {wb['units_per_s']}/s", flush=True)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--workloads", required=True, help="comma-separated names under bench/p3/gen/src")
    ap.add_argument("--copies", type=int, default=1)
    ap.add_argument("--pairs", help="comma-separated A/B config pairs (e.g. or-opy/opy,or-opy/or-opy); default: all four")
    ap.add_argument("-o", "--output", required=True)
    args = ap.parse_args(argv)
    if sha(T.OVERRUST) != T.OVERRUST_SHA:
        raise SystemExit(f"{T.OVERRUST} is not the pinned rc.4 build")
    root = Path(args.output)
    pairs = PAIRS
    if args.pairs:
        pairs = [tuple(x.split("/", 1)) for x in args.pairs.split(",")]
        bad = [x for p in pairs for x in p if x not in LABEL]
        if bad or any(len(p) != 2 for p in pairs):
            raise SystemExit(f"--pairs: unknown configs {bad} (known: {sorted(LABEL)})")
    rows: list[dict] = []
    for wl in args.workloads.split(","):
        if not (SRC / wl).is_dir():
            raise SystemExit(f"{wl}: not a hand-written workload under {SRC}")
        for a, b in pairs:
            pair(wl, a, b, args.copies, root, rows)
    cols = list(rows[0])
    lines = ["\t".join(cols)] + ["\t".join(str(r[c]) for c in cols) for r in rows]
    (root / "MANIFEST.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(rows)} pastes; manifest {root / 'MANIFEST.tsv'}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
