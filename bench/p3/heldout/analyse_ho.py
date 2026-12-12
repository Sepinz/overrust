"""HO-1 analysis: every figure in section 5 of 2026-12-12-phase3-followups.md.

Reads only the run records and the failure-class names in WrightKit's diagnostics, never
program text. Run: python -I bench/p3/heldout/analyse_ho.py
"""
from __future__ import annotations

import json
import math
import random
import re
import statistics as st
from collections import Counter, defaultdict
from math import comb
from pathlib import Path

EVID = Path("C:/OverRust-durable/evidence/phase3-heldout")
RUN = EVID / "run"
W_CFGS = ("or-ws", "opy-rt", "wk-ws")


def load(name: str) -> list[dict]:
    return [json.loads(line) for line in (RUN / name).open(encoding="utf-8")]


def wilson(k: int, n: int, z: float = 1.96) -> tuple[float, float]:
    p = k / n
    d = 1 + z * z / n
    c = p + z * z / (2 * n)
    h = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n))
    return (c - h) / d, (c + h) / d


def mcnemar(b: int, c: int) -> float:
    n = b + c
    if n == 0:
        return 1.0
    return min(1.0, 2 * sum(comb(n, i) for i in range(min(b, c) + 1)) / 2 ** n)


def gm_boot(ratios: list[float], b: int = 10000, seed: int = 1) -> tuple[float, float, float]:
    rng = random.Random(seed)
    lg = [math.log(r) for r in ratios]
    gm = math.exp(sum(lg) / len(lg))
    bs = sorted(math.exp(sum(lg[rng.randrange(len(lg))] for _ in lg) / len(lg)) for _ in range(b))
    return gm, bs[int(0.025 * b)], bs[int(0.975 * b)]


def repo_weighted(ids: list[str], f, repo: dict[str, str]) -> list[float]:
    g: dict[str, list[float]] = defaultdict(list)
    for i in ids:
        g[repo[i]].append(math.log(f(i)))
    return [math.exp(sum(x) / len(x)) for x in g.values()]


def fmt(t: tuple[float, float, float]) -> str:
    return f"{t[0]:.3f} ({t[1]:.3f}-{t[2]:.3f})"


def p1(v: dict, ids: list[str]) -> None:
    ok = lambda c, i: v[(c, i)]["ok"]  # noqa: E731
    for c in W_CFGS:
        k = sum(ok(c, i) for i in ids)
        lo, hi = wilson(k, len(ids))
        print(f"P1 {c}: {k}/{len(ids)} [{lo:.3f}, {hi:.3f}]")
    tests = []
    for c in ("opy-rt", "wk-ws"):
        b = sum(ok("or-ws", i) and not ok(c, i) for i in ids)
        cc = sum(ok(c, i) and not ok("or-ws", i) for i in ids)
        tests.append((mcnemar(b, cc), c, b, cc))
    tests.sort()
    for j, (p, c, b, cc) in enumerate(tests):
        print(f"  McNemar or-ws vs {c}: {b} vs {cc}, p={p:.4f}, Holm p={min(1, p * (len(tests) - j)):.4f}")
    for c in W_CFGS:
        codes = Counter(re.sub(r"`.*", "", v[(c, i)]["code"] or "")[:40] for i in ids if not ok(c, i))
        print(f"  failures {c}: {dict(codes)}")
    for i in ids:
        if not ok("wk-ws", i):
            t = (RUN / "outputs" / "wk-ws" / f"{i}.ow").read_text(encoding="utf-8", errors="replace")
            print(f"  wk-ws {i} diagnostic classes: {sorted(set(re.findall(r'diagnostic: error ([a-z-]+)', t)))}")


def p2(e: list[dict]) -> None:
    ctl = [r for r in e if r["cfg"] == "control"]
    print(f"P2 controls usable {sum(r['usable'] for r in ctl)}/{len(ctl)}")
    c = Counter((r["cfg"], r["level"]) for r in e if r["cfg"] != "control")
    for k, n in sorted(c.items()):
        print(f"  {k}: {n}")


def p3(v: dict, ids: list[str], repo: dict[str, str]) -> None:
    el = lambda c, i: v[(c, i)]["wsstats"]["elements"]  # noqa: E731
    ref = lambda i: (v[("ref", i)].get("wsstats") or {}).get("elements")  # noqa: E731
    ok = lambda c, i: v[(c, i)]["ok"]  # noqa: E731
    allok = [i for i in ids if all(ok(c, i) for c in W_CFGS) and isinstance(ref(i), int)]
    print(f"P3 (pre-registered) all-succeed n={len(allok)}, repos={len({repo[i] for i in allok})}")
    for c in W_CFGS:
        f = lambda i, c=c: el(c, i) / ref(i)  # noqa: E731
        print(f"  {c}/original: programs {fmt(gm_boot([f(i) for i in allok]))}; "
              f"repos {fmt(gm_boot(repo_weighted(allok, f, repo)))}")
    two = [i for i in ids if ok("or-ws", i) and ok("opy-rt", i) and isinstance(ref(i), int)]
    print(f"P3 (post hoc) or-ws and opy-rt n={len(two)}, repos={len({repo[i] for i in two})}")
    for c in ("or-ws", "opy-rt"):
        print(f"  {c}/original: {fmt(gm_boot([el(c, i) / ref(i) for i in two]))}")
    f = lambda i: el("or-ws", i) / el("opy-rt", i)  # noqa: E731
    rs = [f(i) for i in two]
    print(f"  or-ws/opy-rt: programs {fmt(gm_boot(rs))}; repos {fmt(gm_boot(repo_weighted(two, f, repo)))}; "
          f"smaller {sum(r < 1 for r in rs)}, equal {sum(r == 1 for r in rs)}, larger {sum(r > 1 for r in rs)}")


def timing(repo: dict[str, str]) -> None:
    w = [r for r in load("time.jsonl") if r.get("kind") == "wall" and r["round"] >= 0]
    print(f"S1 runs {len(w)}, all rc 0: {all(r['rc'] == 0 for r in w)}, "
          f"hash unchecked: {Counter(r['cfg'] for r in w if r['sha_ok'] is None)}, "
          f"hash mismatch: {sum(r['sha_ok'] is False for r in w)}, busy max {max(r['busy'] for r in w):.4f}")
    g: dict[tuple[str, str], list[float]] = defaultdict(list)
    for r in w:
        g[(r["cfg"], r["wl"])].append(r["ms"])
    med: dict[str, dict[str, float]] = defaultdict(dict)
    for (c, i), xs in g.items():
        med[c][i] = st.median(xs)
    med["opy-rt-sum"] = {i: med["opy-decompile"][i] + med["opy-rt-compile"][i]
                         for i in med["opy-decompile"] if i in med["opy-rt-compile"]}
    for c, m in med.items():
        print(f"  {c}: n={len(m)}, median {st.median(m.values()):.1f} ms")
        if c != "or-ws":
            ids = sorted(set(med["or-ws"]) & set(m))
            rs = [med["or-ws"][i] / m[i] for i in ids]
            print(f"    or-ws/{c}: {fmt(gm_boot(rs))}, OverRust faster on {sum(r < 1 for r in rs)}/{len(ids)}")
    mm: dict[str, dict[str, tuple[int, int]]] = defaultdict(dict)
    for r in load("mem.jsonl"):
        if r["rc"] == 0:
            mm[r["cfg"]][r["id"]] = (r["peak_job"], r["peak_ws"])
    for c, m in mm.items():
        print(f"S2 {c}: n={len(m)}, commit {st.median(x[0] for x in m.values()) / 2**20:.1f} MiB, "
              f"ws {st.median(x[1] for x in m.values()) / 2**20:.1f} MiB")


def main() -> int:
    v = {(r["cfg"], r["id"]): r for r in load("verify.jsonl")}
    e = load("equiv.jsonl")
    man = json.loads((EVID / "manifest.json").read_text(encoding="utf-8"))
    repo = {p["id"]: p["repo"] for p in man["programs"]}
    ids = sorted({k[1] for k in v if v[k]["stratum"] == "W"})
    p1(v, ids)
    p2(e)
    p3(v, ids, repo)
    timing(repo)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
