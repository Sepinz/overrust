"""Oracle (a): `compile` gives byte for byte the same text with and without every test, the helper only
tests call, and the package only tests use (also gone from overrust.toml).

Feature programs (forge.py), in their row's flags. A difference is named as a known defect when one
feature taken away makes it go. Cannot see: other reports (stats, explain: see `isolation`); a
difference that is in what the text does but not in the text is impossible here, as the text is compared."""

import forgework as fw
from core import Finding
from c_isolation import difference


def cases(ctx, seeds, start=0):
    return fw.cases("frozen", ctx, seeds, start, run)


def texts(ctx, p, files=None):
    from tool import Work
    files = files or p.files(True)
    out = []
    for f in (fw.without_tests(files), files):
        with Work(f) as w:
            out.append(ctx.exe.compile(w.path, *p.flags, "-q", "--no-analysis"))
    return out


def run(ctx, p):
    if not fw.fit(ctx, p):
        return []
    a, b = texts(ctx, p)
    if a.code or b.code:
        f = fw.refusal(ctx, p, a if a.code else b, "the mode" if a.code else "the mode with its tests")
        if a.code != b.code and (f is None or b.code):
            n7 = "N7" if b.code and fw.limited(b.err) and "tk" in p.test_only else None
            if n7 is None:
                def decides(q):
                    x, y = texts(ctx, q)
                    return x.code != y.code
                n7 = fw.attribute(ctx, p, decides, "frozen")
            f = Finding("frozen", "the tests decide whether the mode compiles", f"without {a.code}, with {b.code}",
                        p.files(), f"overrust compile main.ovr {' '.join(p.flags)}", (a.err + b.err)[:3000], None,
                        False, n7)
        return [f] if f else []
    ctx.count("frozen: programs compared")
    if a.out == b.out:
        return []

    def still(q):
        x, y = texts(ctx, q)
        return x.code == 0 and y.code == 0 and x.out != y.out

    def shows(files):
        x, y = texts(ctx, p, files)
        return y.code == 0 and x.code == 0 and x.out != y.out
    return [Finding("frozen", "tests, a helper or a test-only package change the compiled mode",
                    f"{difference(a.out, b.out)} (row {p.row})", p.files(),
                    f"overrust compile main.ovr {' '.join(p.flags)}, with and without the tests",
                    f"without:\n{a.out[:20000]}\n\nwith:\n{b.out[:20000]}", shows, False, fw.attribute(ctx, p, still, "frozen"))]
