"""S7a: refit the load model from the published figures of 2026-12-01.

The raw readings of the 2026-12-01 load sittings were lost with the drive
that held them (2026-12-02). What survives is the table of B - A
differences with 95% intervals in `docs/qualification/v0.9.0.md`
("Calibration" and "Optimisations"). This script fits prices to those
figures only, and says so: every price it prints is **provisional, refit
from published figures**, and it writes no prices file.

Inputs:

* `PUBLISHED` below, copied from v0.9.0.md: one row per experiment and
  session, the difference in `Server Load Average` units and its interval.
* The simulator's work series of the same pastes, tick by tick, written by
  `crates/overrust-cli/tests/load_series.rs` (one `<section>-<id>.tsv`
  per paste). For each experiment, the work per tick of every class is
  averaged over the kept window of each block (the harness drops a
  block's first two 2 s samples: here its first 250 ticks), and A's mean
  is taken from B's.

Each experiment then reads `y = sum_k p_k * dw_k` with non-negative
prices `p_k` (load units per unit of work per tick). The fit is weighted
non-negative least squares (Lawson-Hanson), weights from the published
intervals read as normal (s.e. = half-width / 1.96). Intervals on the
prices come from a parametric bootstrap that redraws each figure from
its interval; the between-game spread is in them only where an
experiment was repeated in a second session (O4, O6, O9). Models are
compared by leave-one-experiment-out error (there is one session for
most experiments, so not by held-out sessions as S7 plans).

Usage:
    python verify/load/refit.py SERIES_DIR [--draws N] [--seed S]
"""

from __future__ import annotations

import argparse
import csv
import math
import random
import sys
from dataclasses import dataclass
from pathlib import Path

DROP = 250  # ticks dropped at the start of each block: two 2 s samples
FLOOR = 0.5  # a B - A below this much work per tick is the harness's own: 0
Z = 1.96

# (experiment, session, B - A, low, high), from docs/qualification/v0.9.0.md.
PUBLISHED: list[tuple[str, int, float, float, float]] = [
    ("P-action", 1, 2.4, 1.6, 3.2),
    ("P-value", 1, 12.6, 11.9, 13.4),
    ("P-custom_string", 1, 5.5, 4.7, 6.3),
    ("P-call_subroutine", 1, 0.5, -0.3, 1.2),
    ("P-start_rule", 1, -0.3, -1.0, 0.5),
    ("P-raycast", 1, 9.8, 9.1, 10.6),
    ("P-array_element", 1, 30.5, 27.6, 33.5),
    ("P-entity_pair", 1, 22.6, 21.9, 23.4),
    ("P-condition_check", 1, 34.2, 33.0, 35.4),
    ("P-condition_value", 1, 31.7, 30.9, 32.5),
    ("X-team", 1, -0.5, -1.3, 0.3),
    ("A18", 1, -0.2, -1.0, 0.6),
    ("A19s", 1, 0.8, 0.1, 1.6),
    ("A19n", 1, 29.6, 28.9, 30.4),
    ("S12", 1, 6.9, 6.1, 7.7),
    ("S13", 1, 4.5, 3.7, 5.4),
    ("S14", 1, 30.4, 29.5, 31.2),
    ("O2", 1, 0.4, -0.4, 1.2),
    ("O3", 1, -0.5, -2.5, 1.5),
    ("O4", 1, -9.6, -11.0, -8.2),
    ("O4", 2, -6.8, -9.2, -4.5),
    ("O6", 1, -3.8, -4.6, -3.0),
    ("O6", 2, -4.3, -5.5, -3.0),
    ("O7", 1, -91.8, -93.2, -90.3),
    ("O7", 2, -108.8, -111.1, -106.4),
    ("O8", 1, -0.1, -0.9, 0.7),
    ("O9", 1, -17.4, -18.8, -15.9),
    ("O9", 2, -18.2, -20.6, -15.9),
    ("O10", 1, -0.2, -1.0, 0.6),
]

# Figures the price fit leaves out, and why. They are still reported
# against each model's prediction.
EXCLUDED: dict[str, str] = {
    "O7": "bot state re-issues have no class in the work vector "
          "(simulated B - A is a few dozen actions and values)",
    "S13": "4 bots against none: a base load, not work",
}

# Bots present in B minus A, for the pressure model.
BOTS: dict[str, float] = {"S13": 4.0}

# The work vector's classes, as the fit groups them. Conditions come from
# the chosen condition model; an entity pair is one create and one destroy
# (the pastes always do both).
CLASSES = ["action", "value", "condition_check", "condition_value", "custom_string",
           "call_subroutine", "start_rule", "raycast", "array_element", "entity_pair",
           "reevaluation", "nearest_walkable"]
GENERIC = ["action", "value", "condition_check", "condition_value"]
CONDITION_MODELS = ("every-tick", "on-change-strict")


# ------------------------------------------------------------ the series


def block_means(path: Path, model: str) -> dict[str, list[dict[str, float]]]:
    """Per kind ("1" A, "2" B), the mean work per tick of each block's kept
    window. A block is a run of consecutive ticks of one kind."""
    with path.open(newline="") as f:
        rows = list(csv.DictReader(f, delimiter="\t"))
    blocks: list[tuple[str, list[dict[str, str]]]] = []
    prev: tuple[int, str] | None = None
    for r in rows:
        t, k = int(r["tick"]), r["kind"]
        if prev is None or k != prev[1] or t != prev[0] + 1:
            blocks.append((k, []))
        blocks[-1][1].append(r)
        prev = (t, k)
    out: dict[str, list[dict[str, float]]] = {"1": [], "2": []}
    for k, b in blocks:
        kept = b[DROP:]
        if not kept:
            continue
        out[k].append({c: sum(work(r, c, model) for r in kept) / len(kept) for c in CLASSES})
    return out


def work(r: dict[str, str], c: str, model: str) -> float:
    if model == "on-change-strict" and c in ("condition_check", "condition_value"):
        return float(r["strict_check" if c == "condition_check" else "strict_value"])
    if c == "entity_pair":
        return float(r["entity_create"])
    return float(r[c])


def differences(series: Path, model: str) -> dict[str, dict[str, float]]:
    """B - A work per tick by class, for every paste with a series."""
    out = {}
    for path in sorted(series.glob("*.tsv")):
        exp = path.stem.split("-", 1)[1]
        m = block_means(path, model)
        if not m["1"] or not m["2"]:
            continue
        dw = {c: sum(b[c] for b in m["2"]) / len(m["2"]) - sum(a[c] for a in m["1"]) / len(m["1"])
              for c in CLASSES}
        out[exp] = {c: v if abs(v) >= FLOOR else 0.0 for c, v in dw.items()}
    return out


# ------------------------------------------------------------ the fit


def solve(a: list[list[float]], b: list[float]) -> list[float] | None:
    """Gaussian elimination with partial pivoting; None if singular."""
    n = len(b)
    m = [row[:] + [b[i]] for i, row in enumerate(a)]
    for col in range(n):
        piv = max(range(col, n), key=lambda r: abs(m[r][col]))
        if abs(m[piv][col]) < 1e-12:
            return None
        m[col], m[piv] = m[piv], m[col]
        for r in range(n):
            if r != col and m[r][col] != 0.0:
                f = m[r][col] / m[col][col]
                for c in range(col, n + 1):
                    m[r][c] -= f * m[col][c]
    return [m[i][n] / m[i][i] for i in range(n)]


def lstsq(x: list[list[float]], y: list[float], cols: list[int]) -> list[float] | None:
    """Least squares on the given columns (normal equations, a small ridge
    against exact collinearity)."""
    ata = [[sum(row[i] * row[j] for row in x) for j in cols] for i in cols]
    for k in range(len(cols)):
        ata[k][k] *= 1.0 + 1e-10
    aty = [sum(row[i] * yy for row, yy in zip(x, y)) for i in cols]
    return solve(ata, aty)


def nnls(x: list[list[float]], y: list[float], iters: int = 200) -> list[float]:
    """Lawson-Hanson non-negative least squares: min |y - x p|, p >= 0."""
    n = len(x[0])
    p = [0.0] * n
    passive: list[int] = []
    for _ in range(iters):
        resid = [yy - sum(r[j] * p[j] for j in range(n)) for r, yy in zip(x, y)]
        grad = [sum(r[j] * e for r, e in zip(x, resid)) for j in range(n)]
        free = [j for j in range(n) if j not in passive and grad[j] > 1e-9 * (1 + abs(grad[j]))]
        if not free:
            break
        passive.append(max(free, key=lambda j: grad[j]))
        while True:
            z = lstsq(x, y, passive)
            if z is None:
                passive.pop()
                break
            if all(v > 0 for v in z):
                p = [0.0] * n
                for j, v in zip(passive, z):
                    p[j] = v
                break
            alpha = min(p[j] / (p[j] - v) for j, v in zip(passive, z) if v <= 0)
            for j, v in zip(passive, z):
                p[j] += alpha * (v - p[j])
            passive = [j for j in passive if p[j] > 1e-12]
            for j in range(n):
                if j not in passive:
                    p[j] = 0.0
        else:
            continue
    return p


@dataclass(frozen=True)
class Obs:
    exp: str
    session: int
    y: float
    se: float


@dataclass(frozen=True)
class Model:
    name: str
    terms: list[str]  # one price each

    def uses(self, exp: str) -> bool:
        """Whether the fit uses this experiment's figure."""
        return exp not in EXCLUDED or (exp in BOTS and "bots" in self.terms)

    def row(self, dw: dict[str, float], exp: str) -> list[float]:
        out = []
        for t in self.terms:
            if t == "generic":
                out.append(sum(dw[c] for c in GENERIC))
            elif t == "bots":
                out.append(BOTS.get(exp, 0.0))
            else:
                out.append(dw[t])
        return out


def models() -> list[Model]:
    surcharges = [c for c in CLASSES if c not in GENERIC]
    return [
        Model("generic+surcharge", ["generic"] + surcharges),
        Model("per-class", CLASSES),
        Model("per-class+bots", CLASSES + ["bots"]),
    ]


def fit(model: Model, dws: dict[str, dict[str, float]], obs: list[Obs]) -> list[float]:
    x = [[v / o.se for v in model.row(dws[o.exp], o.exp)] for o in obs]
    y = [o.y / o.se for o in obs]
    return nnls(x, y)


def predict(model: Model, p: list[float], dw: dict[str, float], exp: str) -> float:
    return sum(a * b for a, b in zip(p, model.row(dw, exp)))


def quantile(xs: list[float], q: float) -> float:
    s = sorted(xs)
    i = q * (len(s) - 1)
    lo = int(math.floor(i))
    hi = min(lo + 1, len(s) - 1)
    return s[lo] + (s[hi] - s[lo]) * (i - lo)


# ------------------------------------------------------------ the report


def observations(dws: dict[str, dict[str, float]]) -> tuple[list[Obs], list[str]]:
    used, notes = [], []
    for exp, session, y, lo, hi in PUBLISHED:
        if exp not in dws:
            notes.append(f"{exp}: no series (not simulated)")
            continue
        used.append(Obs(exp, session, y, max((hi - lo) / 2 / Z, 1e-3)))
    return used, notes


def report(series: Path, draws: int, seed: int) -> str:
    out: list[str] = []
    w = out.append
    w("# S7a refit from the published figures of 2026-12-01")
    w("")
    w("Provisional: refit from the B - A figures and intervals published in")
    w("docs/qualification/v0.9.0.md; the raw readings were lost. No prices file.")
    w(f"Series: {series.name}; kept window: each block after its first {DROP} ticks.")
    w(f"Bootstrap: {draws} parametric draws, seed {seed}.")
    w("")
    rng = random.Random(seed)
    for cmodel in CONDITION_MODELS:
        dws = differences(series, cmodel)
        all_obs, notes = observations(dws)
        w(f"## Conditions counted {cmodel}")
        w("")
        w("Simulated B - A work per tick (classes that move):")
        w("")
        w("| Exp | " + " | ".join(CLASSES) + " |")
        w("|---|" + "---|" * len(CLASSES))
        for exp in sorted({o.exp for o in all_obs} | set(dws)):
            if exp in dws:
                w(f"| {exp} | " + " | ".join(f"{dws[exp][c]:.1f}" if abs(dws[exp][c]) > 0.05 else ""
                                          for c in CLASSES) + " |")
        w("")
        for n in notes:
            w(f"* {n}")
        for exp, why in EXCLUDED.items():
            w(f"* {exp} left out of the fit: {why}")
        w(f"* A B - A below {FLOOR} work per tick counts as 0 (the harness's own work).")
        w("")
        for model in models():
            fit_obs = [o for o in all_obs if model.uses(o.exp)]
            p = fit(model, dws, fit_obs)
            boot: list[list[float]] = []
            for _ in range(draws):
                redrawn = [Obs(o.exp, o.session, rng.gauss(o.y, o.se), o.se) for o in fit_obs]
                boot.append(fit(model, dws, redrawn))
            chi2 = sum(((o.y - predict(model, p, dws[o.exp], o.exp)) / o.se) ** 2 for o in fit_obs)
            moved = [j for j in range(len(model.terms))
                     if any(model.row(dws[o.exp], o.exp)[j] != 0.0 for o in fit_obs)]
            dof = len(fit_obs) - sum(1 for j in moved if p[j] > 0)
            loo, alone = [], []
            for exp in sorted({o.exp for o in fit_obs}):
                rest = [o for o in fit_obs if o.exp != exp]
                own = model.row(dws[exp], exp)
                if any(v != 0.0 and all(model.row(dws[o.exp], o.exp)[j] == 0.0 for o in rest)
                       for j, v in enumerate(own)):
                    alone.append(exp)  # the only experiment that moves a term
                    continue
                q = fit(model, dws, rest)
                for o in fit_obs:
                    if o.exp == exp:
                        loo.append((o.y - predict(model, q, dws[exp], exp)) / o.se)
            rms = math.sqrt(sum(e * e for e in loo) / len(loo))
            w(f"### {model.name}")
            w("")
            w(f"chi2 {chi2:.1f} on {dof} degrees of freedom; leave-one-experiment-out "
              f"RMS error {rms:.1f} s.e. over {len(loo)} figures (not predictable when held out, "
              f"each the only one moving a term: {', '.join(alone) or 'none'}).")
            w("")
            w("| Term | Price per 1000 per tick | 95% bootstrap | Moved by |")
            w("|---|---|---|---|")
            for j, t in enumerate(model.terms):
                if j not in moved:
                    w(f"| {t} | unpriced | | no experiment moves it |")
                    continue
                by = [o.exp for o in fit_obs if model.row(dws[o.exp], o.exp)[j] != 0.0]
                lo, hi = quantile([b[j] for b in boot], 0.025), quantile([b[j] for b in boot], 0.975)
                scale = 1.0 if t == "bots" else 1000.0
                unit = " (per bot)" if t == "bots" else ""
                w(f"| {t}{unit} | {p[j] * scale:.3f} | [{lo * scale:.3f}, {hi * scale:.3f}] | "
                  f"{', '.join(sorted(set(by)))} |")
            w("")
            w("| Exp | Session | Published | Predicted | (y - pred) / s.e. |")
            w("|---|---|---|---|---|")
            for o in all_obs:
                pred = predict(model, p, dws[o.exp], o.exp)
                mark = "" if model.uses(o.exp) else " (left out)"
                w(f"| {o.exp}{mark} | {o.session} | {o.y:+.1f} | {pred:+.1f} | {(o.y - pred) / o.se:+.1f} |")
            for exp in sorted(set(dws) - {o.exp for o in all_obs}):
                row = model.row(dws[exp], exp)
                if any(v != 0.0 and j not in moved for j, v in enumerate(row)):
                    w(f"| {exp} (no figure) | | | unpriced term | |")
                else:
                    w(f"| {exp} (no figure) | | | {predict(model, p, dws[exp], exp):+.1f} | |")
            w("")
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("series", type=Path)
    ap.add_argument("--draws", type=int, default=2000)
    ap.add_argument("--seed", type=int, default=7)
    a = ap.parse_args(argv)
    print(report(a.series, a.draws, a.seed))
    return 0


if __name__ == "__main__":
    sys.exit(main())
