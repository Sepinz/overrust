"""Compiler-source mutation: how many targeted faults in the test-build and isolation code the harness kills.

Black box still: the mutants are made in a scratch worktree of the compiler, built, and the harness (checks
`known`, `verdicts`, `frozen`, `vsrc4`, `pkggraph`, `packages`) is run on each binary exactly as on a release. A mutant is killed
when the harness reports a finding (new or known, in any case) that the unmutated build of the same commit
does not report in that case.

    python -I verify/qual/mutate_src.py --tree <worktree at the commit> [--baseline rc5.exe] [--only M3] [--keep]
        [--seeds 30] [--budget 1500] [--out DIR] [--unit SECONDS]

`--unit SECONDS` also runs the compiler's own workspace tests (`cargo test --release -j 4 --workspace`, the same
profile as the build) on each mutant and on the unmutated tree, killed whole after SECONDS: a mutant the harness
misses may still be killed by them (`unit` in mutants.json: passed, failed, or out of time).

The tree must be a checkout of its own (never one another session uses). Builds use -j 4, a
release profile without LTO and with incremental compiling; target/ is deleted at the end unless --keep.
Each build and harness run is one process tree, killed whole at its time limit (an hour; --budget plus ten
minutes); a mutant is not started with less than 5 GB free at the tree or at --out. `mutants.json` is
rewritten after each mutant.
Cannot see: whether a surviving mutant is equivalent (each survivor is listed for a reader to judge)."""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proc  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
C = "crates/overrust-compiler/src/"
CHECKS = ("known", "verdicts", "frozen", "vsrc4", "pkggraph", "packages")
BUILD_TIMEOUT = 3600       # seconds one build may take
MIN_DISK = 5.0             # gigabytes that must stay free, at the tree and at --out
DEFAULT_BASELINE = "C:/OverRust-durable/bin/left-rounds/rc5.exe"   # 1.0.0-rc.5, sha256 8f05f776...

# (id, file, text, replacement, what it breaks)
MUTANTS = [
    ("M1", C + "untested.rs",
     "    if theirs.len() <= ours.len() {\n        return Some(format!(\"rule {}\", ours.len() + 1));\n    }\n",
     "", "the not-run comparison ignores a test build with too few rules"),
    ("M2", C + "untested.rs", ".find(|&k| theirs.get(k) != Some(&ours[k]))",
     ".find(|&k| theirs.get(k).is_none())", "the not-run comparison only counts rules, not their text"),
    ("M3", "crates/overrust-cli/src/testing.rs", "overrust_compiler::mode_differs(m, b).map(",
     "overrust_compiler::mode_differs(m, b).filter(|_| false).map(", "the not-run guard is off"),
    ("M4", C + "lower/scan.rs", "!self.tests_count() && from.is_some_and(|f| p >= f)",
     "!self.tests_count() && from.is_some_and(|f| p > f)", "the first test-only package shapes the mode"),
    ("M5", C + "lower/scan.rs", "self.testing || (self.count_tests && self.test.is_none())",
     "self.testing || self.count_tests || self.test.is_some()", "tests' bodies count in the mode's decisions"),
    ("M6", C + "lower/scan.rs", "ItemKind::Fn(_) if !self.tests_count() && it.attr(self.sym.test).is_some() => {}",
     "", "test bodies are scanned with the mode's"),
    ("M7", C + "lower/testing.rs", "                self.mode_rules = Some(rules);\n", "",
     "the test build optimises the test rule with the mode"),
    ("M8", C + "lib.rs", "Some(n) if n <= prog.rules.len() => prog.rules.split_off(n),",
     "Some(n) if n < prog.rules.len() && n > 1 => prog.rules.split_off(n),",
     "optimize_ir keeps the test's rules in the mode's passes for a mode of one rule"),
    ("M9", C + "lib.rs", "            without_packages_from(&mut mode, first, &files);\n", "",
     "`compile`'s mode keeps the test-only packages"),
    ("M10", C + "lib.rs", "        tests.remove_from(&mut mode);\n", "",
     "`compile`'s mode keeps the tests"),
    ("M11", C + "packages.rs", "        ItemKind::Fn(_) => it.attr(subroutine).is_some(),",
     "        ItemKind::Fn(_) => false,", "an unused package subroutine is kept"),
    ("M12", C + "lower/testing.rs", "                self.rules.truncate(rules);\n", "",
     "tests checked in `compile` leave their rules in the mode"),
    # Since rc.4's last round (dec9ee20 to 9752708e): the exact not-run check, `prune`'s visible impls, E0476.
    ("M13", C + "untested.rs", "        .find(|e| !names.contains(e))", "        .find(|_| false)",
     "the not-run comparison ignores the mode's variables and subroutines (numbers and names)"),
    ("M14", C + "packages.rs", "            if !can_have {\n                continue;\n            }\n", "",
     "an unused package's impl is visible whatever its type (`can_have` always true)"),
    ("M15", C + "packages.rs", "q == 0 || used[q]", "q == 0 || q > 0",
     "an unused package's impl for a type of another unused package is visible (`used[q]` dropped)"),
    ("M16", C + "packages.rs", "None => crate::types::builtin_type(int.resolve(ty.sym)).is_some(),", "None => false,",
     "an unused package's impl for a built-in type is not visible"),
    ("M17", C + "packages.rs", "if keep[i] || costly(&ast.items[i], subroutine) {", "if keep[i] {",
     "globals, player variables, rules and subroutines are kept through a visible impl"),
    ("M18", C + "packages.rs", "            visible.push(i);\n            visible.extend(resolve(*tr));\n", "",
     "an unused package's visible impls are not kept at all"),
    ("M19", C + "packages.rs", "k || p == 0 || (used[p] && !costly(it, subroutine))", "k || p == 0 || !costly(it, subroutine)",
     "an unused package keeps its functions, types and impls (N8's class)"),
    ("M20", C + "lib.rs",
     "                    let at = opts\n                        .test\n                        .and_then(|i| tests.get(i))\n"
     "                        .map_or(Span::DUMMY, |t| t.span);\n",
     "                    let at = Span::DUMMY;\n", "E0476 (a test does not fit on the mode) has no place"),
    ("M21", C + "stitch.rs", "        .filter(|r| r.origin.is_some_and(&helper))", "        .filter(|_| false)",
     "a test's build leaves out the rules of packages only tests use"),
    ("M22", C + "stitch.rs", "n.as_ref() == Some(name) && declared.get(j) == Some(&true)",
     "n.as_ref() == Some(name) && declared.get(j) == Some(&false)",
     "a test's declared variables are never the mode's (each gets a fresh slot)"),
    # Since rc.5 (17 December), the rest of `stitch.rs`: slot allocation, moving initial values, renumbering.
    ("M23", C + "stitch.rs", ".filter(|&j| names.get(usize::from(j)).is_none_or(|n| n.is_none()))",
     ".filter(|&j| names.get(usize::from(j)).is_none_or(|n| n.is_some()))",
     "a test's own variables get the mode's taken slots, not its free ones"),
    ("M24", C + "stitch.rs", "            if fresh.len() > free.len() {", "            if fresh.len() >= free.len() {",
     "a test that needs exactly the slots the mode leaves does not fit (E0476 off by one)"),
    ("M25", C + "stitch.rs", "        if inits[k].is_empty() {\n            continue;\n        }",
     "        if k == 0 || inits[k].is_empty() {\n            continue;\n        }",
     "the initial values of globals only the test has are not moved into the test"),
    ("M26", C + "stitch.rs", "_ => args.get(1).and_then(|&a| match self.from.expr(a) {",
     "_ => args.get(usize::MAX).and_then(|&a| match self.from.expr(a) {",
     "a player variable only the test has is not seen as set by its initial value (not moved)"),
    ("M27", C + "stitch.rs", "return Ok((self.mode_subs + k) as u8);", "return Ok(k as u8);",
     "a call of the test's copy of a subroutine goes to the mode's subroutine of that number"),
]


ENV = dict(CARGO_PROFILE_RELEASE_LTO="false", CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16",
           CARGO_PROFILE_RELEASE_INCREMENTAL="true", CARGO_PROFILE_RELEASE_OPT_LEVEL="2")


def cargo():
    return shutil.which("cargo") or os.path.expanduser("~/.cargo/bin/cargo.exe")


def build(tree, log):
    with open(log, "w", encoding="utf-8") as out:
        code = bounded([cargo(), "build", "--release", "-j", "4", "-p", "overrust-cli"], BUILD_TIMEOUT, cwd=tree,
                       env=dict(os.environ, **ENV), stdout=out, stderr=subprocess.STDOUT)
    exe = os.path.join(tree, "target", "release", "overrust.exe" if os.name == "nt" else "overrust")
    return exe if code == 0 else None


def unit(tree, log, seconds):
    """The workspace's own tests on the tree as it is: "passed", "failed" (with the first failing tests in the
    log) or "out of time"."""
    with open(log, "w", encoding="utf-8") as out:
        code = bounded([cargo(), "test", "--release", "-j", "4", "--workspace", "--no-fail-fast"], seconds,
                       cwd=tree, env=dict(os.environ, **ENV), stdout=out, stderr=subprocess.STDOUT)
    return "out of time" if code is None else "passed" if code == 0 else "failed"


def bounded(args, seconds, **more):
    """Runs `args` with everything it starts as one process tree, killed whole when `seconds` are up.
    The return code, or None when it was killed."""
    c = proc.Child(args, **more)
    try:
        return c.wait(timeout=seconds)
    except subprocess.TimeoutExpired:
        return None
    finally:
        c.end()


def disk_ok(*paths):
    low = [p for p in paths if shutil.disk_usage(p).free / 2 ** 30 < MIN_DISK]
    if low:
        print(f"less than {MIN_DISK} GB free at {low}: stopped", flush=True)
    return not low


o_baseline = ""
o_budget = 1500


def harness(exe, out, seeds):
    """Every (check, kind, case) the run found, notes apart: a mutant that adds a case to a kind the
    unmutated build already has is killed too."""
    shutil.rmtree(out, ignore_errors=True)
    cmd = [sys.executable, "-I", os.path.join(HERE, "run.py"), "--exe", exe, "--seeds", str(seeds),
           "--no-reduce", "--out", out, "--baseline", o_baseline, "--budget", str(o_budget),
           "--min-disk", str(MIN_DISK)]
    for c in CHECKS:
        cmd += ["--check", c]
    with open(out + ".log", "w", encoding="utf-8") as log:
        bounded(cmd, o_budget + 600, stdout=log, stderr=subprocess.STDOUT)
    return found(out)


def found(out):
    """The findings, or None when the run wrote no summary (killed). Cases a run did not reach (time, disk)
    are in `not_run` and printed: a mutant is only judged on what both runs covered."""
    try:
        with open(os.path.join(out, "summary.json"), encoding="utf-8") as f:
            s = json.load(f)
    except (OSError, ValueError):
        return None
    if s.get("not_run") or s.get("harness_errors"):
        print(f"{out}: {len(s.get('not_run') or [])} cases not run, {len(s.get('harness_errors') or [])} harness "
              f"errors", flush=True)
    # A case the harness itself fails on is listed too: an oracle that crashes on a mutant's output is a gap
    # of the harness (M20 found one in `verdicts`), never a kill, so it is reported apart.
    return ({(r["check"], r["signature"], case) for r in s["groups"] if not r.get("note") for case in r["cases"]}
            | {(e["check"], "harness error", e["case"]) for e in s.get("harness_errors") or []})


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--tree", required=True)
    a.add_argument("--only", action="append")
    a.add_argument("--seeds", type=int, default=30)
    a.add_argument("--out", default=os.path.join(os.environ.get("TEMP", "/tmp"), "oqm"))
    a.add_argument("--keep", action="store_true")
    a.add_argument("--baseline", default=DEFAULT_BASELINE,
                   help=f"the released build (default {DEFAULT_BASELINE}; rc4.exe beside it for rc.4)")
    a.add_argument("--budget", type=int, default=1500, help="seconds each harness run may take")
    a.add_argument("--unit", type=int, default=0, help="also run the workspace's tests, at most this many seconds")
    a.add_argument("--no-harness", action="store_true", help="with --unit: the workspace's tests only")
    o = a.parse_args()
    global o_baseline, o_budget
    o_baseline, o_budget = os.path.abspath(o.baseline), o.budget
    proc.set_memory(0)          # rustc may need more than a child of the harness; run.py caps its own
    results = []
    try:
        os.makedirs(o.out, exist_ok=True)
        exe = build(o.tree, os.path.join(o.out, "base-build.log"))
        if exe is None:
            sys.exit("the unmutated tree does not build")
        base = set() if o.no_harness else harness(exe, os.path.join(o.out, "base"), o.seeds)
        if base is None:
            sys.exit("the harness gave no summary on the unmutated build")
        print(f"base: {len(base)} finding kinds", flush=True)
        if o.unit:
            base_unit = unit(o.tree, os.path.join(o.out, "base-unit.log"), o.unit)
            print(f"base: workspace tests {base_unit}", flush=True)
            results.append({"id": "base", "what": "the unmutated tree", "result": "reference", "unit": base_unit})
        for mid, rel, old, new, what in MUTANTS:
            if o.only and mid not in o.only:
                continue
            if not disk_ok(o.tree, o.out):
                results.append({"id": mid, "what": what, "result": "not run (disk)"})
                continue
            path = os.path.join(o.tree, rel)
            with open(path, encoding="utf-8", newline="") as f:
                text = f.read()
            if text.count(old) != 1:
                results.append({"id": mid, "what": what, "result": "not applied (text not found once)"})
                continue
            with open(path, "w", encoding="utf-8", newline="") as f:
                f.write(text.replace(old, new))
            t, n = time.monotonic(), len(results)
            try:
                exe = build(o.tree, os.path.join(o.out, f"{mid}-build.log"))
                if exe is None:
                    results.append({"id": mid, "what": what, "result": "does not build"})
                    continue
                got = set() if o.no_harness else harness(exe, os.path.join(o.out, mid), o.seeds)
                if got is None:
                    results.append({"id": mid, "what": what, "result": "harness gave no summary"})
                    continue
                new_kinds = sorted(map(list, got - base), key=str)
                crashed = [k for k in new_kinds if k[1] == "harness error"]
                new_kinds = [k for k in new_kinds if k[1] != "harness error"]
                verdict = "not judged (--no-harness)" if o.no_harness else \
                    "killed" if new_kinds else "survived, harness errors" if crashed else "survived"
                results.append({"id": mid, "what": what, "result": verdict, "harness_errors": crashed,
                                "count": len(new_kinds), "checks": sorted({k[0] for k in new_kinds}),
                                "by": new_kinds[:6], "seconds": round(time.monotonic() - t)})
                if o.unit:
                    results[-1]["unit"] = unit(o.tree, os.path.join(o.out, f"{mid}-unit.log"), o.unit)
            finally:
                with open(path, "w", encoding="utf-8", newline="") as f:
                    f.write(text)
                if len(results) > n:
                    print(json.dumps(results[-1]), flush=True)
                    with open(os.path.join(o.out, "mutants.json"), "w", encoding="utf-8") as f:
                        json.dump(results, f, indent=1)
    finally:
        if not o.keep:
            shutil.rmtree(os.path.join(o.tree, "target"), ignore_errors=True)
        os.makedirs(o.out, exist_ok=True)
        with open(os.path.join(o.out, "mutants.json"), "w", encoding="utf-8") as f:
            json.dump(results, f, indent=1)
    built = [r for r in results if r["result"].startswith(("killed", "survived"))]
    print(f"killed {sum(r['result'] == 'killed' for r in built)} of {len(built)} built mutants")


if __name__ == "__main__":
    main()
