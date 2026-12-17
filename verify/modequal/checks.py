"""Correctness: C1 to C5 and C7 of the plan (C6, test adequacy, is mutate.py; C8 is in game)."""

import difflib
import os
import re
import shutil

import mode as modes
import tracelog
from context import FAIL, FLAGSETS, GOALS, KNOWN, NOT_RUN, PASS, json_lines, worst
from tool import Runner

TITLE = re.compile(r'^(?:disabled )?rule\("(.*)"\)$', re.M)
SUB_EVENT = re.compile(r'rule\("([^"]*)"\)\s*\{\s*event\s*\{\s*Subroutine;\s*(\w+);', re.M)
INVISIBLE = re.compile(r"^(Set|Modify|Chase|Stop Chasing|For) (Global|Player) Variable|^(Wait|Wait Until|Loop.*|If|"
                       r"Else|Else If|End|Abort.*|Skip.*|Call Subroutine|Start Rule|While|Break|Continue|"
                       r"Log To Inspector)$")
ENTITY_ID = re.compile(r"#[0-9a-f]+")


def compile_to(ctx, src, path, flags, cwd=None, test=None, exe=None, runner=None):
    """Compile `src` with `flags` (and a test compiled in) to `path`; the text or None, and the result."""
    args = ["compile", src, "-o", path, "-q", *(["--test", test] if test else []), *flags]
    r = (runner or ctx.r).run(args, cwd=cwd, exe=exe)
    if not r.ok or not os.path.isfile(path):
        return None, r
    with open(path, encoding="utf-8") as f:
        return f.read(), r


def mode_rules(text):
    """(rules, subroutines) of a compiled mode, by title; subroutines by the name `Call Subroutine` uses."""
    subs = {}
    for title, name in SUB_EVENT.findall(text):
        subs[title] = name
    rules = [t for t in TITLE.findall(text) if t not in subs]
    return rules, subs


# C1 and C3 share the test runs and the traces ----------------------------------------------------------

def run_all_tests(ctx):
    """Every test of the copy with scenarios, in each flag set; every test traced (default and --no-opt)."""
    for name in FLAGSETS:
        res, r = ctx.run_tests(name)
        ctx.tests[name], ctx.test_cmd[name] = res, r.cmd
    names = sorted(ctx.tests["default"])
    ctx.pool(lambda t: ctx.trace(t), names)
    ctx.pool(lambda t: ctx.trace(t, no_opt=True), [s.test for s in ctx.mode.scenarios])


def c1(ctx, compiled_default):
    own = [t for t in sorted(ctx.tests["default"]) if t not in {s.test for s in ctx.mode.scenarios}]
    rows, failed = [], []
    for goal in GOALS:
        res = ctx.tests[goal]
        ok = [t for t in own if res.get(t, {}).get("result") == "passed"]
        bad = [(t, res.get(t, {}).get("message", "not run")) for t in own if t not in ok]
        failed += [(goal, t, m) for t, m in bad]
        rows.append({"goal": goal, "tests": len(own), "passed": len(ok), "failed": len(bad),
                     "cmd": ctx.test_cmd[goal]})
    rules, subs = mode_rules(compiled_default)
    reached_r, reached_s, cmds = set(), set(), []
    for (test, flags), (trace, cmd) in ctx.traces.items():
        if flags != "default":
            continue
        r, s = tracelog.rules_reached(trace)
        reached_r |= r
        reached_s |= s
        cmds.append(cmd)
    missing = [x for x in rules if x not in reached_r] + [f"subroutine {n}" for t, n in subs.items()
                                                          if n not in reached_s]
    total = len(rules) + len(subs)
    lines = line_coverage(ctx)
    notes = []
    if not own:
        notes.append("the mode has no #[test] of its own: only the scenarios (C3) exercise it")
    verdict = FAIL if failed or missing else KNOWN if not own else PASS
    return {"verdict": verdict, "goals": rows, "failed": failed, "notes": notes,
            "coverage": {"method": "rules that started a thread and subroutines called, in `trace --test` of "
                                   "every test and scenario (default build, test world)",
                         "reached": total - len(missing), "total": total, "missing": missing,
                         "cmds": sorted(cmds, key=lambda c: int(c[1:]))},
            "lines": lines}


def line_coverage(ctx):
    """Source lines of the mode's entry file with an action, against those a test or scenario ran."""
    path = ctx.tmp("c1", "map.json")
    import json
    r = ctx.r.run(["compile", ctx.combined, "-o", ctx.tmp("c1", "mode.ow"), "--source-map", path, "-q"],
                  cwd=ctx.combined_dir)
    if not r.ok:
        return {"error": f"compile failed [{r.cmd}]"}
    with open(path, encoding="utf-8") as f:
        sm = json.load(f)
    src = sm["sources"].index(ctx.combined) if ctx.combined in sm["sources"] else 0
    limit = modes.line_offset(ctx.mode, None)
    mapped = {o[1] for o in sm["origins"] if o[0] == src and o[1] < limit}
    ran = set()
    for (test, flags), (trace, cmd) in ctx.traces.items():
        if flags == "default":
            ran |= tracelog.lines_run(trace, ctx.combined)
    hit = mapped & ran
    return {"lines": len(mapped), "ran": len(hit), "not_ran": sorted(mapped - ran), "cmd": r.cmd}


def c3(ctx):
    rows, bad = [], []
    for s in ctx.mode.scenarios:
        row = {"test": s.test, "covers": s.covers, "verdicts": {}, "log": [], "peaks": None}
        for name in FLAGSETS:
            res = ctx.tests[name].get(s.test)
            v = res["result"] if res else "not run"
            row["verdicts"][name] = v
            if v != "passed":
                bad.append(f"{s.test} under {name}: {v}" + (f" ({res.get('message')})" if res else ""))
        for flags in ("default", "no-opt"):
            got = ctx.traces.get((s.test, flags))
            if got is None:
                bad.append(f"{s.test}: no trace ({flags})")
                continue
            trace, cmd = got
            log = tracelog.actions(trace)
            for e in s.log:
                n, ok = tracelog.match(log, e)
                row["log"].append({"flags": flags, "expect": tracelog.describe(e), "seen": n, "ok": ok,
                                   "cmd": cmd})
                if not ok:
                    bad.append(f"{s.test} ({flags}): expected {tracelog.describe(e)}, saw {n}")
            if flags == "default":
                t, e = tracelog.peaks(trace)
                row["peaks"] = {"texts": t, "entities": e, "cmd": cmd}
                if s.max_texts is not None and t > s.max_texts:
                    bad.append(f"{s.test}: {t} texts at once, more than the {s.max_texts} expected")
                if s.max_entities is not None and e > s.max_entities:
                    bad.append(f"{s.test}: {e} entities at once, more than the {s.max_entities} expected")
        rows.append(row)
    gaps = ctx.mode.config.get("gap", [])
    if not ctx.mode.scenarios:
        return {"verdict": FAIL, "rows": [], "failures": ["the mode has no scenarios (scenarios.toml)"],
                "gaps": gaps}
    return {"verdict": FAIL if bad else KNOWN if gaps else PASS, "rows": rows, "failures": bad, "gaps": gaps,
            "cmds": ctx.test_cmd}


# C2 --------------------------------------------------------------------------------------------------

def compare(ctx, a, b, seconds, runner=None):
    r = (runner or ctx.r).run(["compare", a, b, "--scenario", "all,bots", "--seconds", str(int(seconds))],
                              limit=600)
    same = r.code == 0 and "same behaviour" in r.out
    first = (r.out + r.err).strip().splitlines()[:6]
    return same, r, first


def c2(ctx):
    rows, bad = [], []
    builds = [("mode alone", None, 30)] + [(s.test, s.test, max(10, s.seconds + 5)) for s in ctx.mode.scenarios]

    def one(item):
        label, test, seconds = item
        texts, out = {}, []
        for name, flags in FLAGSETS.items():
            path = ctx.tmp("c2", f"{label.replace(' ', '_')}.{name}.ow")
            text, r = compile_to(ctx, ctx.combined, path, flags, cwd=ctx.combined_dir, test=test)
            texts[name] = (path if text is not None else None, r.cmd)
        base = texts["default"][0]
        for name in ("size", "no-opt", "experimental-all"):
            other = texts[name][0]
            if base is None or other is None:
                out.append({"build": label, "against": name, "same": False, "detail": ["a build failed"],
                            "cmd": texts[name][1]})
                continue
            same, r, first = compare(ctx, base, other, seconds)
            out.append({"build": label, "against": name, "same": same, "detail": [] if same else first,
                        "cmd": r.cmd, "compile_cmds": [texts["default"][1], texts[name][1]]})
        return out

    for got in ctx.pool(one, builds):
        rows += got
    bad = [f"{x['build']}: default and {x['against']} differ: {' / '.join(x['detail'][:2])}" for x in rows
           if not x["same"]]
    world = test_world_noopt(ctx)
    bad += world["differences"]
    return {"verdict": FAIL if bad else PASS, "rows": rows, "test_world": world, "failures": bad,
            "method": "each scenario's test build (`compile --test NAME`) and the mode alone, compiled with "
                      "default flags and with each other flag set, run by `overrust compare` in the "
                      "simulator's worlds (skirmish, duel, full, brawl, bots), where the scenario's own "
                      "actions play out once its players are present; and in the test world, the event "
                      "log of `trace --test` against `trace --test --no-opt` (trace takes no --goal)"}


def visible(trace):
    return [(e["tick"], e["action"], ENTITY_ID.sub("#id", " | ".join(e.get("args") or [])))
            for e in trace["entries"] if e["kind"] == "action" and not INVISIBLE.match(e["action"])
            and not e["thread"].startswith('rule "test: ')]


def test_world_noopt(ctx):
    rows, diffs = [], []
    for s in ctx.mode.scenarios:
        a, b = ctx.traces.get((s.test, "default")), ctx.traces.get((s.test, "no-opt"))
        if not a or not b:
            continue
        va, vb = visible(a[0]), visible(b[0])
        same = va == vb
        rows.append({"test": s.test, "actions": len(va), "same": same, "cmds": [a[1], b[1]]})
        if not same:
            k = next((i for i, (x, y) in enumerate(zip(va, vb)) if x != y), min(len(va), len(vb)))
            diffs.append(f"{s.test}: the game actions of the default and --no-opt builds differ at #{k}: "
                         f"{va[k] if k < len(va) else 'end'} / {vb[k] if k < len(vb) else 'end'}")
    return {"rows": rows, "differences": diffs}


# C4 --------------------------------------------------------------------------------------------------

def c4(ctx):
    explained = ctx.mode.config.get("explained", {})
    r = ctx.r.run(["analyze", ctx.entry, "--simulate", "--message-format", "json"], limit=600)
    ra = ctx.r.run(["analyze", ctx.entry, "--simulate", "--all", "--message-format", "json"], limit=600)
    found = [d for d in json_lines(r.out + "\n" + r.err) if d.get("code", "").startswith("W06")]
    every = [d for d in json_lines(ra.out + "\n" + ra.err) if d.get("code", "").startswith("W06")]

    def key(d):
        return f"{d['code']}@{os.path.basename(d.get('file') or '')}:{d.get('line')}"

    rows = [{"key": key(d), "confidence": d.get("confidence"), "message": d.get("message"),
             "explained": explained.get(key(d))} for d in every]
    open_ = [x for x in rows if x["confidence"] != "heuristic" and not x["explained"]]
    explained_hazards = [x for x in rows if x["confidence"] != "heuristic" and x["explained"]]
    ok = r.code in (0, 1) and not r.timed_out
    verdict = FAIL if open_ or not ok else KNOWN if explained_hazards else PASS
    return {"verdict": verdict, "findings": rows, "open": open_, "cmd": r.cmd, "cmd_all": ra.cmd,
            "counts": {c: sum(1 for x in rows if x["confidence"] == c)
                       for c in ("proven", "simulated", "possible", "heuristic")},
            "rule": "proven, simulated and possible findings (`analyze --simulate`) fail unless explained in "
                    "scenarios.toml [explained]; heuristic ones (`--all`) are listed, to be explained, and "
                    "do not fail"}


# C5 --------------------------------------------------------------------------------------------------

def c5(ctx):
    if not ctx.compare_exe:
        return {"verdict": NOT_RUN, "note": "no --compare-exe: the release identity needs the candidate "
                                            "compiler that ships E1 and rc.5"}
    other = os.path.abspath(ctx.compare_exe)
    src = os.path.abspath(ctx.compare_source) if ctx.compare_source else None
    rows, bad, gaps = [], [], []
    for name, flags in FLAGSETS.items():
        pa, pb = ctx.tmp("c5", f"exe.{name}.ow"), ctx.tmp("c5", f"other.{name}.ow")
        ta, ra = compile_to(ctx, ctx.entry, pa, flags)
        tb, rb = compile_to(ctx, src or ctx.entry, pb, flags, exe=other)
        row = {"flags": name, "cmds": [ra.cmd, rb.cmd]}
        if src and ta is not None:
            # the bridge: this compiler must build both sources to the same bytes, so the older source
            # stands for the current one (they may differ only in test code, which no build emits)
            tc, rc = compile_to(ctx, src, ctx.tmp("c5", f"exe-src.{name}.ow"), flags)
            row["cmds"].append(rc.cmd)
            if tc != ta:
                row["result"] = "the two sources compile differently"
                bad.append(f"{name}: --compare-source does not compile to the mode's bytes")
                rows.append(row)
                continue
        if ta is None:
            row["result"] = "a build failed"
            bad.append(f"{name}: a build failed")
        elif tb is None:
            row["result"] = "the other compiler cannot build this source"
            gaps.append(f"{name}: the other compiler cannot build this source; give --compare-source, a copy "
                        f"of the mode it can build (an earlier tests file, say)")
        elif ta == tb:
            row["result"] = "identical"
        else:
            diff = list(difflib.unified_diff(tb.splitlines(), ta.splitlines(), "compare-exe", "exe", n=0,
                                             lineterm=""))
            same, r, first = compare(ctx, pb, pa, 30)
            row.update(result="text differs", diff=diff[:40], diff_lines=len(diff), behaviour_same=same,
                       compare_cmd=r.cmd)
            if not same:
                bad.append(f"{name}: the two compilers' outputs behave differently")
        rows.append(row)
    differs = [x for x in rows if x["result"] != "identical"]
    return {"verdict": FAIL if bad else KNOWN if differs else PASS, "rows": rows, "failures": bad,
            "notes": gaps, "compare_exe": ctx.show(other),
            "compare_source": ctx.show(src) if src else None,
            "rule": "identical output passes; a text difference whose behaviour `compare` finds the same is "
                    "KNOWN until a qualified change explains it; a behaviour difference fails. With "
                    "--compare-source the other compiler builds that copy, and this compiler must build it "
                    "to the mode's own bytes"}


# C7 --------------------------------------------------------------------------------------------------

def c7(ctx):
    """The per-program oracles of verify/qual (frozen, determinism, termination, budgets) applied to the
    mode. verify/qual's own CLI generates its programs and takes none, so these are re-implemented here."""
    bad, rows = [], []
    for name, flags in FLAGSETS.items():
        ta, ra = compile_to(ctx, ctx.entry, ctx.tmp("c7", f"mode.{name}.ow"), flags)
        tb, rb = compile_to(ctx, ctx.combined, ctx.tmp("c7", f"with-tests.{name}.ow"), flags, cwd=ctx.combined_dir)
        same = ta is not None and ta == tb
        rows.append({"oracle": "frozen", "flags": name, "ok": same, "cmds": [ra.cmd, rb.cmd],
                     "what": "the mode compiles to the same bytes with and without its tests and scenarios"})
        if not same:
            bad.append(f"frozen ({name}): the scenarios change the compiled mode")
    # determinism: again, from another folder, by an absolute path, a copy elsewhere
    base, r0 = compile_to(ctx, ctx.entry, ctx.tmp("c7", "det.0.ow"), [])
    again, r1 = compile_to(ctx, ctx.entry, ctx.tmp("c7", "det.1.ow"), [])
    other_cwd, r2 = compile_to(ctx, os.path.abspath(ctx.entry), ctx.tmp("c7", "det.2.ow"), [],
                               cwd=ctx.tmp("c7"))
    copy = ctx.tmp("c7", "copy")
    entry = modes.copy_mode(ctx.mode, copy, scenarios=False)
    moved, r3 = compile_to(ctx, os.path.relpath(entry, copy), ctx.tmp("c7", "det.3.ow"), [], cwd=copy)
    for label, text, r in (("again", again, r1), ("another working folder, absolute path", other_cwd, r2),
                           ("a copy in another folder", moved, r3)):
        ok = base is not None and text == base
        rows.append({"oracle": "determinism", "flags": label, "ok": ok, "cmds": [r0.cmd, r.cmd],
                     "what": "the same bytes"})
        if not ok:
            bad.append(f"determinism: {label} gives other bytes")
    res2, rr = ctx.run_tests("default")
    v1 = {k: v["result"] for k, v in ctx.tests["default"].items()}
    v2 = {k: v["result"] for k, v in res2.items()}
    rows.append({"oracle": "determinism", "flags": "tests again", "ok": v1 == v2,
                 "cmds": [ctx.test_cmd["default"], rr.cmd], "what": "the same verdicts"})
    if v1 != v2:
        bad.append("determinism: a second test run gives other verdicts")
    # budgets: every scenario's test build fits beside the mode (no E0476) in every flag set
    notrun = [(n, t) for n in FLAGSETS for t in ctx.tests[n].values()
              if "E0476" in (t.get("message") or "") or "not run" in (t.get("message") or "")]
    rows.append({"oracle": "budgets", "flags": "all", "ok": not notrun,
                 "cmds": list(ctx.test_cmd.values()),
                 "what": "every test's build fits in the variables and subroutines the mode leaves (E0476)"})
    if notrun:
        bad += [f"budgets ({n}): {t['name']} not run: {t.get('message')}" for n, t in notrun]
    return {"verdict": FAIL if bad else PASS, "rows": rows, "failures": bad,
            "note": "verify/qual's run.py takes a compiler, not a program (its checks generate their own "
                    "programs), so its per-program oracles are applied here: frozen, determinism, budgets "
                    "(E0476 and the limits, see Resources) and termination (every command of this run ended "
                    "within its time limit, judged at the end of the run)"}


def termination(ctx):
    late = [c for c in ctx.r.commands if c.timed_out]
    return {"ok": not late, "late": [ctx.r.line(c.id) for c in late], "commands": len(ctx.r.commands)}
