#!/usr/bin/env python3
"""What packages cost: compile time and Workshop budget (v0.7).

Builds, in a scratch folder, a library `big` with many globals, player
variables, rules, subroutines and functions, served as a local Git
repository, and programs that use it in different ways. It measures:

* the Workshop cost of each program (elements, rules, variables), to show
  that a dependency costs only what the program reaches;
* compile time of `overrust check` for a plain file, a project with a
  path dependency, a project with a Git dependency resolved from its
  lockfile (`--locked --offline`), and the same project in a fresh cache;
* that the same manifest gives the same lockfile and the same output in
  two separate caches.

Usage: python bench/packages.py [path/to/overrust] [--json out.json]
"""

import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RUNS = 15


def exe() -> str:
    args = [
        a for i, a in enumerate(sys.argv[1:], 1)
        if not a.startswith("--") and sys.argv[i - 1] != "--json"
    ]
    if args:
        return args[0]
    name = "overrust.exe" if os.name == "nt" else "overrust"
    for d in ("target/l/release", "target/release"):
        p = ROOT / d / name
        if p.exists():
            return str(p)
    sys.exit("build overrust first: cargo build --release -p overrust-cli")


def run(cmd, cwd, env):
    r = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit(f"{' '.join(map(str, cmd))} failed:\n{r.stdout}\n{r.stderr}")
    return r.stdout


def git(cwd, *args):
    subprocess.run(
        ["git", "-c", "user.name=b", "-c", "user.email=b@b", "-c", "core.autocrlf=false", *args],
        cwd=cwd, check=True, capture_output=True,
    )


def library(n: int) -> str:
    """A library with n of each kind of item; `pick` is the only one most
    programs use."""
    out = ["//! A large library for the benchmark."]
    for i in range(n):
        out.append(f"pub global g{i}: Number = {i};")
        out.append(f"pub player p{i}: Number = 0;")
        out.append(f"pub fn f{i}(x: Number) -> Number {{ x * {i + 1} + g{i} }}")
        out.append(f"#[subroutine]\npub fn s{i}(p: Player) {{ p.p{i} += 1; small_message(p, \"{i}\"); }}")
    out.append("pub fn pick(x: Number) -> Number { min(max(x, 0), 10) }")
    out.append("pub fn touch() { g0 += 1; }")
    out.append('rule "Tick" { loop { wait(1); g0 += 1; } }')
    return "\n".join(out) + "\n"


MAIN_FLAT = 'global score: Number = 0;\nrule "r" { score = min(max(score + 1, 0), 10); }\n'
MAIN_PICK = 'global score: Number = 0;\nrule "r" { score = big::pick(score + 1); }\n'
MAIN_PICK_VIA_USE = 'use big::pick;\nglobal score: Number = 0;\nrule "r" { score = pick(score + 1); }\n'
MAIN_TOUCH = 'global score: Number = 0;\nrule "r" { big::touch(); score += 1; }\n'
MAIN_UNUSED = MAIN_FLAT


def stats(o, cwd, env, target="."):
    out = run([o, "stats", target], cwd, env)
    d = {}
    for line in out.splitlines():
        parts = line.split()
        if not parts:
            continue
        if parts[0] in ("elements", "rules", "actions", "conditions"):
            d[parts[0]] = int(parts[1])
        elif line.startswith("global vars"):
            d["globals"] = int(parts[2])
        elif line.startswith("player vars"):
            d["players"] = int(parts[2])
    return d


def timed(cmd, cwd, env, runs=RUNS):
    ts = []
    for _ in range(runs):
        t = time.perf_counter()
        run(cmd, cwd, env)
        ts.append((time.perf_counter() - t) * 1000)
    return {"median_ms": round(statistics.median(ts), 1), "min_ms": round(min(ts), 1)}


def main():
    o = exe()
    tmp = Path(tempfile.mkdtemp(prefix="overrust-bench-pkg-"))
    try:
        env = dict(os.environ, OVERRUST_HOME=str(tmp / "home"), OVERRUST_TEST_FILE_URLS="1")
        run([o, "new", "big", "--lib"], tmp, env)
        (tmp / "big" / "lib.ovr").write_text(library(40), newline="\n")
        git(tmp / "big", "init", "-q")
        git(tmp / "big", "add", "-A")
        git(tmp / "big", "commit", "-qm", "1.0.0")
        git(tmp / "big", "tag", "v1.0.0")
        url = "file:///" + str(tmp / "big").replace("\\", "/").lstrip("/")

        result = {"overrust": run([o, "--version"], tmp, env).strip(), "library": "40 globals, 40 player variables, 40 subroutines, 42 functions, 1 rule"}

        # Budget: each program as a project with the Git dependency.
        budget = {}
        (tmp / "flat.ovr").write_text(MAIN_FLAT, newline="\n")
        budget["no dependency (hand-written clamp)"] = stats(o, tmp, env, "flat.ovr")
        for name, main in [
            ("depends on big, uses nothing", MAIN_UNUSED),
            ("big::pick (a function)", MAIN_PICK),
            ("use big::pick", MAIN_PICK_VIA_USE),
            ("big::touch (writes one global)", MAIN_TOUCH),
        ]:
            d = tmp / "p"
            shutil.rmtree(d, ignore_errors=True)
            run([o, "new", "p"], tmp, env)
            run([o, "add", url, "--name", "big"], d, env)
            (d / "main.ovr").write_text(main, newline="\n")
            budget[name] = stats(o, d, env)
        result["budget"] = budget

        # Time.
        times = {}
        times["plain file"] = timed([o, "check", "flat.ovr"], tmp, env)
        run([o, "new", "pathp"], tmp, env)
        run([o, "add", "../big"], tmp / "pathp", env)
        (tmp / "pathp" / "main.ovr").write_text(MAIN_PICK, newline="\n")
        times["path dependency"] = timed([o, "check"], tmp / "pathp", env)
        d = tmp / "p"
        (d / "main.ovr").write_text(MAIN_PICK, newline="\n")
        times["git dependency, locked and cached (--locked --offline)"] = timed([o, "check", "--locked", "--offline"], d, env)
        fresh = []
        for i in range(5):
            env2 = dict(env, OVERRUST_HOME=str(tmp / f"home{i}"))
            t = time.perf_counter()
            run([o, "check", "--locked"], d, env2)
            fresh.append((time.perf_counter() - t) * 1000)
        times["git dependency, empty cache (fetch + check)"] = {"median_ms": round(statistics.median(fresh), 1), "min_ms": round(min(fresh), 1)}
        result["time"] = times

        # Reproducibility: two caches, the same lockfile bytes and output.
        lock = (d / "overrust.lock").read_bytes()
        out1 = run([o, "compile"], d, env)
        (d / "overrust.lock").unlink()
        env3 = dict(env, OVERRUST_HOME=str(tmp / "home-repro"))
        out2 = run([o, "compile"], d, env3)
        result["reproducible"] = {
            "same_lockfile": (d / "overrust.lock").read_bytes() == lock,
            "same_output": out1 == out2,
        }
    finally:
        def writable(fn, p, _):
            os.chmod(p, 0o700)
            fn(p)
        shutil.rmtree(tmp, onerror=writable)

    text = json.dumps(result, indent=2)
    print(text)
    if "--json" in sys.argv:
        Path(sys.argv[sys.argv.index("--json") + 1]).write_text(text + "\n", newline="\n")


if __name__ == "__main__":
    main()
