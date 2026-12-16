"""A test passes or fails on the mode that ships, not on another one.

`overrust test` compiles the mode with its tests; `compile` without them. Round 5 found a test that passed
because, in the test build alone, what the test said of an expression changed a rule of the mode. Here the
mode of `carry` is compiled alone and simulated; its settled numbers are what a test must see. Two tests
assert them: a control that does nothing else, and one that first says things of the mode's own expressions
through functions with declared types. The control must pass, or the test world is not the simulator's and
the case is only noted; then the other must pass too.
Cannot see: values that are not numbers; tests with players or events of their own."""

import json
import random

from c_carry import EXPRS, put, typed
from c_isolation import patient
from core import Case, Finding, verdict
from tool import Work, simulate

SAYS = ["!{b}", "!!{b}", "{b} == true", "{b} != false", "{n} + 1", "[{b}, {b2}]"]
SETTLED, LATER = 6, 9                   # seconds: the asserts; a later look that must agree


def cases(ctx, seeds, start=0):
    for seed in range(start, start + seeds):
        yield Case("tested", f"typed/{seed}", lambda c, s=seed: run(c, s))


def claims(seed, mode):
    """Statements of a test that say things of the mode's expressions and assert nothing."""
    r = random.Random(f"tested/{seed}")
    text = "\n".join(mode)
    asked = "\n".join(x for x in mode if x.startswith('rule "when'))     # what the `when` rules test first
    used = [e for e in EXPRS if e in asked] or [e for e in EXPRS if e in text] or EXPRS[:2]

    def seen(kind):
        e = r.choice(used)
        return f"all_{kind}(){e[5:]}" if e.startswith("cells[") and r.random() < 0.6 else f"as_{kind}({e})"
    says = [r.choice(SAYS[:2]) for _ in used] + [r.choice(SAYS) for _ in range(r.randint(0, 2))]
    out, kinds = [], iter(used * 2)

    def one(e):
        return f"all_bool(){e[5:]}" if e.startswith("cells[") and r.random() < 0.6 else f"as_bool({e})"
    for i, say in enumerate(says):
        e = next(kinds, None)
        b = one(e) if e and i < len(used) else seen("bool")
        out.append(f"    let _q{i} = " + put(say, b=b, b2=seen("bool"), n=seen("num")) + ";")
    return out


def test(name, says, values):
    return [f"#[test(seconds: {LATER + 3})]", f"fn {name}() {{", *says, f"    wait({SETTLED});",
            *(f"    assert_eq({n}, {v});" for n, v in values.items()), "}"]


def run(ctx, seed):
    mode, _ = typed(seed)
    files = {"main.ovr": "\n".join(mode) + "\n"}
    with Work(files) as w:
        r = patient(ctx, w, ())
        if r.code != 0:
            return [verdict(ctx, r, files)[1]]
        early, late = (simulate(ctx.sim, w.path, r.out, s, None)[0] for s in (SETTLED, LATER))
    if not early or not late:
        return []
    values = {n: v for n, v in early.items() if n in ("runs", "marks", "at") and isinstance(v, (int, float))
              and late.get(n) == v}
    if not values:
        return []
    control, said = (outcome(ctx, mode, test("agrees", s, values)) for s in ([], claims(seed, mode)))
    ctx.count("tested: tests run")
    if control is None or said is None:
        return []
    if not control[0]:
        ctx.count("tested: control failed: the test world is not the simulator's")
        return [Finding("tested", "the control test fails: the test world is not the simulator's (harness)",
                        control[1], control[2], "overrust test main.ovr", note=True)]
    if said[0]:
        return []
    return [Finding("tested", "a test sees a mode other than the one that ships", said[1], said[2],
                    "overrust test main.ovr, against overrust compile main.ovr && overrust simulate",
                    f"shipped, after {SETTLED} s: {values}")]


def outcome(ctx, mode, lines):
    """(passed, what it said, files) of one test, or None when it could not run."""
    files = {"main.ovr": "\n".join(mode + lines) + "\n"}
    with Work(files) as w:
        r = ctx.patient("test", lambda limit: ctx.exe("test", "main.ovr", "-q", "--message-format", "json",
                                                      cwd=w.path, limit=limit * 4))
    results = [json.loads(x) for x in r.out.splitlines() if x.startswith("{")]
    tests = [x for x in results if x.get("type") == "test"]
    if not tests:
        return None
    return tests[0]["result"] == "passed", str(tests[0].get("message"))[:300], files
