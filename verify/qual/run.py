"""Qualify a compiler binary: python -I verify/qual/run.py --exe PATH [--seeds N] [--check NAME]

See README.md. Exits with 0 only when every check ran and found nothing."""

import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import argparse
import shlex
import collections
import hashlib
import importlib
import json
import re
import subprocess
import threading
import time
import traceback
from concurrent.futures import ThreadPoolExecutor, wait

from core import Context, Finding
from proc import Stopped, stop_all, survivors
from reduce import reduce
from tool import Build, Starved

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
WORKERS = 6
# The seeds of each check in the fast and the deep mode.
CHECKS = {"known": (1, 1), "isolation": (24, 400), "carry": (20, 400), "tested": (30, 400), "packages": (12, 250),
          "termination": (40, 800), "equivalence": (40, 1500),
          "live": (60, 1500), "order": (40, 800), "left": (40, 1200), "released": (40, 1500), "budgets": (6, 150),
          "determinism": (5, 100), "sweep": (1, 1)}
LIMITS = (6, 20)            # seconds for one command, fast and deep
LEFT = 3                    # seconds a killed process has to go
SAVED = 10                  # findings of one kind whose programs are saved
REDUCE = (6, 40)            # seconds to spend on making one finding smaller


def options(argv):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--exe", help="the build to qualify")
    p.add_argument("--baseline", help="the released build, for what it accepts (default: rc4.exe beside --exe)")
    p.add_argument("--sim", help="the build whose simulator runs the compiled text (default: --exe)")
    p.add_argument("--seeds", type=int, help="seeds for each check, in place of the mode's own number")
    p.add_argument("--start", type=int, default=0, help="the first seed")
    p.add_argument("--check", action="append", choices=list(CHECKS), help="only this check (may be repeated)")
    p.add_argument("--case", help="only the cases with this id, as a finding names them")
    p.add_argument("--deep", action="store_true", help="many more seeds, every variant and report")
    p.add_argument("--workers", type=int, default=WORKERS, help=f"processes at once, at most {WORKERS}")
    p.add_argument("--out", help="where to write findings and the summary (default: a folder under the temp folder)")
    p.add_argument("--budget", type=float, help=f"seconds the whole run may take (default {BUDGET[0]}, deep {BUDGET[1]})")
    p.add_argument("--flags", help="compiler flags added after every case's own to each compile, test, check, stats "
                   "and explain of --exe and the baseline, e.g. --flags=\"--experimental all\" (with `=`); checks that compare flag "
                   "sets then compare less")
    p.add_argument("--no-reduce", action="store_true", help="do not look for smaller programs")
    p.add_argument("--self-test", action="store_true", help="test the harness itself, without a build")
    return p.parse_args(argv)


def self_test():
    import unittest
    suite = unittest.defaultTestLoader.discover(HERE, "test_*.py", HERE)
    return 0 if unittest.TextTestRunner(verbosity=1).run(suite).wasSuccessful() else 1


def context(o):
    limit = LIMITS[o.deep]
    baseline = o.baseline or beside(o)
    extra = shlex.split(o.flags or "")
    exe = Build(o.exe, limit, extra)
    sim = Build(o.sim, limit) if o.sim else exe
    return Context(exe, sim, Build(baseline, limit, extra) if baseline else None,
                   REPO, o.deep)


def guarded(case, ctx):
    """Run a case. An exception here is the harness's own fault: it fails the run under its own name."""
    try:
        return case.run(ctx), None
    except Stopped:
        return [], "stopped"
    except Exception:       # the report must name the case, whatever went wrong in it
        return [], traceback.format_exc()


def safely(shows):
    """For the reducer: a candidate that could not be judged does not show the finding."""
    def judge(files):
        try:
            return shows(files)
        except Starved:
            return False
    return judge


def slug(text):
    return re.sub(r"[^A-Za-z0-9]+", "-", text).strip("-")[:60]


def save(out, o, case, f, number):
    """Write a finding's program, its smaller form, and how to see it again."""
    folder = os.path.join(out, case.check, f"{number:03}-{slug(f.signature)}")
    again = f'python -I verify/qual/run.py --exe "{o.exe}" --check {case.check} --case {case.id}'
    again += "".join(f' --{n}="{getattr(o, n)}"' for n in ("sim", "baseline", "flags") if getattr(o, n))
    again += " --deep" if o.deep else ""
    parts = {"program": f.files}
    small = None
    if f.shows and not o.no_reduce:
        try:
            small = reduce(f.files, safely(f.shows), REDUCE[o.deep])
        except Exception:
            small = None
            f.detail += "\n\nthe reducer failed:\n" + traceback.format_exc()
        if small:
            parts["minimised"] = small
    for part, files in parts.items():
        for name, text in files.items():
            path = os.path.join(folder, part, name)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8", newline="\n") as h:
                h.write(text.replace(" //!", "") if part == "minimised" else text)
    os.makedirs(folder, exist_ok=True)
    record = {"check": case.check, "case": case.id, "kind": f.kind, "signature": f.signature, "message": f.message,
              "command": f.command, "repeat": again, "minimised": bool(small), "note": f.note}
    with open(os.path.join(folder, "finding.json"), "w", encoding="utf-8", newline="\n") as h:
        json.dump(record, h, indent=1)
    if f.detail:
        with open(os.path.join(folder, "detail.txt"), "w", encoding="utf-8", newline="\n") as h:
            h.write(f.detail)
    return {**record, "folder": folder}


def gather(check, ctx, o):
    number = o.seeds or CHECKS[check][o.deep]
    cases = list(importlib.import_module("c_" + check).cases(ctx, number, o.start))
    return [c for c in cases if not o.case or c.id == o.case]


def execute(ctx, o, checks):
    """Run the checks. Returns (findings in order, harness errors, per check figures)."""
    found, errors, figures = [], [], {}
    for check in checks:
        start = time.perf_counter()
        cases = gather(check, ctx, o)
        try:
            done = parallel(o, lambda c: guarded(c, ctx), cases)
        except Overrun as e:
            errors.append({"check": check, "case": "(the rest)", "error": str(e)})
            o.overrun = True
            break
        for case, (fs, error) in zip(cases, done):
            found += [(case, f) for f in fs if f]
            if error:
                errors.append({"check": check, "case": case.id, "error": error})
        figures[check] = {"cases": len(cases), "seconds": round(time.perf_counter() - start, 1)}
        say(f"  {check}: {len(cases)} cases, {sum(c.check == check and not f.note for c, f in found)} findings, "
            f"{figures[check]['seconds']} s")
    return found, errors, figures


class Overrun(Exception):
    """The run, or one case of it, took longer than it may. Its threads are left to die with the process."""


BUDGET = (900, 7200)        # seconds a whole run may take: fast, deep
CASE = (120, 600)           # seconds one case may take
busy = {}                   # thread id: (case or item, start)


def parallel(o, work, items):
    """`work` of each item, in order, with a word every minute. Whatever ends this early, Ctrl+C too, an
    item or the run out of time, takes the children with it; a case out of time is named with its stack."""
    pool, out = ThreadPoolExecutor(max(1, min(o.workers, WORKERS))), []

    def timed(x):
        busy[threading.get_ident()] = (x, time.monotonic())
        try:
            return work(x)
        finally:
            busy.pop(threading.get_ident(), None)
    try:
        heard = time.monotonic()
        for i, f in enumerate([pool.submit(timed, x) for x in items]):
            while not wait([f], 0.5).done:
                now = time.monotonic()
                late = [(t, x) for t, (x, s) in list(busy.items()) if now - s > CASE[o.deep]]
                if late or now > o.ends:
                    raise Overrun(stacks(late or [(t, x) for t, (x, _) in busy.items()],
                                         "a case ran out of time" if late else "the run ran out of time"))
                if now - heard > 60:
                    heard = now
                    say(f"    {i} of {len(items)} done")
            out.append(f.result())
        return out
    except BaseException:
        stop_all()
        pool.shutdown(wait=False, cancel_futures=True)
        raise
    finally:
        pool.shutdown(wait=False, cancel_futures=True)


def stacks(threads, why):
    frames = sys._current_frames()
    return why + "".join(f"\n--- {getattr(x, 'id', x)}\n" + "".join(traceback.format_stack(frames[t]))
                         for t, x in threads if t in frames)


def say(text):
    print(text, flush=True)


def group(found):
    groups = collections.OrderedDict()
    for case, f in found:
        groups.setdefault((case.check, f.signature, f.note), []).append((case, f))
    return groups


def record(out, o, groups):
    """Save the first finding of each group with a smaller form, the next ones as they are, and of the
    rest, which would only fill the disk, the line in the summary."""
    jobs = []
    for members in groups.values():
        for i, (case, f) in enumerate(members[:SAVED]):
            if i:
                f.shows = None
            jobs.append((case, f, i))
    return parallel(o, lambda j: save(out, o, *j[1], j[0]), list(enumerate(((c, f) for c, f, _ in jobs), 1)))


def hash_of(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def head():
    r = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=HERE, capture_output=True, text=True, check=False,
                       timeout=60)
    return r.stdout.strip() or "unknown"


def report(o, ctx, out, groups, saved, errors, figures, seconds, skipped):
    rows, at = [], 0
    for (check, signature, note), members in groups.items():
        first = saved[at]
        at += min(len(members), SAVED)
        rows.append({"check": check, "signature": signature, "count": len(members), "note": note,
                     "message": first["message"], "cases": [c.id for c, _ in members], "folder": first["folder"], "repeat": first["repeat"]})
    real = [r for r in rows if not r["note"]]
    summary = {"exe": os.path.abspath(o.exe), "sha256": hash_of(o.exe),
               "version": o.version, "sim": ctx.sim.exe, "flags": list(ctx.exe.extra),
               "baseline": ctx.baseline and ctx.baseline.exe, "harness": head(), "mode": "deep" if o.deep else "fast",
               "start": o.start, "seeds": o.seeds, "seconds": round(seconds, 1), "checks": figures,
               "passed": not real and not errors and not skipped, "findings": sum(r["count"] for r in real),
               "groups": rows, "harness_errors": errors, "not_run": skipped,
               "counts": dict(sorted(ctx.counts.items())), "notes": ctx.notes}
    with open(os.path.join(out, "summary.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(summary, f, indent=1)
    lines = [f"{'PASSED' if summary['passed'] else 'FAILED'}: {summary['version']} {os.path.basename(o.exe)} "
             f"({summary['mode']}, {summary['seconds']} s)"]
    for r in rows:
        lines += [f"{'note   ' if r['note'] else 'FINDING'} {r['check']}: {r['signature']} (x{r['count']})",
                  f"        {r['message'][:400]}", f"        {r['folder']}", f"        {r['repeat']}"]
    for last, same in by_last_line(errors).items():
        lines += [f"HARNESS ERROR {same[0]['check']} {same[0]['case']} (x{len(same)}): {last}", same[0]["error"]]
    lines += [f"NOT RUN: {s}" for s in skipped]
    lines += ["counts:", *(f"  {n:7}  {what}" for what, n in summary["counts"].items())]
    lines += [f"{name}: {json.dumps(v)[:1500]}" for name, v in ctx.notes.items()]
    with open(os.path.join(out, "summary.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    print("\n".join(lines))
    return 0 if summary["passed"] else 1


def by_last_line(errors):
    out = collections.OrderedDict()
    for e in errors:
        out.setdefault(e["error"].strip().splitlines()[-1][:200], []).append(e)
    return out


def default_out(exe):
    import tempfile
    stem = os.path.splitext(os.path.basename(exe))[0]
    return os.path.join(tempfile.gettempdir(), "overrust-qual", f"{stem}-{time.strftime('%Y%m%d-%H%M%S')}")


def main(argv=None):
    """`qualify`, and then the check that nothing it started is left."""
    o = options(argv)
    try:
        code = qualify(o)
    except KeyboardInterrupt:
        print("run.py: stopped", file=sys.stderr)
        code = 130
    finally:
        left = survivors([p for p in (o.exe, o.sim, o.baseline or beside(o)) if p], LEFT)
        for pid, exe in left:
            print(f"run.py: PROCESS LEFT BEHIND: {pid} {exe} (killed now). This is a fault of the harness: "
                  "see proc.py", file=sys.stderr, flush=True)
    code = 3 if left else code
    if getattr(o, "overrun", False):        # a worker that never ends must not keep the process alive
        sys.stdout.flush()
        sys.stderr.flush()
        os._exit(code)
    return code


def beside(o):
    path = os.path.join(os.path.dirname(os.path.abspath(o.exe)), "rc4.exe") if o.exe else ""
    return path if os.path.exists(path) else None


def qualify(o):
    if o.self_test:
        return self_test()
    if not o.exe or not os.path.isfile(o.exe):
        print("run.py: --exe must name a compiler binary", file=sys.stderr)
        return 2
    out = os.path.abspath(o.out or default_out(o.exe))
    os.makedirs(out, exist_ok=True)
    ctx = context(o)
    o.version = ctx.exe("--version", cwd=out).out.strip()
    o.ends, o.overrun = time.monotonic() + (o.budget or BUDGET[o.deep]), False
    start = time.perf_counter()
    say(f"{o.exe}: writing to {out}")
    checks = o.check or list(CHECKS)
    skipped = [] if ctx.baseline or "sweep" not in checks else ["sweep: no baseline build (--baseline)"]
    found, errors, figures = execute(ctx, o, [c for c in checks if c != "sweep" or ctx.baseline])
    if o.case and not any(f["cases"] for f in figures.values()):
        print(f"run.py: no case `{o.case}` in {', '.join(checks)}", file=sys.stderr)
        return 2
    groups = group(found)
    if o.overrun:
        o.no_reduce = True                  # every child it would start is refused now
        skipped += [f"{c}: the run ran out of time first" for c in checks if c not in figures]
    saved = record(out, o, groups)
    return report(o, ctx, out, groups, saved, errors, figures, time.perf_counter() - start, skipped)


if __name__ == "__main__":
    sys.exit(main())
