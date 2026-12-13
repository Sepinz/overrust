"""The fit behind the price table `fitted-2026-12-13` (overrust cost --prices).

    python bench/ingame/load/fit/fit_1213.py [--rust] [--rev1]

`--rust` ends with one JSON line: prices, s.d. and covariance. The Rust table (revision 2) and
../validate3/build.py are made from `fit_1213_rev2.json`.

Revision 2 (2026-12-13, before anything was published). An independent review
(evidence/phase3-sim/cost-independent-1213.md) found that revision 1 took the session term, 12.4%,
of the MEASURED load: a row that happened to read low got more weight, which pulls the prices down.
The term is now 12.4% of the FITTED load, iterated until it settles. Intervals are +- 3.18 s.d. (t, 3
degrees of freedom: the data are four sittings, not 43 independent rows) instead of 1.96. `--rev1`
reproduces revision 1, whose line is kept as `fit_1213.json` (../validate2/, never run, is built
from it).

Data: the 28 rows of the cost-model audit (fitted-2026-12; costaudit/fit.py) and the 12 test
rows of the validation sitting of 2026-12-13 plus its three P:value rows. The sitting validated
(and partly falsified) fitted-2026-12; used here it is FITTING data, so nothing this script
prints is a validation of the new table.

Work per tick of the new rows is `delta_per_tick` of ../validate/predictions.json (simulator,
on-change-strict); measured B - A and its s.e. come from ../validate/decode.py's own method.

Model. y = sum of price x work, by the method of fitted-2026-12 unchanged: weighted least squares,
each row's own s.e. in quadrature with 12.4% of its fitted load for the scale of its session (and paste),
covariance inflated by chi2/dof. A fit with one scale shared by all rows of a session is printed
beside it as a sensitivity check. It is not used: the condition rows, which no price
fits, then set the session scales, and the value, effect and beam prices come out above every direct
measurement of them.

Entities. Parameters: per kind, `<kind>_pair` (one create, the entity's removal, and one destroy
action) and `extra_destroy` (a destroy action beyond one per create; negative when there are fewer,
as with Destroy All). Creation and removal enter every measured row in equal numbers, so only their
sum exists in these data: nothing here separates them. That one destroy action costs the same
whatever it finds and whatever its kind is an assumption; V:hud_dh and V:iwt_dall agree with it.
"""
from __future__ import annotations

import json
import math
import sys
from pathlib import Path

sys.dont_write_bytecode = True
import numpy as np  # noqa: E402

HERE = Path(__file__).resolve().parent
VALIDATE = HERE.parent / "validate"
sys.path.insert(0, str(VALIDATE))
import decode  # noqa: E402

K = 62.5 / 1000  # thousand a second per occurrence a tick
T3 = 3.18  # t, 97.5%, 3 degrees of freedom: four sittings
SITTINGS = ["12-01", "12-09", "12-12", "12-13"]
PASTE_SD = 0.04  # between pastes of one sitting: the three P:value figures of 2026-12-13 (see spread())

# (experiment, session, paste, B - A, lo, hi, work per tick): the audit's 28 rows, as in its fit.py.
OLD = [
    ("P:action", "12-01", 2.4, 1.6, 3.2, {"action": 1000, "value": 1000}),
    ("P:value", "12-01", 12.6, 11.9, 13.4, {"value": 3200}),
    ("P:value", "12-12", 11.8, 11.2, 12.3, {"value": 3200}),
    ("P:custom_string", "12-01", 5.5, 4.7, 6.3, {"value": 576, "custom_string": 144}),
    ("P:call_subroutine", "12-01", 0.5, -0.3, 1.2, {"action": 640, "call_subroutine": 640}),
    ("P:start_rule", "12-01", -0.3, -1.0, 0.5, {"action": 320, "value": 320, "start_rule": 320}),
    ("P:raycast", "12-01", 9.8, 9.1, 10.6, {"value": 800, "raycast": 160}),
    ("P:array_element", "12-01", 30.5, 27.6, 33.5, {"value": 6480, "array_element": 1600}),
    ("P:entity_pair", "12-01", 22.6, 21.9, 23.4,
     {"action": 18, "value": 171, "custom_string": 9, "hud_pair": 9}),
    ("P:condition_check", "12-01", 34.2, 33.0, 35.4, {"condition_check": 544, "condition_value": 2176}),
    ("P:condition_value", "12-01", 31.7, 30.9, 32.5, {"condition_value": 1760}),
    ("A19n", "12-01", 29.6, 28.9, 30.4, {"action": 3, "value": 4, "condition_check": 100, "condition_value": 2800}),
    ("A19s", "12-01", 0.8, 0.1, 1.6, {"action": 3, "value": 3}),
    ("A18", "12-01", -0.2, -1.0, 0.6, {}),
    ("S14", "12-01", 30.4, 29.5, 31.2, {"condition_check": 200, "condition_value": 3600}),
    ("O4", "12-01", -9.6, -11.0, -8.2, {"action": -624, "value": -1856}),
    ("O4", "12-01b", -6.8, -9.2, -4.5, {"action": -624, "value": -1856}),
    ("O6", "12-01", -3.8, -4.6, -3.0, {"action": -488, "value": -968, "array_element": 160}),
    ("O6", "12-01b", -4.3, -5.5, -3.0, {"action": -488, "value": -968, "array_element": 160}),
    ("O9", "12-01", -17.4, -18.8, -15.9, {"value": -3520, "array_element": -1600}),
    ("O9", "12-01b", -18.2, -20.6, -15.9, {"value": -3520, "array_element": -1600}),
    ("L2:action_value", "12-09", -3.6, -4.84, -2.36, {"action": 1000, "value": -1000}),
    ("L2:condition_value_5", "12-09", 15.4, 14.14, 16.61, {"condition_value": 704}),
    ("L2:condition_value_21", "12-09", 57.8, 56.54, 59.01, {"condition_value": 3200}),
    ("L2:checks_values", "12-09", 1.65, -0.93, 4.23, {"condition_check": 320}),
    ("L2:index_read", "12-09", 14.1, 9.68, 18.52, {"value": 2000}),
    ("L2:index_write", "12-09", 3.6, 2.39, 4.86, {"value": 1000}),
    ("P:reevaluation", "12-09", 0.55, -0.69, 1.79, {"custom_string": 100, "reevaluation": 6500}),
]
PARAMS = ["value", "condition_value", "custom_string", "raycast", "array_element", "extra_destroy", "hud_pair",
          "iwt_pair", "icon_pair", "effect_pair", "beam_pair", "action", "condition_check", "call_subroutine",
          "start_rule", "reevaluation"]
NPRICED = 11  # the first 11 carry a price; the rest are assumed 0 within their bounds
KIND = {"V:hud4": "hud", "V:hud9": "hud", "V:hud_dh": "hud", "V:iwt4": "iwt", "V:iwt_dall": "iwt",
        "V:icon4": "icon", "V:effect4": "effect", "V:beam4": "beam"}


def new_rows() -> list[tuple]:
    pred = json.loads((VALIDATE / "predictions.json").read_text(encoding="utf-8"))
    by = {Path(p["file"]).stem: {e["id"]: e for e in p["experiments"]} for p in pred["pastes"]}
    data = decode.parse(HERE / "validate-2026-12-13.txt", {i for e in by.values() for i in e})
    out = []
    for paste, rows in data.items():
        decode.intervals(rows, set())
        for id_, r in rows.items():
            if id_ == "F3-AA":
                continue
            w = dict(by[paste][id_]["delta_per_tick"])
            made, destroys = w.pop("entity_create", 0), w.pop("entity_destroy", 0)
            if made:
                w[KIND[id_] + "_pair"] = made
            if destroys != made:  # V:iwt_dall creates (and removes) 8 in both arms
                w["extra_destroy"] = destroys - made
            out.append((id_, "12-13", paste, r["mean"], r["se"], w))
    return out


def rows() -> list[tuple]:
    """(experiment, session, paste, y, se, work): every audit row is its own paste."""
    return [(e, s, f"{s}/{e}", y, (hi - lo) / 2 / 1.96, w) for e, s, y, lo, hi, w in OLD] + new_rows()


def spread(rs: list[tuple]) -> float:
    """Session s.d. of the log scale from repeated figures (it contains their own noise)."""
    f = {(e, s): y for e, s, _, y, _, _ in rs}
    pv = [y for e, s, _, y, _, _ in rs if e == "P:value" and s == "12-13"]
    pse = [se / y for e, s, _, y, se, _ in rs if e == "P:value" and s == "12-13"]
    m = [math.log(x) for x in pv]
    tot = float(np.std(m, ddof=1))
    noise = math.sqrt(sum(x * x for x in pse) / 3)
    print(f"P:value in the three pastes of 12-13: {[round(x, 2) for x in pv]}; s.d. of log {tot:.3f}, own noise {noise:.3f}, "
          f"net {math.sqrt(max(0, tot**2 - noise**2)):.3f} (used {PASTE_SD})")
    groups = [[f["P:value", "12-01"], f["P:value", "12-12"], sum(pv) / 3], [f["P:entity_pair", "12-01"], f["V:hud9", "12-13"]],
              [9.6, 6.8], [3.8, 4.3], [17.4, 18.2], [6.9, 5.9], [4.5, 3.9]]  # O4, O6, O9, S12, S13
    ss = sum(float(np.var(np.log(g), ddof=1)) * (len(g) - 1) for g in groups)
    sd = math.sqrt(ss / sum(len(g) - 1 for g in groups))
    old = math.sqrt(sum(math.log(a / b) ** 2 for a, b in [(12.6, 11.8), (9.6, 6.8), (3.8, 4.3), (17.4, 18.2), (6.9, 5.9),
                                                            (4.5, 3.9)]) / 12)
    print(f"between-session s.d.: {sd:.3f} with the two new repeats ({old:.3f} before); the larger, {max(sd, old):.3f}, is used")
    return round(max(sd, old), 3)


def fit(rs: list[tuple], sd: float, shared: bool = False, rev1: bool = False, params=PARAMS) -> tuple:
    x = np.array([[r[5].get(p, 0) * K for p in params] for r in rs])
    y = np.array([r[3] for r in rs])
    se = np.array([r[4] for r in rs])
    session = np.array([[a[1] == b[1] for b in rs] for a in rs])
    paste = np.array([[a[2] == b[2] for b in rs] for a in rs])
    mu = y.copy()
    for _ in range(1 if rev1 else 300):
        v = np.diag(se**2) + (np.outer(mu, mu) * ((sd**2 - PASTE_SD**2) * session + PASTE_SD**2 * paste) if shared
                              else np.diag((sd * mu) ** 2))
        vi = np.linalg.inv(v)
        cov = np.linalg.pinv(x.T @ vi @ x)
        beta = cov @ x.T @ vi @ y
        last, mu = mu, x @ beta
        if np.allclose(mu, last, rtol=0, atol=1e-10):
            break
    else:
        assert rev1, "the session term did not settle"
    res = y - mu
    chi2, dof = float(res @ vi @ res), len(rs) - int(np.linalg.matrix_rank(x))
    return beta, cov * max(1.0, chi2 / dof), chi2, dof, res / np.sqrt(np.diag(v)), mu


def estimable(w: dict, rs: list[tuple]) -> bool:
    """Whether the other rows determine this row's load at all (its work is in their row space)."""
    x = np.array([[r[5].get(p, 0) for p in PARAMS] for r in rs], dtype=float)
    x /= np.maximum(np.abs(x).max(axis=1, keepdims=True), 1)
    g = np.array([w.get(p, 0) for p in PARAMS], dtype=float)
    g /= max(1.0, np.abs(g).max())
    return np.linalg.matrix_rank(np.vstack([x, g]), tol=1e-6) == np.linalg.matrix_rank(x, tol=1e-6)


def work_error(w: dict, beta, cov, sd: float) -> tuple[float, float]:
    g = np.array([w.get(p, 0) * K for p in PARAMS])
    load = float(g @ beta)
    return load, math.sqrt(max(0, float(g @ cov @ g)) + (sd * load) ** 2)


def main() -> None:
    rs = rows()
    sd = spread(rs)
    rev1 = "--rev1" in sys.argv
    q = 1.96 if rev1 else T3
    beta, cov, chi2, dof, z, mu = fit(rs, sd, rev1=rev1)
    print(f"\n{len(rs)} rows, chi2 {chi2:.1f} on {dof} dof = {chi2 / dof:.2f}; session s.d. {sd}; intervals +- {q} s.d.")
    s = np.sqrt(np.diag(cov))
    for i, p in enumerate(PARAMS):
        print(f"{p:16} {beta[i]:+9.4f} [{beta[i] - q * s[i]:+9.4f}, {beta[i] + q * s[i]:+9.4f}]"
              f"   {beta[i] / beta[0]:+9.2f} values{'' if i < NPRICED else '   (assumed 0)'}")
    print("\nresiduals (measured, fitted, in s.d. with the scale terms):")
    for r, a, m in zip(rs, z, mu):
        print(f"  {r[0]:22} {r[2][:18]:18} {r[3]:+7.2f} {m:+7.2f} {a:+5.1f}")
    b2, c2, x2, d2, *_ = fit(rs, sd, shared=True)
    print(f"\nsensitivity, one scale per session and paste (chi2 {x2:.1f} / {d2}; not used): " +
          ", ".join(f"{p} {b2[i]:.4g} +- {q * math.sqrt(c2[i, i]):.2g}" for i, p in enumerate(PARAMS[:NPRICED])))
    shares(rs, z, chi2)
    if not rev1:
        loso(rs, sd)
        jackknife(rs, sd)
        splits(rs, sd)
    destroys(rs)
    hud_dose(rs)
    if "--rust" in sys.argv:
        print(json.dumps({"beta": beta.tolist(), "sd": s.tolist(), "cov": cov[:NPRICED, :NPRICED].tolist()}))


def shares(rs: list[tuple], z, chi2: float) -> None:
    print("\nshare of chi2 by group of rows:")
    groups = {"conditions": ("P:condition", "L2:condition", "L2:checks", "A19n", "S14"),
              "actions and literals": ("P:action", "V:act_", "L2:action"),
              "arrays and indexed reads": ("L2:index", "P:array", "O6", "O9"), "O4": ("O4",), "A18, A19s": ("A18", "A19s")}
    for name, ids in groups.items():
        c = sum(a * a for r, a in zip(rs, z) if r[0].startswith(ids))
        print(f"  {name:26} {c:5.1f} of {chi2:.1f} ({c / chi2:.0%})")


def sitting(r: tuple) -> str:
    return r[1][:5]  # 12-01 and 12-01b are one sitting


def loso(rs: list[tuple], sd: float) -> None:
    print("\nleave one SITTING out (what the intervals are worth on a sitting they have not seen; rows whose "
          "work the other sittings determine, and with any priced work):")
    out = []
    for s in SITTINGS:
        rest = [r for r in rs if sitting(r) != s]
        b, c, *_ = fit(rest, sd)
        for r in rs:
            if sitting(r) == s and r[5] and estimable(r[5], rest):
                load, se = work_error(r[5], b, c, sd)
                out.append((s, r[0], r[3], load, math.hypot(se, r[4])))
    for q in (1.96, T3):
        ok = [abs(y - m) <= q * e for _, _, y, m, e in out]
        by = ", ".join(f"{s} {sum(k for k, o in zip(ok, out) if o[0] == s)}/{sum(o[0] == s for o in out)}" for s in SITTINGS)
        print(f"  +- {q}: {sum(ok)} of {len(ok)} = {sum(ok) / len(ok):.0%} ({by})")
    for s, i, y, m, e in out:
        if abs(y - m) > T3 * e:
            print(f"    outside +- {T3}: {s} {i} measured {y:+.2f} predicted {m:+.2f} +- {T3 * e:.2f}")
    logs = [math.log(y / m) for _, _, y, m, _ in out if abs(y) > 3]
    rms = math.sqrt(sum(x * x for x in logs) / len(logs))
    print(f"  loads above 3: RMS log error {rms:.2f} ({len(logs)} rows)")


def jackknife(rs: list[tuple], sd: float) -> None:
    print("\nprices with one sitting left out (- = the others do not determine it):")
    for s in SITTINGS:
        rest = [r for r in rs if sitting(r) != s]
        b, *_ = fit(rest, sd)
        print(f"  without {s}: " + ", ".join(
            f"{p} {b[i]:.4g}" if estimable({p: 1}, rest) else f"{p} -" for i, p in enumerate(PARAMS[:NPRICED])))


# Per tick, of each row: reads of Total Time Elapsed in conditions; values that are literals (counts of
# the independent review's misfit.py, recomputed there from the paste texts).
CLOCK = {"P:condition_value": 880, "L2:condition_value_5": 352, "L2:condition_value_21": 1600, "P:condition_check": 544}
LITERAL = {"P:action": 1000, "P:custom_string": 432, "P:start_rule": 320, "P:raycast": 480, "P:array_element": 1600,
           "P:entity_pair": 126, "O4": -224, "O6": -592, "L2:index_read": 1000, "L2:index_write": 1000, "A19s": 3,
           "A19n": 3, "V:act_lit1000": 1000, "V:act_lit3000": 3000, "V:hud4": 56, "V:hud9": 126}


def splits(rs: list[tuple], sd: float) -> None:
    print("\nHYPOTHESIS, not in the table: splits of the value and condition classes, chosen on these same rows "
          "(after the fit was seen), so their chi2 is no test of them. ../validate3/ tests them.")
    for name, keys in (("as the table", ()), ("clock reads apart", ("clock",)), ("literals apart", ("literal",)),
                       ("both", ("clock", "literal")), ("both, and indexed reads", ("clock", "literal", "index"))):
        new = []
        for r in rs:
            w = dict(r[5])
            if "clock" in keys:
                w["clock"] = CLOCK.get(r[0], 0)
            if "literal" in keys:
                w["literal"] = LITERAL.get(r[0], 0)
                w["value"] = w.get("value", 0) - w["literal"]
            if "index" in keys and r[0] == "L2:index_read":
                w["index"] = 1000
            new.append((*r[:5], w))
        params = [*PARAMS, *keys]
        b, c, x2, dof, *_ = fit(new, sd, params=params)
        show = ["value", "condition_value", *keys]
        print(f"  {name:24} chi2/dof {x2:5.1f}/{dof} = {x2 / dof:.2f}: " + ", ".join(
            f"{p} {b[params.index(p)]:.4f} (s.d. {math.sqrt(c[params.index(p), params.index(p)]):.4f})" for p in show))


def destroys(rs: list[tuple]) -> None:
    r = {x[0]: x for x in rs if x[1] == "12-13"}
    a, b = r["V:hud_dh"], r["V:iwt_dall"]
    print("\none destroy action, load per 1000 a second, from each row alone (7 actions a tick):")
    for x, sg in ((a, 1), (b, -1)):
        print(f"  {x[0]:11} {sg * x[3] / 7 / K:.2f} +- {1.96 * x[4] / 7 / K:.2f}")
    d, se = a[3] + b[3], math.hypot(a[4], b[4])
    print(f"  they agree: difference {d:+.2f} +- {1.96 * se:.2f} load")


def hud_dose(rs: list[tuple]) -> None:
    r = {(x[0], x[1]): x for x in rs}
    print("\nHUD pair, load per 1000 pairs a second from each row alone:")
    for key, n in ((("V:hud4", "12-13"), 4), (("V:hud9", "12-13"), 9), (("P:entity_pair", "12-01"), 9)):
        x = r[key]
        print(f"  {key[0]:14} n={n}: {x[3] / n / K:.1f} +- {1.96 * x[4] / n / K:.1f}")
    a, b = r["V:hud4", "12-13"], r["V:hud9", "12-13"]
    print(f"  slope 4 to 9: {(b[3] - a[3]) / 5 / K:.1f} +- {1.96 * math.hypot(a[4], b[4]) / 5 / K:.1f}; "
          f"intercept at 0: {a[3] - 4 * (b[3] - a[3]) / 5:+.2f} +- {1.96 * math.hypot(9 * a[4], 4 * b[4]) / 5:.2f} load")


if __name__ == "__main__":
    main()
