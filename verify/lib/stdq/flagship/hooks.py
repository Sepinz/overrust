"""Harness hooks for qualifying the flagship mode (E1) against its specification.

Ready for when Session 1 has a flagship branch; until then it runs on a
stand-in (examples/koth-std, the mode E1 is to be built on) so the hooks are
exercised. Nothing here reads the mode's source for expected values: they
come from the spec file (flagship/spec.example.json shows the shape).

    python -I verify/lib/stdq/flagship/hooks.py --overrust <exe> --spec <spec.json> --out <dir>

Sections of the report (flagship/PLAN.md says what each is for):
  correctness  the spec's scenario tests appended to the mode, run by `overrust test`
  identity     the mode compiles to the same bytes with and without those tests
  resources    `overrust stats`, against the spec's budgets and the game's limits
  texts/ents   the peak text and entity counts the scenarios read (from their asserts)
  load         `overrust cost` per scenario: the registered work units (primary,
               T1's units) and, separately, the fitted table (experimental)
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from stdq import common  # noqa: E402

GAME_LIMITS = {"elements": 32768, "global_variables": 128, "player_variables": 128, "subroutines": 128}
FITTED = "fitted-2026-12-13"
CONDITION_MODELS = ("on-change-strict", "on-change", "every-tick")


def correctness(exe: str, mode_text: str, spec: dict, base: Path, out: Path) -> dict:
    results = {}
    for scen in spec.get("scenarios", []):
        tests = (base / scen["tests"]).read_text(encoding="utf-8")
        path = common.write_temp(mode_text + "\n" + tests, f"{scen['name']}.ovr", out / "flagship")
        run = common.run_tests(exe, path, timeout=scen.get("timeout", 120))
        results[scen["name"]] = {
            "summary": run.summary,
            "failed": [f"{r.name}: {r.message}" for r in run.failed],
            "rests_on": sorted({f"{a['id']} ({a['evidence']})" for r in run.results for a in r.assumptions
                                if a.get("evidence") in ("unknown", "contradicted", "assumed")}),
            "spec_rows": scen.get("spec_rows", []),
        }
    return results


def identity(exe: str, mode_path: Path, mode_text: str, spec: dict, base: Path, out: Path) -> dict:
    res = {}
    alone = common.compile_text(exe, mode_path)
    for scen in spec.get("scenarios", []):
        path = out / "flagship" / f"{scen['name']}.ovr"
        res[scen["name"]] = common.compile_text(exe, path) == alone
    return res


def resources(exe: str, mode_path: Path, spec: dict) -> dict:
    s = common.stats_json(exe, mode_path)
    got = {
        "elements": s["elements"]["total"],
        "global_variables": s["variables"]["global"]["total"],
        "player_variables": s["variables"]["player"]["total"],
        "subroutines": s["subroutines"]["used"],
        "rules": s["rules"],
        "conditions": s["conditions"],
        "actions": s["actions"],
    }
    budget = spec.get("budgets", {})
    over = [f"{k} {got[k]} over the spec's {v}" for k, v in budget.items() if k in got and got[k] > v]
    over += [f"{k} {got[k]} over the game's {v}" for k, v in GAME_LIMITS.items() if got[k] > v]
    return {"measured": got, "budget": budget, "over": over,
            "heaviest_rules": s.get("heaviest_rules", [])[:5]}


def load(exe: str, mode_path: Path, spec: dict) -> dict:
    """Registered units first (primary); the fitted table apart (secondary,
    experimental, not validated on independent data: owner decision 2026-12-13)."""
    cfg = spec.get("load", {})
    seconds = cfg.get("seconds", 60)
    out: dict = {"registered": {}, "fitted_experimental": {}}
    for scenario in cfg.get("scenarios", ["skirmish", "full"]):
        reg = common.cost_json(exe, mode_path, scenario, seconds, timeout=600)
        sc = reg["scenarios"][0]
        per = sc["per_second"]
        out["registered"][scenario] = {
            "per_second": per,
            # the simulator's documented provisional unit: an action 1, a value 0.25
            "work_units_per_second": {m: round(per[m]["action"] + 0.25 * per[m]["value"], 2)
                                      for m in CONDITION_MODELS if m in per},
            "peak": sc["peak"],
            "clipped": sc["clipped"]["clipped"],
            "budget": cfg.get("work_units_per_second_max", {}).get(scenario),
        }
        fit = common.cost_json(exe, mode_path, scenario, seconds, prices=FITTED, timeout=600)
        fsc = fit["scenarios"][0].get("load_estimate") or {}
        out["fitted_experimental"][scenario] = {
            "table": (fit.get("load_estimate") or {}).get("version"),
            "validated": (fit.get("load_estimate") or {}).get("validated"),
            "models": {m: {k: v.get(k) for k in ("load", "low", "high", "bound_low", "bound_high")}
                       for m, v in (fsc.get("models") or {}).items()},
            "not_priced": [c["class"] for c in (fit.get("load_estimate") or {}).get("not_priced", [])],
        }
    over = []
    for scenario, r in out["registered"].items():
        cap = r["budget"]
        if cap is not None and r["work_units_per_second"].get("on-change-strict", 0) > cap:
            over.append(f"{scenario}: {r['work_units_per_second']['on-change-strict']} work units/s over {cap}")
    out["over"] = over
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--overrust")
    ap.add_argument("--spec", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--skip-load", action="store_true")
    args = ap.parse_args(argv)
    exe = common.binary(args.overrust)
    spec_path = Path(args.spec).resolve()
    spec = json.loads(spec_path.read_text(encoding="utf-8"))
    base = spec_path.parent
    mode_path = (base / spec["mode"]).resolve()
    mode_text = mode_path.read_text(encoding="utf-8")
    out = Path(args.out)
    report = {"binary_sha256": common.sha256_file(exe), "mode": str(mode_path),
              "mode_sha256": common.sha256_file(mode_path), "spec": spec.get("name")}
    report["correctness"] = correctness(exe, mode_text, spec, base, out)
    report["identity"] = identity(exe, mode_path, mode_text, spec, base, out)
    report["resources"] = resources(exe, mode_path, spec)
    if not args.skip_load:
        report["load"] = load(exe, mode_path, spec)
    fails = [f"correctness/{k}: {f}" for k, v in report["correctness"].items() for f in v["failed"]]
    fails += [f"identity/{k}: output changes with its tests" for k, v in report["identity"].items() if not v]
    fails += [f"resources: {x}" for x in report["resources"]["over"]]
    fails += [f"load: {x}" for x in report.get("load", {}).get("over", [])]
    report["failures"] = fails
    out.mkdir(parents=True, exist_ok=True)
    (out / "flagship-report.json").write_text(json.dumps(report, indent=1, sort_keys=True), encoding="utf-8")
    for f in fails:
        print("FAIL", f)
    print(f"[flagship] {len(fails)} failure(s); {out / 'flagship-report.json'}")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
