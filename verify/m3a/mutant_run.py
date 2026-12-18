"""Run mutant_cases.py against one compiler and judge each case's expectation (see that file).

    python -I mutant_run.py --overrust BIN --out DIR [--only a,b]
Exit 1 if any case fails (the compiler under test would be killed by it).
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import budget as B  # noqa: E402
import mutant_cases as M  # noqa: E402


def judge(row, exp):
    why = []
    g = row["goals"]
    if any("error" in v for v in g.values()):
        return ["compile error: " + str({k: v.get("error", "")[:200] for k, v in g.items()})]
    if row.get("compare") != "same":
        why.append("behaviour differs: " + str(row.get("compare"))[:200])
    b = row.get("budget")
    if b and b["over_in_window"]:
        why.append(f"over the cap in the window: {b['w_size_60']} > {b['cap_60']}")
    subs = g["size"].get("subroutines")
    if "subs_eq" in exp and subs != exp["subs_eq"]:
        why.append(f"size build uses {subs} subroutines, expected {exp['subs_eq']}")
    if "subs_gt" in exp and not (subs or 0) > exp["subs_gt"]:
        why.append(f"size build uses {subs} subroutines, expected more than {exp['subs_gt']}")
    if "no_call" in exp:
        text = (Path(row["dir"]) / "size.ow").read_text(encoding="utf-8")
        if f"Call Subroutine({exp['no_call']}" in text:
            why.append(f"size build calls a subroutine {exp['no_call']}")
    return why


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("--overrust", required=True)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--only", default="")
    a = ap.parse_args(argv)
    todo = M.cases()
    if a.only:
        todo = {k: v for k, v in todo.items() if k in a.only.split(",")}
    bad = 0
    res = []
    for name, (kind, text, exp) in todo.items():
        row = B.one(a.overrust, name, kind, text, a.out, 120, 900)
        row["dir"] = str(a.out / name)
        why = judge(row, exp)
        bad += bool(why)
        b = row.get("budget", {})
        print(f"{name}: {'FAIL ' + '; '.join(why) if why else 'ok'} | subs {row['goals'].get('size', {}).get('subroutines')} "
              f"W60 {b.get('w_ref_60')}->{b.get('w_size_60')} cap {b.get('cap_60')}", flush=True)
        res.append({"case": name, "why": why, "row": row})
    a.out.mkdir(parents=True, exist_ok=True)
    (a.out / "verdicts.json").write_text(json.dumps(res, indent=1), encoding="utf-8")
    print(f"{len(todo)} cases, {bad} fail")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
