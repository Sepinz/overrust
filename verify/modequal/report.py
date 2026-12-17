"""report.md and report.json: every number with the id of the command that produced it ([c12]); the
commands are listed in full at the end."""

import json
import os


def c(cmd):
    if not cmd:
        return ""
    if isinstance(cmd, (list, tuple)):
        return " ".join(f"[{x}]" for x in cmd if x)
    return f"[{cmd}]"


def table(head, rows):
    out = ["| " + " | ".join(head) + " |", "|" + "---|" * len(head)]
    for r in rows:
        out.append("| " + " | ".join(str(x).replace("|", "\\|").replace("\n", " ") for x in r) + " |")
    return out


def pct(x):
    return f"{100 * x:.1f}%"


def write(out, data, runner):
    data = {**data, "commands": runner.table()}
    with open(os.path.join(out, "report.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, indent=1, ensure_ascii=False)
        f.write("\n")
    with open(os.path.join(out, "report.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(markdown(data)) + "\n")


def markdown(d):
    h, p = d["head"], d["parts"]
    L = [f"# Mode qualification: {h['mode']}", "",
         f"Harness `verify/modequal` at `{h['harness_commit']}`, {h['date']}. Compiler `{h['exe']}` "
         f"({h['exe_version']}, sha256 `{h['exe_sha256'][:16]}…`). Mode `{h['mode_path']}` "
         f"({', '.join(h['mode_files'])}); scenarios `{h['scenarios']}`. Run: `{h['argv']}`.", "",
         f"**Overall verdict: {d['verdict']}**" + (f" (only {h['only']} was run)" if h.get("only") else ""), "",
         "Every number carries the id of the command that produced it, e.g. [c12]; the commands are listed "
         "in full at the end, as typed from the repository root (`overrust` is the compiler above). Files "
         "under `build/` are in this report's folder.", ""]
    L += table(["Part", "Verdict", "Checks"],
               [["1. Correctness", p["correctness"]["verdict"],
                 ", ".join(f"{k} {v['verdict']}" for k, v in p["correctness"]["checks"].items())],
                ["2. Resources", p["resources"]["verdict"], ""],
                ["3. Performance", p["performance"]["verdict"], ""],
                ["4. Developer experience", p["dx"]["verdict"], ""]])
    L += ["", "PASS: nothing found. KNOWN: only recorded limits (a simulator gap, a check not run, a difference "
          "awaiting its explanation). FAIL: anything else. C8 (in game) is outside the harness.", ""]
    L += findings(d)
    k = p["correctness"]["checks"]
    for name, md in (("C1", c1_md), ("C2", c2_md), ("C3", c3_md), ("C4", c4_md), ("C5", c5_md), ("C6", c6_md),
                     ("C7", c7_md), ("C9", c9_md)):
        if name in k:
            L += md(k[name])
    for title, key, md in (("2. Resources", "resources", res_md), ("3. Performance", "performance", perf_md),
                           ("4. Developer experience", "dx", dx_md)):
        L += md(p[key]) if "note" not in p[key] else [f"## {title}", "", f"{p[key]['verdict']}: {p[key]['note']}.", ""]
    L += ["## Plan items not implemented by the harness", ""] + [f"- {x}" for x in d["not_implemented"]] + [""]
    L += ["## Commands", ""]
    L += table(["id", "command", "exit", "s"], [[x["id"], f"`{x['command']}`", ("TIMEOUT" if x["timed_out"]
                                                                                 else x["exit"]), x["seconds"]]
                                                for x in d["commands"]])
    return L


def findings(d):
    L = ["## What failed or is recorded", ""]
    items = []
    for name, part in [("correctness", d["parts"]["correctness"])] + [(k, d["parts"][k]) for k in
                                                                       ("resources", "performance", "dx")]:
        checks = part.get("checks", {name: part})
        for cn, ch in checks.items():
            for f in ch.get("failures", []):
                items.append(f"- {cn} ({ch['verdict']}): {f}")
            for f in ch.get("notes", []):
                items.append(f"- {cn}: {f}")
    for g in d["parts"]["correctness"]["checks"].get("C3", {}).get("gaps", []):
        items.append(f"- C3 gap ({g['scenario']}): {g['what']}")
    L += items or ["Nothing."]
    return L + [""]


def c1_md(x):
    L = ["## C1 Own tests", ""]
    L += table(["goal", "tests", "passed", "failed", "cmd"],
               [[g["goal"], g["tests"], g["passed"], g["failed"], c(g["cmd"])] for g in x["goals"]])
    cv = x["coverage"]
    L += ["", f"Rule coverage: **{cv['reached']} of {cv['total']}** rules and subroutines reached by a test or "
          f"scenario ({cv['method']}) {c(cv['cmds'])}." +
          (f" Not reached: {', '.join(cv['missing'])}." if cv["missing"] else "")]
    ln = x["lines"]
    if "error" not in ln:
        L += ["", f"Line coverage (secondary): {ln['ran']} of {ln['lines']} source lines of the entry file that "
              f"compile to actions ran in some test or scenario {c(ln['cmd'])}; not run: "
              f"{', '.join(map(str, ln['not_ran'])) or 'none'}."]
    return L + [""]


def c2_md(x):
    L = ["## C2 Goals agree", "", x["method"] + ".", ""]
    L += table(["build", "default against", "same behaviour", "cmd"],
               [[r["build"], r["against"], "yes" if r["same"] else "NO: " + " / ".join(r["detail"][:2]),
                 c([*(r.get("compile_cmds") or []), r["cmd"]])] for r in x["rows"]])
    L += ["", "Test world, default against `--no-opt` (game actions of each scenario, in order and tick):", ""]
    L += table(["scenario", "game actions", "same", "cmd"],
               [[r["test"], r["actions"], "yes" if r["same"] else "NO", c(r["cmds"])]
                for r in x["test_world"]["rows"]])
    return L + [""]


def c3_md(x):
    L = ["## C3 Scenarios", ""]
    if not x["rows"]:
        return L + ["No scenarios.", ""]
    names = list(x["rows"][0]["verdicts"])
    L += table(["scenario", "covers", *names, "log expectations met", "peak texts / entities"],
               [[r["test"], r["covers"], *[r["verdicts"][n] for n in names],
                 f"{sum(1 for e in r['log'] if e['ok'])} of {len(r['log'])}",
                 f"{r['peaks']['texts']} / {r['peaks']['entities']} {c(r['peaks']['cmd'])}" if r["peaks"] else "-"]
                for r in x["rows"]])
    L += ["", "Test verdicts: " + ", ".join(f"{k} {c(v)}" for k, v in x["cmds"].items()) + ".", "",
          "Event-log expectations (default build; each is checked again on the `--no-opt` trace):", ""]
    rows = []
    for r in x["rows"]:
        for e in r["log"]:
            if e["flags"] == "default":
                rows.append([r["test"], e["expect"], e["seen"], "ok" if e["ok"] else "FAILED", c(e["cmd"])])
    L += table(["scenario", "expected", "seen", "", "cmd"], rows)
    if x["gaps"]:
        L += ["", "What the simulator cannot express (from scenarios.toml):", ""]
        L += [f"- {g['scenario']}: {g['what']}" for g in x["gaps"]]
    return L + [""]


def c4_md(x):
    L = ["## C4 Hazards", "", x["rule"] + ".", "",
         f"`analyze --simulate` {c(x['cmd'])} and `--all` {c(x['cmd_all'])}: " +
         ", ".join(f"{v} {k}" for k, v in x["counts"].items()) + ".", ""]
    if x["findings"]:
        L += table(["finding", "confidence", "message", "explained"],
                   [[f["key"], f["confidence"], f["message"], f["explained"] or "not yet"] for f in x["findings"]])
    return L + [""]


def c5_md(x):
    L = ["## C5 Release identity", ""]
    if x["verdict"] == "NOT RUN":
        return L + [f"Not run: {x['note']}.", ""]
    L += [x["rule"] + f". Other compiler: `{x['compare_exe']}`"
          + (f", building `{x['compare_source']}`" if x.get("compare_source") else "") + ".", ""]
    L += table(["flags", "result", "cmd"],
               [[r["flags"], r["result"] + (f" ({r['diff_lines']} diff lines; behaviour "
                                            f"{'same' if r['behaviour_same'] else 'DIFFERENT'} {c(r['compare_cmd'])})"
                                            if r.get("diff_lines") else ""), c(r["cmds"])] for r in x["rows"]])
    for r in x["rows"]:
        if r.get("diff"):
            L += ["", f"First differences under {r['flags']} (`-` the other compiler, `+` this one):", "", "```diff"]
            L += r["diff"][:30] + ["```"]
    return L + [""]


def c6_md(x):
    L = ["## C6 Test adequacy", "", x["rule"] + ".", "",
         f"{x['planted']} faults planted of {x['sites']} sites"
         + (f" (random draw, seed {x['seed']})" if x.get('seed') is not None else " (fixed spread draw)") + "; "
         f"{x['stillborn']} did not compile; of the "
         f"{x['judged']} that did, **{x['caught']} caught ({pct(x['score'])})**, {x['survived']} survived "
         f"({x['equivalent']} equivalent by their text, {x['possibly_equivalent']} with no difference seen in "
         f"the simulated worlds). Without those two: {pct(x['score_without_equivalents'])}.", ""]
    L += table(["id", "kind", "at", "fault", "verdict", "by / class", "cmd"],
               [[r["id"], r["kind"], r["at"], r["fault"], r["verdict"],
                 r.get("by") or r.get("class") or "", c(r["cmds"])] for r in x["rows"]])
    return L + [""]


def c7_md(x):
    L = ["## C7 Qualification oracles", "", x["note"] + ".", ""]
    L += table(["oracle", "case", "what", "holds", "cmd"],
               [[r["oracle"], r["flags"], r["what"], "yes" if r["ok"] else "NO", c(r["cmds"])] for r in x["rows"]])
    t = x.get("termination")
    if t:
        L += ["", f"Termination: {t['commands']} commands, {'none' if t['ok'] else len(t['late'])} ran out of time."]
    return L + [""]


def c9_md(x):
    n = x["counts"]
    L = ["## C9 Live arguments", "", x["rule"] + ".", "",
         f"**{n['fail']} FAIL** and {n['known']} KNOWN findings (an argument the program's option does not "
         "re-evaluate) over the flag sets.", ""]
    L += table(["flags", "actions with re-evaluation", "findings", "compiled text", "cmd"],
               [[r["flags"], r["live_actions"], len(r["findings"]) if r["ok"] else "BUILD FAILED",
                 f"build/c9/{r['output']}" if r.get("output") else "-", c(r["cmd"])] for r in x["rows"]])
    rows = [[r["flags"], f["verdict"], f["rule"], f"{f['action']} (out line {f['line']}, {f['source']})",
             f["argument"], f["option"], f["variable"],
             f"`{f['write']}` (out line {f['write_line']}, {f['write_source']}): {f['how']}"]
            for r in x["rows"] for f in r["findings"]]
    if rows:
        L += ["", "Findings:", ""]
        L += table(["flags", "verdict", "rule", "action", "argument", "option", "reads", "the write"], rows)
    return L + [""]


def res_md(x):
    L = ["## 2. Resources", "", f"Verdict: {x['verdict']}. Limits: {x['limits']}.", ""]
    L += table(["flags", "elements", "rules", "conditions", "actions", "globals (shared tmp, hoisted)",
                "player vars (shared tmp, hoisted)", "subroutines", "heaviest rule (elements)",
                "largest rule (KB, model)", "cmd"],
               [[r["flags"], f"{r['elements']} ({pct(r['elements'] / 32768)}; {r['headroom']['elements']} left)",
                 r["rules"], r["conditions"], r["actions"],
                 f"{r['globals']} ({r['globals_shared_temporaries']}, {r['globals_hoisted']}); "
                 f"{r['headroom']['global']} left",
                 f"{r['players']} ({r['players_shared_temporaries']}, {r['players_hoisted']}); "
                 f"{r['headroom']['player']} left",
                 f"{r['subroutines']}; {r['headroom']['subroutines']} left",
                 f"{r['heaviest_rule']['name']} ({r['heaviest_rule']['elements']})" if r["heaviest_rule"] else "-",
                 f"{r['largest_rule_by_size']} {r['largest_rule_kb']} ({r['headroom']['rule_kb']} KB left)",
                 c([r["cmd"], r["size_cmd"]])] for r in x["rows"]])
    L += ["", f"Rule size: {x['rule_size_method']}. W0503 at the default lint level: "
          f"{len(x['w0503']['found'])} {c(x['w0503']['cmd'])}.", "",
          f"Peak texts and entities in the scenarios ({x['peak_method']}):", ""]
    L += table(["scenario", "texts (of 128)", "entities", "cmd"],
               [[p["test"], p["texts"], p["entities"], c(p["cmd"])] for p in x["peaks"]])
    if x["rows"] and x["rows"][0]["std"]:
        L += ["", "Elements per library call (default goal, `stats --by-function`; own = the function's own "
              "elements over all its calls; one-expression functions count in their caller, see "
              "docs/std-costs.md):", ""]
        L += table(["function", "calls", "own", "total", "cmd"],
                   [[f["name"], f["calls"], f["own"], f["total"], c(x["rows"][0]["cmd"])] for f in x["rows"][0]["std"]])
    if x["against"]:
        L += ["", "Against other programs (default goal):", ""]
        L += table(["program", "elements", "rules", "conditions", "actions", "globals", "player vars",
                    "subroutines", "cmd"],
                   [[a["program"], a.get("elements"), a.get("rules"), a.get("conditions"), a.get("actions"),
                     a.get("globals"), a.get("players"), a.get("subroutines"), c(a.get("cmd"))] for a in x["against"]])
    return L + [""]


def perf_md(x):
    L = ["## 3. Performance", "", f"Verdict: {x['verdict']}. {x['method']}.", ""]
    L += table(["goal", "world", "players", "work units/s", "units in run", "actions/s", "reevaluation/s",
                "peak tick (bound)", "costliest rule (units/s)", "fitted load (secondary, NOT validated)", "cmd"],
               [[r["goal"], r["scenario"], r["players"], "clipped" if r["clipped"] else r["units_per_second"],
                 r["units_total"], r["actions_per_second"], r["reevaluation_per_second"], r["peak_tick_bound"],
                 f"{r['costliest_rule'][0]} ({r['costliest_rule'][1]})" if r["costliest_rule"] else "-",
                 f"{r['fitted']['load']:.2f} [{r['fitted']['low']:.2f}, {r['fitted']['high']:.2f}]"
                 if r["fitted"] else "-", c([r["cmd"], r["fitted_cmd"]])] for r in x["rows"]])
    L += ["", "C3 scenarios in the test world (actions only; `trace`):", ""]
    L += table(["scenario", "actions", "actions/s", "busiest tick (s, actions)", "most actions in", "cmd"],
               [[s["test"], s["actions"], s["actions_per_second"], f"{s['busiest_time']}, {s['busiest_actions']}",
                 f"{s['top_thread']} ({s['top_thread_actions']})", c(s["cmd"])] for s in x["scenarios"]])
    return L + [""]


def dx_md(x):
    L = ["## 4. Developer experience", "", f"Verdict: {x['verdict']}. Timings from a {x['machine']}.", ""]
    rows = []
    for k in ("compile", "check"):
        t = x[k]
        if t:
            rows.append([k, t["median_s"], t["min_s"], t["max_s"], t["runs"], c(t["cmds"])])
    L += table(["command", "median s", "min s", "max s", "runs", "cmd (first, last)"], rows)
    L += ["", f"Warnings at the default lint level: {len(x['warnings'])} {c(x['warnings_cmd'])}" +
          ("".join(f"; {w['key']} {w['message']} ({w['justified'] or 'not justified'})" for w in x["warnings"])) + ".",
          "", f"`overrust fmt` idempotent: {'yes' if x['fmt']['idempotent'] else 'NO'}; the source already "
          f"formatted: {'yes' if x['fmt']['already_formatted'] else 'no'} "
          f"{c([cc for f in x['fmt']['files'] for cc in f['cmds']])} (formatted through standard input; the "
          "source is never written).", ""]
    d = x["debugger"]
    L += [f"Debugger (CLI, `debug --test {d.get('test')}`, breakpoint at line {d.get('line')}): "
          + ("not run: " + d.get("note", "") if d["ok"] is None else
             f"{'stops, steps and shows variables' if d['ok'] else 'FAILED'} ({d.get('stops')} stops) {c(d.get('cmd'))}.")]
    if d.get("commands"):
        L += ["", "```text"] + d["commands"] + ["```"]
    lsp = x["lsp"]
    L += ["", f"Editor latency (edit_latency): {lsp['verdict']}. " + (lsp.get("note", "") or "") +
          f" Command: `{lsp['how']}`" + (f" {c(lsp.get('cmd'))}" if lsp.get("cmd") else "") + "."]
    if lsp.get("output"):
        L += ["", "```text"] + lsp["output"] + ["```"]
    L += ["", "Not automated: " + "; ".join(x["not_automated"]) + "."]
    return L + [""]
