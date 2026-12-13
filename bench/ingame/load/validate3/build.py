"""Third validation set: pastes for the refit `fitted-2026-12-13` revision 2, pre-registered.

    python bench/ingame/load/validate3/build.py --overrust PATH/overrust.exe --commit HASH

Replaces ../validate2/ (never run) after an independent review. Writes `pastes/`, `parts/` (each
experiment's A and B as standalone programs, which `overrust cost --prices fitted-2026-12-13` sizes),
`predictions.json`, `MANIFEST.tsv` and the generated tables of PREDICTIONS.md. Snippets and controls
come from ../validate/build.py, the spawn wait and the work readers from ../validate2/build.py; the
harness is verify/load/harness.py, unedited. `power.py` simulates the decision rules on the result.
Nothing here runs the game.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import math
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent


def load_v2():
    spec = importlib.util.spec_from_file_location("validate_v2", HERE.parent / "validate2" / "build.py")
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


V2 = load_v2()
V = V2.V
from experiments import Codes, Exp, Part, loop_rule, sum_of  # noqa: E402  (V put verify/load on the path)
from gen import RULE_BUDGET, rule_count  # noqa: E402
from harness import Options, plan, program, seconds  # noqa: E402
from wtext import GLOBAL, rule  # noqa: E402

FIT = json.loads((HERE.parent / "fit" / "fit_1213_rev2.json").read_text(encoding="utf-8"))
NAMES, ZERO, N = V2.NAMES, V2.ZERO, V2.N
BETA, SD, COV = FIT["beta"], FIT["sd"], FIT["cov"]
PRICE = dict(zip(NAMES + ZERO, BETA))
T3 = 3.18  # the table's interval: t, 3 degrees of freedom
SESSION_SD = 0.124


def estimate(work: dict, kinds: dict, clamp: bool) -> dict:
    """fitted_1213.rs `estimate` (revision 2) for work a second. A difference B - A is signed: nothing
    is clamped, and an assumed-0 class widens both ways."""
    g = [work.get(n, 0.0) / 1000 for n in NAMES[:5]] + [0.0] * 6
    for k, (made, gone) in kinds.items():
        if k != "bar":
            g[NAMES.index(k)] += made / 1000
            g[5] += (gone - made) / 1000
    load = sum(a * b for a, b in zip(g, BETA))
    wl = wh = 0.0
    for i, c in enumerate(ZERO, N):
        k = work.get(c, 0.0) / 1000
        lo, hi = sorted((k * (BETA[i] - T3 * SD[i]), k * (BETA[i] + T3 * SD[i])))
        wl, wh = wl + min(0.0, lo), wh + max(0.0, hi)
    var = max(0.0, sum(g[i] * g[j] * COV[i][j] for i in range(N) for j in range(N)))
    sd_all = math.sqrt(var + (SESSION_SD * load) ** 2)
    f = (lambda x: max(0.0, x)) if clamp else (lambda x: x)
    out = {"load": load, "low": f(load - T3 * sd_all), "high": load + T3 * sd_all}
    return {**out, "bound_low": f(out["low"] + wl), "bound_high": out["high"] + wh}


# ------------------------------------------------------------------ Y1: entities

EFF_DESTROYS = 48   # of W:eff_dh that find nothing
STANDING = 120      # effects W:stand120 keeps alive (the game allows 128 with beams and icons)


def standing() -> Exp:
    """B holds 120 effects all block; nothing else runs in either arm. `gk` stays the same between two
    B blocks, so the effects stay too; they are made 2 a tick, in the dropped first 4 s."""
    def build(c: Codes, _reps: int) -> Part:
        b = rule("W:stand120 B", GLOBAL, [f"Global.gk == {c.b};"], [
            "Destroy All Effects;", f"For Global Variable(si, 0, {STANDING}, 2);", V.EFF_C, V.EFF_C,
            "Wait(0.016, Ignore Condition);", "End;", f"Wait Until(Global.gk != {c.b}, 99999);",
            "Destroy All Effects;"])
        a = rule("W:stand120 A", GLOBAL, [f"Global.gk == {c.a};"], ["Destroy All Effects;"])
        return Part(rules=[a, b], end=["Destroy All Effects;"], vars=["si"])
    return Exp("W:stand120", "validate3", f"B: {STANDING} effects stand, none made or destroyed   A: none", build,
               lo=1, hi=1)


def entities() -> list[Exp]:
    return [
        V.ab("W:effect4", "B: effect pairs, 4 a tick (the fitted row again, in a new sitting)   A: nothing", [], V2.EFF, 4),
        V.ab("W:effect2", "B: effect pairs, 2 a tick   A: nothing", [], V2.EFF, 2),
        V.ab("W:hud12", "B: HUD text pairs, 12 a tick (beyond the fitted 4 and 9)   A: nothing", [], V2.HUD, 12),
        V.ab("W:mixed", "B: 2 HUD text, 1 in-world text, 1 icon, 1 effect and 1 beam pair, 3 destroys that find "
             "nothing and 240 one-read actions a tick   A: nothing", [], V2.MIXED, 1),
        V.ab("W:eff_dh", f"B: 1 Create Effect + {1 + EFF_DESTROYS} Destroy Effect ({EFF_DESTROYS} of a destroyed "
             "effect)   A: 1 create + 1 destroy", V2.EFF, [V.EFF_C] + [V.EFF_D] * (1 + EFF_DESTROYS), 1),
        standing(),
    ]


# ------------------------------------------------------------------ Y2: conditions and values

CRULES = 40
TERMS = {"W:c_clock": ("Total Time Elapsed", 11), "W:c_global": ("Global.w3", 11),
         "W:c_position": ("Position Of(Host Player)", 7), "W:c_distance": ("Distance Between(Global.p0, Global.p1)", 5)}
NEVER = {"W:c_position": "Vector(0, 0, -9999)"}
SAYS = {"W:c_clock": "11 reads of Total Time Elapsed", "W:c_global": "11 reads of a global written every tick (in A too)",
        "W:c_position": "7 Position Of(Host Player), who stands still",
        "W:c_distance": "5 Distance Between of two globals that never change"}


def condition(id_: str) -> Exp:
    """CRULES rules: a gate, then a long sum that is never true. A closes the gate."""
    term, n = TERMS[id_]

    def build(c: Codes, _reps: int) -> Part:
        cond = f"({sum_of(term, n)}) == {NEVER.get(id_, '-9999')};"
        rules = [rule(f"{id_} {k}", GLOBAL, [f"Global.gk == {c.b};", cond], []) for k in range(CRULES)]
        if id_ == "W:c_global":
            rules += [loop_rule(f"{id_} writer {k}", code, ["Global.w3 += 1;"], 1) for k, code in (("A", c.a), ("B", c.b))]
        return Part(rules=rules, vars=["w3"])
    return Exp(id_, "validate3", f"B: {CRULES} rules, gate open, then a sum of {SAYS[id_]}   A: gate closed", build,
               lo=1, hi=1)


LITERALS = 4000


def conditions() -> list[Exp]:
    return [
        *(condition(i) for i in TERMS),
        V.ab("W:literal", f"B: x = 1, {LITERALS} a tick   A: x = a, {LITERALS} a tick (one literal for one read)",
             ["Global.x = Global.a;"], ["Global.x = 1;"], LITERALS),
        V.ab("W:barhud4", "B: progress bar HUD text pairs, 4 a tick   A: nothing", [], [V2.BAR_H, V2.BAR_HD], 4),
    ]


# ------------------------------------------------------------------ Y3: create against destroy

TIMED, WINDOW, ROUNDS = V2.TIMED, V2.WINDOW, (1, 2, 3)
STALE = 127  # the index of es that holds a destroyed effect


def timed_rule(name: str, code: int, seen: str, setup: int, stale: bool, work: list[str]) -> str:
    """V2's timed rule (effects only), with one more thing in the set-up: `stale` makes and destroys
    one effect and keeps its id, so that a later destroy has an id that once was an effect."""
    old = V2.timed_rule(name, code, seen, setup, V.EFF_C, work)
    if not stale:
        return old
    mark = f"Wait Until(Total Time Elapsed >= Global.et + {WINDOW[0]}, 99999);"
    if old.count(mark) != 1:
        raise SystemExit("validate2's timed rule changed")
    make = [V.EFF_C, f"Global.es[{STALE}] = Last Created Entity;", f"Destroy Effect(Global.es[{STALE}]);"]
    return old.replace(mark, "\n\t\t".join([*make, mark]))


def timed(id_: str, what: str, a: tuple, b: tuple) -> Exp:
    def build(c: Codes, _reps: int) -> Part:
        return Part(rules=[timed_rule(f"{id_} A", c.a, "ea", *a), timed_rule(f"{id_} B", c.b, "eb", *b)],
                    end=["Destroy All Effects;", "Global.es = Empty Array;"],
                    vars=["es", "ei", "et", "ea", "eb", "hb"])
    return Exp(id_, "validate3", what, build, lo=1, hi=1)


PV_REPS = 400
PV_A, PV_B = "Global.x = Global.a;", "Global.x = Global.a + Global.b + Global.a + Global.b + Global.a;"


def values(body: str) -> list[str]:
    """P:value's loop, once (one tick's work)."""
    return [f"For Global Variable(i, 0, {PV_REPS // 8}, 1);", *([body] * 8), "End;"]


def renamed(e: Exp, id_: str) -> Exp:
    def build(c: Codes, reps: int) -> Part:
        p = e.build(c, reps)
        return Part(**{**p.__dict__, "rules": [r.replace(e.id, id_) for r in p.rules]})
    return Exp(id_, e.session, e.what, build, unit=e.unit, prior=0.0, lo=e.reps(20.0), hi=e.reps(20.0))


def split() -> list[Exp]:
    pv, aa = V.controls()
    save = "Global.es[Global.ei] = Last Created Entity;"
    live = ["Destroy Effect(Global.es[Global.ei]);", PV_A]
    dead = [f"Destroy Effect(Global.es[{STALE}]);", PV_A]
    out = []
    for r in ROUNDS:
        out += [
            renamed(pv, f"P:value.{r}"), renamed(aa, f"F3-AA.{r}"),
            timed(f"W:timing.{r}", "P:value's work in the kept 2 s only, in A and in B", (0, False, values(PV_A)),
                  (0, False, values(PV_B))),
            timed(f"W:eff_cd.{r}", "B: 120 creates in the kept 2 s   A: 120 destroys in them, each removing one",
                  (TIMED, False, live), (0, False, [V.EFF_C, save])),
            timed(f"W:eff_rm.{r}", "B: 120 destroys in the kept 2 s, each removing an effect   A: 120 destroys of one "
                  "effect already destroyed, 60 others standing", (60, True, dead), (TIMED, False, live))]
    return out


STEADY = 12
BLOCKS = [("Y1-entities", STEADY, lambda: V.controls() + entities()),
          ("Y2-conditions", STEADY, lambda: V.controls() + conditions()),
          ("Y3-create-destroy", 6, split)]
TIMED_IDS = ("W:timing", "W:eff_cd", "W:eff_rm")


# ------------------------------------------------------------------ sizing

def predict(binary: Path, exp: Exp, reps: int, parts: Path) -> dict:
    c = Codes(0)
    part = exp.build(c, reps)
    is_timed = exp.id.startswith(TIMED_IDS)
    works, rates, est = {}, {}, {}
    for side, code in (("A", c.a), ("B", c.b)):
        p = parts / f"{exp.id.split('.')[0].replace(':', '-')}-{side}.ow"
        text = V.standalone(part, code, 0)
        p.write_text(text, encoding="utf-8", newline="\n")
        chk = V.run([str(binary), "check", str(p)])
        if chk.returncode != 0:
            raise SystemExit(f"{p.name}: overrust check failed: {(chk.stderr or chk.stdout)[:300]}")
        got = V2.cost(binary, p, V.SIM_SECONDS)
        # The kinds made come from this side's rule; the other one never runs.
        mine = next((r for r in part.rules if f"{exp.id} {side}" in r), "")
        rate = V2.kind_rates(mine, got["work"])
        port = estimate(got["work"], rate, clamp=True)
        for key, x in port.items():
            if abs(x - got["estimate"][key]) > 2e-4 + 2e-4 * abs(x):
                raise SystemExit(f"{p.name}: the port gives {key} {x}, the binary {got['estimate'][key]}")
        work, est[side] = got["work"], got["estimate"]["load"]
        # What happens in the kept seconds alone: the totals to their end less those to their start.
        span = WINDOW if is_timed else (4, STEADY) if exp.id == "W:stand120" else None
        if span:
            lo, hi = (V2.cost(binary, p, t)["work"] for t in span)
            work = {k: (hi[k] * span[1] - lo[k] * span[0]) / (span[1] - span[0]) for k in hi}
            rate = V2.kind_rates(mine, work)
            est[side] = estimate(work, rate, clamp=True)["load"]
        works[side], rates[side] = work, rate
    delta = V2.minus(works["B"], works["A"])
    kinds = {k: [rates["B"].get(k, [0, 0])[i] - rates["A"].get(k, [0, 0])[i] for i in (0, 1)]
             for k in {*rates["A"], *rates["B"]}}
    units = delta.get("action", 0) + 0.25 * (delta.get("value", 0) + delta.get("condition_value", 0))
    return {"id": exp.id, "what": exp.what, "timed": is_timed,
            "delta_per_s": {k: round(v, 2) for k, v in delta.items() if abs(v) > 0.05},
            "kinds_per_s": {k: [round(x, 2) for x in v] for k, v in sorted(kinds.items())},
            "load_A": est["A"], "load_B": est["B"], "fitted": estimate(delta, kinds, clamp=False),
            "registered": 4 * units / 1000 * BETA[0]}


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--overrust", required=True, type=Path)
    ap.add_argument("--commit", required=True, help="the commit the binary was built from")
    args = ap.parse_args(argv)
    binary = args.overrust
    pastes, parts = HERE / "pastes", HERE / "parts"
    for d in (pastes, parts):
        d.mkdir(exist_ok=True)
    version = V.run([str(binary), "--version"]).stdout.strip()
    pair, act, rate = PRICE["effect"], PRICE["extra_destroy"], TIMED / (WINDOW[1] - WINDOW[0]) / 1000
    out = {"binary": {"version": version, "commit": args.commit, "sha256": V.sha(binary)}, "table": f"{V2.TABLE} rev 2",
           "prices": {k: PRICE[k] for k in NAMES}, "pastes": [],
           "split": {"all in the create": rate * (pair - 2 * act), "all in the removal": -rate * pair, "rate": rate}}
    manifest = [["order", "file", "sha256", "experiments", "rules", "minutes", "overrust_check"]]
    for order, (name, block, tests) in enumerate(BLOCKS, 1):
        opts = Options(session=f"validate3-{name}", block=block, target=20.0, cap=180.0, inspector=False, prices={})
        planned = plan(tests(), opts)
        text = V2.spawn_first(program(planned, opts))
        V.xc.limits(text)
        rules = rule_count(text)
        if rules > RULE_BUDGET:
            raise SystemExit(f"{name}: {rules} rules, over {RULE_BUDGET}")
        path = pastes / f"{name}.ow"
        path.write_text(text, encoding="utf-8", newline="\n")
        chk = V.run([str(binary), "check", str(path)])
        if chk.returncode != 0:
            raise SystemExit(f"{path.name}: overrust check failed: {(chk.stderr or chk.stdout)[:400]}")
        minutes = seconds(planned, opts) / 60 + V.OVERHEAD_MIN
        out["pastes"].append({"order": order, "file": f"pastes/{path.name}", "sha256": V.sha(path), "rules": rules,
                              "minutes": round(minutes, 1), "block": block,
                              "experiments": [predict(binary, p.exp, p.reps, parts) for p in planned]})
        manifest.append([str(order), f"pastes/{path.name}", V.sha(path), ",".join(p.exp.id for p in planned),
                         str(rules), f"{minutes:.1f}", "pass"])
        print(f"{path.name}: {rules} rules, {minutes:.1f} min, check ok", flush=True)
    for p in sorted(parts.glob("*.ow")):
        manifest.append(["support", f"parts/{p.name}", V.sha(p), "standalone part for overrust cost", "-", "-", "pass"])
    total = sum(p["minutes"] for p in out["pastes"])
    out["minutes"] = round(total, 1)
    (HERE / "predictions.json").write_text(json.dumps(out, indent=1) + "\n", encoding="utf-8", newline="\n")
    lines = ["\t".join(r) for r in manifest] + [f"# binary\t{version}\tcommit {args.commit}\tsha256 {V.sha(binary)}",
                                               f"# sitting\t{total:.1f} min, {V.OVERHEAD_MIN} min a paste of them start-up"]
    (HERE / "MANIFEST.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    write_tables(out)
    print(f"total {total:.1f} min")
    return 0


def write_tables(out: dict) -> None:
    b = out["binary"]
    rows = [f"Binary: `{b['version']}`, phase3/cost-refit-2 {b['commit']}, sha256 `{b['sha256']}`.", ""]
    for p in out["pastes"]:
        rows += [f"### {p['file']} ({p['minutes']} min, blocks of {p['block']} s, {p['rules']} rules, "
                 f"sha256 `{p['sha256'][:16]}...`)", "",
                 "| id | creates and destroys a second, B - A | other work a second, B - A | load A / B | "
                 "**fitted B - A (F)** | the table's interval | registered units |", "|---|---|---|---|---|---|---|"]
        for e in p["experiments"]:
            if e["id"][-2:] in (".2", ".3"):
                continue
            f = e["fitted"]
            k = ", ".join(f"{a} {m:+g}/{d:+g}" for a, (m, d) in e["kinds_per_s"].items()) or "none"
            w = ", ".join(f"{a} {v:+g}" for a, v in e["delta_per_s"].items() if not a.startswith("entity")) or "none"
            rows.append(f"| {e['id']} | {k} | {w} | {e['load_A']:.2f} / {e['load_B']:.2f} | **{f['load']:+.2f}** | "
                        f"[{f['bound_low']:+.2f}, {f['bound_high']:+.2f}] | {e['registered']:+.2f} |")
        rows.append("")
    h = out["split"]
    rows += [f"W:eff_cd, D expected once divided by the share seen: {h['all in the create']:+.2f} if the whole pair is in "
             f"the create, {h['all in the removal']:+.2f} if it is in the removal.", "", f"Sitting: {out['minutes']} min."]
    md = HERE / "PREDICTIONS.md"
    begin, end = "<!-- BEGIN GENERATED -->", "<!-- END GENERATED -->"
    text = md.read_text(encoding="utf-8") if md.exists() else f"{begin}\n{end}\n"
    i, j = text.index(begin) + len(begin), text.index(end)
    md.write_text(text[:i] + "\n" + "\n".join(rows) + "\n" + text[j:], encoding="utf-8", newline="\n")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
