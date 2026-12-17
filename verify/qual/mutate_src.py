"""Compiler-source mutation: how many targeted faults in the test-build and isolation code the harness kills.

Black box still: the mutants are made in a scratch worktree of the compiler, built, and the harness (checks
`known`, `verdicts`, `frozen`, `vsrc4`) is run on each binary exactly as on a release. A mutant is killed
when the harness reports a finding (new or known, in any case) that the unmutated build of the same commit
does not report in that case.

    python -I verify/qual/mutate_src.py --tree <worktree at the commit> [--only M3] [--keep]

The tree must be a checkout of its own (never one another session uses). Builds use -j 4, a
release profile without LTO and with incremental compiling; target/ is deleted at the end unless --keep.
Cannot see: whether a surviving mutant is equivalent (each survivor is listed for a reader to judge)."""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
C = "crates/overrust-compiler/src/"
CHECKS = ("known", "verdicts", "frozen", "vsrc4")

# (id, file, text, replacement, what it breaks)
MUTANTS = [
    ("M1", C + "untested.rs", ".or_else(|| (theirs.len() <= ours.len()).then_some(ours.len()))",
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
]


def build(tree, log):
    env = dict(os.environ, CARGO_PROFILE_RELEASE_LTO="false", CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16",
               CARGO_PROFILE_RELEASE_INCREMENTAL="true", CARGO_PROFILE_RELEASE_OPT_LEVEL="2")
    cargo = shutil.which("cargo") or os.path.expanduser("~/.cargo/bin/cargo.exe")
    with open(log, "w", encoding="utf-8") as out:
        r = subprocess.run([cargo, "build", "--release", "-j", "4", "-p", "overrust-cli"], cwd=tree, env=env,
                           stdout=out, stderr=subprocess.STDOUT, timeout=3600)
    exe = os.path.join(tree, "target", "release", "overrust.exe" if os.name == "nt" else "overrust")
    return exe if r.returncode == 0 else None


o_baseline = ""


def harness(exe, out, seeds):
    """Every (check, kind, case) the run found, notes apart: a mutant that adds a case to a kind the
    unmutated build already has is killed too."""
    shutil.rmtree(out, ignore_errors=True)
    cmd = [sys.executable, "-I", os.path.join(HERE, "run.py"), "--exe", exe, "--seeds", str(seeds),
           "--no-reduce", "--out", out, "--baseline", o_baseline]
    for c in CHECKS:
        cmd += ["--check", c]
    subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=1800)
    return found(out)


def found(out):
    with open(os.path.join(out, "summary.json"), encoding="utf-8") as f:
        s = json.load(f)
    return {(r["check"], r["signature"], case) for r in s["groups"] if not r.get("note") for case in r["cases"]}


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--tree", required=True)
    a.add_argument("--only", action="append")
    a.add_argument("--seeds", type=int, default=30)
    a.add_argument("--out", default=os.path.join(os.environ.get("TEMP", "/tmp"), "oqm"))
    a.add_argument("--keep", action="store_true")
    a.add_argument("--baseline", required=True, help="the released build (rc4.exe)")
    o = a.parse_args()
    global o_baseline
    o_baseline = os.path.abspath(o.baseline)
    results = []
    try:
        os.makedirs(o.out, exist_ok=True)
        exe = build(o.tree, os.path.join(o.out, "base-build.log"))
        if exe is None:
            sys.exit("the unmutated tree does not build")
        base = harness(exe, os.path.join(o.out, "base"), o.seeds)
        print(f"base: {len(base)} finding kinds", flush=True)
        for mid, rel, old, new, what in MUTANTS:
            if o.only and mid not in o.only:
                continue
            path = os.path.join(o.tree, rel)
            with open(path, encoding="utf-8", newline="") as f:
                text = f.read()
            if text.count(old) != 1:
                results.append({"id": mid, "what": what, "result": "not applied (text not found once)"})
                continue
            with open(path, "w", encoding="utf-8", newline="") as f:
                f.write(text.replace(old, new))
            t = time.monotonic()
            try:
                exe = build(o.tree, os.path.join(o.out, f"{mid}-build.log"))
                if exe is None:
                    results.append({"id": mid, "what": what, "result": "does not build"})
                    continue
                got = harness(exe, os.path.join(o.out, mid), o.seeds)
                new_kinds = sorted(map(list, got - base), key=str)
                results.append({"id": mid, "what": what, "result": "killed" if new_kinds else "survived",
                                "by": new_kinds[:6], "seconds": round(time.monotonic() - t)})
            finally:
                with open(path, "w", encoding="utf-8", newline="") as f:
                    f.write(text)
            print(json.dumps(results[-1]), flush=True)
    finally:
        if not o.keep:
            shutil.rmtree(os.path.join(o.tree, "target"), ignore_errors=True)
        os.makedirs(o.out, exist_ok=True)
        with open(os.path.join(o.out, "mutants.json"), "w", encoding="utf-8") as f:
            json.dump(results, f, indent=1)
    built = [r for r in results if r["result"] in ("killed", "survived")]
    print(f"killed {sum(r['result'] == 'killed' for r in built)} of {len(built)} built mutants")


if __name__ == "__main__":
    main()
