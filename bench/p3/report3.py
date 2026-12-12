#!/usr/bin/env python3
"""Statistics and tables for a Phase III pass (METHODOLOGY.md 4.1-4.6).

  python bench/p3/report3.py --pass A [--pass B]   # writes <evidence>/report-<passes>.md and .json

Every number here is derived from the raw JSONL files of the pass folders; nothing is typed in.
A pairwise verdict ("win"/"loss") needs, in every pass given: the paired BCa 95% CI of the
median per-round ratio excluding 1.0, a difference above 5% and above 1 ms, and a Holm-adjusted
Wilcoxon signed-rank p below 0.05 within its table. Otherwise: "no measurable difference".
"""
from __future__ import annotations

import argparse
import json
import math
import sys
from collections import defaultdict
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import common as C  # noqa: E402

BOOT = 10_000
RNG = np.random.default_rng(20261212)
BUSY_LIMIT = 0.15

# Headline pairs: OverRust's configuration against each competitor's matching one.
PAIRS_OVR = [("or", "opy"), ("or", "wk"), ("or", "wk-nc"), ("or", "ostw"),
             ("or-opy", "opy"), ("or-opy", "wk"), ("or-opy", "wk-nc")]
PAIRS_SIZE = [("or-size", "opy-size"), ("or-size", "wk-size"), ("or-size", "ostw-best")]
CODE_CFGS = ["or", "or-opy", "or-size", "opy", "opy-size", "opy-size-strict", "wk", "wk-size", "ostw", "ostw-best"]
LIMITS = {"elements": 32768, "global_vars_used": 128, "player_vars_used": 128, "subroutines": 128}


def pasteable(ws: dict) -> list[str]:
    """Game limits an output exceeds (empty: pasteable as far as these limits go)."""
    return [f"{k} {ws.get(k)} > {v}" for k, v in LIMITS.items() if (ws.get(k) or 0) > v]


# ------------------------------------------------------------------ io

def load(pd: Path, name: str) -> list[dict]:
    f = pd / name
    if not f.exists():
        return []
    return [json.loads(x) for x in f.read_text(encoding="utf-8").splitlines() if x.strip()]


# ------------------------------------------------------------------ statistics

def phi(x: float) -> float:
    return 0.5 * (1 + math.erf(x / math.sqrt(2)))


def phi_inv(p: float) -> float:
    lo, hi = -10.0, 10.0
    for _ in range(80):
        mid = (lo + hi) / 2
        if phi(mid) < p:
            lo = mid
        else:
            hi = mid
    return (lo + hi) / 2


def median_ci(xs) -> tuple[float, float, float]:
    """Median with a distribution-free 95% CI from order statistics."""
    s = np.sort(np.asarray(xs, float))
    n = len(s)
    med = float(np.median(s))
    if n < 6:
        return med, float(s[0]), float(s[-1])
    # smallest symmetric (j, n-1-j) with binomial coverage >= 0.95
    # [s_j, s_(n-1-j)] covers the median with probability P(j < B <= n-1-j), B ~ Bin(n, 1/2)
    best = (0, n - 1)
    for j in range(n // 2):
        cover = sum(math.comb(n, k) for k in range(j + 1, n - j)) / 2 ** n
        if cover >= 0.95:
            best = (j, n - 1 - j)
        else:
            break
    return med, float(s[best[0]]), float(s[best[1]])


def bca_median(ratios) -> tuple[float, float, float]:
    """Median of paired ratios with a BCa bootstrap 95% CI (round resampling)."""
    x = np.asarray(ratios, float)
    n = len(x)
    est = float(np.median(x))
    if n < 5:
        return est, float(x.min()), float(x.max())
    idx = RNG.integers(0, n, size=(BOOT, n))
    boots = np.median(x[idx], axis=1)
    prop = (np.sum(boots < est) + 0.5 * np.sum(boots == est)) / BOOT
    prop = min(max(prop, 1 / BOOT), 1 - 1 / BOOT)
    z0 = phi_inv(prop)
    jack = np.array([np.median(np.delete(x, i)) for i in range(n)])
    d = jack.mean() - jack
    den = 6 * (np.sum(d ** 2) ** 1.5)
    a = float(np.sum(d ** 3) / den) if den > 0 else 0.0
    out = []
    for alpha in (0.025, 0.975):
        z = phi_inv(alpha)
        adj = phi(z0 + (z0 + z) / (1 - a * (z0 + z)))
        out.append(float(np.quantile(boots, min(max(adj, 0.0), 1.0))))
    return est, out[0], out[1]


def wilcoxon_p(log_ratios) -> float:
    """Two-sided Wilcoxon signed-rank p (normal approximation with tie correction)."""
    d = np.asarray([v for v in log_ratios if v != 0.0], float)
    n = len(d)
    if n < 6:
        return 1.0
    a = np.abs(d)
    order = np.argsort(a)
    ranks = np.empty(n)
    i = 0
    tie = 0.0
    while i < n:
        j = i
        while j + 1 < n and a[order[j + 1]] == a[order[i]]:
            j += 1
        r = (i + j) / 2 + 1
        ranks[order[i:j + 1]] = r
        t = j - i + 1
        tie += t ** 3 - t
        i = j + 1
    w = float(np.sum(ranks[d > 0]))
    mu = n * (n + 1) / 4
    sd = math.sqrt(n * (n + 1) * (2 * n + 1) / 24 - tie / 48)
    if sd == 0:
        return 1.0
    z = (abs(w - mu) - 0.5) / sd
    return 2 * (1 - phi(z))


def holm(ps: list[float]) -> list[float]:
    m = len(ps)
    order = sorted(range(m), key=lambda i: ps[i])
    adj = [0.0] * m
    run = 0.0
    for k, i in enumerate(order):
        run = max(run, min(1.0, (m - k) * ps[i]))
        adj[i] = run
    return adj


# ------------------------------------------------------------------ timing

def flagged(r: dict) -> bool:
    """A round with background load: mean busy over the pinned CPUs above 15%, or one of
    them above 50%, in the second before the round."""
    return r.get("busy", 0) > BUSY_LIMIT or r.get("busy_max", 0) > 0.5


def wall_table(rows: list[dict], drop_busy: bool):
    """{(cfg, wl): {round: ms}} over timed rounds (round >= 0). A cell with any failed run or
    any run whose output hash differs from verify's (warm-up included) is invalid as a whole
    (METHODOLOGY 4.1) and left out; `invalid` counts its bad runs."""
    t = defaultdict(dict)
    invalid = defaultdict(int)
    for r in rows:
        if r.get("kind") != "wall":
            continue
        if r["rc"] != 0 or r.get("sha_ok") is False:
            invalid[(r["cfg"], r["wl"])] += 1
            continue
        if r["round"] < 0 or (drop_busy and flagged(r)):
            continue
        t[(r["cfg"], r["wl"])][r["round"]] = r["ms"]
    for k in invalid:
        t.pop(k, None)
    return t, invalid


def first_runs(rows: list[dict]) -> dict:
    lo = min((r["round"] for r in rows if r.get("kind") == "wall"), default=0)
    return {(r["cfg"], r["wl"]): r["ms"] for r in rows if r.get("kind") == "wall" and r["round"] == lo}


def compare_pairs(t: dict, pairs, wls) -> list[dict]:
    res = []
    for a, b in pairs:
        for wl in wls:
            ra, rb = t.get((a, wl)), t.get((b, wl))
            if not ra or not rb:
                continue
            common = sorted(set(ra) & set(rb))
            if len(common) < 5:
                continue
            ratios = [ra[k] / rb[k] for k in common]
            est, lo, hi = bca_median(ratios)
            ma, mb = float(np.median([ra[k] for k in common])), float(np.median([rb[k] for k in common]))
            res.append({"a": a, "b": b, "wl": wl, "n": len(common), "ratio": est, "lo": lo, "hi": hi,
                        "ms_a": ma, "ms_b": mb, "p": wilcoxon_p([math.log(x) for x in ratios])})
    adj = holm([r["p"] for r in res])
    for r, p in zip(res, adj):
        r["p_holm"] = p
        sig = p < 0.05 and (r["hi"] < 1 or r["lo"] > 1) and abs(r["ratio"] - 1) > 0.05 \
            and abs(r["ms_a"] - r["ms_b"]) > 1.0
        r["verdict"] = ("faster" if r["ratio"] < 1 else "slower") if sig else "no measurable difference"
    return res


# ------------------------------------------------------------------ report

def fmt(x, d=1):
    return "-" if x is None else f"{x:.{d}f}"


def section_time(out: list[str], data: dict, passes: list[str], name: str, title: str, pairs) -> dict:
    out.append(f"\n## {title}\n")
    verdicts = {}
    for pn in passes:
        rows = data[pn].get(name, [])
        if not rows:
            out.append(f"_pass {pn}: no data_\n")
            continue
        meta = next((r for r in rows if r.get("kind") == "meta"), {})
        busy = [r["busy"] for r in rows if r.get("kind") == "wall" and "busy" in r]
        n_busy = len({r["round"] for r in rows if r.get("kind") == "wall" and flagged(r)})
        load = (f"rounds flagged for background load: {n_busy}; median busy {np.median(busy):.1%}" if busy
                else "background load not measured in this file")
        out.append(f"\n### Pass {pn} (seed {meta.get('seed', 'not recorded')}, "
                   f"{meta.get('rounds', 'see data')} rounds + {meta.get('warmup', 'see data')} timed "
                   f"warm-up, affinity {meta.get('affinity', 'P-cores')}; {load})\n")
        t, invalid = wall_table(rows, drop_busy=False)
        tq, _ = wall_table(rows, drop_busy=True)
        first = first_runs(rows)
        wls = sorted({wl for _, wl in list(t) + list(invalid)}, key=_wl_key)
        cfgs = sorted({c for c, _ in list(t) + list(invalid)})
        out.append("Median ms [95% CI] (min), first run in session in braces; `~` marks an indicative "
                   "cell (CI wider than 10% of the median); INVALID: a run failed or its output differed.\n")
        out.append("| workload | " + " | ".join(cfgs) + " |")
        out.append("|---" * (len(cfgs) + 1) + "|")
        meds = {}
        for wl in wls:
            cells = []
            for c in cfgs:
                if (c, wl) in invalid:
                    cells.append(f"INVALID ({invalid[(c, wl)]} bad runs)")
                    continue
                v = t.get((c, wl))
                if not v:
                    cells.append("-")
                    continue
                m, lo, hi = median_ci(list(v.values()))
                meds[(c, wl)] = m
                ind = "~" if (hi - lo) > 0.10 * m else ""
                cells.append(f"{ind}{m:.1f} [{lo:.1f}-{hi:.1f}] ({min(v.values()):.1f}) {{{fmt(first.get((c, wl)))}}}")
            out.append(f"| {wl} | " + " | ".join(cells) + " |")
        if invalid:
            out.append("\nInvalid cells (failed run or output hash differed): " +
                       ", ".join(f"{c}/{w}: {n}" for (c, w), n in sorted(invalid.items())))
        rev = []
        for c in cfgs:
            series = [(int(wl[5:]), meds[(c, wl)]) for wl in wls if wl.startswith("rules") and (c, wl) in meds]
            series.sort()
            rev += [f"{c}: rules{a} {ma:.1f} ms > rules{b} {mb:.1f} ms"
                    for (a, ma), (b, mb) in zip(series, series[1:]) if ma > mb * 1.02]
        if rev:
            out.append("\nMonotonicity reversals (time falls as the program grows; each explained in the report): "
                       + "; ".join(rev))
        res = compare_pairs(t, pairs, wls)
        resq = {(r["a"], r["b"], r["wl"]): r for r in compare_pairs(tq, pairs, wls)}
        out.append("\nPaired per-round ratios (A/B; below 1 means A is faster).\n")
        out.append("| A | B | workload | n | ratio [BCa 95% CI] | ms A | ms B | p (Holm) | verdict | quiet rounds only |")
        out.append("|---|---|---|---|---|---|---|---|---|---|")
        for r in res:
            q = resq.get((r["a"], r["b"], r["wl"]))
            qv = q["verdict"] if q else "-"
            out.append(f"| {r['a']} | {r['b']} | {r['wl']} | {r['n']} | {r['ratio']:.3f} [{r['lo']:.3f}-{r['hi']:.3f}] | "
                       f"{r['ms_a']:.1f} | {r['ms_b']:.1f} | {r['p_holm']:.2g} | {r['verdict']} | "
                       f"{qv if qv == r['verdict'] else '**' + qv + '** (not robust)'} |")
            verdicts.setdefault((r["a"], r["b"], r["wl"]), {})[pn] = r["verdict"]
    if len(passes) > 1:
        out.append("\n### Agreement between passes\n")
        out.append("| A | B | workload | " + " | ".join(f"pass {p}" for p in passes) + " | conclusion |")
        out.append("|---|---|---|" + "---|" * len(passes) + "---|")
        for (a, b, wl), v in sorted(verdicts.items(), key=lambda kv: (kv[0][0], kv[0][1], _wl_key(kv[0][2]))):
            vs = [v.get(p, "-") for p in passes]
            concl = vs[0] if len(set(vs)) == 1 else "no measurable difference (passes disagree)"
            out.append(f"| {a} | {b} | {wl} | " + " | ".join(vs) + f" | {concl} |")
    return {f"{a}|{b}|{wl}": v for (a, b, wl), v in verdicts.items()}


def _wl_key(wl: str):
    import re
    m = re.match(r"rules(\d+)$", wl)
    order = {"trivial": (0, 0), "floor": (9, 0), "koth": (2, 0)}
    if m:
        return (1, int(m.group(1)), wl)
    return (*order.get(wl, (3, 0)), wl)


def section_pinning(out: list[str], data: dict, passes: list[str]) -> dict:
    """METHODOLOGY 4.1: where a tool's pinned/unpinned time ratio moves by more than 5%, its
    headline uses the unpinned number. Ratio = geometric mean over the shared T0/T1 cells."""
    out.append("\n## Pinning control\n")
    out.append("Pinned median / unpinned median per tool (geometric mean over the T0 and T1 workloads). "
               "Beyond 0.95-1.05, that tool's headline time is its unpinned number.\n")
    out.append("| pass | cfg | workloads | pinned/unpinned | headline uses |")
    out.append("|---|---|---|---|---|")
    decision = {}
    for pn in passes:
        tp, _ = wall_table(data[pn].get("time-T0-T1.jsonl", []), False)
        tu, _ = wall_table(data[pn].get("time-unpinned.jsonl", []), False)
        by = defaultdict(list)
        for (c, wl), v in tp.items():
            if (c, wl) in tu and not c.startswith("floor"):
                by[c].append(math.log(np.median(list(v.values())) / np.median(list(tu[(c, wl)].values()))))
        for c, xs in sorted(by.items()):
            g = math.exp(sum(xs) / len(xs))
            use = "unpinned" if abs(g - 1) > 0.05 else "pinned"
            decision.setdefault(c, set()).add(use)
            out.append(f"| {pn} | {c} | {len(xs)} | {g:.3f} | {use} |")
    return {c: sorted(v) for c, v in decision.items()}


def section_code(out: list[str], rows: list[dict], tier_filter=None, title="Generated code") -> dict:
    out.append(f"\n## {title}\n")
    by = {(r["cfg"], r["wl"]): r for r in rows if tier_filter is None or r["tier"] in tier_filter}
    wls = sorted({w for _, w in by}, key=_wl_key)
    cfgs = [c for c in CODE_CFGS if any((c, w) in by for w in wls)]
    out.append("Elements (wsstats) and ratio to the smallest in the row; `!` marks a wright-analyze count "
               "more than 1% away; `x` a failed compile; **NP** an output over a game limit "
               "(32,768 elements, 128 global or player variables, 128 subroutines).\n")
    out.append("| workload | " + " | ".join(cfgs) + " |")
    out.append("|---" * (len(cfgs) + 1) + "|")
    flags, summary = [], {}
    for wl in wls:
        els = {}
        for c in cfgs:
            r = by.get((c, wl))
            if r and r["rc"] == 0 and isinstance((r.get("wsstats") or {}).get("elements"), int):
                els[c] = r["wsstats"]["elements"]
        best = min(els.values()) if els else None
        cells = []
        for c in cfgs:
            r = by.get((c, wl))
            if r is None:
                cells.append("")
            elif c not in els:
                cells.append("x")
            else:
                e = els[c]
                we = r.get("wright_elements")
                flag = "!" if we is not None and abs(we - e) > 0.01 * max(e, 1) else ""
                if flag:
                    flags.append(f"{c}/{wl}: wsstats {e}, wright {we}")
                over = pasteable(r["wsstats"])
                if over:
                    flags.append(f"{c}/{wl}: NOT PASTEABLE ({', '.join(over)})")
                cells.append((f"{e} ({e / best:.3f}){flag}" if best else str(e)) + (" **NP**" if over else ""))
        out.append(f"| {wl} | " + " | ".join(cells) + " |")
        summary[wl] = els
    if flags:
        out.append("\nFlags: " + "; ".join(flags))
    return summary


def section_vars(out: list[str], rows: list[dict]) -> None:
    out.append("\n## Variables, subroutines, determinism, validity\n")
    out.append("| cfg | outputs | deterministic | wright check PASS | importer OK | sum global vars | sum player vars | sum subroutines |")
    out.append("|---|---|---|---|---|---|---|---|")
    agg = defaultdict(lambda: [0, 0, 0, 0, 0, 0, 0])
    for r in rows:
        if r["rc"] != 0:
            continue
        a = agg[r["cfg"]]
        ws = r.get("wsstats") or {}
        a[0] += 1
        a[1] += bool(r["deterministic"])
        a[2] += r.get("wright_check") == "PASS"
        a[3] += (r.get("overrust_import") or {}).get("rc") == 0
        a[4] += ws.get("global_vars_used", 0) or 0
        a[5] += ws.get("player_vars_used", 0) or 0
        a[6] += ws.get("subroutines", 0) or 0
    for c, a in sorted(agg.items()):
        out.append(f"| {c} | " + " | ".join(str(x) for x in a) + " |")


FAIL_CLASSES = [
    ("timeout", r"^timeout$"),
    ("JavaScript script or hook", r"__script__|postCompileHook|hooks are not allowed|allow-scripts|javascript"),
    ("missing included file", r"ENOENT|no such file|cannot read|not found.*\.opy|could not (open|read)"),
    ("name declared in another file (module, not a main program)", r"unknown member|not a player variable|not a global variable|unknown name|unknown function name|unknown variable"),
    ("redeclaration", r"already defined|declared a second time|already imported|redeclar"),
    ("parse error", r"parse-error|expected '|expected \"|expected `|bracket isn't closed|unexpected|syntax"),
    ("construct not supported by this tool", r"unsupported|not representable|not supported|unknown preprocessor directive|removed from the game"),
]


def failure_text(r: dict, pd: Path | None) -> str:
    if r["rc"] == "timeout":
        return "timeout"
    text = r.get("err") or ""
    if not text.strip() and pd is not None:  # WrightKit prints its diagnostics on stdout
        f = pd / "outputs" / r["cfg"] / f"{r['wl']}.ow"
        if f.exists():
            text = f.read_text(encoding="utf-8", errors="replace")[-3000:]
    return text


def classify(text: str) -> str:
    import re
    for name, pat in FAIL_CLASSES:
        if re.search(pat, text, re.I | re.M):
            return name
    return "other"


def section_corpus(out: list[str], rows: list[dict], pd: Path | None = None) -> None:
    out.append("\n## Corpus (T4): compile success and code size\n")
    t4 = [r for r in rows if r["tier"] == "T4"]
    if not t4:
        out.append("_no corpus data_")
        return
    by = defaultdict(dict)
    for r in t4:
        by[r["cfg"]][r["wl"]] = r
    names = sorted({r["wl"] for r in t4})
    ref_ok = {w for w, r in by.get("opy", {}).items() if r["rc"] == 0}
    out.append(f"{len(names)} programs; OverPy (the language's reference compiler) compiles {len(ref_ok)} of them.\n")
    out.append("| cfg | compiled (all) | compiled (of the OverPy-valid set) | failure classes (all programs) |")
    out.append("|---|---|---|---|")
    for c, d in sorted(by.items()):
        ok = sum(1 for r in d.values() if r["rc"] == 0)
        ok_ref = sum(1 for w, r in d.items() if r["rc"] == 0 and w in ref_ok)
        cls = defaultdict(int)
        for r in d.values():
            if r["rc"] != 0:
                cls[classify(failure_text(r, pd))] += 1
        out.append(f"| {c} | {ok} / {len(d)} | {ok_ref} / {len(ref_ok)} | "
                   + "; ".join(f"{k}: {v}" for k, v in sorted(cls.items(), key=lambda kv: -kv[1])) + " |")
    for base in ("opy", "opy-size"):
        out.append(f"\nElements against `{base}` on programs both compile (geometric mean ratio, "
                   "programs smaller/equal/larger):\n")
        out.append("| cfg | shared | geo-mean ratio | smaller | equal | larger | total elements cfg / base | notes |")
        out.append("|---|---|---|---|---|---|---|---|")
        for c in sorted(by):
            if c == base:
                continue
            rs, sm, eq, lg, tc, tb = [], 0, 0, 0, 0, 0
            empty, by_wright, uncounted = 0, 0, []
            for wl in names:
                a, b = by[c].get(wl), by[base].get(wl)
                if not a or not b or a["rc"] != 0 or b["rc"] != 0:
                    continue
                ea, eb = (a.get("wsstats") or {}).get("elements"), (b.get("wsstats") or {}).get("elements")
                if a.get("bytes") == 0 or b.get("bytes") == 0:
                    empty += 1
                    continue
                if not isinstance(ea, int) or not isinstance(eb, int):
                    # wsstats reads only en-US Workshop text: one counter for both sides or none
                    ea, eb = a.get("wright_elements"), b.get("wright_elements")
                    if not ea or not eb:
                        uncounted.append(wl)
                        continue
                    by_wright += 1
                if ea == 0 or eb == 0:
                    empty += 1
                    continue
                rs.append(math.log(ea / eb))
                sm += ea < eb
                eq += ea == eb
                lg += ea > eb
                tc += ea
                tb += eb
            if rs:
                notes = []
                if empty:
                    notes.append(f"{empty} programs with no elements left out")
                if by_wright:
                    notes.append(f"{by_wright} localised programs counted by wright on both sides")
                if uncounted:
                    notes.append(f"not countable by one counter: {', '.join(uncounted)}")
                out.append(f"| {c} | {len(rs)} | {math.exp(sum(rs) / len(rs)):.4f} | {sm} | {eq} | {lg} | "
                           f"{tc} / {tb} | {'; '.join(notes)} |")


def equiv_level(r: dict) -> str:
    return r.get("level", "not run")


def section_equiv(out: list[str], rows: list[dict]) -> None:
    out.append("\n## Behaviour against OverPy's output (OverRust simulator; see 4.4)\n")
    out.append("Levels. `same`: `overrust compare` finds no difference in any of its four worlds, and the "
               "default world's action trace and the final values of shared global variables are equal. "
               "`same in compare; trace text differs`: every world agrees, but the action text differs "
               "(first difference logged). `same up to Null/False/0 coercion`: the same once both outputs are "
               "rewritten with Null and False as 0 and True as 1, outside strings, in every world. "
               "`same up to coercion and Null for White`: also with a White colour read as Null, which "
               "OverPy's size mode writes and the simulator does not model. `differs; coercion not judged`: "
               "the rewritten text could not be read. `differs` also covers equal actions with a different final "
               "global value even when `compare` agrees (the globals list shows which). `not run`: the "
               "simulator could not run the outputs, or the reference showed nothing observable (no "
               "actions and no globals in 20 s; empty or rule-less programs). "
               "Player variables are not compared; the simulator is OverRust's, so this is evidence, not proof.\n")
    if not rows:
        out.append("_no data_")
        return
    agg = defaultdict(lambda: defaultdict(int))
    diffs = []
    for r in rows:
        if not r.get("cfg"):
            continue
        lvl = equiv_level(r)
        agg[r["cfg"]][lvl] += 1
        if lvl != "same":
            det = r["compare"].get("detail") or []
            fa = r["sim"].get("first_action_diff")
            diffs.append(f"{r['cfg']}/{r['wl']}: {lvl}; globals differ {r['sim']['globals_differ']}; "
                         f"compare: {' / '.join(det[:3]) if det else 'same'}"
                         + (f"; first trace difference: `{fa[0]}` vs `{fa[1]}`" if fa else ""))
    levels = ["same", "same in compare; trace text differs", "same up to Null/False/0 coercion",
              "same up to coercion and Null for White", "differs", "differs; coercion not judged", "not run"]
    out.append("| cfg | " + " | ".join(levels) + " |")
    out.append("|---" * (len(levels) + 1) + "|")
    for c, a in sorted(agg.items()):
        out.append(f"| {c} | " + " | ".join(str(a.get(l, 0)) for l in levels) + " |")
    if diffs:
        out.append("\nMismatch log (each explained in the report):\n")
        out.extend(f"- {d}" for d in diffs[:300])


def section_mem(out: list[str], rows: list[dict], label: str = "") -> None:
    out.append(f"\n## Peak memory (job tree peak commit, MB; median / max of runs){label}\n")
    if not rows:
        out.append("_no data_")
        return
    d, bad = defaultdict(list), defaultdict(int)
    for r in rows:
        if r["rc"] == 0 and r.get("sha_ok") is True and r.get("peak_job"):
            d[(r["cfg"], r["wl"])].append(r["peak_job"] / 2 ** 20)
        else:
            bad[(r["cfg"], r["wl"])] += 1
    for k in bad:
        d.pop(k, None)
    if bad:
        out.append("Left out (a run failed, its output differed, or the job measurement failed): "
                   + ", ".join(f"{c}/{w}: {n}" for (c, w), n in sorted(bad.items())) + "\n")
    wls = sorted({w for _, w in d}, key=_wl_key)
    cfgs = sorted({c for c, _ in d})
    out.append("| workload | " + " | ".join(cfgs) + " |")
    out.append("|---" * (len(cfgs) + 1) + "|")
    for wl in wls:
        out.append(f"| {wl} | " + " | ".join(
            f"{np.median(d[(c, wl)]):.1f} / {max(d[(c, wl)]):.1f}" if d.get((c, wl)) else "-" for c in cfgs) + " |")


def section_warm(out: list[str], rows: list[dict], label: str = "") -> None:
    out.append(f"\n## Warm compile in one process (ms; median [95% CI] of measured runs; first compile in braces)"
               f"{label}\n")
    if not rows:
        out.append("_no data_")
        return
    d, notes = {}, {}
    for r in rows:
        if r.get("kind") != "warm":
            continue
        key = r["cfg"] + (f"({r['src_ext']})" if r.get("src_ext") else "")
        notes[key] = r.get("what", "")
        if r.get("ok") and r.get("warm_ms"):
            xs = [x for x in r["warm_ms"] if x is not None]
            if xs:
                d[(key, r["wl"])] = (median_ci(xs), r.get("cold_ms"), r.get("identical_to_cli"))
    wls = sorted({w for _, w in d}, key=_wl_key)
    cfgs = sorted({c for c, _ in d})
    out.append("| workload | " + " | ".join(cfgs) + " |")
    out.append("|---" * (len(cfgs) + 1) + "|")
    for wl in wls:
        cells = []
        for c in cfgs:
            v = d.get((c, wl))
            if not v:
                cells.append("-")
                continue
            (m, lo, hi), cold, ident = v
            mark = "" if ident in (None, True) else " (output differs from CLI!)"
            cells.append(f"{m:.2f} [{lo:.2f}-{hi:.2f}] {{{fmt(cold, 1)}}}{mark}")
        out.append(f"| {wl} | " + " | ".join(cells) + " |")
    out.append("")
    out.extend(f"- `{k}`: {v}" for k, v in sorted(notes.items()))


def section_dx(out: list[str], rows: list[dict], label: str = "") -> None:
    out.append(f"\n## Developer experience{label}\n")
    if not rows:
        out.append("_no data_")
        return
    chk = defaultdict(list)
    for r in rows:
        if r["kind"] == "check" and r.get("i", 0) >= 0:
            chk[r["wl"]].append(r)
    if chk:
        out.append("`overrust check` (cold CLI, after 3 warm-up runs): median ms [95% CI], peak job commit MB\n")
        out.append("| workload | ms | peak MB |")
        out.append("|---|---|---|")
        for wl, rs in chk.items():
            bad = [r["rc"] for r in rs if r["rc"] != 0]
            if bad:
                out.append(f"| {wl} | not measured: check exited {sorted(set(map(str, bad)))} | |")
                continue
            m, lo, hi = median_ci([r["ms"] for r in rs])
            out.append(f"| {wl} | {m:.1f} [{lo:.1f}-{hi:.1f}] | {max(r['peak_job'] or 0 for r in rs) / 2 ** 20:.1f} |")
    mcp = [r for r in rows if r["kind"] == "mcp"]
    if mcp:
        out.append("\nMCP `overrust_compile` round trip (ms, median after 3 warm-up calls)\n")
        out.extend(f"- {r['wl']}: {np.median(r['ms']):.1f}" + ("" if r.get("ok", True) else
                   f" (**{r.get('errors')} calls returned an error**)") for r in mcp)
    lsp = [r for r in rows if r["kind"] == "lsp"]
    if lsp:
        out.append("\nLanguage servers: open-to-diagnostics and edit-to-diagnostics (ms). OverRust's server "
                   "waits a 120 ms debounce after each change by design; the others' policies are not "
                   "documented, so edit latency includes each server's own scheduling.\n")
        lsp_table(out, lsp)


def lsp_table(out: list[str], lsp: list[dict]) -> None:
    out.append("| server | workload | KB | open | edit median [95% CI] | spawn-to-first-diagnostics | peak WS MB "
               "| edit criterion |")
    out.append("|---|---|---|---|---|---|---|---|")
    for r in lsp:
        if not r["ok"]:
            out.append(f"| {r['cfg']} | {r['wl']} | | not measured: {r.get('err', '')} | | | | |")
            continue
        m, lo, hi = median_ci(r["edit_ms"])
        out.append(f"| {r['cfg']} | {r['wl']} | {r['file_bytes'] / 1024:.0f} | {r['open_ms']:.1f} | "
                   f"{m:.1f} [{lo:.1f}-{hi:.1f}] | {r['spawn_to_first_diag_ms']:.0f} | "
                   f"{(r.get('peak_ws') or 0) / 2 ** 20:.0f} | {r.get('criterion', 'errors')} |")


def section_dx_lsp(out: list[str], data: dict, supplements: list[str]) -> None:
    out.append("\n## Language servers on the largest corpus program (supplement, run after the passes)\n")
    out.append("In both passes the wright-lsp row for this program timed out: wright-lsp reports one syntax "
               "error at a time, the program opens with one, so an added error never raised the count the "
               "probe waited for. The probe now uses the error count only for files that open without "
               "errors and otherwise waits for the first publish for the edited document version "
               "(criterion `version`). Both servers were measured again, twice; see METHODOLOGY 10.\n")
    for s in supplements:
        rows = data[s].get("dx-lsp.jsonl", [])
        out.append(f"\n### Run {s}\n")
        lsp_table(out, [r for r in rows if r.get("kind") == "lsp"])


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--pass", dest="passes", action="append", required=True)
    ap.add_argument("--supplement", dest="supplements", action="append", default=[],
                    help="a pass directory holding dx-lsp.jsonl (the language-server supplement)")
    args = ap.parse_args()
    data = {}
    for p in args.passes + args.supplements:
        pd = C.EVIDENCE / f"pass-{p}"
        data[p] = {f.name: load(pd, f.name) for f in pd.glob("*.jsonl")}
    first = data[args.passes[0]]
    out = [f"# Phase III benchmark: passes {', '.join(args.passes)}",
           "", "Generated by bench/p3/report3.py from the raw JSONL files; do not edit by hand."]
    js = {}
    js["time_T0_T1"] = section_time(out, data, args.passes, "time-T0-T1.jsonl", "Cold CLI time, T0 and T1",
                                    PAIRS_OVR + PAIRS_SIZE)
    js["time_T2_T3"] = section_time(out, data, args.passes, "time-T2-T3.jsonl", "Cold CLI time, T2 and T3",
                                    PAIRS_OVR + PAIRS_SIZE)
    js["time_unpinned"] = section_time(out, data, args.passes, "time-unpinned.jsonl",
                                       "Cold CLI time, unpinned control (T0, T1)", PAIRS_OVR)
    js["pinning"] = section_pinning(out, data, args.passes)
    js["hval"] = section_time(out, data, args.passes, "hval.jsonl",
                              "OSTW harness validation: harness (`ostw`) against OSTW's own Deltinteger.exe "
                              "(`ostw-exe`; its output goes to the clipboard and is not checked)",
                              [("ostw", "ostw-exe")])
    js["time_corpus"] = section_time(out, data, args.passes, "time-corpus.jsonl", "Cold CLI time, corpus",
                                     [("or-opy", "opy"), ("or-opy", "wk"), ("or-opy", "wk-nc")])
    ver = first.get("verify.jsonl", [])
    js["code"] = section_code(out, ver, {"T0", "T1", "T2", "T3"}, "Generated code (hand-written workloads)")
    section_vars(out, ver)
    section_corpus(out, ver, C.EVIDENCE / f"pass-{args.passes[0]}")
    section_equiv(out, first.get("equiv.jsonl", []))
    # Outputs are deterministic and identical across passes (verify hashes), so code size and behaviour come
    # from the first pass; measurements are shown for every pass.
    multi = len(args.passes) > 1
    for fn, name in ((section_mem, "mem.jsonl"), (section_warm, "warm.jsonl"), (section_dx, "dx.jsonl")):
        for p in args.passes:
            fn(out, data[p].get(name, []), f", pass {p}" if multi else "")
    if args.supplements:
        section_dx_lsp(out, data, args.supplements)
    tag = "".join(args.passes)
    (C.EVIDENCE / f"report-{tag}.md").write_text("\n".join(out) + "\n", encoding="utf-8")
    (C.EVIDENCE / f"report-{tag}.json").write_text(json.dumps(js, indent=1, default=str), encoding="utf-8")
    print(f"wrote {C.EVIDENCE / f'report-{tag}.md'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
