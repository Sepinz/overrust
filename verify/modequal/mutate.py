"""C6, test adequacy: single faults planted in the mode's source, each judged by the mode's tests and
scenarios (C1 + C3: the assertions and the event-log expectations, default build).

A fault is one change on one line of a mode file (never the scenarios): a comparison flipped, `&&` and
`||` swapped, a `!` dropped, a number made one larger or smaller, a reset (`x = 0;`, `= false`) or a
counter step (`+= n`) dropped, a team swapped, `min` and `max` swapped, `+` and `-` swapped. Comments and
strings are never touched. Sites are drawn round-robin over the kinds, in source order, up to the limit.

Verdicts: caught (a test or scenario fails, or an expectation of its log), survived, stillborn (does not
compile). A survivor is classified: `same text` when it compiles to the mode's own bytes (equivalent);
`no difference seen` when `overrust compare` finds the same behaviour in every simulated world (possibly
equivalent, to be confirmed by reading it); else `missing test`."""

import os
import random
import re

import mode as modes
import tracelog
from checks import compile_to, compare
from context import FAIL, PASS

KINDS = [
    ("comparison", re.compile(r"(?<=\s)(>=|<=|==|!=|>|<)(?=\s)"),
     {">=": ">", ">": ">=", "<=": "<", "<": "<=", "==": "!=", "!=": "=="}),
    ("logic", re.compile(r"(?<=\s)(&&|\|\|)(?=\s)"), {"&&": "||", "||": "&&"}),
    ("negation", re.compile(r"(?<![\w!])!(?=[\w(])"), {"!": ""}),
    ("team", re.compile(r"\bTeam::Team([12])\b"), {"1": "2", "2": "1"}),
    ("min-max", re.compile(r"\b(min|max)(?=\()"), {"min": "max", "max": "min"}),
    ("arithmetic", re.compile(r"(?<=\s)([+\-])(?=\s)"), {"+": "-", "-": "+"}),
    ("number+1", re.compile(r"(?<![\w.])(\d+)(?![\w.])"), None),
    ("number-1", re.compile(r"(?<![\w.])(\d+)(?![\w.])"), None),
]
RESET = re.compile(r"^\s*[\w.]+\s*=\s*(0|false|null)\s*;\s*$")
STEP = re.compile(r"^\s*[\w.]+\s*[+-]=\s*[\w.]+\s*;\s*$")
STRING = re.compile(r'"(?:[^"\\]|\\.)*"')


def code_part(line):
    """The line with its strings blanked and its comment cut, the same length up to the comment."""
    blanked = STRING.sub(lambda m: '"' + " " * (len(m.group(0)) - 2) + '"', line)
    cut = blanked.find("//")
    return blanked if cut < 0 else blanked[:cut]


def test_lines(lines):
    """Line numbers inside `#[test]` functions: faults there test the tests, not the mode, so C6 plants
    none (they compile to the same mode and would count as survivors)."""
    inside, pending, depth = set(), False, 0
    for i, line in enumerate(lines):
        code = code_part(line)
        if depth == 0:
            if code.strip().startswith(("#[test]", "#[test(")):
                pending = True
                continue
            if not pending:
                continue
            if "{" not in code:
                inside.add(i)
                continue
        inside.add(i)
        depth += code.count("{") - code.count("}")
        if depth <= 0:
            depth, pending = 0, False
    return inside


def is_test_file(path):
    """A module of tests (tests.ovr, tests/..., test_*.ovr): its helpers serve the tests, so faults
    there would judge the tests, not the mode."""
    parts = os.path.normpath(path).split(os.sep)
    name = parts[-1]
    return name in ("tests.ovr", "test.ovr") or name.startswith("test_") or "tests" in parts[:-1]


def sites(path):
    """Every fault one can plant in a file: (kind, line number, new line, what)."""
    lines = modes.read(path).split("\n")
    out = {k[0]: [] for k in KINDS}
    out["dropped reset"], out["dropped step"] = [], []
    tests = test_lines(lines)
    for i, line in enumerate(lines):
        if i in tests:
            continue
        code = code_part(line)
        if not code.strip() or code.lstrip().startswith(("use ", "#[", "///", "//!")):
            continue
        if RESET.match(code):
            out["dropped reset"].append((i, "", f"dropped `{line.strip()}`"))
        if STEP.match(code):
            out["dropped step"].append((i, "", f"dropped `{line.strip()}`"))
        for kind, rx, swap in KINDS:
            for m in rx.finditer(code):
                tok = m.group(1) if m.groups() else m.group(0)
                if kind == "negation" and code[m.start():m.start() + 2] == "!=":
                    continue
                if kind in ("number+1", "number-1"):
                    n = int(tok)
                    new = str(n + 1 if kind == "number+1" else n - 1)
                    if new.startswith("-"):
                        continue
                else:
                    new = swap[tok]
                s, e = m.span(1) if m.groups() else m.span(0)
                changed = line[:s] + new + line[e:]
                out[kind].append((i, changed, f"`{line[s:e] or tok}` -> `{new}`: {changed.strip()}"))
    return lines, out


def choose(m, limit, seed=None):
    """Faults drawn round-robin over the kinds and files, up to `limit`."""
    pools = []
    for path in m.sources:
        if is_test_file(path):
            continue
        lines, per = sites(path)
        for kind, items in per.items():
            for i, new, what in items:
                pools.append((kind, path, lines, i, new, what))
    by_kind = {}
    for p in pools:
        by_kind.setdefault(p[0], []).append(p)
    if seed is not None:
        # A random draw, for a score not measured against the faults the tests were written for.
        rng = random.Random(seed)
        for items in by_kind.values():
            rng.shuffle(items)
    chosen, k = [], 0
    kinds = [k for k in by_kind]
    while len(chosen) < limit and any(by_kind.values()):
        kind = kinds[k % len(kinds)]
        k += 1
        if by_kind[kind]:
            # spread over the file: take from the front, then the back, alternately
            item = by_kind[kind].pop(0 if len(by_kind[kind]) % 2 else -1)
            chosen.append(item)
    return chosen, len(pools)


def plant(item):
    kind, path, lines, i, new, what = item
    changed = list(lines)
    if new == "":
        changed[i] = ""
    else:
        changed[i] = new
    return {path: "\n".join(changed)}


def run(ctx, original_text):
    chosen, total = choose(ctx.mode, ctx.faults, ctx.fault_seed)
    rows = []

    def judge(item):
        n = chosen.index(item) + 1
        kind, path, lines, i, new, what = item
        where = f"{os.path.relpath(path, ctx.mode.folder)}:{i + 1}"
        dest = ctx.tmp("c6", f"f{n:03}")
        entry = modes.copy_mode(ctx.mode, dest, replace=plant(item))
        row = {"id": f"F{n:02}", "kind": kind, "at": where, "fault": what, "cmds": []}
        text, rc = compile_to(ctx, os.path.relpath(entry, dest), os.path.join(dest, "mode.ow"), [], cwd=dest)
        row["cmds"].append(rc.cmd)
        if text is None:
            row["verdict"] = "stillborn"
            return row
        res, rt = ctx.run_tests("default", cwd=dest, entry=os.path.relpath(entry, dest))
        row["cmds"].append(rt.cmd)
        failed = [t for t, v in res.items() if v["result"] != "passed"]
        if not res:
            row.update(verdict="caught", by="the tests did not run: " + (rt.err.strip().splitlines() or ["?"])[-1])
            return row
        if failed:
            row.update(verdict="caught", by="test " + ", ".join(failed[:4]) + (" ..." if len(failed) > 4 else ""))
            return row
        for s in ctx.mode.scenarios:
            if not s.log:
                continue
            trace, r = ctx.trace(s.test, cwd=dest, entry=os.path.relpath(entry, dest), keep=False)
            row["cmds"].append(r.cmd)
            if trace is None:
                continue
            log = tracelog.actions(trace)
            for e in s.log:
                seen, ok = tracelog.match(log, e)
                if not ok:
                    row.update(verdict="caught", by=f"{s.test}'s log: expected {tracelog.describe(e)}, saw {seen}")
                    return row
        row["verdict"] = "survived"
        if text == original_text:
            row["class"] = "equivalent (same compiled text)"
        else:
            same, r, first = compare(ctx, ctx.tmp("c6", "original.ow"), os.path.join(dest, "mode.ow"), 120)
            row["cmds"].append(r.cmd)
            row["class"] = "no difference seen in the simulated worlds (possibly equivalent)" if same \
                else "missing test"
            if not same:
                row["difference"] = first[:3]
        return row

    with open(ctx.tmp("c6", "original.ow"), "w", encoding="utf-8", newline="") as f:
        f.write(original_text)
    rows = ctx.pool(judge, chosen)
    caught = sum(1 for x in rows if x["verdict"] == "caught")
    stillborn = sum(1 for x in rows if x["verdict"] == "stillborn")
    judged = len(rows) - stillborn
    equivalent = sum(1 for x in rows if x.get("class", "").startswith("equivalent"))
    possibly = sum(1 for x in rows if x.get("class", "").startswith("no difference"))
    score = caught / judged if judged else 0.0
    score_ex = caught / (judged - equivalent - possibly) if judged - equivalent - possibly else 0.0
    verdict = PASS if judged >= 15 and score >= 0.8 else FAIL
    return {"verdict": verdict, "rows": rows, "sites": total, "planted": len(rows), "seed": ctx.fault_seed, "stillborn": stillborn,
            "judged": judged, "caught": caught, "survived": judged - caught, "equivalent": equivalent,
            "possibly_equivalent": possibly, "score": round(score, 3), "score_without_equivalents":
            round(score_ex, 3),
            "rule": "PASS when at least 15 faults compile and at least 80% of them are caught (the score "
                    "counts every survivor, equivalent or not); each survivor is classified"}

