"""Qualify one OverRust game mode against docs/qualification/plans/e1-flagship.md:

    python -I verify/modequal/run.py --mode examples/koth-std --out DIR [--exe rc5.exe] [--compare-exe X]

Writes DIR/report.md and DIR/report.json (DIR/build/ keeps the files the commands made). Exit code: 0
PASS, 1 KNOWN, 2 FAIL, 3 a harness error or a process left running. See README.md."""

import argparse
import datetime
import hashlib
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import checks          # noqa: E402
import live            # noqa: E402
import measure         # noqa: E402
import mode as modes   # noqa: E402
import mutate          # noqa: E402
import proc            # noqa: E402
import report          # noqa: E402
from context import FAIL, KNOWN, NOT_RUN, PASS, Ctx, worst   # noqa: E402
from tool import LowDisk, Runner, rel   # noqa: E402

DEFAULT_EXE = r"C:\OverRust-durable\bin\left-rounds\rc5.exe"
NOT_IMPLEMENTED = [
    "C8 in game (paste, Script Diagnostics against `stats`, a played round): needs the owner's approval for "
    "a sitting; outside the harness by design",
    "C2 `--goal size` and `--experimental all` in the test world: `overrust trace` takes `--no-opt` but no "
    "`--goal` or `--experimental`, so those builds are compared in the simulator's worlds (`compare`) and by "
    "their test verdicts, and only `--no-opt` by its test-world event log",
    "C3 event-log expectations under `--goal size` and `--experimental all`: for the same reason the log is "
    "read from the default and `--no-opt` traces; the final-state assertions run under every flag set",
    "Performance per C3 scenario in work units: `cost` runs the simulator's own worlds and `trace` counts "
    "actions, not values; the scenarios' work is given in actions, the work units per world",
    "Rule size against 98 KB: the compiler exposes W0503 only as a warning, not the figure; the harness "
    "ports the model to the compiled text (rulesize.py), and the in-game reading needs a sitting",
    "C5 release identity: needs `--compare-exe` (the candidate that ships E1, or rc.5 when --exe is the "
    "candidate)",
    "C7: verify/qual's run.py takes a compiler, not a program; its frozen, determinism, termination and "
    "budget oracles are re-implemented on the mode here",
    "Developer experience: the editor's debugger (DAP, real editor), the friction log review and the "
    "tutorial path are not automatable; the editor latency needs a release build of edit_latency "
    "(`--lsp-latency`)",
    "Compile time is a median of `--dx-runs` (default 20) wall-clock runs including process start; a "
    "reference needs `--quiet-machine` on a quiet machine",
]


def options(argv):
    p = argparse.ArgumentParser(prog="verify/modequal/run.py", description=__doc__,
                                formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--mode", required=True, help="the mode: a folder (main.ovr, or a package) or an .ovr file")
    p.add_argument("--scenarios", help="the folder with scenarios.toml (default: <mode>/scenarios, then "
                                       "verify/modequal/modes/<name>)")
    p.add_argument("--exe", default=DEFAULT_EXE, help="the compiler (default: rc5.exe)")
    p.add_argument("--compare-exe", help="another compiler for C5, release identity")
    p.add_argument("--compare-source", help="C5: the mode's entry file as --compare-exe can build it (when "
                                            "its tests use newer language); --exe must build it to the "
                                            "mode's own bytes")
    p.add_argument("--out", required=True, help="the folder for report.md, report.json and build/")
    p.add_argument("--workers", type=int, default=4, help="processes at once (default 4)")
    p.add_argument("--fault-seed", type=int, default=None,
                   help="draw C6's faults at random with this seed (default: the fixed spread draw)")
    p.add_argument("--faults", type=int, default=60, help="faults planted for C6 (default 60, at least 15)")
    p.add_argument("--cost-seconds", type=int, default=60,
                   help="performance: seconds each `cost` run lasts, passed explicitly (default 60: past a "
                        "15 s warmup; before M3-c, cost ran 10 s and measured only the warmup)")
    p.add_argument("--dx-runs", type=int, default=20, help="runs of compile and check timed (default 20)")
    p.add_argument("--quiet-machine", action="store_true", help="the machine is quiet: timings are a reference")
    p.add_argument("--lsp-latency", help="a built edit_latency example: measure the language server")
    p.add_argument("--limit", type=float, default=120.0, help="seconds one command may take (default 120)")
    p.add_argument("--min-disk", type=float, default=5.0, help="GB of free disk kept (default 5)")
    p.add_argument("--skip", action="append", default=[], choices=["C6", "dx"],
                   help="leave a slow part out (reported as not run)")
    p.add_argument("--only", type=str.upper, choices=["C9"],
                   help="run only this check (C9, live arguments): no tests, traces or measurements")
    o = p.parse_args(argv)
    if o.faults < 15:
        p.error("--faults must be at least 15 (the plan's minimum)")
    return o


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def git_head():
    try:
        return subprocess.run(["git", "-C", HERE, "rev-parse", "--short=8", "HEAD"], capture_output=True,
                              text=True, timeout=20).stdout.strip() or "?"
    except (OSError, subprocess.SubprocessError):
        return "?"


def main(argv=None):
    o = options(argv if argv is not None else sys.argv[1:])
    exe = os.path.abspath(o.exe)
    if not os.path.isfile(exe):
        raise SystemExit(f"modequal: no compiler at {exe}")
    out = os.path.abspath(o.out)
    os.makedirs(out, exist_ok=True)
    m = modes.locate(o.mode, o.scenarios)
    r = Runner(exe, modes.REPO, limit=o.limit, min_disk_gb=o.min_disk, disk_path=out)
    r.check_disk(force=True)
    ctx = Ctx(r, m, out, workers=o.workers, compare_exe=o.compare_exe, compare_source=o.compare_source,
              quiet_machine=o.quiet_machine,
              dx_runs=o.dx_runs, faults=o.faults, fault_seed=o.fault_seed, cost_seconds=o.cost_seconds, lsp_latency=o.lsp_latency)
    ctx.combined_dir = ctx.tmp("mode")
    modes.copy_mode(m, ctx.combined_dir)
    start = time.monotonic()
    say = lambda t: print(f"[{time.monotonic() - start:6.1f} s] {t}", flush=True)   # noqa: E731
    try:
        version = r.run(["--version"]).out.strip()
        compiled, rc = checks.compile_to(ctx, ctx.entry, ctx.tmp("mode.ow"), [])
        if compiled is None:
            raise SystemExit(f"modequal: the mode does not compile [{r.line(rc.cmd)}]:\n{rc.err[-2000:]}")
        if o.only:
            say("C9 only")
            return only_c9(o, ctx, r, m, exe, version, start, say, argv)
        say("tests and traces")
        checks.run_all_tests(ctx)
        k = {}
        say("C1, C3")
        k["C1"] = checks.c1(ctx, compiled)
        k["C3"] = checks.c3(ctx)
        say("C2")
        k["C2"] = checks.c2(ctx)
        say("C4")
        k["C4"] = checks.c4(ctx)
        say("C5")
        k["C5"] = checks.c5(ctx)
        if "C6" in o.skip:
            k["C6"] = {"verdict": "NOT RUN", "rows": [], "sites": 0, "planted": 0, "stillborn": 0, "judged": 0,
                       "caught": 0, "survived": 0, "equivalent": 0, "possibly_equivalent": 0, "score": 0,
                       "score_without_equivalents": 0, "rule": "skipped (--skip C6)"}
        else:
            say(f"C6 ({o.faults} faults)")
            k["C6"] = mutate.run(ctx, compiled)
        say("C7")
        k["C7"] = checks.c7(ctx)
        say("resources")
        res = measure.resources(ctx)
        say("performance")
        perf = measure.performance(ctx)
        if "dx" in o.skip:
            dx = None
        else:
            say("developer experience")
            dx = measure.dx(ctx)
        say("C9")
        k["C9"] = live.c9(ctx)
        k["C7"]["termination"] = term = checks.termination(ctx)
        if not term["ok"]:
            k["C7"]["verdict"] = FAIL
            k["C7"]["failures"].append(f"{len(term['late'])} command(s) ran out of time")
        k = {n: k[n] for n in ("C1", "C2", "C3", "C4", "C5", "C6", "C7", "C9")}
    except LowDisk as e:
        print(f"modequal: stopped: {e}", file=sys.stderr)
        proc.stop_all()
        return 3
    left = proc.survivors([exe] + ([os.path.abspath(o.compare_exe)] if o.compare_exe else []))
    correctness = worst(*(x["verdict"] for x in k.values()))
    if dx is None:
        dx = {"verdict": "NOT RUN", "compile": None, "check": None, "machine": "-", "warnings": [],
              "warnings_cmd": None, "fmt": {"idempotent": True, "already_formatted": True, "files": []},
              "debugger": {"ok": None, "note": "skipped"}, "lsp": {"verdict": "NOT RUN", "how": "-"}, "failures": [],
              "not_automated": ["skipped (--skip dx)"]}
    parts = {"correctness": {"verdict": correctness, "checks": k}, "resources": res, "performance": perf,
             "dx": dx}
    verdict = worst(correctness, res["verdict"], perf["verdict"], dx["verdict"])
    head = header(o, m, exe, version, start, left, argv)
    report.write(out, {"verdict": verdict, "head": head, "parts": parts, "not_implemented": NOT_IMPLEMENTED},
                 r)
    say(f"verdict {verdict}: {os.path.join(out, 'report.md')}")
    if left:
        print(f"modequal: {len(left)} process(es) left running were killed", file=sys.stderr)
        return 3
    return {PASS: 0, KNOWN: 1, FAIL: 2}[verdict]


def header(o, m, exe, version, start, left, argv):
    return {"mode": m.name, "mode_path": rel(o.mode, modes.REPO), "mode_files": [rel(f, modes.REPO) for f in m.sources],
            "scenarios": rel(m.scen_dir, modes.REPO) if m.scen_dir else "none",
            "exe": rel(exe, modes.REPO), "exe_version": version, "exe_sha256": sha256(exe),
            "compare_exe": rel(o.compare_exe, modes.REPO) if o.compare_exe else None,
            "harness_commit": git_head(), "date": datetime.date.today().isoformat(),
            "argv": "python -I verify/modequal/run.py " + " ".join(sys.argv[1:] if argv is None else argv),
            "seconds": round(time.monotonic() - start, 1), "left_running": [list(x) for x in left],
            "only": o.only}


def only_c9(o, ctx, r, m, exe, version, start, say, argv):
    """`--only C9`: the live-arguments check alone; the other checks and parts are reported as not run and
    the verdict is C9's."""
    k = {"C9": live.c9(ctx)}
    left = proc.survivors([exe])
    skipped = {"verdict": NOT_RUN, "note": "not run (--only C9)"}
    parts = {"correctness": {"verdict": k["C9"]["verdict"], "checks": k}, "resources": dict(skipped),
             "performance": dict(skipped), "dx": dict(skipped)}
    verdict = k["C9"]["verdict"]
    report.write(ctx.out, {"verdict": verdict, "head": header(o, m, exe, version, start, left, argv),
                           "parts": parts, "not_implemented": ["--only C9: only C9 was run"]}, r)
    say(f"verdict {verdict} (C9 only): {os.path.join(ctx.out, 'report.md')}")
    if left:
        print(f"modequal: {len(left)} process(es) left running were killed", file=sys.stderr)
        return 3
    return {PASS: 0, KNOWN: 1, FAIL: 2}[verdict]


if __name__ == "__main__":
    sys.exit(main())
