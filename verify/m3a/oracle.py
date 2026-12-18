"""Independent work-budget oracle for `--goal size` over existing program files.

    python -I oracle.py --overrust BIN --out DIR [--long 600] FILE_OR_DIR...

Runs budget.py's measurement on every .ovr/.opy/.ow given (directories are searched): the default goal as
reference, `--goal size` as candidate; work in the budget's window (0-60 s) and after it (60 s to --long),
summed over skirmish, full and brawl and per scenario; whether either build clipped (a clipped run has no
rate); and `compare` of the two builds. Writes results.json and a one-line summary per program. Simulated
work only (registered units), never server load.
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import budget as B  # noqa: E402


def files(args):
    for a in args:
        p = Path(a)
        if p.is_dir():
            yield from sorted(x for x in p.rglob("*") if x.suffix in (".ovr", ".opy", ".ow"))
        elif p.suffix in (".ovr", ".opy", ".ow"):
            yield p


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--overrust", required=True)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--long", type=int, default=600)
    ap.add_argument("--timeout", type=int, default=900)
    ap.add_argument("paths", nargs="+")
    a = ap.parse_args(argv)
    a.out.mkdir(parents=True, exist_ok=True)
    rows, seen = [], set()
    for f in files(a.paths):
        name = f.stem
        while name in seen:
            name += "_"
        seen.add(name)
        row = B.one(a.overrust, name, f.suffix[1:], None, a.out, a.long, a.timeout, src=f)
        row["file"] = str(f)
        rows.append(row)
        g, b = row["goals"], row.get("budget", {})
        err = [k for k, v in g.items() if "error" in v]
        clip = [k for k, v in g.items() if v.get("clipped")]
        print(f"{name}: " + (f"ERROR {err} " if err else "") + (f"CLIPPED {clip} " if clip else "")
              + (f"el {g['default'].get('elements')}->{g['size'].get('elements')} compare {str(row.get('compare'))[:40]} "
                 f"W60 {b['w_ref_60']}->{b['w_size_60']} (cap {b['cap_60']}) late {b['w_ref_late']}->{b['w_size_late']} "
                 f"(cap {b['late_cap']}) OVER window={b['over_in_window']} late={b['over_after_window']} "
                 f"scen={b['scenarios_over']} t_size {g['size'].get('compile_s')} s" if b else ""), flush=True)
        (a.out / "results.json").write_text(json.dumps(rows, indent=1), encoding="utf-8")
    over = [r["file"] for r in rows if r.get("budget", {}).get("over_in_window") or r.get("budget", {}).get("over_after_window")]
    print(f"{len(rows)} programs; over the cap in or after the window: {len(over)}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
