"""Oracle (b): every right test passes and every wrong test fails, and no right test is "not run".

Feature programs (forge.py). The right tests' values are computed from the source in Python; each wrong
test is its right one off by one, or `assert(false)`. A test build refused for a Workshop limit near the
limit is accepted (round 8). A failure that one feature, taken away, makes go is named as the known
defect that feature stands for (forgework.ABLATIONS); otherwise it is new.
Cannot see: tests with their own players or events; values that are not numbers."""

import forgework as fw
from core import Finding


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


SIGNATURES = {"not run": "a right test is not run", "fails": "a right test fails", "missing": "a test gives no result",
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
    bad = wrongs(p, verdict)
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
    known = fw.attribute(ctx, p, still)
    return [Finding("verdict", SIGNATURES[kind], "; ".join(t for _, t in bad[:3]) + f" (row {p.row})", p.files(),
                    f"overrust test main.ovr {' '.join(p.flags)}", r.out[-3000:], shows, False, known)]
