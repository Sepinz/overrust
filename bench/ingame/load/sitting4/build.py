"""Load parts of the next sitting: condition order (S12), operand order (A21) and Call Subroutine (F3).

    python -I bench/ingame/load/sitting4/build.py --overrust PATH/overrust.exe

Writes, next to this file: `pastes/Z1-order.ow` and `pastes/Z2-calls.ow` (load harness v2 from
verify/load, imported and never edited; the spawn wait of ../validate2), `parts/<exp>-{A,B}.ow` (each
experiment's A and B as standalone programs), `predictions.json`, `MANIFEST.tsv` and the generated
tables of PREDICTIONS.md. Each paste holds the controls P:value and F3-AA of the earlier sets.

Predictions come from the binary's `cost --json` (on-change-strict, skirmish, 20 s), priced two ways:
registered units (action 1, value and condition value 0.25; T1's units, primary) turned into load at the
fitted value price, and the table `fitted-2026-12-13` rev 2 (secondary; ported in ../validate3/build.py
and checked there against the binary).

The two order experiments take their B side from the compiler's own pass: build.py compiles a small
OverRust program of the same shape with and without `--experimental condition-order` (and
`operand-order`) and stops if the pass does not produce exactly B's order from A's. Nothing here runs
the game.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import re
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent


def _load(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


V3 = _load("validate_v3", HERE.parent / "validate3" / "build.py")
V2, V = V3.V2, V3.V
import harness  # noqa: E402  (V put verify/load on the path)
from experiments import Codes, Exp, Part, loop_rule  # noqa: E402
from gen import RULE_BUDGET, rule_count  # noqa: E402
from harness import Options, plan, program, seconds  # noqa: E402
from wtext import GLOBAL, rule, subroutine, sum_of, variables  # noqa: E402

TICK = 62.5
BLOCK = 12            # seconds, as Y1 and Y2 of validate3
VALUE_PRICE = V3.BETA[0]  # fitted load per 1000 values a second

# ------------------------------------------------------------------ Z1: order

CRULES = 40           # condition rules per arm
TERMS = 11            # a sum of 11 reads: 21 values, 23 with the comparison
EXPENSIVE = "({}) != -9999"   # always true
CHEAP = "Global.never == 1"   # never true: nothing writes `never`


def cond_rules(id_: str, side: str, var: str, cheap_first: bool) -> list[str]:
    exp = EXPENSIVE.format(sum_of(f"Global.{var}", TERMS)) + ";"
    conds = [CHEAP + ";", exp] if cheap_first else [exp, CHEAP + ";"]
    return [rule(f"{id_} {side} {k}", GLOBAL, conds, ["Global.x = 1;"]) for k in range(CRULES)]


def condorder() -> Exp:
    """A: 40 rules as written, [an always-true sum of a global written every tick in A's blocks, a
    never-true cheap test]. B: the same rules as `condition-order` writes them, cheap test first. A's
    rules read `wa`, written only in A's blocks; B's read `wb`, written only in B's: a rule whose
    inputs do not change is not checked again (A18, A19s), so the other arm's rules stay quiet."""
    def build(c: Codes, _reps: int) -> Part:
        rules = (cond_rules("X:condorder", "A", "wa", False) + cond_rules("X:condorder", "B", "wb", True)
                 + [loop_rule("X:condorder writer A", c.a, ["Global.wa += 1;"], 1),
                    loop_rule("X:condorder writer B", c.b, ["Global.wb += 1;"], 1)])
        return Part(rules=rules, vars=["wa", "wb", "never"])
    return Exp("X:condorder", "sitting4", f"A: {CRULES} rules [sum of {TERMS} reads, changing; cheap test, false]   "
               "B: the same, cheap test first (condition-order's output)", build, lo=1, hi=1)


OPS = 160  # And values a tick


def operand() -> Exp:
    """A: r = (sum != -9999) && (a == 5), as written. B: r = (a == 5) && (sum != -9999), operand-order's
    output (it orders comparisons, not a bare Bool variable). `a` is 3, so the cheap test is False: if
    the game stops an And at a false left operand (A21), B skips the sum."""
    s = "(" + EXPENSIVE.format(sum_of("Global.a", TERMS)) + ")"
    a = [f"Global.r = {s} && (Global.a == 5);"]
    b = [f"Global.r = (Global.a == 5) && {s};"]
    return V.ab("X:operand", f"A: r = (sum of {TERMS} reads != -9999) && (a == 5)   B: r = (a == 5) && (the same)   "
                f"(a is 3; {OPS} a tick; operand-order's output)", a, b, OPS, vars=["r"])


def operand_if_short() -> Exp:
    """X:operand's A against B as the game would run it if it stopped at B's false left operand: the
    cheap test, the And and a literal in place of the sum (one value too many, out of about 25)."""
    s = "(" + EXPENSIVE.format(sum_of("Global.a", TERMS)) + ")"
    return V.ab("X:operand_if_short", "as X:operand, B's right operand never evaluated",
                [f"Global.r = {s} && (Global.a == 5);"], ["Global.r = (Global.a == 5) && False;"], OPS, vars=["r"])


# ------------------------------------------------------------------ Z2: calls

SUB = "f3s1"
CALL_BODY = ["Global.x = 1;"]  # P:action's body: one action and a literal


def calls(n: int) -> Exp:
    return V.ab(f"F3:call{n}", f"A: x = 1 inline   B: Call Subroutine({SUB}) holding x = 1   ({n} a tick)",
                CALL_BODY, [f"Call Subroutine({SUB});"], n)


def call_part_hook(e: Exp) -> Exp:
    def build(c: Codes, reps: int) -> Part:
        p = e.build(c, reps)
        return Part(**{**p.__dict__, "rules": [*p.rules, subroutine(SUB, CALL_BODY)]})
    return Exp(e.id, e.session, e.what, build, lo=e.lo, hi=e.hi)


DOSES = (1500, 3000)
BLOCKS = [("Z1-order", lambda: V.controls() + [condorder(), operand()]),
          ("Z2-calls", lambda: V.controls() + [call_part_hook(calls(n)) for n in DOSES])]


# ------------------------------------------------------------------ the passes produce B

ORDER_OVR = """global wa: Number = 0;
global never: Number = 0;
global x: Number = 0;
rule "writer" {{
    loop {{
        wa += 1;
        wait(0.016);
    }}
}}
rule "c" when {exp} && never == 1 {{
    x = 1;
}}
"""

OPERAND_OVR = """global a: Number = 0;
global r: Bool = false;
rule "o" {{
    a = 3;
    loop {{
        r = {exp} && a == 5;
        wait(0.016);
    }}
}}
"""


def conditions_of(text: str, name: str) -> list[str]:
    m = re.search(r'rule\("' + re.escape(name) + r'"\).*?conditions\s*\{(.*?)\}', text, re.S)
    return [c.strip() for c in m.group(1).strip().splitlines()] if m else []


def check_passes(binary: Path) -> dict:
    """Compile the A shapes with and without each pass: the pass must write B's order."""
    out = {}
    with tempfile.TemporaryDirectory() as d:
        src = Path(d) / "order.ovr"
        src.write_text(ORDER_OVR.format(exp=" + ".join(["wa"] * TERMS) + " != -9999"), encoding="utf-8")
        plain = V.run([str(binary), "compile", str(src)]).stdout
        passed = V.run([str(binary), "compile", str(src), "--experimental", "condition-order"]).stdout
        before, after = conditions_of(plain, "c"), conditions_of(passed, "c")
        if len(before) != 2 or after != [before[1], before[0]] or not after[0].startswith("Global.never == 1"):
            raise SystemExit(f"condition-order did not move the cheap test first: {before} -> {after}")
        out["condition-order"] = {"written": before, "pass": after}
        src = Path(d) / "operand.ovr"
        src.write_text(OPERAND_OVR.format(exp="(" + " + ".join(["a"] * TERMS) + " != -9999)"), encoding="utf-8")
        plain = V.run([str(binary), "compile", str(src)]).stdout
        passed = V.run([str(binary), "compile", str(src), "--experimental", "operand-order"]).stdout
        get = lambda t: next(ln.strip() for ln in t.splitlines() if ln.strip().startswith("Global.r =") and "&&" in ln)
        a, b = get(plain), get(passed)
        if not a.endswith("&& (Global.a == 5);") or not b.startswith("Global.r = (Global.a == 5) &&"):
            raise SystemExit(f"operand-order did not move the cheap test first: {a} -> {b}")
        out["operand-order"] = {"written": a, "pass": b}
    return out


# ------------------------------------------------------------------ sizing


def standalone(part: Part, code: int, nplayers: int) -> str:
    """validate's standalone program, with the subroutines it calls declared."""
    text = V_STANDALONE(part, code, nplayers)
    subs = sorted(set(re.findall(r'Subroutine;\s*(\w+);', "".join(part.rules))))
    if not subs:
        return text
    head = text.index("variables")
    end = text.index("}", head) + 1
    names = re.findall(r"^\t\t\d+: (\w+)$", text[head:end], re.M)
    return text[:head] + variables(names, subs).rstrip("\n") + text[end:]



RULE = re.compile(r'rule\("[^"]*"\)\n\{\n.*?\n\}\n', re.S)


def one_definition_each(text: str) -> str:
    """Keep the first rule of each subroutine. Every F3 part carries its own copy of the subroutine (its
    standalone program needs it), so a paste of two parts defined it twice, and the game refuses that at
    import ("Multiple rules define the same subroutine", sitting 2026-12-17; rc.5 `check` passes it)."""
    seen, out, last = set(), [], 0
    for m in RULE.finditer(text):
        sub = re.search(r"event\n\t\{\n\t\tSubroutine;\n\t\t(\w+);", m.group(0))
        if sub and sub.group(1) in seen:
            out.append(text[last:m.start()])
            last = m.end() + (1 if text[m.end():m.end() + 1] == "\n" else 0)
            continue
        if sub:
            seen.add(sub.group(1))
    out.append(text[last:])
    text = "".join(out)
    defs = re.findall(r"event\n\t\{\n\t\tSubroutine;\n\t\t(\w+);", text)
    dup = sorted({d for d in defs if defs.count(d) > 1})
    if dup:
        raise SystemExit(f"subroutines defined more than once: {dup}")
    return text

V_STANDALONE = V.standalone


def predict(binary: Path, exp: Exp, reps: int, parts: Path) -> dict:
    r = V3.predict(binary, exp, reps, parts)
    d = r["delta_per_s"]
    units = d.get("action", 0) + 0.25 * (d.get("value", 0) + d.get("condition_value", 0))
    if exp.id.startswith("F3:"):
        # A call is one action in the registered units; make sure the simulator counted it so.
        calls_ = d.get("call_subroutine", 0)
        if abs(calls_ - reps * TICK) > 0.02 * reps * TICK:
            raise SystemExit(f"{exp.id}: the simulator counts {calls_} calls a second, want {reps * TICK}")
        r["calls_per_s"] = calls_
    r["registered_units_per_s"] = round(units, 1)
    return r


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--overrust", required=True, type=Path)
    args = ap.parse_args(argv)
    binary = args.overrust
    V.standalone = standalone
    if SUB not in harness.SUBROUTINES:
        harness.SUBROUTINES.append(SUB)
    pastes, parts = HERE / "pastes", HERE / "parts"
    for d in (pastes, parts):
        d.mkdir(exist_ok=True)
    version = V.run([str(binary), "--version"]).stdout.strip()
    out = {"binary": {"version": version, "sha256": V.sha(binary)}, "table": f"{V2.TABLE} rev 2",
           "value_price": VALUE_PRICE, "passes": check_passes(binary), "pastes": []}
    manifest = [["order", "file", "sha256", "experiments", "rules", "minutes", "overrust_check"]]
    for order, (name, tests) in enumerate(BLOCKS, 1):
        opts = Options(session=f"sitting4-{name}", block=BLOCK, target=20.0, cap=180.0, inspector=False, prices={})
        planned = plan(tests(), opts)
        text = one_definition_each(V2.spawn_first(program(planned, opts)))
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
                              "minutes": round(minutes, 1), "block": BLOCK,
                              "experiments": [predict(binary, p.exp, p.reps, parts) for p in planned]})
        manifest.append([str(order), f"pastes/{path.name}", V.sha(path), ",".join(p.exp.id for p in planned),
                         str(rules), f"{minutes:.1f}", "pass"])
        print(f"{path.name}: {rules} rules, {minutes:.1f} min, check ok", flush=True)
    alt = predict(binary, operand_if_short(), OPS, parts)
    out["if_short_circuit"] = {"X:operand": alt, "X:condorder": "B - A = 0 if the game evaluates every condition"}
    for p in sorted(parts.glob("*.ow")):
        manifest.append(["support", f"parts/{p.name}", V.sha(p), "standalone part for overrust cost", "-", "-", "pass"])
    total = sum(p["minutes"] for p in out["pastes"])
    out["minutes"] = round(total, 1)
    (HERE / "predictions.json").write_text(json.dumps(out, indent=1) + "\n", encoding="utf-8", newline="\n")
    lines = ["\t".join(r) for r in manifest] + [f"# binary\t{version}\tsha256 {V.sha(binary)}",
                                               f"# sitting\t{total:.1f} min, {V.OVERHEAD_MIN} min a paste of them start-up"]
    (HERE / "MANIFEST.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    write_tables(out)
    print(f"total {total:.1f} min")
    return 0


def write_tables(out: dict) -> None:
    b = out["binary"]
    rows = [f"Binary: `{b['version']}`, sha256 `{b['sha256']}`. Table `{out['table']}`.", ""]
    for p in out["pastes"]:
        rows += [f"### {p['file']} ({p['minutes']} min, blocks of {p['block']} s, {p['rules']} rules, "
                 f"sha256 `{p['sha256'][:16]}...`)", "",
                 "| id | simulated work a second, B - A | load A / B (fitted) | **registered B - A (R)** | "
                 "fitted B - A (F) | the table's interval |", "|---|---|---|---|---|---|"]
        for e in p["experiments"]:
            f = e["fitted"]
            w = ", ".join(f"{a} {v:+g}" for a, v in e["delta_per_s"].items() if not a.startswith("entity")) or "none"
            rows.append(f"| {e['id']} | {w} | {e['load_A']:.2f} / {e['load_B']:.2f} | **{e['registered']:+.2f}** | "
                        f"{f['load']:+.2f} | [{f['bound_low']:+.2f}, {f['bound_high']:+.2f}] |")
        rows.append("")
    a = out["if_short_circuit"]["X:operand"]
    rows.append(f"X:operand if the game stops at B's false left operand (A21 holds): simulated work B - A "
                f"{', '.join(f'{k} {v:+g}' for k, v in a['delta_per_s'].items())}; registered **{a['registered']:+.2f}**, "
                f"fitted {a['fitted']['load']:+.2f} [{a['fitted']['bound_low']:+.2f}, {a['fitted']['bound_high']:+.2f}]. "
                "The rows above are the simulator's own rule, both operands evaluated: 0.")
    rows.append("")
    rows.append("X:condorder if the game evaluated every condition of a rule (S12 false): 0.")
    rows.append("")
    for k, v in out["passes"].items():
        rows.append(f"`--experimental {k}` writes B from A: `{v['written']}` becomes `{v['pass']}`.")
        rows.append("")
    rows.append(f"Sitting: {out['minutes']} min.")
    md = HERE / "PREDICTIONS.md"
    begin, end = "<!-- BEGIN GENERATED -->", "<!-- END GENERATED -->"
    text = md.read_text(encoding="utf-8") if md.exists() else f"{begin}\n{end}\n"
    i, j = text.index(begin) + len(begin), text.index(end)
    md.write_text(text[:i] + "\n" + "\n".join(rows) + "\n" + text[j:], encoding="utf-8", newline="\n")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
