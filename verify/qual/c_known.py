"""Each finding of the review rounds and of this harness, tried on the build: see corpus.py."""

from core import Case, Finding, broken, command_of
from corpus import ALL, Wrong
from tool import Work, first_error, messages_of, simulate


def cases(ctx, _seeds, _start=0):
    for k in ALL:
        yield Case("known", k.id, lambda c, k=k: run(c, k))


def run(ctx, k):
    with Work(k.files) as w:
        p = Probe(ctx, w)
        try:
            k.judge(p)
            why = None
        except Wrong as e:
            why = str(e)
    ctx.notes.setdefault("known findings", {})[k.id] = why or "right"
    if why is None:
        return []
    return [Finding("known", f"{k.id}: {k.title}", why, k.files, p.last and command_of(p.last), p.detail, None, k.note,
                    k.id)]


class Probe:
    """One program in a folder, and what a probe may ask of the build."""

    def __init__(self, ctx, work):
        self.ctx, self.work, self.last, self.detail = ctx, work, None, ""

    def command(self, *args):
        r = self.ctx.patient(args[0], lambda limit: self.ctx.exe(*args, cwd=self.work.path, limit=limit))
        self.last, self.detail = r, r.err[:3000] or r.out[:20000]
        if broken(r):
            raise Wrong(f"{broken(r)}: {args[0]} after {r.seconds:.0f} s")
        return r

    def text(self, extra="", flags=(), file="main.ovr"):
        """The compiled text, with `extra` lines at the end of one file."""
        as_it_is = self.work.files[file]
        self.work.put({file: as_it_is + (extra and extra + "\n")})
        r = self.command("compile", "main.ovr", *flags, "-q", "--no-analysis")
        self.work.put({file: as_it_is})
        if r.code != 0:
            raise Wrong("refused: " + ": ".join(first_error(r) or (r.err[:200],)))
        return r.out

    def refusal(self):
        r = self.command("compile", "main.ovr", "-q", "--no-analysis")
        return (first_error(r) or ("?",))[0] if r.code else None

    def ends(self):
        """Compiled or refused, but ended and did not crash."""
        self.command("check", "main.ovr")

    def finals(self, seconds, scenario):
        values, r, clipped = simulate(self.ctx.sim, self.work.path, self.text(), seconds, scenario)
        if values is None or clipped:
            raise Wrong(f"the simulator gave no result: {r.err[:200]}")
        return values

    def messages(self):
        r, said = messages_of(self.ctx.exe, self.work.path)
        self.last, self.detail = r, r.err[:3000]
        if broken(r) or r.code != 0:
            raise Wrong(f"{broken(r) or 'refused'}: {[m['message'] for m in said if m['severity'] == 'error']}")
        return said

    def tests(self):
        r = self.command("test", "main.ovr", "-q")
        if r.code != 0:
            raise Wrong("the test fails: " + (r.out + r.err).strip()[:200])

    def same_report(self, tests, *args):
        def lines():
            r = self.command(args[0], "main.ovr", *args[1:], "-q", "--no-analysis")
            if r.code != 0:
                raise Wrong(f"no report: {r.err[:200]}")
            return [x for x in r.out.splitlines() if not x.startswith("time ")]
        before = lines()
        self.work.put({"main.ovr": self.work.files["main.ovr"] + tests + "\n"})
        if lines() != before:
            raise Wrong("the report differs with a test")
