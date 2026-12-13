#!/usr/bin/env python3
"""Identity harness for simulator speed work.

Runs one or two `overrust` binaries over a list of programs and writes, for
each (program, command), the exit code and sha256 of stdout and stderr. Two
manifests are then compared byte for byte (by hash).

  perf_identity.py run  --bin B --list FILE --out MANIFEST [--jobs N] [--keep DIR]
  perf_identity.py diff A.json B.json

Commands per program: compile (default goal), --goal size and speed,
simulate in full and brawl,
simulate --json (default world), simulate --json --scenario bots,
cost --json, test, and compare of the program against its own compiled
text (Workshop text output of the default compile).  Wall-clock fields are
not printed by these commands, so identical binaries give identical hashes;
`run` twice with the same binary checks determinism.
"""
import argparse, hashlib, json, os, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor


def sh(binp, args, timeout=600):
    try:
        p = subprocess.run([binp] + args, capture_output=True, timeout=timeout)
        return p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        return -999, b"", b"timeout"


def h(b):
    return hashlib.sha256(b).hexdigest()[:16]


def one(binp, path, tmp):
    res = {}

    def rec(name, args, tin=None):
        rc, out, err = sh(binp, args)
        # file paths appear in messages: normalise the temp dir only
        err = err.replace(tmp.encode(), b"<tmp>")
        out = out.replace(tmp.encode(), b"<tmp>")
        res[name] = [rc, h(out), h(err), len(out)]
        return rc, out

    base = os.path.join(tmp, hashlib.md5(path.encode()).hexdigest())
    rc, out = rec("compile", ["compile", path])
    rec("compile_size", ["compile", path, "--goal", "size"])
    rec("compile_speed", ["compile", path, "--goal", "speed"])
    rec("sim", ["simulate", path, "--json"])
    rec("sim_full40", ["simulate", path, "--json", "--scenario", "full", "--seconds", "40"])
    rec("sim_brawl", ["simulate", path, "--json", "--scenario", "brawl"])
    rec("sim_bots", ["simulate", path, "--json", "--scenario", "bots"])
    rec("cost", ["cost", path, "--json"])
    rec("test", ["test", path])
    if rc == 0 and out:
        ow = base + ".ow"
        with open(ow, "wb") as f:
            f.write(out)
        rec("compare", ["compare", path, ow])
        rec("compare_noopt", ["compare", path, ow, "--no-opt"])
    return path, res


def run(a):
    paths = [l.strip() for l in open(a.list) if l.strip()]
    out = {}
    with tempfile.TemporaryDirectory() as tmp:
        with ThreadPoolExecutor(a.jobs) as ex:
            for p, r in ex.map(lambda p: one(a.bin, p, tmp), paths):
                out[p] = r
    json.dump(out, open(a.out, "w"), indent=0, sort_keys=True)
    n = sum(len(v) for v in out.values())
    print(f"{len(paths)} programs, {n} runs -> {a.out}")


def diff(a):
    x, y = json.load(open(a.a)), json.load(open(a.b))
    bad = 0
    for p in sorted(set(x) | set(y)):
        for c in sorted(set(x.get(p, {})) | set(y.get(p, {}))):
            if x.get(p, {}).get(c) != y.get(p, {}).get(c):
                bad += 1
                print("DIFF", p, c, x.get(p, {}).get(c), y.get(p, {}).get(c))
    n = sum(len(v) for v in x.values())
    print(f"compared {n} runs: {bad} differ")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--bin", required=True)
    r.add_argument("--list", required=True)
    r.add_argument("--out", required=True)
    r.add_argument("--jobs", type=int, default=6)
    d = sub.add_parser("diff")
    d.add_argument("a")
    d.add_argument("b")
    args = ap.parse_args()
    (run if args.cmd == "run" else diff)(args)
