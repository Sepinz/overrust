#!/usr/bin/env python3
"""Phase III competitive benchmark harness (bench/p3/METHODOLOGY.md).

  python bench/p3/bench3.py env      --pass A    # env.json (versions, hashes, machine)
  python bench/p3/bench3.py verify   --pass A    # outputs, stats, validity, determinism, equivalence
  python bench/p3/bench3.py time     --pass A [--tier T0,T1,T2,T3] [--rounds 30] [--unpinned]
  python bench/p3/bench3.py corpus-time --pass A [--rounds 20]
  python bench/p3/bench3.py mem      --pass A
  python bench/p3/bench3.py warm     --pass A
  python bench/p3/bench3.py seal     --pass A    # MANIFEST.sha256

Raw records go to <evidence>/<pass>/<phase>.jsonl, one JSON object per sample.
"""
from __future__ import annotations

import argparse
import json
import os
import random
import re
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import common as C  # noqa: E402
import tools3 as T  # noqa: E402
import workloads3 as W  # noqa: E402

PASS_DIR: Path = C.EVIDENCE


def pass_dir(name: str) -> Path:
    d = C.EVIDENCE / f"pass-{name}"
    d.mkdir(parents=True, exist_ok=True)
    return d


# ------------------------------------------------------------------ cells

def all_configs() -> dict:
    return {**T.CONFIGS, **T.NOOPT}


def cells(wls, configs) -> list[tuple]:
    """(config, workload, source) for every config whose language the workload has."""
    out = []
    for w in wls:
        for c in configs:
            src = w.source(c.ext, c.variant)
            if src is not None:
                out.append((c, w, src))
    return out


def out_path(pd: Path, cfg_id: str, wl: str) -> Path:
    p = pd / "outputs" / cfg_id / f"{wl}.ow"
    p.parent.mkdir(parents=True, exist_ok=True)
    return p


def produce(cfg, src: Path, dest: Path) -> dict:
    """One untimed run writing stdout to `dest`."""
    with open(dest, "wb") as f:
        try:
            r = subprocess.run(cfg.argv(src), cwd=src.parent, stdin=subprocess.DEVNULL, stdout=f,
                               stderr=subprocess.PIPE, timeout=C.TIMEOUT_S, env=cfg.environ())
            rc, err = r.returncode, r.stderr.decode("utf-8", "replace")
        except subprocess.TimeoutExpired:
            rc, err = "timeout", ""
    data = dest.read_bytes()
    return {"rc": rc, "bytes": len(data), "sha": C.hashlib.sha256(data).hexdigest(),
            "err": C.redact(err.strip()[-1500:])}


# ------------------------------------------------------------------ analysis of one output

def wright_analyze(p: Path) -> int | None:
    r = C.sh([str(T.WRIGHT), "analyze", "--kind", "workshop", str(p), "--format", "json"])
    try:
        return json.loads(r.stdout)["result"]["cost"]["elementCount"]
    except Exception:
        return None


def wright_check(p: Path) -> str:
    r = C.sh([str(T.WRIGHT), "check", "--kind", "workshop", str(p), "--color", "never"])
    return "PASS" if r.returncode == 0 else f"FAIL({r.returncode})"


def overrust_import(p: Path) -> dict:
    r = C.sh([str(T.OVERRUST), "stats", str(p), "--no-opt", "-q"])
    m = re.search(r"^elements\s+(\d+)", r.stdout, re.M)
    return {"rc": r.returncode, "elements": int(m.group(1)) if m else None}


SIM_LINE = re.compile(r"^\s+[\d.]+s\s+(.*?)\s+\[[^\]]*\]\s*$")


def simulate(p: Path, seconds: int = 20) -> dict:
    r = C.sh([str(T.OVERRUST), "simulate", str(p), "--no-opt", "--seconds", str(seconds)], timeout=300)
    acts, glob, mode, rel = [], {}, None, []
    for line in r.stdout.splitlines():
        if line.startswith("global variables at the end"):
            mode = "g"
            continue
        if line.startswith("work:") or line.startswith("not measured"):
            mode = "rel" if line.startswith("not measured") else None
            continue
        if mode == "g":
            m = re.match(r"^\s+(\S+) = (.*)$", line)
            if m:
                glob[m.group(1)] = m.group(2).strip()
        elif mode == "rel":
            m = re.match(r"^\s+(unknown|assumed|contradicted|derived)\s+(\S+?):", line)
            if m:
                rel.append(f"{m.group(1)}:{m.group(2)}")
        else:
            m = SIM_LINE.match(line)
            if m:
                acts.append(line.rsplit(" [", 1)[0].strip())
    work = re.search(r"^work: (\d+) actions and (\d+) values", r.stdout, re.M)
    return {"rc": r.returncode, "actions": acts, "globals": glob, "reliance": rel,
            "work": [int(work.group(1)), int(work.group(2))] if work else None}


def compare(a: Path, b: Path, seconds: int = 20) -> dict:
    r = C.sh([str(T.OVERRUST), "compare", str(a), str(b), "--seconds", str(seconds)], timeout=600)
    lines = (r.stdout + r.stderr).strip().splitlines() or [""]
    same = lines[0].startswith("same behaviour")
    return {"rc": r.returncode, "same": same, "first_line": C.redact(lines[0])[:300],
            "detail": [] if same else [C.redact(x)[:400] for x in lines[:8]]}


def coerce(text: str) -> str:
    """The game's own coercions OverPy's size mode relies on (documented: 0/1/zero vector to
    False/True/Null): Null and False compare equal to 0, True to 1."""
    text = re.sub(r"\b(null|Null|False|false)\b", "0", text)
    return re.sub(r"\b(True|true)\b", "1", text)


def sim_equal(ref: dict, got: dict) -> dict:
    """Compare simulate traces: action lines (with times stripped) and shared global names."""
    strip = lambda xs: [re.sub(r"^[\d.]+s\s+", "", x) for x in xs]  # noqa: E731
    same_actions_timed = ref["actions"] == got["actions"]
    same_actions = strip(ref["actions"]) == strip(got["actions"])
    shared = sorted(set(ref["globals"]) & set(got["globals"]))
    diff = [k for k in shared if ref["globals"][k] != got["globals"][k]]
    diff_c = [k for k in shared if coerce(ref["globals"][k]) != coerce(got["globals"][k])]
    same_actions_c = [coerce(x) for x in strip(ref["actions"])] == [coerce(x) for x in strip(got["actions"])]
    # OverPy's size mode also writes Null where a colour argument is White; whether the game
    # shows a Null colour as White is not modelled by the simulator: its own level.
    white = lambda x: coerce(re.sub(r"\bWhite\b", "0", x))  # noqa: E731
    same_actions_w = [white(x) for x in strip(ref["actions"])] == [white(x) for x in strip(got["actions"])]
    first_diff = next((i for i, (a, b) in enumerate(zip(ref["actions"], got["actions"])) if a != b), None)
    return {"actions_equal": same_actions, "actions_equal_with_times": same_actions_timed,
            "actions_equal_up_to_coercion": same_actions_c, "globals_differ_up_to_coercion": diff_c[:10],
            "actions_equal_up_to_coercion_and_null_white": same_actions_w,
            "first_action_diff": None if first_diff is None else
            [C.redact(ref["actions"][first_diff])[:300], C.redact(got["actions"][first_diff])[:300]],
            "n_actions": [len(ref["actions"]), len(got["actions"])],
            "globals_shared": len(shared), "globals_differ": diff[:10],
            "globals_only_ref": sorted(set(ref["globals"]) - set(got["globals"]))[:10],
            "globals_only_got": sorted(set(got["globals"]) - set(ref["globals"]))[:10]}


# ------------------------------------------------------------------ phases

def phase_env(pd: Path, args) -> None:
    env = C.environment()
    env["tools"] = T.versions()
    env["affinity_p_mask"] = hex(C.core_masks()["p_mask"])
    hw = W.hand_written()
    env["workload_sha256"] = W.source_hashes(hw)
    env["corpus"] = [{"id": w.name, "project": w.project, "path": w.rel,
                      "sha256": C.sha256_file(w.files["opy"])} for w in W.corpus()]
    env["harness_sha256"] = {f.name: C.sha256_file(f) for f in sorted(C.P3.glob("*.py"))}
    env["methodology_sha256"] = C.sha256_file(C.P3 / "METHODOLOGY.md")
    (pd / "env.json").write_text(json.dumps(env, indent=1), encoding="utf-8")
    print(f"wrote {pd / 'env.json'}")


def phase_verify(pd: Path, args) -> None:
    sink = C.Sink(pd / "verify.jsonl")
    wls = W.hand_written() + (W.corpus() if args.corpus else [])
    if args.only:
        wls = [w for w in wls if args.only in w.name]
    cfgs = list(all_configs().values())
    if args.configs:
        keep = set(args.configs.split(","))
        cfgs = [c for c in cfgs if c.id in keep]
    for cfg, w, src in cells(wls, cfgs):
        if w.tier == "T4" and cfg.id in ("or-size", "or-port", "or-exp", "or-noopt", "wk050"):
            continue
        dest = out_path(pd, cfg.id, w.name)
        runs = [produce(cfg, src, dest) for _ in range(3 if w.tier != "T4" else 2)]
        rec = {"cfg": cfg.id, "wl": w.name, "tier": w.tier, "rc": runs[0]["rc"], "bytes": runs[0]["bytes"],
               "sha": runs[0]["sha"], "deterministic": len({r["sha"] for r in runs}) == 1,
               "err": runs[0]["err"] if runs[0]["rc"] != 0 else ""}
        if runs[0]["rc"] == 0 and runs[0]["bytes"] > 0:
            try:
                rec["wsstats"] = C.wsstats.summary(C.wsstats.analyse_file(dest))
            except Exception as e:  # report, never hide
                rec["wsstats"] = {"parse_error": str(e)[:300]}
            rec["wright_elements"] = wright_analyze(dest)
            rec["wright_check"] = wright_check(dest)
            rec["overrust_import"] = overrust_import(dest)
        sink.put(**rec)
        ws = rec.get("wsstats", {})
        print(f"{cfg.id:12} {w.name:16} rc={rec['rc']} el={ws.get('elements', '-')} det={rec['deterministic']}",
              flush=True)
    sink.close()


STRING = re.compile(r'"(?:[^"\\]|\\.)*"')


def normalise(text: str, null_white: bool) -> str:
    """Workshop text with the game's coercions applied outside string literals: Null and False
    become 0, True becomes 1; with `null_white`, a White colour also becomes 0 (OverPy's size
    mode writes Null there). Both sides of a comparison are normalised the same way."""
    # A value stands alone between operators or argument separators; keyword phrases such as
    # `Loop If Condition Is True` or `Abort When False` are left alone.
    pre, post = r"(?<=[(,=<>!&|+\-*/%^?:\[])(\s*)", r"(?=\s*[),;=<>!&|+\-*/%^?:\]])"

    def fix(part: str) -> str:
        if null_white:
            part = re.sub(pre + r"Color\(White\)" + post, r"\g<1>0", part)
            part = re.sub(pre + r"White" + post, r"\g<1>0", part)
        part = re.sub(pre + r"(?:Null|False)" + post, r"\g<1>0", part)
        return re.sub(pre + r"True" + post, r"\g<1>1", part)
    out, pos = [], 0
    for m in STRING.finditer(text):
        out.append(fix(text[pos:m.start()]))
        out.append(m.group(0))
        pos = m.end()
    out.append(fix(text[pos:]))
    return "".join(out)


def compare_normalised(ref: Path, got: Path, null_white: bool) -> dict:
    tag = "nw" if null_white else "co"
    d = got.parent.parent.parent / "normalised"
    d.mkdir(exist_ok=True)
    a, b = d / f"{ref.stem}.{ref.parent.name}.{tag}.ow", d / f"{got.stem}.{got.parent.name}.{tag}.ow"
    for src, dst in ((ref, a), (got, b)):
        dst.write_text(normalise(src.read_text(encoding="utf-8-sig"), null_white), encoding="utf-8")
    return compare(a, b)


def equiv_record(w, c, ref: Path, got: Path, sref: dict) -> dict:
    cmp = compare(ref, got)
    sg = simulate(got)
    rec = {"wl": w.name, "tier": w.tier, "cfg": c.id, "compare": cmp, "sim": sim_equal(sref, sg),
           "sim_rc": [sref["rc"], sg["rc"]], "reliance_ref": sref["reliance"], "reliance": sg["reliance"],
           "work_ref": sref["work"], "work": sg["work"]}
    ran = cmp["rc"] in (0, 1) and sref["rc"] == 0 and sg["rc"] == 0 and (sref["actions"] or sref["globals"])
    if not ran:
        rec["level"] = "not run"
    elif cmp["same"] and rec["sim"]["actions_equal"] and not rec["sim"]["globals_differ"]:
        rec["level"] = "same"
    elif cmp["same"] and not rec["sim"]["globals_differ"]:
        # every world agrees by `compare`, but the default world's action text differs (for
        # example an effect's reevaluation flags): reported on its own, with the first difference
        rec["level"] = "same in compare; trace text differs"
    else:
        glob_ok = not rec["sim"]["globals_differ_up_to_coercion"]
        co = compare_normalised(ref, got, False)
        rec["compare_coerced"] = co
        if co["rc"] not in (0, 1):
            rec["level"] = "differs; coercion not judged"
        elif co["same"] and glob_ok and rec["sim"]["actions_equal_up_to_coercion"]:
            rec["level"] = "same up to Null/False/0 coercion"
        else:
            nw = compare_normalised(ref, got, True)
            rec["compare_null_white"] = nw
            if nw["rc"] not in (0, 1):
                rec["level"] = "differs; coercion not judged"
            elif nw["same"] and glob_ok and rec["sim"]["actions_equal_up_to_coercion_and_null_white"]:
                rec["level"] = "same up to coercion and Null for White"
            else:
                rec["level"] = "differs"
    return rec


def phase_equiv(pd: Path, args) -> None:
    """Behaviour of each output against OverPy's (the reference language compiler), in every
    simulated world of `overrust compare`, for outputs whose compile succeeded in verify."""
    ok = _expected_sha(pd)
    sink = C.Sink(pd / "equiv.jsonl")
    wls = W.corpus() if args.corpus_only else W.hand_written() + (W.corpus() if args.corpus else [])
    if args.only:
        wls = [w for w in wls if args.only in w.name]
    cfgs = [c for c in all_configs().values() if c.id != "opy"]
    if args.configs:
        keep = set(args.configs.split(","))
        cfgs = [c for c in cfgs if c.id in keep]
    for w in wls:
        ref = out_path(pd, "opy", w.name)
        if ("opy", w.name) not in ok:
            sink.put(wl=w.name, tier=w.tier, cfg=None, level="no reference", note="OverPy did not compile it")
            continue
        sref = simulate(ref)
        for c in cfgs:
            if (c.id, w.name) not in ok:
                continue
            rec = equiv_record(w, c, ref, out_path(pd, c.id, w.name), sref)
            sink.put(**rec)
            print(f"{w.name:16} {c.id:16} {rec['level']}", flush=True)
    sink.close()


def _expected_sha(pd: Path) -> dict:
    exp = {}
    f = pd / "verify.jsonl"
    if f.exists():
        for line in f.read_text(encoding="utf-8").splitlines():
            r = json.loads(line)
            if r["rc"] == 0:
                exp[(r["cfg"], r["wl"])] = r["sha"]
    return exp


def interleaved(pd: Path, name: str, todo: list[tuple], rounds: int, warmup: int, seed: int,
                pinned: bool) -> None:
    """Every cell once per round, shuffled per round; warm-up rounds are timed and kept.

    Refuses to append to an existing file (a restart would mix runs) and to time a cell whose
    output hash verify did not record (its runs could not be checked)."""
    out = pd / f"{name}.jsonl"
    if out.exists():
        raise SystemExit(f"{out} exists: a restarted phase must not mix with an earlier run; move it away first")
    exp = _expected_sha(pd)
    missing = sorted({(t[0], t[1]) for t in todo if t[5] is not None and t[5] not in exp})
    if missing:
        raise SystemExit(f"no verified output hash for {len(missing)} cells, e.g. {missing[:5]}; run verify first")
    sink = C.Sink(out)
    rng = random.Random(seed)
    mask = C.core_masks()["p_mask"] if pinned else (1 << (os.cpu_count() or 1)) - 1
    sink.put(kind="meta", seed=seed, rounds=rounds, warmup=warmup, pinned=pinned,
             cells=len(todo), affinity=hex(mask) if pinned else "all")
    for rnd in range(-warmup, rounds):
        busy = C.core_busy(mask, 1.0)
        order = list(range(len(todo)))
        rng.shuffle(order)
        t_round = time.time()
        for i in order:
            label, wl, argv, cwd, env, key = todo[i]
            r = C.timed(argv, cwd, env=env)
            sink.put(kind="wall", round=rnd, cfg=label, wl=wl, ms=round(r.ms, 4), rc=r.rc,
                     sha_ok=None if key is None else (r.sha == exp[key]), nbytes=r.nbytes,
                     busy=round(busy["mean"], 4), busy_max=round(busy["max"], 4))
        print(f"{name} round {rnd:3d}: {len(todo)} cells, {time.time() - t_round:6.1f}s, "
              f"busy mean {busy['mean']:.1%} max {busy['max']:.1%}", flush=True)
    sink.close()


def seed_for(args, phase: str) -> int:
    """A different, recorded seed per pass and phase unless --seed is given."""
    import zlib  # noqa: PLC0415
    return args.seed if args.seed is not None else zlib.crc32(f"{args.pass_name}:{phase}".encode())


def timing_cells(pd: Path, wls, cfg_ids) -> list[tuple]:
    cfgs = [all_configs()[i] for i in cfg_ids]
    todo = []
    for cfg, w, src in cells(wls, cfgs):
        todo.append((cfg.id, w.name, cfg.argv(src), src.parent, cfg.environ(), (cfg.id, w.name)))
    return todo


TIME_CFGS = ["or", "or-size", "or-opy", "opy", "opy-size", "wk", "wk-nc", "wk-size", "wk050", "ostw", "ostw-best"]


def phase_time(pd: Path, args) -> None:
    if not args.unpinned:
        C.pin_to_p_cores()
    tiers = set(args.tier.split(","))
    wls = [w for w in W.hand_written() if w.tier in tiers]
    cfg_ids = args.configs.split(",") if args.configs else TIME_CFGS
    todo = timing_cells(pd, wls, cfg_ids)
    if "T0" in tiers:
        empty = W.SRC / "empty" / "main.ovr"
        for k, argv in T.floors(empty).items():
            todo.append((f"floor:{k}", "floor", argv, W.SRC / "empty", None, None))
    name = "time-unpinned" if args.unpinned else f"time-{'-'.join(sorted(tiers))}"
    interleaved(pd, name, todo, args.rounds, args.warmup, seed_for(args, name), pinned=not args.unpinned)


def phase_corpus_time(pd: Path, args) -> None:
    C.pin_to_p_cores()
    exp = _expected_sha(pd)
    wls = [w for w in W.corpus() if all(exp.get((c, w.name)) for c in ("opy", "wk-nc", "or-opy"))] \
        if args.shared_only else W.corpus()
    cfg_ids = args.configs.split(",") if args.configs else ["or-opy", "opy", "wk", "wk-nc"]
    todo = [t for t in timing_cells(pd, wls, cfg_ids) if (t[0], t[1]) in exp]
    interleaved(pd, "time-corpus", todo, args.rounds, args.warmup, seed_for(args, "time-corpus"), pinned=True)


def phase_mem(pd: Path, args) -> None:
    C.pin_to_p_cores()
    exp = _expected_sha(pd)
    sink = C.Sink(pd / "mem.jsonl")
    wls = W.hand_written() + (W.corpus() if args.corpus else [])
    cfg_ids = args.configs.split(",") if args.configs else TIME_CFGS
    todo = [t for t in timing_cells(pd, wls, cfg_ids) if (t[0], t[1]) in exp]
    rng = random.Random(seed_for(args, "mem"))
    for rnd in range(args.rounds):
        rng.shuffle(todo)
        for label, wl, argv, cwd, env, key in todo:
            r = C.timed(argv, cwd, env=env, memory=True)
            sink.put(kind="mem", round=rnd, cfg=label, wl=wl, rc=r.rc, sha_ok=r.sha == exp.get(key),
                     peak_ws=r.peak_ws, peak_job=r.peak_job, ms=round(r.ms, 3))
        print(f"mem round {rnd}: {len(todo)} cells", flush=True)
    sink.close()


def phase_hval(pd: Path, args) -> None:
    """METHODOLOGY 4.1, harness validation: OSTW's own `Deltinteger.exe FILE` (it compiles,
    writes the output to the clipboard and waits for Enter, sent on stdin) against the harness
    configuration `ostw`, interleaved, on `trivial` and `rules100`. The clipboard is saved
    before and restored after."""
    ps = ["powershell", "-NoProfile", "-Command"]
    saved = subprocess.run(ps + ["Get-Clipboard -Raw"], capture_output=True, text=True).stdout
    try:
        C.pin_to_p_cores()
        hw = {w.name: w for w in W.hand_written()}
        exe = T.OSTW_DIR / "Deltinteger.exe"
        todo = []
        for name in ("trivial", "rules100"):
            src = hw[name].files["del"]
            todo.append(("ostw-exe", name, [str(exe), str(src)], src.parent, None, None))
            cfg = T.CONFIGS["ostw"]
            todo.append(("ostw", name, cfg.argv(src), src.parent, cfg.environ(), ("ostw", name)))
        exp = _expected_sha(pd)
        out = pd / "hval.jsonl"
        if out.exists():
            raise SystemExit(f"{out} exists")
        sink = C.Sink(out)
        seed = seed_for(args, "hval")
        rng = random.Random(seed)
        mask = C.core_masks()["p_mask"]
        sink.put(kind="meta", seed=seed, rounds=args.rounds, warmup=3, pinned=True,
                 cells=len(todo), affinity=hex(mask))
        for rnd in range(-3, args.rounds):
            busy = C.core_busy(mask, 1.0)
            rng.shuffle(todo)
            for label, wl, argv, cwd, env, key in todo:
                r = C.timed(argv, cwd, env=env, stdin_bytes=b"\r\n" if label == "ostw-exe" else None)
                sink.put(kind="wall", round=rnd, cfg=label, wl=wl, ms=round(r.ms, 4), rc=r.rc,
                         sha_ok=None if key is None else r.sha == exp.get(key), nbytes=r.nbytes,
                         busy=round(busy["mean"], 4), busy_max=round(busy["max"], 4))
            print(f"hval round {rnd}", flush=True)
        sink.close()
    finally:
        subprocess.run(ps + ["Set-Clipboard -Value $input"], input=saved, text=True)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("phase", choices=["env", "verify", "equiv", "time", "corpus-time", "mem", "hval", "warm", "dx", "dx-lsp", "dx-lsp-common", "dx-lsp-p8", "seal"])
    ap.add_argument("--pass", dest="pass_name", default="A")
    ap.add_argument("--tier", default="T0,T1,T2,T3")
    ap.add_argument("--configs", default="")
    ap.add_argument("--rounds", type=int, default=30)
    ap.add_argument("--warmup", type=int, default=5)
    ap.add_argument("--seed", type=int, default=None, help="default: crc32 of pass and phase")
    ap.add_argument("--unpinned", action="store_true")
    ap.add_argument("--corpus", action="store_true", help="include T4 (verify, equiv, mem)")
    ap.add_argument("--shared-only", action="store_true")
    ap.add_argument("--corpus-only", action="store_true", help="equiv: T4 only")
    ap.add_argument("--only", default="")
    args = ap.parse_args()
    if C.sha256_file(T.OVERRUST) != T.OVERRUST_SHA:
        raise SystemExit(f"{T.OVERRUST} is not the published rc.4 overrust.exe (sha256 mismatch)")
    pd = pass_dir(args.pass_name)
    if args.phase in ("warm", "dx", "dx-lsp", "dx-lsp-common", "dx-lsp-p8"):
        import warm3  # noqa: PLC0415
        return warm3.main(pd, args)
    if args.phase == "seal":
        import seal3  # noqa: PLC0415
        return seal3.main(pd)
    {"env": phase_env, "verify": phase_verify, "equiv": phase_equiv, "time": phase_time,
     "corpus-time": phase_corpus_time, "mem": phase_mem, "hval": phase_hval}[args.phase](pd, args)
    return 0


if __name__ == "__main__":
    sys.exit(main())
