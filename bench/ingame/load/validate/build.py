"""Validation pastes for the fitted price table `fitted-2026-12`: build, size and pre-register.

    python bench/ingame/load/validate/build.py --overrust PATH/overrust.exe [--block 16]

Writes, next to this file:
* `pastes/V<k>-<name>.ow`: one paste per block of the sitting (load harness v2, imported from
  verify/load and never edited), each holding P:value (positive control), F3-AA (A/A null) and
  the block's tests, every one in A B B A A B B A blocks;
* `controls/P-value.ow`, `controls/F3-AA.ow`: the committed control pastes, copied after their
  sha256 is checked (and after checking that this script regenerates them byte for byte, which
  shows the embedded controls are the committed ones);
* `parts/<exp>-{A,B}.ow`: each experiment's A and B workloads as standalone programs, which
  `overrust cost --prices fitted-2026-12` sizes;
* `predictions.json`, `MANIFEST.tsv`, and the generated tables of PREDICTIONS.md (between the
  GENERATED markers).

Predictions. For each experiment the simulator's work a second (on-change-strict, skirmish
scenario, 20 s) of A and of B is read from `overrust cost --json`, and B - A is priced two ways:
* fitted: the table of `crates/overrust-workshop/src/sim/prices/fitted.rs` (ported below, and
  checked against the binary's own `load_estimate` of A and of B), with its two intervals:
  priced classes only (fit covariance and the 12.4% session term), and with the assumed-0
  classes at their fit bounds;
* registered: today's units (action 1, value and condition value 0.25 each), turned into load
  with the same value price (1 unit = 4 values = 4 x 0.0639 load per 1000 a second).
Nothing here runs the game or a timed benchmark.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import shutil
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True  # no __pycache__ next to the imported harness modules

HERE = Path(__file__).resolve().parent
LOADDIR = HERE.parent
REPO = HERE.parents[3]
VERIFY = REPO / "verify" / "load"
sys.path.insert(0, str(VERIFY))
sys.path.insert(0, str(LOADDIR))

import harness  # noqa: E402
import f3  # noqa: E402
import xc  # noqa: E402
from experiments import NO_BOTS, PRICES, Codes, Exp, Part, bots, loop_rule  # noqa: E402
from gen import RULE_BUDGET, rule_count  # noqa: E402
from harness import Options, plan, program, seconds  # noqa: E402
from wtext import GLOBAL, each_player, rule, variables  # noqa: E402

COMMITTED = {
    "P-value.ow": (VERIFY / "calibration" / "P-value.ow",
                   "9a036ef91005a2cf8702ff9abe96c21f535ec684a83e910336f41517fda09fa1"),
    "F3-AA.ow": (LOADDIR / "F3-AA.ow", "e4d05de8b36c56285a6cd90bb4cd4f4b85b12dc8e8044c3c138e58c42e0f6590"),
}
TICK = 62.5
SIM_SECONDS = 20
SCENARIO = "skirmish"
MODEL = "on-change-strict"
# Paste overhead not in harness.seconds: paste, start, spawn, countdown, bot positions (minutes).
OVERHEAD_MIN = 1.5
# Harness resolution: about 1.5 load with 4 pairs at 20 s blocks (16 s kept); at 16 s blocks
# 12 s are kept, so the noise of a block mean grows by sqrt(16/12). Bots: S3 noise 1.24 / 0.87.
RES_20 = 1.5
BOT_NOISE = 1.24 / 0.87

# ------------------------------------------------------------------ the fitted table (fitted.rs)

SESSION_SD = 0.124
BETA = {"value": (0.06393984251998087, 0.0066005670530074854), "condition_value": (0.1916723720421742, 0.021822315014147983),
        "custom_string": (0.3553517410311889, 0.17299847931145543), "raycast": (0.6603007874000819, 0.24896285089446388),
        "array_element": (0.031092280261868263, 0.03186670062653033), "entity_pair": (38.62709281703064, 9.743081880166185)}
PARAMS = ["value", "condition_value", "custom_string", "raycast", "array_element", "entity_pair"]
PRICED = {"value": ("value", 1.0), "condition_value": ("condition_value", 1.0), "custom_string": ("custom_string", 1.0),
          "raycast": ("raycast", 1.0), "array_element": ("array_element", 1.0),
          "entity_create": ("entity_pair", 0.5), "entity_destroy": ("entity_pair", 0.5)}
COV = [
    [4.356748542124792e-05, -6.02357525567934e-09, -0.00017426994168499168, -0.00021783742710623986,
     -8.450919733883614e-05, -0.0005793488693628428],
    [-6.02357525567934e-09, 0.0004762134325767085, 2.4094301017936903e-08, 3.0117876256608604e-08,
     6.290524474239935e-10, 1.6037078437805668e-07],
    [-0.00017426994168499128, 2.4094301022148258e-08, 0.029928473844076074, 0.0008713497084249664,
     0.00033803678935533966, -0.026913998599884484],
    [-0.00021783742710623986, 3.0117876279929095e-08, 0.0008713497084249904, 0.06198250112549906,
     0.00042254598669418103, 0.0028967443467983497],
    [-8.450919733883612e-05, 6.290524475732794e-10, 0.00033803678935533493, 0.00042254598669418103,
     0.0010154866088209085, 0.0010466679618696551],
    [-0.0005793488693629015, 1.6037078667539365e-07, -0.026913998599883793, 0.0028967443468141878,
     0.001046667961869777, 94.92764452362265],
]
ASSUMED_ZERO = {"action": (-0.009761894082013884, 0.013097359573340262),
                "condition_check": (0.06888203862437782, 0.11754360569435245),
                "call_subroutine": (0.022261894082013567, 0.02285171891453977),
                "start_rule": (-0.06917794843796725, 0.03899360001069923),
                "reevaluation": (-0.004113103708172129, 0.00403027853622006)}
LAMBDA, LAMBDA_SD = BETA["value"]


def fitted(work: dict[str, float], clamp: bool) -> dict[str, float]:
    """fitted.rs `estimate` for work a second. With signed work (a difference B - A) an
    assumed-0 class widens the bound interval by k x [low, high] whatever the sign of k, and
    nothing is clamped at 0; with `clamp` it is the binary's estimate of one program."""
    g = [0.0] * 6
    load = wl = wh = 0.0
    for c, n in work.items():
        k = n / 1000.0
        if c in PRICED:
            p, share = PRICED[c]
            load += k * share * BETA[p][0]
            g[PARAMS.index(p)] += k * share
        elif c in ASSUMED_ZERO:
            b, sd = ASSUMED_ZERO[c]
            lo, hi = k * (b - 1.96 * sd), k * (b + 1.96 * sd)
            wl += min(0.0, lo, hi)
            wh += max(0.0, lo, hi)
    var = max(0.0, sum(g[i] * g[j] * COV[i][j] for i in range(6) for j in range(6)))
    sd_fit, sd_all = math.sqrt(var), math.sqrt(var + (SESSION_SD * load) ** 2)
    f = (lambda x: max(0.0, x)) if clamp else (lambda x: x)
    out = {"load": load, "fit_low": f(load - 1.96 * sd_fit), "fit_high": load + 1.96 * sd_fit,
           "low": f(load - 1.96 * sd_all), "high": load + 1.96 * sd_all}
    out["bound_low"] = f(out["low"] + wl)
    out["bound_high"] = out["high"] + wh
    return out


def registered(work: dict[str, float]) -> dict[str, float]:
    """Registered units a second, and as load at the value price (1 unit = 4 values)."""
    units = work.get("action", 0) + 0.25 * (work.get("value", 0) + work.get("condition_value", 0))
    k = 4 * units / 1000.0
    load = k * LAMBDA
    sd = math.sqrt((k * LAMBDA_SD) ** 2 + (SESSION_SD * load) ** 2)
    return {"units": units, "load": load, "low": load - 1.96 * sd, "high": load + 1.96 * sd}


# ------------------------------------------------------------------ workloads

def xs(n: int) -> list[str]:
    """n one-read actions, alternating a and b."""
    return ["Global.x = Global.a;" if k % 2 == 0 else "Global.x = Global.b;" for k in range(n)]


SUM8 = "Global.x = " + " + ".join(["Global.a", "Global.b"] * 4) + ";"  # 1 action, 8 reads, 7 adds
LIT = "Global.x = 1;"  # P:action's B body: an action and a literal
POS = "Vector(0, -500, 0)"
HUD_C = ('Create HUD Text(Null, Custom String("e"), Null, Null, Right, 99, Color(White), Color(White), '
         "Color(White), None, Default Visibility);")  # P:entity_pair's create, as committed
HUD_D = "Destroy HUD Text(Last Text ID);"
IWT_C = f'Create In-World Text(Null, Custom String("e"), {POS}, 1, Do Not Clip, None, Color(White), Default Visibility);'
IWT_D = "Destroy In-World Text(Last Text ID);"
EFF_C = f"Create Effect(Null, Sphere, Color(White), {POS}, 1, None);"
EFF_D = "Destroy Effect(Last Created Entity);"
ICON_C = f"Create Icon(Null, {POS}, Arrow: Down, None, Color(White), False);"
ICON_D = "Destroy Icon(Last Created Entity);"
BEAM_C = f"Create Beam Effect(Null, Good Beam, {POS}, Vector(0, -499, 0), Color(White), None);"


def ab(id_: str, what: str, a: list[str], b: list[str], reps: int, post_a: list[str] | None = None,
       post_b: list[str] | None = None, **hooks) -> Exp:
    def build(c: Codes, r: int) -> Part:
        return Part(rules=[loop_rule(f"{id_} A", c.a, a, r, post_a), loop_rule(f"{id_} B", c.b, b, r, post_b)],
                    **hooks)
    return Exp(id_, "validate", what, build, lo=reps, hi=reps)


def action_tests() -> list[Exp]:
    return [
        ab("V:act_vm", "B: 15 actions x = a|b   A: 1 action x = a+b+...+b (8 reads, 7 adds); values equal, 14 actions more",
           [SUM8], xs(15), 128),
        ab("V:act_rm", "B: 8 actions x = a|b   A: 1 action x = a+b+...+b; reads equal, 7 actions more, 7 adds fewer",
           [SUM8], xs(8), 192),
        ab("V:act_lit1000", "B: x = 1   A: nothing (P:action again), 1000 a tick", [], [LIT], 1000),
        ab("V:act_lit3000", "B: x = 1   A: nothing, 3000 a tick (dose 3x)", [], [LIT], 3000),
    ]


def entity_tests_hud() -> list[Exp]:
    return [
        ab("V:hud4", "B: Create HUD Text + Destroy HUD Text, 4 a tick   A: nothing", [], [HUD_C, HUD_D], 4),
        ab("V:hud9", "B: Create HUD Text + Destroy HUD Text, 9 a tick (P:entity_pair's measured dose)   A: nothing",
           [], [HUD_C, HUD_D], 9),
        ab("V:hud_dh", "B: 1 Create HUD Text + 8 Destroy HUD Text (7 of a destroyed id)   A: 1 create + 1 destroy",
           [HUD_C, HUD_D], [HUD_C] + [HUD_D] * 8, 1),
        ab("V:iwt4", "B: Create In-World Text + Destroy In-World Text, 4 a tick   A: nothing", [], [IWT_C, IWT_D], 4),
    ]


def entity_tests_kinds() -> list[Exp]:
    return [
        ab("V:iwt_dall", "B: 8 Create In-World Text, then Destroy All In-World Text   A: 8 x (create, destroy)",
           [IWT_C, IWT_D], [IWT_C], 8, post_b=["Destroy All In-World Text;"]),
        ab("V:icon4", "B: Create Icon + Destroy Icon, 4 a tick   A: nothing", [], [ICON_C, ICON_D], 4),
        ab("V:effect4", "B: Create Effect + Destroy Effect, 4 a tick   A: nothing", [], [EFF_C, EFF_D], 4),
        ab("V:beam4", "B: Create Beam Effect + Destroy Effect, 4 a tick   A: nothing", [], [BEAM_C, EFF_D], 4),
    ]


# V5, RFC 0002 in-game question 4: one text every player sees, built once from Local Player, against
# one text per player. UI_K copies of each, so the difference is above the resolution; both arms run the
# same tick (every player's cp0 changes, so every text is re-evaluated each tick) with the host and 3
# bots present in A and B.
UI_K = 24
UI_TEXT = ('Create HUD Text({to}, Custom String("{{0}} {{1}} {{2}}", {who}.cp0, {who}.cp0 + 1, {who}.cp0 * 2), Null, Null, '
           'Right, 99, Color(White), '
           'Color(White), Color(White), Visible To And String, Default Visibility);')


def ui_tests() -> list[Exp]:
    def build(c: Codes, reps: int) -> Part:
        tick = ["All Players(All Teams).cp0 = Global.x;", "Global.x += 1;"]
        mine = [UI_TEXT.format(to="Event Player", who="Event Player"),
                "Modify Player Variable(Event Player, cp1, Append To Array, Last Text ID);"]
        shared = [UI_TEXT.format(to="All Players(All Teams)", who="Local Player"),
                  "Modify Global Variable(ut, Append To Array, Last Text ID);"]
        a_texts = rule("V:ui_local A texts", each_player(), [f"Global.gk == {c.a};"],
                       ["Event Player.cp1 = Empty Array;", *(mine * reps), f"Wait Until(Global.gk != {c.a}, 99999);",
                        *[f"Destroy HUD Text(Event Player.cp1[{k}]);" for k in range(reps)]])
        b_texts = rule("V:ui_local B texts", GLOBAL, [f"Global.gk == {c.b};"],
                       ["Global.ut = Empty Array;", *(shared * reps), f"Wait Until(Global.gk != {c.b}, 99999);",
                        *[f"Destroy HUD Text(Global.ut[{k}]);" for k in range(reps)]])
        hook = bots("Team 2", n=3)
        return Part(rules=[loop_rule("V:ui_local A", c.a, tick, 1), loop_rule("V:ui_local B", c.b, tick, 1),
                           a_texts, b_texts], on_a=hook, on_b=hook, end=NO_BOTS, vars=["ut"])
    what = (f"B: {UI_K} HUD texts visible to all players reading three values of Local Player.cp0   A: {UI_K} HUD texts per player, "
            "each visible to its player and reading the same of Event Player.cp0; every player's cp0 changes every tick in A and B   "
            "(host and 3 bots in A and B)")
    return [Exp("V:ui_local", "validate", what, build, lo=UI_K, hi=UI_K)]


UI_PLAYER_VARS = 2  # cp0 (the value the texts read), cp1 (A's text ids)
UI_IDS = ("V:ui_local",)
BOT_IDS = ("V:cx_players", "V:ui_local")


# Composites: (id, source, reps a tick, bots). Reps size the fitted B - A to about 15 load.
COMPOSITES = [("V:cx_tables", "cx_tables", 24, False), ("V:cx_logic", "cx_logic", 72, False),
              ("V:cx_players", "cx_players", 32, True)]
SHARED_G, SHARED_P = "cg", "cp"


def composite_body(binary: Path, name: str, out: Path) -> tuple[list[str], int, int]:
    """The compiled actions of composites/src/<name>.ovr (OverRust, default options), renamed to the
    shared slots cg<i> / cp<i>, without the rule's Wait and Loop: (actions, globals, player vars)."""
    src = HERE / "composites" / "src" / f"{name}.ovr"
    r = subprocess.run([str(binary), "compile", str(src), "-q"], capture_output=True, text=True, encoding="utf-8")
    if r.returncode != 0 or "rule(" not in r.stdout:
        raise SystemExit(f"{name}: compile failed: {r.stderr[:300]}")
    compiled = out / f"{name}.compiled.ow"
    compiled.write_text(r.stdout, encoding="utf-8", newline="\n")
    b = xc.prepare(1, name, compiled, None, 1, False)
    rules = [x[1] if isinstance(x, tuple) else x for x in b.rules]
    if len(rules) != 1:
        raise SystemExit(f"{name}: expected one compiled rule, got {len(rules)}")
    body = rules[0][rules[0].index("actions"):]
    body = body[body.index("{") + 1:body.rindex("}")]
    body = body[:body.rindex("}")]
    acts = [ln.strip() for ln in body.splitlines() if ln.strip()]
    acts = [a for a in acts if not a.startswith(("Wait(", "Loop If"))]
    text = "\n".join(acts)
    text = re.sub(r"\bx1g(\d+)\b", lambda m: f"{SHARED_G}{m.group(1)}", text)
    text = re.sub(r"\bx1p(\d+)\b", lambda m: f"{SHARED_P}{m.group(1)}", text)
    if re.search(r"\bx1s\d+\b", text):
        raise SystemExit(f"{name}: compiled output calls a subroutine")
    return text.splitlines(), len(b.globals_), len(b.players)


def composite_tests(binary: Path, out: Path) -> tuple[list[Exp], int, int]:
    exps, ng, npl = [], 0, 0
    for id_, name, reps, with_bots in COMPOSITES:
        body, g, p = composite_body(binary, name, out)
        ng, npl = max(ng, g), max(npl, p)
        reset = [f"Global.{SHARED_G}{i} = 0;" for i in range(g)]
        hook = (bots("Team 2", n=3) if with_bots else []) + reset
        what = f"B: the compiled body of composites/src/{name}.ovr, {reps} a tick   A: nothing" + \
            ("   (host and 3 bots in A and B)" if with_bots else "")
        exps.append(ab(id_, what, [], body, reps, on_a=hook, on_b=hook, end=(NO_BOTS if with_bots else []),
                       vars=[f"{SHARED_G}{i}" for i in range(g)]))
    return exps, ng, npl


def controls() -> list[Exp]:
    pv = next(e for e in PRICES if e.id == "P:value")
    aa = next(e for e in f3.experiments() if e.id == "F3-AA")
    return [pv, aa]


# ------------------------------------------------------------------ files

def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def run(argv: list[str], timeout: int = 900) -> subprocess.CompletedProcess:
    return subprocess.run(argv, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout)


def with_players(text: str, nplayers: int) -> str:
    return xc.add_players_and_subs(text, [f"{SHARED_P}{i}" for i in range(nplayers)], [])


def check_committed(out: Path) -> None:
    """Copy the committed controls by hash, and check that the imported definitions regenerate
    them byte for byte (so the controls embedded in the pastes are the committed ones)."""
    out.mkdir(parents=True, exist_ok=True)
    pv, aa = controls()
    regen = {}
    opts = Options(session="calibration", block=20, target=20.0, cap=180.0, inspector=False, prices={})
    regen["P-value.ow"] = program(plan([pv], opts), opts)
    saved = list(harness.SUBROUTINES)
    try:
        for s in f3.SUBS:
            if s not in harness.SUBROUTINES:
                harness.SUBROUTINES.append(s)
        opts = Options(session="f3", block=20, target=20.0, cap=180.0, inspector=False, prices={})
        regen["F3-AA.ow"] = program(plan([aa], opts), opts)
    finally:
        harness.SUBROUTINES[:] = saved
    for name, (src, want) in COMMITTED.items():
        if sha(src) != want:
            raise SystemExit(f"{src}: sha256 {sha(src)} is not the committed {want}")
        have = src.read_text(encoding="utf-8").replace("\r\n", "\n")
        if have != regen[name]:
            raise SystemExit(f"{name}: the imported definition no longer regenerates the committed paste")
        shutil.copyfile(src, out / name)
        if sha(out / name) != want:
            raise SystemExit(f"{name}: copy changed the bytes")


BASE_VARS = ["gk", "x", "a", "b", "zero", "arr", "p0", "p1", "p2", "i"]


def standalone(part: Part, code: int, nplayers: int) -> str:
    """One experiment's rules as a program in which only block kind `code` runs."""
    setup = rule("validate: setup", GLOBAL, [], [
        "Global.a = 3;", "Global.b = 4;", "Global.zero = 0;",
        "Global.arr = Array(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20);",
        "Global.p0 = Vector(0, 1.5, 0);", "Global.p1 = Vector(0, -2.5, 0);", "Global.p2 = Vector(1, 4.5, 1);",
        f"Global.gk = {code};"])
    names = BASE_VARS + [v for v in part.vars if v not in BASE_VARS]
    names += [m for m in sorted(set(re.findall(rf"\b{SHARED_G}\d+\b", "".join(part.rules)))) if m not in names]
    text = variables(names, []) + "\n" + "\n".join([setup, *part.rules])
    return with_players(text, nplayers)


def cost(binary: Path, path: Path) -> dict:
    r = run([str(binary), "cost", str(path), "--prices", "fitted-2026-12", "--json", "-q",
             "--seconds", str(SIM_SECONDS), "--scenario", SCENARIO])
    if r.returncode != 0:
        raise SystemExit(f"cost failed on {path}: {r.stderr[:300]}")
    d = json.loads(r.stdout)
    s = d["scenarios"][0]
    if (s.get("clipped") or {}).get("clipped") or d.get("clipped") is True:
        raise SystemExit(f"{path}: the simulator clipped the run")
    return {"work": s["per_second"][MODEL], "estimate": s["load_estimate"]["models"][MODEL]}


def predict(binary: Path, exp: Exp, reps: int, nplayers: int, parts: Path) -> dict:
    part = exp.build(Codes(0), reps)
    c = Codes(0)
    got = {}
    for kind, code in (("A", c.a), ("B", c.b)):
        p = parts / f"{exp.id.replace(':', '-')}-{kind}.ow"
        p.write_text(standalone(part, code, nplayers), encoding="utf-8", newline="\n")
        chk = run([str(binary), "check", str(p)])
        if chk.returncode != 0:
            raise SystemExit(f"{p.name}: overrust check failed: {(chk.stderr or chk.stdout)[:300]}")
        got[kind] = cost(binary, p)
        mine = fitted(got[kind]["work"], clamp=True)
        theirs = got[kind]["estimate"]
        for key in ("load", "low", "high", "bound_low", "bound_high", "fit_low", "fit_high"):
            if abs(mine[key] - theirs[key]) > 2e-4 + 1e-4 * abs(theirs[key]):
                raise SystemExit(f"{p.name}: port of fitted.rs gives {key} {mine[key]}, binary {theirs[key]}")
    wa, wb = got["A"]["work"], got["B"]["work"]
    delta = {k: wb.get(k, 0) - wa.get(k, 0) for k in sorted(set(wa) | set(wb))}
    return {"id": exp.id, "what": exp.what, "reps": reps, "work_A": wa, "work_B": wb,
            "delta_per_tick": {k: round(v / TICK, 3) for k, v in sorted(delta.items()) if abs(v) > 1e-9},
            "fitted_A": got["A"]["estimate"], "fitted_B": got["B"]["estimate"],
            "registered_A": registered(wa), "registered_B": registered(wb),
            "fitted": fitted(delta, clamp=False), "registered": registered(delta)}


# ------------------------------------------------------------------ the pastes

BLOCKS = [
    ("V1-actions", "validate-actions", action_tests),
    ("V2-entities-hud", "validate-entities-hud", entity_tests_hud),
    ("V3-entities-kinds", "validate-entities-kinds", entity_tests_kinds),
]


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--overrust", required=True, type=Path)
    ap.add_argument("--commit", default="c0d9477", help="the cost-model commit the binary was built from")
    ap.add_argument("--block", type=int, default=16)
    args = ap.parse_args(argv)
    binary = args.overrust
    bin_sha = sha(binary)
    version = run([str(binary), "--version"]).stdout.strip()
    pastes, parts, ctl, cdir = HERE / "pastes", HERE / "parts", HERE / "controls", HERE / "composites"
    for d in (pastes, parts):
        d.mkdir(parents=True, exist_ok=True)
    check_committed(ctl)

    cx, ng, npl = composite_tests(binary, cdir)
    blocks = BLOCKS + [("V4-composites", "validate-composites", lambda: cx), ("V5-ui-local", "validate-ui-local", ui_tests)]
    res = 1.5 * math.sqrt((20 - 4) / (args.block - 4))
    out = {"binary": {"path": str(binary), "version": version, "sha256": bin_sha, "commit": args.commit},
           "simulation": {"scenario": SCENARIO, "seconds": SIM_SECONDS, "conditions": MODEL},
           "block_seconds": args.block, "resolution": {"loops": round(res, 2), "bots": round(res * BOT_NOISE, 2)},
           "pastes": []}
    manifest = [["order", "file", "sha256", "experiments", "rules", "minutes", "overrust_check"]]
    total = 0.0
    for order, (fname, session, tests) in enumerate(blocks, 1):
        exps = controls() + tests()
        opts = Options(session=session, block=args.block, target=20.0, cap=180.0, inspector=False, prices={})
        planned = plan(exps, opts)
        text = with_players(program(planned, opts), npl if fname.startswith("V4") else
                            UI_PLAYER_VARS if fname.startswith("V5") else 0)
        xc.limits(text)
        n = rule_count(text)
        if n > RULE_BUDGET:
            raise SystemExit(f"{fname}: {n} rules, over {RULE_BUDGET}")
        path = pastes / f"{fname}.ow"
        path.write_text(text, encoding="utf-8", newline="\n")
        chk = run([str(binary), "check", str(path)])
        ok = chk.returncode == 0
        if not ok:
            raise SystemExit(f"{path.name}: overrust check failed: {(chk.stderr or chk.stdout)[:400]}")
        minutes = seconds(planned, opts) / 60 + OVERHEAD_MIN
        total += minutes
        preds = [predict(binary, p.exp, p.reps, npl if p.exp.id == "V:cx_players" else
                         UI_PLAYER_VARS if p.exp.id in UI_IDS else 0, parts) for p in planned]
        for pr, p in zip(preds, planned):
            pr["bots"] = p.exp.id in BOT_IDS
            pr["slot"] = planned.index(p) + 1
        out["pastes"].append({"order": order, "file": f"pastes/{path.name}", "sha256": sha(path), "rules": n,
                              "minutes": round(minutes, 1), "core": fname[:2] not in ("V4", "V5"),
                              "experiments": preds})
        manifest.append([str(order), f"pastes/{path.name}", sha(path), ",".join(p.exp.id for p in planned), str(n),
                         f"{minutes:.1f}", "pass"])
        print(f"{path.name}: {n} rules, {minutes:.1f} min, check ok", flush=True)
    for name in COMMITTED:
        p = ctl / name
        chk = run([str(binary), "check", str(p)])
        manifest.append(["-", f"controls/{name}", sha(p), "committed copy (standalone fallback)", str(rule_count(
            p.read_text(encoding="utf-8"))), f"{(201 / 60) + OVERHEAD_MIN:.1f}", "pass" if chk.returncode == 0 else "FAIL"])
    for p in sorted(parts.glob("*.ow")) + sorted(cdir.glob("*.compiled.ow")):
        chk = run([str(binary), "check", str(p)])
        manifest.append(["support", p.relative_to(HERE).as_posix(), sha(p), "standalone part for overrust cost"
                         if p.parent == parts else "OverRust output of the composite source", str(rule_count(
                             p.read_text(encoding="utf-8"))), "-", "pass" if chk.returncode == 0 else "FAIL"])
    core = sum(p["minutes"] for p in out["pastes"] if p["core"])
    out["minutes"] = {"core": round(core, 1), "with_composites": round(total, 1)}
    (HERE / "predictions.json").write_text(json.dumps(out, indent=1, sort_keys=False) + "\n", encoding="utf-8",
                                           newline="\n")
    lines = ["\t".join(r) for r in manifest]
    lines.append(f"# binary\t{version}\tcommit {args.commit}\tsha256 {bin_sha}")
    lines.append(f"# sitting\tcore (V1-V3) {core:.1f} min\twith the optional V4 and V5 {total:.1f} min\t"
                 f"blocks of {args.block} s; {OVERHEAD_MIN} min a paste for pasting and start-up")
    (HERE / "MANIFEST.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    write_tables(out)
    print(f"core {core:.1f} min; with the optional V4 and V5 {total:.1f} min")
    return 0


# ------------------------------------------------------------------ PREDICTIONS.md tables

def f2(x: float) -> str:
    return f"{x:+.2f}"


def write_tables(out: dict) -> None:
    b = out["binary"]
    rows = [f"Binary: `{b['version']}`, phase3/cost-model {b['commit']}, sha256 `{b['sha256']}`. "
            f"Simulation: `overrust cost --prices fitted-2026-12 --json --seconds {SIM_SECONDS} --scenario {SCENARIO}`, "
            f"conditions {MODEL}. Blocks of {out['block_seconds']} s; resolution R = {out['resolution']['loops']} "
            f"(loops), {out['resolution']['bots']} (bots).", ""]
    for p in out["pastes"]:
        rows += [f"### {p['file']} ({p['minutes']} min, {p['rules']} rules, sha256 `{p['sha256'][:16]}...`)", "",
                 "| # | id | B - A work a tick (simulator) | registered units/s A / B / B-A | registered load B-A [95%] | "
                 "fitted load A / B (binary) | fitted B-A | priced-only 95% | with assumed-0 bounds |",
                 "|---|---|---|---|---|---|---|---|---|"]
        for e in p["experiments"]:
            d = ", ".join(f"{k} {v:+g}" for k, v in e["delta_per_tick"].items()) or "none"
            r, f = e["registered"], e["fitted"]
            rows.append(
                f"| {e['slot']} | {e['id']} | {d} | {e['registered_A']['units']:.0f} / {e['registered_B']['units']:.0f} / "
                f"{r['units']:+.0f} | {f2(r['load'])} [{f2(r['low'])}, {f2(r['high'])}] | "
                f"{e['fitted_A']['load']:.2f} / {e['fitted_B']['load']:.2f} | **{f2(f['load'])}** | "
                f"[{f2(f['low'])}, {f2(f['high'])}] | [{f2(f['bound_low'])}, {f2(f['bound_high'])}] |")
        rows.append("")
    rows.append(f"Sitting: core V1-V3 {out['minutes']['core']} min; with the optional V4 and V5 "
                f"{out['minutes']['with_composites']} min.")
    md = HERE / "PREDICTIONS.md"
    text = md.read_text(encoding="utf-8") if md.exists() else "<!-- BEGIN GENERATED -->\n<!-- END GENERATED -->\n"
    begin, end = "<!-- BEGIN GENERATED -->", "<!-- END GENERATED -->"
    i, j = text.index(begin) + len(begin), text.index(end)
    md.write_text(text[:i] + "\n" + "\n".join(rows) + "\n" + text[j:], encoding="utf-8", newline="\n")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
