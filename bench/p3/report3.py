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

def wall_table(rows: list[dict], drop_busy: bool):
    """{(cfg, wl): {round: ms}} over timed rounds (round >= 0), valid runs only."""
    t = defaultdict(dict)
    invalid = defaultdict(int)
    for r in rows:
        if r.get("kind") != "wall" or r["round"] < 0:
            continue
        if drop_busy and r.get("busy", 0) > BUSY_LIMIT:
            continue
        if r["rc"] != 0 or r.get("sha_ok") is False:
            invalid[(r["cfg"], r["wl"])] += 1
            continue
        t[(r["cfg"], r["wl"])][r["round"]] = r["ms"]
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
        busy = [r["busy"] for r in rows if r.get("kind") == "wall"]
        n_busy = len({r["round"] for r in rows if r.get("kind") == "wall" and r["busy"] > BUSY_LIMIT})
        out.append(f"\n### Pass {pn} (seed {meta.get('seed')}, {meta.get('rounds')} rounds + "
                   f"{meta.get('warmup')} timed warm-up, affinity {meta.get('affinity')}; "
                   f"rounds over {BUSY_LIMIT:.0%} CPU busy: {n_busy}; median busy {np.median(busy):.1%})\n")
        t, invalid = wall_table(rows, drop_busy=False)
        tq, _ = wall_table(rows, drop_busy=True)
        first = first_runs(rows)
        wls = sorted({wl for _, wl in t}, key=_wl_key)
        cfgs = sorted({c for c, _ in t})
        out.append("Median ms [95% CI] (min), first run in session in braces.\n")
        out.append("| workload | " + " | ".join(cfgs) + " |")
        out.append("|---" * (len(cfgs) + 1) + "|")
        for wl in wls:
            cells = []
            for c in cfgs:
                v = t.get((c, wl))
                if not v:
                    cells.append("-")
                    continue
                m, lo, hi = median_ci(list(v.values()))
                cells.append(f"{m:.1f} [{lo:.1f}-{hi:.1f}] ({min(v.values()):.1f}) {{{fmt(first.get((c, wl)))}}}")
            out.append(f"| {wl} | " + " | ".join(cells) + " |")
        if invalid:
            out.append("\nInvalid runs (failed or output hash differed): " +
                       ", ".join(f"{c}/{w}: {n}" for (c, w), n in sorted(invalid.items())))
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


def section_corpus(out: list[str], rows: list[dict]) -> None:
    out.append("\n## Corpus (T4): compile success and code size\n")
    t4 = [r for r in rows if r["tier"] == "T4"]
    if not t4:
        out.append("_no corpus data_")
        return
    by = defaultdict(dict)
    for r in t4:
        by[r["cfg"]][r["wl"]] = r
    names = sorted({r["wl"] for r in t4})
    out.append(f"{len(names)} programs.\n")
    out.append("| cfg | compiled | failed | of which timeout |")
    out.append("|---|---|---|---|")
    for c, d in sorted(by.items()):
        ok = sum(1 for r in d.values() if r["rc"] == 0)
        to = sum(1 for r in d.values() if r["rc"] == "timeout")
        out.append(f"| {c} | {ok} | {len(d) - ok} | {to} |")
    for base in ("opy", "opy-size"):
        out.append(f"\nElements against `{base}` on programs both compile (geometric mean ratio, "
                   "programs smaller/equal/larger):\n")
        out.append("| cfg | shared | geo-mean ratio | smaller | equal | larger | total elements cfg / base |")
        out.append("|---|---|---|---|---|---|---|")
        for c in sorted(by):
            if c == base:
                continue
            rs, sm, eq, lg, tc, tb = [], 0, 0, 0, 0, 0
            for wl in names:
                a, b = by[c].get(wl), by[base].get(wl)
                if not a or not b or a["rc"] != 0 or b["rc"] != 0:
                    continue
                ea, eb = (a.get("wsstats") or {}).get("elements"), (b.get("wsstats") or {}).get("elements")
                if not ea or not eb:
                    continue
                rs.append(math.log(ea / eb))
                sm += ea < eb
                eq += ea == eb
                lg += ea > eb
                tc += ea
                tb += eb
            if rs:
                out.append(f"| {c} | {len(rs)} | {math.exp(sum(rs) / len(rs)):.4f} | {sm} | {eq} | {lg} | {tc} / {tb} |")


def equiv_level(r: dict) -> str:
    sim = r["sim"]
    if r["compare"]["same"] and sim["actions_equal"] and not sim["globals_differ"]:
        return "same"
    if sim.get("actions_equal_up_to_coercion") and not sim.get("globals_differ_up_to_coercion", ["?"]):
        return "same up to Null/False/0 coercion"
    if sim.get("actions_equal_up_to_coercion_and_null_white") and not sim.get("globals_differ_up_to_coercion", ["?"]):
        return "same up to coercion and Null for White"
    return "differs"


def section_equiv(out: list[str], rows: list[dict]) -> None:
    out.append("\n## Behaviour against OverPy's output (OverRust simulator; see 4.4)\n")
    out.append("Levels: `same` (compare reports no difference in any world, the action trace and the final "
               "values of shared globals are equal); `same up to coercion` (equal once Null and False are "
               "read as 0 and True as 1, as the game compares them); `same up to coercion and Null for White` "
               "(also equal once a Null colour is read as White: OverPy's size mode writes it, and the "
               "simulator does not model what the game shows for it); `differs`. The simulator is OverRust's, "
               "so this is evidence, not proof.\n")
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
    levels = ["same", "same up to Null/False/0 coercion", "same up to coercion and Null for White", "differs"]
    out.append("| cfg | " + " | ".join(levels) + " |")
    out.append("|---" * (len(levels) + 1) + "|")
    for c, a in sorted(agg.items()):
        out.append(f"| {c} | " + " | ".join(str(a.get(l, 0)) for l in levels) + " |")
    if diffs:
        out.append("\nMismatch log (each explained in the report):\n")
        out.extend(f"- {d}" for d in diffs[:300])


def section_mem(out: list[str], rows: list[dict]) -> None:
    out.append("\n## Peak memory (job tree peak commit, MB; median / max of runs)\n")
    if not rows:
        out.append("_no data_")
        return
    d = defaultdict(list)
    for r in rows:
        if r["rc"] == 0 and r.get("peak_job"):
            d[(r["cfg"], r["wl"])].append(r["peak_job"] / 2 ** 20)
    wls = sorted({w for _, w in d}, key=_wl_key)
    cfgs = sorted({c for c, _ in d})
    out.append("| workload | " + " | ".join(cfgs) + " |")
    out.append("|---" * (len(cfgs) + 1) + "|")
    for wl in wls:
        out.append(f"| {wl} | " + " | ".join(
            f"{np.median(d[(c, wl)]):.1f} / {max(d[(c, wl)]):.1f}" if d.get((c, wl)) else "-" for c in cfgs) + " |")


def section_warm(out: list[str], rows: list[dict]) -> None:
    out.append("\n## Warm compile in one process (ms; median [95% CI] of measured runs; first compile in braces)\n")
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


def section_dx(out: list[str], rows: list[dict]) -> None:
    out.append("\n## Developer experience\n")
    if not rows:
        out.append("_no data_")
        return
    chk = defaultdict(list)
    for r in rows:
        if r["kind"] == "check":
            chk[r["wl"]].append(r)
    if chk:
        out.append("`overrust check` (cold CLI): median ms [95% CI], peak job commit MB\n")
        out.append("| workload | ms | peak MB |")
        out.append("|---|---|---|")
        for wl, rs in chk.items():
            m, lo, hi = median_ci([r["ms"] for r in rs])
            out.append(f"| {wl} | {m:.1f} [{lo:.1f}-{hi:.1f}] | {max(r['peak_job'] or 0 for r in rs) / 2 ** 20:.1f} |")
    mcp = [r for r in rows if r["kind"] == "mcp"]
    if mcp:
        out.append("\nMCP `overrust_compile` round trip (ms, median)\n")
        out.extend(f"- {r['wl']}: {np.median(r['ms']):.1f}" for r in mcp)
    lsp = [r for r in rows if r["kind"] == "lsp"]
    if lsp:
        out.append("\nLanguage servers: open-to-diagnostics and edit-to-diagnostics (ms). OverRust's server "
                   "waits a 120 ms debounce after each change by design; the others' policies are not "
                   "documented, so edit latency includes each server's own scheduling.\n")
        out.append("| server | workload | KB | open | edit median [95% CI] | spawn-to-first-diagnostics | peak WS MB |")
        out.append("|---|---|---|---|---|---|---|")
        for r in lsp:
            if not r["ok"]:
                out.append(f"| {r['cfg']} | {r['wl']} | | not measured: {r.get('err', '')} | | | |")
                continue
            m, lo, hi = median_ci(r["edit_ms"])
            out.append(f"| {r['cfg']} | {r['wl']} | {r['file_bytes'] / 1024:.0f} | {r['open_ms']:.1f} | "
                       f"{m:.1f} [{lo:.1f}-{hi:.1f}] | {r['spawn_to_first_diag_ms']:.0f} | "
                       f"{(r.get('peak_ws') or 0) / 2 ** 20:.0f} |")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--pass", dest="passes", action="append", required=True)
    args = ap.parse_args()
    data = {}
    for p in args.passes:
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
    js["time_corpus"] = section_time(out, data, args.passes, "time-corpus.jsonl", "Cold CLI time, corpus",
                                     [("or-opy", "opy"), ("or-opy", "wk"), ("or-opy", "wk-nc")])
    ver = first.get("verify.jsonl", [])
    js["code"] = section_code(out, ver, {"T0", "T1", "T2", "T3"}, "Generated code (hand-written workloads)")
    section_vars(out, ver)
    section_corpus(out, ver)
    section_equiv(out, first.get("equiv.jsonl", []))
    section_mem(out, first.get("mem.jsonl", []))
    section_warm(out, first.get("warm.jsonl", []))
    section_dx(out, first.get("dx.jsonl", []))
    tag = "".join(args.passes)
    (C.EVIDENCE / f"report-{tag}.md").write_text("\n".join(out) + "\n", encoding="utf-8")
    (C.EVIDENCE / f"report-{tag}.json").write_text(json.dumps(js, indent=1, default=str), encoding="utf-8")
    print(f"wrote {C.EVIDENCE / f'report-{tag}.md'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
