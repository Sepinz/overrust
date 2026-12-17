"""Resources, performance and the automatable developer-experience items of the plan."""

import json
import os
import re
import statistics

import mode as modes
import rulesize
import tracelog
from checks import compile_to
from context import FAIL, FLAGSETS, KNOWN, NOT_RUN, PASS, json_lines

LIMITS = {"elements": 32768, "global": 128, "player": 128, "subroutines": 128, "rule_kb": rulesize.LIMIT_KB,
          "texts": 128}
MODEL = "on-change-strict"
WEIGHT = 0.25           # registered work: actions + 0.25 x (values + condition values), as bench/ measures it


def units(w):
    return w["action"] + WEIGHT * (w["value"] + w["condition_value"])


# Resources ---------------------------------------------------------------------------------------------

def resources(ctx):
    rows, bad = [], []
    for name, flags in FLAGSETS.items():
        s, r = ctx.stats(ctx.entry, flags)
        if s is None:
            bad.append(f"stats failed under {name} [{r.cmd}]")
            continue
        g, p = s["variables"]["global"], s["variables"]["player"]
        verbose, rv = compile_to(ctx, ctx.entry, ctx.tmp("res", f"verbose.{name}.ow"), [*flags, "--verbose-syntax"])
        sizes = rulesize.estimate(verbose) if verbose else []
        big = max(sizes, key=lambda x: x[1]) if sizes else (None, 0, {})
        row = {"flags": name, "cmd": r.cmd, "size_cmd": rv.cmd,
               "elements": s["elements"]["total"], "rules": s["rules"], "conditions": s["conditions"],
               "actions": s["actions"],
               "globals": g["total"], "globals_shared_temporaries": g.get("pooled", 0),
               "globals_hoisted": g.get("hoisted", 0), "globals_declared": g.get("declared", 0),
               "players": p["total"], "players_shared_temporaries": p.get("pooled", 0),
               "players_hoisted": p.get("hoisted", 0),
               "subroutines": s["subroutines"]["used"], "subroutines_declared": s["subroutines"]["declared"],
               "heaviest_rule": s["heaviest_rules"][0] if s["heaviest_rules"] else None,
               "largest_rule_kb": big[1], "largest_rule_by_size": big[0],
               "std": [f for f in s.get("by_function", {}).get("functions", [])
                       if f.get("package", "").startswith("std")]}
        row["headroom"] = {"elements": LIMITS["elements"] - row["elements"], "global": 128 - row["globals"],
                           "player": 128 - row["players"], "subroutines": 128 - row["subroutines"],
                           "rule_kb": round(LIMITS["rule_kb"] - big[1] * rulesize.MARGIN, 2)}
        over = [k for k, v in row["headroom"].items() if v < 0]
        if over:
            bad.append(f"{name}: over the limit of {', '.join(over)}")
        rows.append(row)
    w = warnings_of(ctx, "W0503")
    if w["found"]:
        bad.append(f"W0503: a rule is near the 98 KB limit [{w['cmd']}]")
    peaks = []
    for s in ctx.mode.scenarios:
        got = ctx.traces.get((s.test, "default"))
        if got:
            t, e = tracelog.peaks(got[0])
            peaks.append({"test": s.test, "texts": t, "entities": e, "cmd": got[1]})
    if peaks and max(x["texts"] for x in peaks) > LIMITS["texts"]:
        bad.append("a scenario had more than 128 texts at once")
    against = []
    for path in ctx.mode.config.get("mode", {}).get("against", []):
        full = os.path.join(modes.REPO, path)
        if not os.path.isfile(full):
            against.append({"program": path, "error": "not found"})
            continue
        s, r = ctx.stats(full)
        if s:
            against.append({"program": path, "cmd": r.cmd, "elements": s["elements"]["total"], "rules": s["rules"],
                            "conditions": s["conditions"], "actions": s["actions"],
                            "globals": s["variables"]["global"]["total"],
                            "players": s["variables"]["player"]["total"],
                            "subroutines": s["subroutines"]["used"]})
    return {"verdict": FAIL if bad else PASS, "rows": rows, "peaks": peaks, "against": against, "w0503": w,
            "failures": bad, "limits": LIMITS,
            "rule_size_method": "W0503's model (rule_size.rs coefficients) applied to `compile --verbose-syntax` "
                                "text by verify/modequal/rulesize.py; headroom is 98 KB less 1.05 x the "
                                "estimate (the warning's margin); provisional, as the model is",
            "peak_method": "rebuilt from each scenario's `trace --values` (creates less destroys of real ids, "
                           "a destroyed bot's own texts and entities removed); `text_count()` asserted in a "
                           "scenario is the exact figure"}


def warnings_of(ctx, code=None):
    r = ctx.r.run(["check", ctx.entry, "--message-format", "json", "--all-diagnostics"])
    diags = json_lines(r.out + "\n" + r.err)
    warns = [d for d in diags if d.get("severity") == "warning" and (code is None or d.get("code") == code)]
    return {"found": warns, "cmd": r.cmd, "exit": r.code, "all": diags}


# Performance -------------------------------------------------------------------------------------------

def performance(ctx):
    rows, bad, notes = [], [], []
    for name in ("default", "size"):
        secs = ["--seconds", str(ctx.cost_seconds)]   # explicit: cost's default moved from 10 s to 60 s
        r = ctx.r.run(["cost", ctx.entry, "--json", "--scenario", "all,bots", "-q", *secs, *FLAGSETS[name]],
                      limit=600)
        rf = ctx.r.run(["cost", ctx.entry, "--json", "--scenario", "all,bots", "-q", *secs, "--prices",
                        "fitted-2026-12-13", *FLAGSETS[name]], limit=600)
        try:
            j = json.loads(r.out)
        except ValueError:
            bad.append(f"cost failed under {name} [{r.cmd}]")
            continue
        try:
            jf = json.loads(rf.out)
        except ValueError:
            jf = None
        for i, s in enumerate(j["scenarios"]):
            clipped = s["clipped"]["clipped"]
            w = s["per_second"][MODEL] if s["per_second"] else None
            pk = s["peak"]
            fitted = None
            if jf:
                le = (jf["scenarios"][i].get("load_estimate") or {}).get("models", {}).get(MODEL)
                if le:
                    fitted = {"load": le["load"], "low": le["low"], "high": le["high"],
                              "bound_low": le["bound_low"], "bound_high": le["bound_high"]}
            costliest = None
            for rule in j["rules"]:
                ps = rule["scenarios"][i]["per_second"]
                u = units(ps)
                if costliest is None or u > costliest[1]:
                    costliest = (rule["name"], round(u, 1), rule.get("source"))
            rows.append({"goal": name, "scenario": s["name"], "players": s["players"], "seconds": s["seconds"],
                         "clipped": clipped, "units_per_second": round(units(w), 1) if w else None,
                         "units_total": round(units(w) * s["seconds"], 1) if w else None,
                         "actions_per_second": w["action"] if w else None,
                         "reevaluation_per_second": w["reevaluation"] if w else None,
                         "peak_tick_bound": round(pk["action"] + WEIGHT * (pk["value"] + pk["condition_value"]), 1),
                         "costliest_rule": costliest, "fitted": fitted, "cmd": r.cmd, "fitted_cmd": rf.cmd,
                         "elements": j["elements"]})
            if clipped:
                bad.append(f"{name} goal, {s['name']}: clipped by a simulator cap")
            for wt in s.get("waiting") or []:     # compilers before M3-c do not report waits
                notes.append(f"{name} goal, {s['name']}: the run ended inside rule \"{wt['rule']}\"'s wait "
                             f"begun at the start (until {wt['until']:.1f} s); these figures are that wait's "
                             f"only: give --cost-seconds past it")
    per_scenario = []
    for s in ctx.mode.scenarios:
        got = ctx.traces.get((s.test, "default"))
        if not got:
            continue
        sm = tracelog.summary(got[0])
        seconds = sm["ticks"] / 62.5 if sm["ticks"] else None
        per_scenario.append({"test": s.test, "actions": sm["actions"],
                             "actions_per_second": round(sm["actions"] / seconds, 1) if seconds else None,
                             "busiest_time": sm["busiest_time"], "busiest_actions": sm["busiest_actions"],
                             "top_thread": sm["top_thread"], "top_thread_actions": sm["top_thread_actions"],
                             "cmd": got[1]})
    return {"verdict": FAIL if bad else KNOWN if notes else PASS, "rows": rows, "scenarios": per_scenario,
            "failures": bad, "notes": sorted(set(notes)), "seconds": ctx.cost_seconds,
            "method": f"{ctx.cost_seconds} s runs (`cost --seconds`); registered work units (T1): actions + {WEIGHT} x (values + condition values) per second, "
                      f"conditions {MODEL}, from `cost --json` in the simulator's worlds; reevaluation is "
                      "shown apart (the provisional budget leaves it out until priced). The peak tick is a "
                      "bound: each class's busiest tick, added. The fitted table (fitted-2026-12-13, NOT "
                      "validated) is a secondary column only. The C3 scenarios run in the test world, where "
                      "`trace` counts actions (not values): actions per scenario, the busiest tick and the "
                      "thread that did the most"}


# Developer experience ----------------------------------------------------------------------------------

def timing(ctx, args, n):
    times, cmds = [], []
    for _ in range(n):
        r = ctx.r.run(args)
        if not r.ok:
            return None, r.cmd
        times.append(r.seconds)
        cmds.append(r.cmd)
    return {"median_s": round(statistics.median(times), 4), "min_s": round(min(times), 4),
            "max_s": round(max(times), 4), "runs": n, "cmds": [cmds[0], cmds[-1]]}, None


def dx(ctx):
    bad, notes = [], []
    comp, e1 = timing(ctx, ["compile", ctx.entry, "-o", ctx.tmp("dx", "time.ow"), "-q"], ctx.dx_runs)
    chk, e2 = timing(ctx, ["check", ctx.entry, "-q"], ctx.dx_runs)
    if comp is None or chk is None:
        bad.append(f"compile or check failed [{e1 or e2}]")
    machine = "quiet machine (as stated by --quiet-machine)" if ctx.quiet_machine else \
        "busy machine: not a reference (other builds may share it; give --quiet-machine on a quiet one)"
    w = warnings_of(ctx)
    justified = ctx.mode.config.get("warnings", {})
    warns = [{"key": f"{d.get('code')}@{os.path.basename(d.get('file') or '')}:{d.get('line')}",
              "message": d.get("message")} for d in w["found"]]
    for x in warns:
        x["justified"] = justified.get(x["key"])
    unjustified = [x for x in warns if not x["justified"]]
    if unjustified:
        bad.append(f"{len(unjustified)} warning(s) not justified")
    fmt = formatting(ctx)
    if not fmt["idempotent"]:
        bad.append("`overrust fmt` is not idempotent on the mode")
    dbg = debugger(ctx)
    if dbg["ok"] is False:
        bad.append("the CLI debugger did not stop, step and show variables")
    lsp = latency(ctx)
    verdict = FAIL if bad else KNOWN if lsp["verdict"] == NOT_RUN or dbg["ok"] is None else PASS
    return {"verdict": verdict, "compile": comp, "check": chk, "machine": machine, "warnings": warns,
            "warnings_cmd": w["cmd"], "fmt": fmt, "debugger": dbg, "lsp": lsp, "failures": bad,
            "not_automated": ["the debugger in a real editor (DAP, isolated profile): the CLI debugger is "
                              "checked here instead",
                              "the friction log review (Session 1's): each item a defect, a limit or a change",
                              "the newcomer path: the tutorial built on E1 compiled step by step"]}


def formatting(ctx):
    """`fmt -` on each source, then on its own output: the second pass must change nothing. The source
    files are never written (standard input to standard output)."""
    files, idem, already = [], True, True
    for path in ctx.mode.sources:
        src = modes.read(path)
        a = ctx.r.run(["fmt", "-"], stdin=src, stdin_name=ctx.show(path))
        b = ctx.r.run(["fmt", "-"], stdin=a.out, stdin_name=f"(output of {a.cmd})")
        ok = a.ok and b.ok and a.out == b.out
        same = a.ok and a.out.replace("\r\n", "\n") == src.replace("\r\n", "\n")
        idem &= ok
        already &= same
        files.append({"file": ctx.show(path), "idempotent": ok, "already_formatted": same,
                      "cmds": [a.cmd, b.cmd]})
    return {"idempotent": idem, "already_formatted": already, "files": files}


def debugger(ctx):
    """`overrust debug --test` with a breakpoint on the line of the mode the first scenario runs most:
    it must stop there, step, and show locals and globals."""
    cfg = ctx.mode.config.get("debug", {})
    names = [s.test for s in ctx.mode.scenarios] + sorted(ctx.tests.get("default", {}))
    if not names and "test" not in cfg:
        return {"ok": None, "note": "the mode has no test or scenario to debug"}
    test, line = cfg.get("test", names[0] if names else None), cfg.get("line")
    got = ctx.traces.get((test, "default"))
    limit = modes.line_offset(ctx.mode, None)
    if line is None and got:
        lines = [x for x in tracelog.summary(got[0])["lines"]
                 if x["file"] == ctx.combined and x["line"] < limit]
        line = lines[0]["line"] if lines else None
    if line is None:
        return {"ok": None, "test": test, "note": "no line of the mode was run by the test"}
    script = f"break {ctx.combined}:{line}\ncontinue\nstep\nlocals\nglobals\ncontinue\nquit\n"
    r = ctx.r.run(["debug", ctx.combined, "--test", test, "--commands", "-"], cwd=ctx.combined_dir,
                  stdin=script, stdin_name="(the commands below)", limit=120)
    stops = len(re.findall(r"^stopped at ", r.out, re.M))
    shown = bool(re.search(r"^\s*\w[\w.\[\]]* = ", r.out, re.M))
    return {"ok": r.ok and stops >= 2 and shown, "test": test, "line": line, "stops": stops,
            "variables_shown": shown, "commands": script.strip().splitlines(), "cmd": r.cmd,
            "excerpt": r.out.strip().splitlines()[:12]}


def latency(ctx):
    cmd = ("cargo build --release -j 4 -p overrust-cli -p overrust-lsp --examples; "
           "target/release/examples/edit_latency target/release/overrust " + ctx.show(ctx.entry) + " 20")
    if not ctx.lsp_latency:
        return {"verdict": NOT_RUN, "how": cmd,
                "note": "needs a release build of the repository's edit_latency example; run with "
                        "--lsp-latency PATH to measure the --exe build's language server"}
    r = ctx.r.run([ctx.r.exe, ctx.entry, "20"], exe=os.path.abspath(ctx.lsp_latency), limit=600)
    return {"verdict": PASS if r.ok else FAIL, "output": r.out.strip().splitlines()[-30:], "cmd": r.cmd,
            "how": cmd}
