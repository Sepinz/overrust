"""Oracle (b): every right test passes and every wrong test fails, and no right test is "not run".

Feature programs (forge.py). The right tests' values are computed from the source in Python; each wrong
test is its right one off by one, or `assert(false)`. A test build refused for a Workshop limit near the
limit is accepted (round 8). A failure that one feature, taken away, makes go is named as the known
defect that feature stands for (forgework.ABLATIONS); otherwise it is new.
A test that "does not fit on the mode" (E0476) is accepted when it says so truly: N needed, M left, N > M, M
equal to 128 less the slots of that kind the mode's compiled text declares (as `compile` gives it), and `compile --test NAME` says
E0476 with a span inside the test function. Otherwise it is a finding: wrong numbers, no E0476, or a span outside.
Cannot see: whether N itself is right (what the test needs is the build's own count); tests with their own players
or events; values that are not numbers."""

import json
import re

import forgework as fw
from core import Finding
from tool import Work

FIT = re.compile(r"does not fit on the mode: it needs (\d+) (global variables?|player variables?|subroutines?) of its own,"
                 r" and the mode leaves (\d+) of the Workshop's (\d+)")


def used_in(text):
    """{"global": n, "player": n, "subroutine": n}: the slots the compiled text declares, and the limit (128)."""
    used, block, section = {"global": 0, "player": 0, "subroutine": 0}, None, None
    for line in text.splitlines():
        s = line.strip()
        if line in ("variables", "subroutines"):
            block, section = line, ("subroutine" if line == "subroutines" else None)
        elif line == "}":
            block = None
        elif block == "variables" and s in ("global:", "player:"):
            section = s[:-1]
        elif block and section and re.match(r"\d+: ", s):
            used[section] += 1
    return used


def left_of(used, kind):
    """What the mode leaves of `kind` of the Workshop's 128."""
    return 128 - used["subroutine" if kind.startswith("subroutine") else kind.split()[0]]


def inside(e, start, end):
    """Whether the JSON diagnostic `e` is placed in main.ovr within lines start..end. A diagnostic with no
    place (`"file": null`, the span a DUMMY) is not."""
    file, line, last = e.get("file") or "", e.get("line") or 0, e.get("end_line") or 0
    return file.endswith("main.ovr") and 0 < start <= line and last <= end


def fit_wrongs(ctx, p, verdict):
    """Judge every "does not fit" answer; return (what is wrong, the names rightly refused)."""
    out, fine, stats = [], [], None
    for name in p.right + p.wrong:
        result, message = verdict.get(name, ("missing", ""))
        m = FIT.search(message)
        if result != "failed" or not m:
            continue
        need, kind, left, limit = int(m.group(1)), m.group(2), int(m.group(3)), int(m.group(4))
        with Work(p.files()) as w:
            if stats is None:          # the mode as `compile` gives it, in the row's flags
                r = ctx.exe.compile(w.path, *p.flags, "-q", "--no-analysis")
                stats = used_in(r.out) if r.code == 0 else {}
            d = ctx.exe("compile", "main.ovr", *p.flags, "--test", name, "--message-format", "json", cwd=w.path)
        said = [json.loads(x) for x in (d.out + "\n" + d.err).splitlines() if x.startswith("{")]
        e = next((x for x in said if x.get("code") == "E0476"), None)
        lines = p.files()["main.ovr"].splitlines()
        start = next((i + 1 for i, x in enumerate(lines) if x.startswith(f"fn {name}(")), 0)
        end = next((i + 1 for i in range(start, len(lines)) if lines[i] == "}"), 0)
        truth = left_of(stats, kind) if stats else None
        if need <= left or (truth is not None and truth != left):
            out.append(("fit numbers", f"{name}: says it needs {need} and the mode leaves {left}; the mode leaves {truth}"))
        elif e is None:
            out.append(("fit unsaid", f"{name}: `test` says it does not fit, `compile --test` has no E0476"))
        elif not inside(e, start, end):
            out.append(("fit span", f"{name}: E0476 at {e.get('file')}:{e.get('line')}-{e.get('end_line')}, "
                                    f"the test is lines {start}-{end}"))
        else:
            fine.append(name)
            ctx.count("verdicts: a test rightly does not fit (E0476)")
    return out, fine


def cases(ctx, seeds, start=0):
    return fw.cases("verdicts", ctx, seeds, start, run)


def wrongs(p, verdict):
    """What is wrong with these test results, as (kind, text) pairs."""
    out = []
    for name in p.right:
        result, message = verdict.get(name, ("missing", ""))
        if result == "passed":
            continue
        if message.startswith("not run"):
            out.append(("not run", f"{name}: {message[:200]}"))
        elif fw.limited(message):
            continue
        elif message.strip() == "does not compile" and p.row["pressure"] != "none":
            out.append(("unsaid", f"{name}: {message}"))
        elif result == "missing":
            out.append(("missing", f"{name}: no result"))
        else:
            out.append(("fails", f"{name}: {message[:200]}"))
    for name in p.wrong:
        result, message = verdict.get(name, ("missing", ""))
        if result == "failed" and not message.startswith("not run") and "does not compile" not in message:
            continue
        if fw.limited(message) or (message.strip() == "does not compile" and p.row["pressure"] != "none"):
            continue
        out.append(("wrong passes" if result == "passed" else "wrong not judged", f"{name}: {result} {message[:200]}"))
    return out


SIGNATURES = {"fit numbers": "a test does not fit, by numbers that are not true",
              "fit unsaid": "a test does not fit, and E0476 is not said",
              "fit span": "E0476 is not at the test",
              "not run": "a right test is not run", "fails": "a right test fails", "missing": "a test gives no result",
              "unsaid": "near a limit a test's build does not compile, and says not why",
              "wrong passes": "a wrong test passes", "wrong not judged": "a wrong test fails for another reason"}


def run(ctx, p):
    if not fw.fit(ctx, p):
        ctx.count("verdicts: no pressure possible")
        return []
    r = fw.compile_mode(ctx, p)
    if r.code != 0:
        f = fw.refusal(ctx, p, r, "the mode")
        return [f] if f else []
    r, verdict = fw.tests(ctx, p)
    fits, fine = fit_wrongs(ctx, p, verdict)
    if fine:        # rightly refused: as good as passed for a right test, as failed for a wrong one
        verdict = {**verdict, **{n: ("passed" if n in p.right else "failed", "") for n in fine}}
    bad = fits + wrongs(p, verdict)
    if not verdict:
        f = fw.refusal(ctx, p, r, "the tests' build")
        return [f] if f else []
    ctx.count("verdicts: programs tested")
    if not bad:
        return []
    kind, text = bad[0]
    if all(k == "unsaid" for k, _ in bad):     # near a limit the test may well not fit; only the silence is wrong
        return [Finding("verdict", SIGNATURES[kind], text + f" (row {p.row})", p.files(),
                        f"overrust test main.ovr {' '.join(p.flags)}", r.out[-3000:], None, True)]
    bad = [b for b in bad if b[0] != "unsaid"]
    kind, text = bad[0]

    def still(q):
        return any(k == kind for k, _ in wrongs(q, fw.tests(ctx, q)[1]))

    def shows(files):
        rr, v = fw.tests(ctx, p, files)
        return any(k == kind for k, _ in wrongs(p, v))
    # The known labels (R8-x, R7-x, R6-3) are all right tests "not run": a test that runs and fails is never one of
    # them (taking the packages away also takes away `right_tk_rule`, which would hide mutant M21 behind R8-2).
    known = fw.attribute(ctx, p, still) if kind == "not run" else None
    return [Finding("verdict", SIGNATURES[kind], "; ".join(t for _, t in bad[:3]) + f" (row {p.row})", p.files(),
                    f"overrust test main.ovr {' '.join(p.flags)}", r.out[-3000:], shows, False, known)]
