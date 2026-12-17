#!/usr/bin/env python3
"""Aggregates of measure.py's results, per set. Prints sums, counts and
distribution figures only: no corpus program is named (the per-program file
stays outside the repository).

  python -I report.py RESULT.json [--set corpus|public|workloads|all]
"""
from __future__ import annotations

import argparse
import json
from collections import Counter, defaultdict

CONFIGS = ["default", "size", "outline", "size-forms", "speed", "cond-order"]
PROTOS = ["dead-vars", "dead-vars-chase", "zero-vars", "const-globals", "const-globals-all", "const-settings",
          "dead-vars+zero-vars+const-globals", "inline-subs"]


def el(d, c):
    s = (d.get(c) or {}).get("stats")
    return s and s.get("elements")


def pct(a, b):
    return f"{100.0 * (a - b) / b:+.2f}%" if b else "n/a"


def category(k: str) -> str:
    if k in ("rule", "cond"):
        return "rule headers and conditions"
    if k.startswith("lit:num"):
        return k
    if k in ("lit:enum", "lit:text"):
        return k
    if k.startswith("var:") or k.startswith("a:Set ") or k.startswith("a:Modify ") or k.startswith("a:For"):
        return "variables (reads, refs, Set/Modify/For actions)"
    if k in ("a:If", "a:Else", "a:Else If", "a:End", "a:While", "a:Loop", "a:Loop If", "a:Abort", "a:Abort If",
             "a:Skip", "a:Skip If", "a:Break", "a:Continue", "a:Wait", "a:Wait Until", "a:Call Subroutine",
             "a:Start Rule", "a:Loop If Condition Is True", "a:Loop If Condition Is False",
             "a:Abort If Condition Is True", "a:Abort If Condition Is False") or k.startswith("sub:"):
        return "control flow actions"
    if k.startswith("a:"):
        return "other actions (game effects)"
    if k in ("v:Compare", "v:And", "v:Or", "v:Not", "v:Add", "v:Subtract", "v:Multiply", "v:Divide",
             "v:Modulo", "v:Raise To Power", "v:Absolute Value", "v:Min", "v:Max"):
        return "operators"
    if k in ("v:True", "v:False", "v:Null"):
        return "Bool/Null values"
    if k in ("v:Custom String", "v:String"):
        return "string values"
    if k.startswith("v:"):
        return "other values"
    return k


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("result")
    ap.add_argument("--set", default="corpus")
    a = ap.parse_args()
    r = json.load(open(a.result, encoding="utf-8"))
    prog = {k: v for k, v in r.items() if a.set == "all" or v.get("set") == a.set}
    ok = {k: v for k, v in prog.items() if el(v, "default") is not None}
    print(f"## set {a.set}: {len(prog)} programs, {len(ok)} compile by default, "
          f"{sum(1 for v in prog.values() if 'error' in v)} driver errors")
    rt = [v.get("roundtrip_identical") for v in ok.values() if "roundtrip_identical" in v]
    print(f"round trip identical: {sum(1 for x in rt if x)}/{len(rt)}")

    # Configurations: elements on programs compiling in every config.
    configs = [c for c in CONFIGS if any(el(v, c) is not None for v in ok.values())]
    every = [v for v in ok.values() if all(el(v, c) is not None for c in configs)]
    base = sum(el(v, "default") for v in every)
    print(f"\n### configurations ({len(every)} programs compiling under all; default = {base:,} elements)")
    print("| config | elements | vs default | programs smaller | larger | work units | vs default | calls/s |"
          " cond checks/s |")
    print("|---|---:|---:|---:|---:|---:|---:|---:|---:|")
    unclipped = [v for v in every if all((v[c].get("work") or {}).get("clipped") is False for c in configs)]
    wbase = sum(v["default"]["work"]["units"] for v in unclipped)
    for c in configs:
        e = sum(el(v, c) for v in every)
        sm = sum(1 for v in every if el(v, c) < el(v, "default"))
        lg = sum(1 for v in every if el(v, c) > el(v, "default"))
        w = sum(v[c]["work"]["units"] for v in unclipped)
        calls = sum(v[c]["work"]["calls"] for v in unclipped)
        cc = sum(v[c]["work"]["cond_check"] for v in unclipped)
        print(f"| {c} | {e:,} | {pct(e, base)} | {sm} | {lg} | {w:,.0f} | {pct(w, wbase)} | {calls:,.0f} | {cc:,.0f} |")
    print(f"(work: {len(unclipped)} programs unclipped in every config)")

    # Resources against limits.
    # From the compiled text (`stats` of an OverPy source reports no player
    # variables and no subroutines in rc.5: counted on its output instead).
    print("\n### resources, default build (counted on the compiled text)")
    def res(v):
        return ((v.get("proto") or {}).get("roundtrip") or {}).get("stats") or v["default"]["stats"]
    for key in ("globals", "players", "subs"):
        xs = sorted(res(v)[key] or 0 for v in ok.values())
        if not xs:
            continue
        print(f"- {key}: total {sum(xs):,}; max {xs[-1]}; >=100: {sum(1 for x in xs if x >= 100)};"
              f" >=120: {sum(1 for x in xs if x >= 120)}; =128: {sum(1 for x in xs if x >= 128)};"
              f" median {xs[len(xs) // 2]}")
    xs = sorted(el(v, "default") for v in ok.values())
    print(f"- elements: total {sum(xs):,}; max {xs[-1]:,}; >=24,576 (75%): {sum(1 for x in xs if x >= 24576)};"
          f" >=30,000: {sum(1 for x in xs if x >= 30000)}")

    # Census.
    cen = [v["census"] for v in ok.values() if v.get("census")]
    attr = Counter()
    cnt = Counter()
    for c in cen:
        attr.update(c["attr"])
        cnt.update(c["counts"])
    tot = cnt["elements"]
    print(f"\n### where elements go ({len(cen)} programs, {tot:,} elements, residual {cnt['attr:residual']})")
    cat = Counter()
    for k, n in attr.items():
        cat[category(k)] += n
    print("| category | elements | share |")
    print("|---|---:|---:|")
    for k, n in cat.most_common():
        print(f"| {k} | {n:,} | {100 * n / tot:.1f}% |")
    print("\ntop 25 single kinds:")
    print("| kind | elements | share |")
    print("|---|---:|---:|")
    for k, n in attr.most_common(25):
        print(f"| `{k}` | {n:,} | {100 * n / tot:.1f}% |")

    print("\n### census counts (summed)")
    for k in sorted(cnt):
        if k.startswith(("global:", "player:", "sub:", "merge:", "pool:", "rules:")) or k == "conditions":
            print(f"- {k}: {cnt[k]:,}  (programs with it: {sum(1 for c in cen if c['counts'].get(k))})")

    # Prototypes.
    print("\n### prototypes on the default build (against its round trip)")
    print("| variant | programs changed | elements | vs | globals freed | players freed | subroutines freed |"
          " work units | fitted load | behaviour same / checked |")
    print("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    have = [v for v in ok.values() if (v.get("proto") or {}).get("roundtrip", {}).get("stats")]
    eb = sum(v["proto"]["roundtrip"]["stats"]["elements"] for v in have)
    for p in PROTOS:
        de = dg = dp = ds = 0
        dw = dl = 0.0
        changed = same = checked = 0
        diff_worlds = Counter()
        for v in have:
            e = v["proto"].get(p)
            if not e or not e.get("rep") or not e.get("stats"):
                continue
            changed += 1
            b = v["proto"]["roundtrip"]
            de += e["stats"]["elements"] - b["stats"]["elements"]
            dg += (b["stats"]["globals"] or 0) - (e["stats"]["globals"] or 0)
            dp += (b["stats"]["players"] or 0) - (e["stats"]["players"] or 0)
            ds += (b["stats"]["subs"] or 0) - (e["stats"]["subs"] or 0)
            wb, we = b.get("work"), e.get("work")
            if wb and we and not wb["clipped"] and not we["clipped"]:
                dw += we["units"] - wb["units"]
                if we.get("fitted_load") is not None and wb.get("fitted_load") is not None:
                    dl += we["fitted_load"] - wb["fitted_load"]
            if "same" in e:
                checked += 1
                same += bool(e["same"])
                diff_worlds.update(e.get("differs_in", []))
        print(f"| {p} | {changed} | {de:+,} | {pct(eb + de, eb)} | {dg} | {dp} | {ds} | {dw:+,.1f} | {dl:+.3f} |"
              f" {same}/{checked} |"
              + (f" differs in {dict(diff_worlds)}" if diff_worlds else ""))
    print(f"(base: {len(have)} programs, {eb:,} elements)")

    # Variables near the limit: what the prototypes free there.
    near = [v for v in have if (v["default"]["stats"]["globals"] or 0) >= 120]
    if near:
        print(f"\nprograms with >=120 globals: {len(near)}; globals before "
              f"{[v['default']['stats']['globals'] for v in near]}")
        for p in ("dead-vars", "dead-vars+zero-vars+const-globals", "const-settings"):
            freed = [((v["proto"]["roundtrip"]["stats"]["globals"] or 0)
                      - ((v["proto"].get(p) or {}).get("stats") or v["proto"]["roundtrip"]["stats"])["globals"])
                     for v in near]
            print(f"- {p}: globals freed per program {sorted(freed)}")

    # By function (OverRust sources).
    bf = [v for v in ok.values() if v.get("by_function") is not None]
    if bf:
        n_fn = sav = sav_user = own_multi = 0
        for v in bf:
            for row in v["by_function"]:
                if row["kind"] in ("fn", "method") and (row["calls"] or 0) >= 2 and (row["own"] or 0) > 0:
                    n_fn += 1
                    own_multi += row["own"]
                    per = row["own"] / row["calls"]
                    s = row["own"] - per - row["calls"] - 1
                    if s > 0:
                        sav += s
                        if not row["std"]:
                            sav_user += s
        print(f"\n### inlined functions with statement bodies called >=2 times ({len(bf)} OverRust programs)")
        print(f"- functions: {n_fn}; their elements (all copies): {own_multi:,}; "
              f"upper bound saved as subroutines (no parameters counted): {sav:,.0f} (user functions {sav_user:,.0f})")
        cats = defaultdict(int)
        for v in bf:
            for k, x in (v.get("variables") or {}).get("global", {}).items():
                if isinstance(x, int):
                    cats[k] += x
        print(f"- global variable categories summed: {dict(cats)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())


def passes(result: str, set_: str) -> None:
    """Elements each default pass removes (taken off against the default),
    and the optimiser as a whole (`--no-opt`), per set."""
    r = json.load(open(result, encoding="utf-8"))
    names = ["noopt"] + [f"off-{x}" for x in ("fold", "long-strings", "inline-locals", "living-players",
                                               "loop-builtins", "hoist")]
    prog = [v for v in r.values() if v.get("set") == set_ and el(v, "default") is not None
            and all(el(v, c) is not None for c in names)]
    base = sum(el(v, "default") for v in prog)
    print(f"### passes ({set_}: {len(prog)} programs compiling in every configuration; default {base:,})")
    print("| configuration | elements | vs default | programs changed |")
    print("|---|---:|---:|---:|")
    for c in names:
        e = sum(el(v, c) for v in prog)
        ch = sum(1 for v in prog if el(v, c) != el(v, "default"))
        print(f"| {c} | {e:,} | {pct(e, base)} | {ch} |")
