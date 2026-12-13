"""Second validation set: pastes for the refit `fitted-2026-12-13`, sized and pre-registered.

    python bench/ingame/load/validate2/build.py --overrust PATH/overrust.exe --commit HASH

Writes, next to this file, `pastes/`, `parts/` (each experiment's A and B as standalone programs,
which `overrust cost --prices fitted-2026-12-13` sizes), `predictions.json`, `MANIFEST.tsv` and the
generated tables of PREDICTIONS.md. The entity snippets, the controls and the helpers are imported
from ../validate/build.py; the harness is verify/load/harness.py, unedited.

Two things differ from the first set:
* the harness creates its status rows before the host has spawned, and a row whose viewers are read
  once is then visible to nobody. The generated text waits for `Has Spawned(Host Player)` first.
* paste S times creates and destroys apart. At most 128 effects, beams and icons exist at once, so a
  steady loop always creates as many as it destroys. Blocks of 6 s keep one load sample, the last 2 s;
  B creates 120 entities in those 2 s and A destroys 120 made in the block's first second. On average
  60 stand in both. Each of S's tests runs three times, 12 pairs in all.
Nothing here runs the game.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import math
import re
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent


def load_v1():
    spec = importlib.util.spec_from_file_location("validate_v1", HERE.parent / "validate" / "build.py")
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


V = load_v1()
from experiments import Codes, Exp, Part  # noqa: E402  (V put verify/load on the path)
from gen import RULE_BUDGET, rule_count  # noqa: E402
from harness import Options, plan, program, seconds  # noqa: E402
from wtext import GLOBAL, rule  # noqa: E402

TABLE = "fitted-2026-12-13"
FIT = json.loads((HERE.parent / "fit" / "fit_1213.json").read_text(encoding="utf-8"))
NAMES = ["value", "condition_value", "custom_string", "raycast", "array_element", "extra_destroy",
         "hud", "iwt", "icon", "effect", "beam"]
ZERO = ["action", "condition_check", "call_subroutine", "start_rule", "reevaluation"]
N = len(NAMES)
BETA, SD, COV = FIT["beta"], FIT["sd"], FIT["cov"]
PRICE = dict(zip(NAMES + ZERO, BETA))
SESSION_SD = 0.124
RES_20 = 1.5  # load, 4 pairs, 8 samples a block (first set, scaled from 20 s blocks)


# ------------------------------------------------------------------ the fitted table (fitted_1213.rs)

def estimate(work: dict, kinds: dict, clamp: bool) -> dict:
    """fitted_1213.rs `estimate` for work a second; `kinds` gives creates and destroys a second by
    kind. A difference B - A is signed: nothing is clamped, and an assumed-0 class widens both ways."""
    g = [work.get(n, 0.0) / 1000 for n in NAMES[:5]] + [0.0] * 6
    for k, (made, gone) in kinds.items():
        if k != "bar":
            g[NAMES.index(k)] += made / 1000
            g[5] += (gone - made) / 1000
    load = sum(a * b for a, b in zip(g, BETA))
    wl = wh = 0.0
    for c in ZERO:
        i = NAMES.__len__() + ZERO.index(c)
        k = work.get(c, 0.0) / 1000
        lo, hi = sorted((k * (BETA[i] - 1.96 * SD[i]), k * (BETA[i] + 1.96 * SD[i])))
        wl, wh = wl + min(0.0, lo), wh + max(0.0, hi)
    var = max(0.0, sum(g[i] * g[j] * COV[i][j] for i in range(N) for j in range(N)))
    sd_all = math.sqrt(var + (SESSION_SD * load) ** 2)
    f = (lambda x: max(0.0, x)) if clamp else (lambda x: x)
    out = {"load": load, "low": f(load - 1.96 * sd_all), "high": load + 1.96 * sd_all}
    return {**out, "bound_low": f(out["low"] + wl), "bound_high": out["high"] + wh}


def registered(work: dict) -> dict:
    units = work.get("action", 0) + 0.25 * (work.get("value", 0) + work.get("condition_value", 0))
    load = 4 * units / 1000 * BETA[0]
    sd = math.hypot(4 * units / 1000 * SD[0], SESSION_SD * load)
    return {"units": units, "load": load, "low": load - 1.96 * sd, "high": load + 1.96 * sd}


# ------------------------------------------------------------------ workloads

BAR_H = ("Create Progress Bar HUD Text(Null, 50, Null, Right, 99, Color(White), Color(White), None, "
         "Default Visibility);")
BAR_HD = "Destroy Progress Bar HUD Text(Last Text ID);"
BAR_W = (f"Create Progress Bar In-World Text(Null, 50, Null, {V.POS}, 1, Do Not Clip, Color(White), Color(White), "
         "None, Default Visibility);")
BAR_WD = "Destroy Progress Bar In-World Text(Last Text ID);"
HUD, IWT, ICON = [V.HUD_C, V.HUD_D], [V.IWT_C, V.IWT_D], [V.ICON_C, V.ICON_D]
EFF, BEAM = [V.EFF_C, V.EFF_D], [V.BEAM_C, V.EFF_D]
CREATES = [("Create Progress Bar", "bar"), ("Create HUD Text", "hud"), ("Create In-World Text", "iwt"),
           ("Create Icon", "icon"), ("Create Effect", "effect"), ("Create Beam Effect", "beam")]
MIXED = [*HUD, V.EFF_D, V.EFF_D, *HUD, V.EFF_D, *IWT, *ICON, *EFF, *BEAM, *V.xs(240)]


def doses() -> list[Exp]:
    return [
        V.ab("W:hud6", "B: HUD text pairs, 6 a tick (between the fitted 4 and 9)   A: nothing", [], HUD, 6),
        V.ab("W:hud12", "B: HUD text pairs, 12 a tick (beyond the fitted 9)   A: nothing", [], HUD, 12),
        V.ab("W:effect2", "B: effect pairs, 2 a tick (fitted at 4 only)   A: nothing", [], EFF, 2),
        V.ab("W:mixed", "B: 2 HUD text, 1 in-world text, 1 icon, 1 effect and 1 beam pair, 3 destroys that find "
             "nothing and 240 one-read actions a tick   A: nothing", [], MIXED, 1),
    ]


def bars() -> list[Exp]:
    return [
        V.ab("W:barhud4", "B: progress bar HUD text pairs, 4 a tick   A: nothing", [], [BAR_H, BAR_HD], 4),
        V.ab("W:bariwt4", "B: progress bar in-world text pairs, 4 a tick   A: nothing", [], [BAR_W, BAR_WD], 4),
        V.ab("W:eff_dh", "B: 1 Create Effect + 17 Destroy Effect (16 of a destroyed effect)   A: 1 create + 1 destroy",
             EFF, [V.EFF_C] + [V.EFF_D] * 17, 1),
    ]


TIMED = 120          # entities a timed window creates or destroys (the game allows 128)
WINDOW = (4, 6)      # the kept seconds of a 6 s block


def timed_rule(name: str, code: int, seen: str, setup: int, create: str, work: list[str]) -> str:
    """A rule that runs once a block: clears the effects, makes `setup` entities (2 a tick), waits for
    the kept 2 s and runs `work` 120 times, once a tick. `gk` does not change between two blocks of one
    kind, so the rule waits for the harness's block index to change, then loops."""
    stop = f"Abort If(Global.gk != {code});"
    keep = f"Global.es[Global.ei] = Last Created Entity;"
    return rule(name, GLOBAL, [f"Global.gk == {code};"], [
        f"Global.{seen} = Global.hb;", "Global.et = Total Time Elapsed;", "Destroy All Effects;",
        "Global.es = Empty Array;",
        *([f"For Global Variable(ei, 0, {setup}, 1);", create, keep, "Global.ei += 1;", create, keep,
           "Wait(0.016, Ignore Condition);", stop, "End;"] if setup else []),
        f"Wait Until(Total Time Elapsed >= Global.et + {WINDOW[0]}, 99999);", stop,
        f"For Global Variable(ei, 0, {TIMED}, 1);", *work, "Wait(0.016, Ignore Condition);", stop, "End;",
        f"Wait Until(Global.hb != Global.{seen} || Global.gk != {code}, 99999);", "Loop If Condition Is True;"])


def timed(id_: str, what: str, create: str, a: tuple[int, list[str]], b: tuple[int, list[str]]) -> Exp:
    def build(c: Codes, _reps: int) -> Part:
        return Part(rules=[timed_rule(f"{id_} A", c.a, "ea", a[0], create, a[1]),
                           timed_rule(f"{id_} B", c.b, "eb", b[0], create, b[1])],
                    end=["Destroy All Effects;", "Global.es = Empty Array;"],
                    vars=["es", "ei", "et", "ea", "eb", "hb"])
    return Exp(id_, "validate2", what, build, lo=1, hi=1)


def split() -> list[Exp]:
    save = "Global.es[Global.ei] = Last Created Entity;"
    live = ["Destroy Effect(Global.es[Global.ei]);", "Global.x = Global.a;"]
    out = []
    for r in (1, 2, 3):
        for kind, create in (("eff", V.EFF_C), ("beam", V.BEAM_C)):
            out.append(timed(f"W:{kind}_cd.{r}", "B: 120 creates in the kept 2 s   A: 120 destroys in them, each "
                             "removing one", create, (TIMED, live), (0, [create, save])))
        out.append(timed(f"W:eff_rm.{r}", "B: 120 destroys in the kept 2 s, each removing an effect   A: 120 destroys "
                         "that find nothing, 60 effects standing", V.EFF_C,
                         (60, ["Destroy Effect(Global.es[100]);", "Global.x = Global.a;"]), (TIMED, live)))
    return out


BLOCKS = [("W1-doses", 16, doses), ("W2-bars", 16, bars), ("W3-create-destroy", 6, split)]
TIMED_IDS = ("W:eff_cd", "W:beam_cd", "W:eff_rm")


# ------------------------------------------------------------------ sizing

def spawn_first(text: str) -> str:
    """Wait for the host to spawn before the first status row, and let no row be drawn before that."""
    first = "Global.phase = 0;"
    if text.count(first) != 1:
        raise SystemExit("the harness's start-up changed: cannot place the spawn wait")
    text = text.replace(first, "Wait Until(Has Spawned(Host Player), 99999);\n\t\t" + first)
    press = "Is Button Held(Host Player, Button(Interact)) == True;"
    if text.count(press) != 1:
        raise SystemExit("the harness's view rule changed")
    text = text.replace(press, press + "\n\t\tHas Spawned(Host Player) == True;")
    if re.search(r"f4g", text, re.I):
        raise SystemExit("the profanity filter refuses this string in a rule title")
    return text


def cost(binary: Path, path: Path, secs: int) -> dict:
    r = V.run([str(binary), "cost", str(path), "--prices", TABLE, "--json", "-q", "--seconds", str(secs),
               "--scenario", V.SCENARIO])
    if r.returncode != 0:
        raise SystemExit(f"cost failed on {path}: {r.stderr[:300]}")
    s = json.loads(r.stdout)["scenarios"][0]
    if (s.get("clipped") or {}).get("clipped"):
        raise SystemExit(f"{path}: the simulator clipped the run")
    return {"work": s["per_second"][V.MODEL], "estimate": s["load_estimate"]["models"][V.MODEL]}


def kind_rates(text: str, work: dict) -> dict:
    """Creates and destroys a second by kind. A standalone part repeats one body, so the kinds share
    the simulator's creates as they share the body's lines. Beams are destroyed by Destroy Effect:
    only the sum over the kinds matters to the estimate, so all destroys go to one kind."""
    n = {k: text.count(a + "(" if k != "bar" else a) for a, k in CREATES}
    total = sum(n.values())
    made, gone = work.get("entity_create", 0.0), work.get("entity_destroy", 0.0)
    out = {k: [made * c / total, 0.0] for k, c in n.items() if c} if total else {}
    if gone:
        out.setdefault("bar" if n["bar"] else next(iter(out), "effect"), [0.0, 0.0])[1] = gone
    return out


def minus(a: dict, b: dict) -> dict:
    return {k: a.get(k, 0) - b.get(k, 0) for k in sorted(set(a) | set(b))}


def predict(binary: Path, exp: Exp, reps: int, parts: Path) -> dict:
    c = Codes(0)
    part = exp.build(c, reps)
    is_timed = exp.id.startswith(TIMED_IDS)
    works, rates, est = {}, {}, {}
    for side, code in (("A", c.a), ("B", c.b)):
        p = parts / f"{exp.id.split('.')[0].replace(':', '-')}-{side}.ow"
        # Only this side's rule: the other one is the same in both and never runs.
        one = Part(rules=[part.rules[0 if side == "A" else 1]], vars=part.vars)
        text = V.standalone(one, code, 0)
        p.write_text(text, encoding="utf-8", newline="\n")
        chk = V.run([str(binary), "check", str(p)])
        if chk.returncode != 0:
            raise SystemExit(f"{p.name}: overrust check failed: {(chk.stderr or chk.stdout)[:300]}")
        got = cost(binary, p, V.SIM_SECONDS)
        rate = kind_rates(text, got["work"])
        mine = estimate(got["work"], rate, clamp=True)
        for key, x in mine.items():
            if abs(x - got["estimate"][key]) > 2e-4 + 2e-4 * abs(x):
                raise SystemExit(f"{p.name}: the port gives {key} {x}, the binary {got['estimate'][key]}")
        work, est[side] = got["work"], got["estimate"]["load"]
        if is_timed:
            # What happens in the kept seconds alone: the totals to their end less those to their start.
            lo, hi = (cost(binary, p, t)["work"] for t in WINDOW)
            work = {k: (hi[k] * WINDOW[1] - lo[k] * WINDOW[0]) / (WINDOW[1] - WINDOW[0]) for k in hi}
            rate = kind_rates(text, work)
            est[side] = estimate(work, rate, clamp=True)["load"]
        works[side], rates[side] = work, rate
    delta = minus(works["B"], works["A"])
    kinds = {k: [rates["B"].get(k, [0, 0])[i] - rates["A"].get(k, [0, 0])[i] for i in (0, 1)]
             for k in {*rates["A"], *rates["B"]}}
    return {"id": exp.id, "what": exp.what, "timed": is_timed,
            "delta_per_s": {k: round(v, 2) for k, v in delta.items() if abs(v) > 0.05},
            "kinds_per_s": {k: [round(x, 2) for x in v] for k, v in sorted(kinds.items())},
            "load_A": est["A"], "load_B": est["B"],
            "fitted": estimate(delta, kinds, clamp=False), "registered": registered(delta)}


def hypotheses(kind: str) -> dict:
    """D of a create/destroy split (60 a second each way) if the whole pair sits on one side. The
    destroy action's own price stays with the destroy."""
    pair, act, rate = PRICE[kind], PRICE["extra_destroy"], TIMED / (WINDOW[1] - WINDOW[0]) / 1000
    return {"all in the create": rate * (pair - 2 * act), "all in the removal": -rate * pair, "rate": rate}


# ------------------------------------------------------------------ main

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
    out = {"binary": {"version": version, "commit": args.commit, "sha256": V.sha(binary)}, "table": TABLE,
           "prices": {k: PRICE[k] for k in NAMES}, "pastes": [],
           "split": {k: hypotheses(k) for k in ("effect", "beam")}}
    manifest = [["order", "file", "sha256", "experiments", "rules", "minutes", "overrust_check"]]
    for order, (name, block, tests) in enumerate(BLOCKS, 1):
        opts = Options(session=f"validate2-{name}", block=block, target=20.0, cap=180.0, inspector=False, prices={})
        planned = plan(V.controls() + tests(), opts)
        text = spawn_first(program(planned, opts))
        V.xc.limits(text)
        rules = rule_count(text)
        if rules > RULE_BUDGET:
            raise SystemExit(f"{name}: {rules} rules, over {RULE_BUDGET}")
        path = pastes / f"{name}.ow"
        path.write_text(text, encoding="utf-8", newline="\n")
        chk = V.run([str(binary), "check", str(path)])
        if chk.returncode != 0:
            raise SystemExit(f"{path.name}: overrust check failed: {(chk.stderr or chk.stdout)[:400]}")
        kept = (block - 4) // 2
        res = RES_20 * math.sqrt(8 / kept)
        minutes = seconds(planned, opts) / 60 + V.OVERHEAD_MIN
        preds = [predict(binary, p.exp, p.reps, parts) for p in planned]
        out["pastes"].append({"order": order, "file": f"pastes/{path.name}", "sha256": V.sha(path), "rules": rules,
                              "minutes": round(minutes, 1), "block": block, "resolution": round(res, 2),
                              "experiments": preds})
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
    rows = [f"Binary: `{b['version']}`, phase3/cost-refit {b['commit']}, sha256 `{b['sha256']}`.", ""]
    for p in out["pastes"]:
        rows += [f"### {p['file']} ({p['minutes']} min, blocks of {p['block']} s, R = {p['resolution']}, {p['rules']} rules, "
                 f"sha256 `{p['sha256'][:16]}...`)", "",
                 "| id | B - A, creates and destroys a second by kind | B - A, other work a second | load A / B | "
                 "**fitted B - A** | 95%, priced classes | with assumed-0 bounds | registered [95%] |",
                 "|---|---|---|---|---|---|---|---|"]
        for e in p["experiments"]:
            if e["id"][-2:] in (".2", ".3"):
                continue
            f, r = e["fitted"], e["registered"]
            k = ", ".join(f"{a} {m:+g}/{d:+g}" for a, (m, d) in e["kinds_per_s"].items()) or "none"
            w = ", ".join(f"{a} {v:+g}" for a, v in e["delta_per_s"].items() if not a.startswith("entity")) or "none"
            rows.append(f"| {e['id']} | {k} | {w} | {e['load_A']:.2f} / {e['load_B']:.2f} | **{f['load']:+.2f}** | "
                        f"[{f['low']:+.2f}, {f['high']:+.2f}] | [{f['bound_low']:+.2f}, {f['bound_high']:+.2f}] | "
                        f"{r['load']:+.2f} [{r['low']:+.2f}, {r['high']:+.2f}] |")
        rows.append("")
    for k, h in out["split"].items():
        rows.append(f"Split of the {k} pair, D expected: {h['all in the create']:+.2f} if the whole cost is in the create, "
                    f"{h['all in the removal']:+.2f} if it is in the removal.")
    rows.append(f"\nSitting: {out['minutes']} min.")
    md = HERE / "PREDICTIONS.md"
    begin, end = "<!-- BEGIN GENERATED -->", "<!-- END GENERATED -->"
    text = md.read_text(encoding="utf-8") if md.exists() else f"{begin}\n{end}\n"
    i, j = text.index(begin) + len(begin), text.index(end)
    md.write_text(text[:i] + "\n" + "\n".join(rows) + "\n" + text[j:], encoding="utf-8", newline="\n")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
