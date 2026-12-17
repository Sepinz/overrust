"""Run the std qualification checks.

    python -I verify/lib/stdq/run.py all --overrust <exe> --out <dir> [--seed 1]
    python -I verify/lib/stdq/run.py props|limits|interact|identity|budgets ...

Each part writes its programs into --out, runs them with a time limit, and
the whole run writes <out>/report.json (with the binary's sha256). Exit status
is 1 when a regression check fails; probe results (behaviour the docs leave
open) are reported, never failed.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from stdq import budgets, common, gen_limits, gen_props, identity, interact  # noqa: E402


def _case_of(program, test: str, message: str) -> str:
    """Map `first_x == -1 (k != -1)` back to the generated case k."""
    descr = program.cases.get(test, [])
    if "(" in message and "!= -1)" in message:
        try:
            k = int(float(message.rsplit("(", 1)[1].split("!=")[0]))
            return descr[k] if 0 <= k < len(descr) else f"case {k}"
        except ValueError:
            pass
    return ""


def run_props(exe: str, out: Path, seed: int) -> dict:
    report = {}
    for name, make in gen_props.ALL.items():
        prog = make(seed)
        path = common.write_temp(prog.source, prog.name + ".ovr", out / "props")
        run = common.run_tests(exe, path, timeout=120)
        report[name] = {
            "file": str(path), "summary": run.summary,
            "failed": [{"test": r.name, "message": r.message,
                        "case": _case_of(prog, r.name, r.message)} for r in run.failed],
        }
    return report


def run_limits(exe: str, out: Path) -> dict:
    report = {}
    for prog in gen_limits.programs():
        path = common.write_temp(prog.source, prog.name + ".ovr", out / "limits")
        run = common.run_tests(exe, path, timeout=120)
        regress = [r for r in run.results if not r.name.startswith("probe_")]
        report[prog.name] = {
            "file": str(path),
            "regression_failed": [{"test": r.name, "message": r.message} for r in regress
                                  if r.result == "failed"],
            "probes": {r.name: {"holds": r.result == "passed", "message": r.message,
                                "rests_on": sorted({a["id"] for a in r.assumptions})}
                       for r in run.results if r.name.startswith("probe_")},
            "summary": run.summary,
        }
    return report


def failures(report: dict) -> list[str]:
    bad = []
    for name, part in report.get("props", {}).items():
        bad += [f"props/{name}: {f['test']}: {f['message']} {f['case']}" for f in part["failed"]]
    for name, part in report.get("limits", {}).items():
        bad += [f"limits/{name}: {f['test']}: {f['message']}" for f in part["regression_failed"]]
    for part in ("interact", "identity", "budgets"):
        bad += [f"{part}: {x}" for x in report.get(part, {}).get("failures", [])]
    return bad


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("part", choices=["all", "props", "limits", "interact", "identity", "budgets"])
    ap.add_argument("--overrust")
    ap.add_argument("--out", required=True)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--bless-budgets", action="store_true",
                    help="write the measured budgets to budgets.json (review the diff)")
    args = ap.parse_args(argv)
    exe = common.binary(args.overrust)
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    report: dict = {"binary": exe, "binary_sha256": common.sha256_file(exe), "seed": args.seed}
    parts = ["props", "limits", "interact", "identity", "budgets"] if args.part == "all" else [args.part]
    for part in parts:
        print(f"[stdq] {part} ...", flush=True)
        if part == "props":
            report["props"] = run_props(exe, out, args.seed)
        elif part == "limits":
            report["limits"] = run_limits(exe, out)
        elif part == "interact":
            report["interact"] = interact.run(exe, out)
        elif part == "identity":
            report["identity"] = identity.run(exe, out)
        elif part == "budgets":
            report["budgets"] = budgets.run(exe, out, bless=args.bless_budgets)
    bad = failures(report)
    report["regression_failures"] = bad
    (out / "report.json").write_text(json.dumps(report, indent=1, sort_keys=True), encoding="utf-8")
    for line in bad:
        print("FAIL", line)
    for name, part in report.get("limits", {}).items():
        for probe, res in part["probes"].items():
            print(f"PROBE {name}/{probe}: {'holds' if res['holds'] else 'does not hold'}"
                  f"{' ' + res['message'] if res['message'] else ''}")
    print(f"[stdq] {len(bad)} regression failure(s); report {out / 'report.json'}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
