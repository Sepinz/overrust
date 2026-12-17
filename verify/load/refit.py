"""S7a: refit the load model from the published figures of 2026-12-01.

The raw readings of the 2026-12-01 load sittings were lost with the drive
that held them (2026-12-02). What survives is the table of B - A
differences with 95% intervals in `docs/qualification/v0.9.0.md`
("Calibration" and "Optimisations"). This script fits prices to those
figures only, and says so: every price it prints is **provisional, refit
from published figures**, and it writes no prices file.

Inputs:

* `PUBLISHED` below, copied from v0.9.0.md: one row per experiment and
  session, the difference in `Server Load Average` units, its interval,
  and the dose the game ran (`n=` per tick). The fit refuses a figure
  whose committed paste, or whose P: series, is at another dose.
* The simulator's work series of the same pastes, tick by tick, written by
  `crates/overrust-cli/tests/load_series.rs` (one `<section>-<id>.tsv`
  per paste). For each experiment, the work per tick of every class is
  averaged over the kept window of each block (the harness drops a
  block's first two 2 s samples: here its first 250 ticks), and A's mean
  is taken from B's.

Each experiment then reads `y = sum_k p_k * dw_k` with non-negative
prices `p_k` (load units per unit of work per tick). The fit is weighted
non-negative least squares (Lawson-Hanson), weights from the published
intervals read as normal (s.e. = half-width / 1.96).

What is measured and what is assumed:

* Measured (in game, as published): the B - A figures and intervals.
* Simulated: the work of each paste. Conditions are counted two ways:
  every tick, and on-change-strict (re-checked only when an input changed
  value). On-change-strict is the simulator's assumption, supported only
  qualitatively by A18 and A19; S12 contradicts it (see the report).
* Chosen after seeing the misfits: `EXCLUDED` (O7, S13). The report also
  gives chi2 with them kept.
* Intervals on positive prices come from a parametric bootstrap that
  redraws each figure from its interval, centred on the published figure
  (not on the fitted model). The between-game spread is in them only
  where an experiment was repeated in a second session (O4, O6, O9). With
  chi2 near 100 per degree of freedom they are much too narrow.
* A price fitted at 0 is at the bound, not measured: the data alone do
  not separate it (for example an action from the value it carries). It
  is reported as not identified, with a one-sided 95% upper bound from
  the chi2 profile (an increase of 2.71 times chi2 per degree of freedom).
* Models are compared by leave-one-experiment-out error (there is one
  session for most experiments, so not by held-out sessions as S7 plans);
  a figure that alone moves a term cannot be predicted when held out.
* The first tick of each block runs the harness's block hooks (several
  hundred units of work; about 9,000 in P:reevaluation, which creates its
  texts there). It lies in the block's dropped ticks, as the harness's
  own first samples do.

Usage:
    python verify/load/refit.py SERIES_DIR [--draws N] [--seed S]
"""

from __future__ import annotations

import argparse
import csv
import math
import random
import re
import sys
import warnings
from dataclasses import dataclass
from pathlib import Path

DROP = 250  # ticks dropped at the start of each block: two 2 s samples
FLOOR = 0.5  # a B - A below this much work per tick is the harness's own: 0
Z = 1.96

# A figure: (experiment, session, B - A, low, high, dose). The dose is the
# `n=` per tick the game ran, or None for a fixed workload (a paste that
# shows no `n=`). The simulated work of a figure must be its paste's at that
# dose: `check_doses` refuses a paste whose `n=` differs, and a P: series
# whose priced class does not move by the dose.
Figure = tuple[str, int, float, float, float, float | None]

# From docs/qualification/v0.9.0.md. Doses: P:entity_pair's n=9 is written
# there (its first guess, n=96, was stopped by the load guard: see
# docs/qualification/errata-entity-pair-dose.md). The 2026-12-01 screen
# lines with the other doses were lost; those are the committed pastes',
# the same at 9b551fa, 3348257 and 1c5f5d2 (O7: 8 re-issues every 4 ticks).
PUBLISHED: list[Figure] = [
    ("P-action", 1, 2.4, 1.6, 3.2, 1000),
    ("P-value", 1, 12.6, 11.9, 13.4, 3200),
    ("P-custom_string", 1, 5.5, 4.7, 6.3, 144),
    ("P-call_subroutine", 1, 0.5, -0.3, 1.2, 640),
    ("P-start_rule", 1, -0.3, -1.0, 0.5, 320),
    ("P-raycast", 1, 9.8, 9.1, 10.6, 160),
    ("P-array_element", 1, 30.5, 27.6, 33.5, 1600),
    ("P-entity_pair", 1, 22.6, 21.9, 23.4, 9),
    ("P-condition_check", 1, 34.2, 33.0, 35.4, 544),
    ("P-condition_value", 1, 31.7, 30.9, 32.5, 1760),
    ("X-team", 1, -0.5, -1.3, 0.3, None),
    ("A18", 1, -0.2, -1.0, 0.6, None),
    ("A19s", 1, 0.8, 0.1, 1.6, None),
    ("A19n", 1, 29.6, 28.9, 30.4, None),
    ("S12", 1, 6.9, 6.1, 7.7, None),
    ("S13", 1, 4.5, 3.7, 5.4, None),
    ("S14", 1, 30.4, 29.5, 31.2, None),
    ("O2", 1, 0.4, -0.4, 1.2, 80),
    ("O3", 1, -0.5, -2.5, 1.5, 352),
    ("O4", 1, -9.6, -11.0, -8.2, 544),
    ("O4", 2, -6.8, -9.2, -4.5, 544),
    ("O6", 1, -3.8, -4.6, -3.0, 8),
    ("O6", 2, -4.3, -5.5, -3.0, 8),
    ("O7", 1, -91.8, -93.2, -90.3, 2),
    ("O7", 2, -108.8, -111.1, -106.4, 2),
    ("O8", 1, -0.1, -0.9, 0.7, None),
    ("O9", 1, -17.4, -18.8, -15.9, 320),
    ("O9", 2, -18.2, -20.6, -15.9, 320),
    ("O10", 1, -0.2, -1.0, 0.6, 496),
]

# Figures the price fit leaves out: (why, whether the choice was made after
# seeing the misfits). They are still reported against each model's
# prediction. The load2 ones were left out before any figure: what they
# measure has no class in the simulator, so they test it by their residuals.
EXCLUDED: dict[str, tuple[str, bool]] = {
    "O7": ("bot state re-issues have no class in the work vector "
           "(simulated B - A is a few dozen actions and values)", True),
    "S13": ("4 bots against none: a base load, not work", True),
    "L2-reissue_2": ("bot state re-issues, as O7: no class; with O7 they give a dose ratio "
                     "(the simulated work is exactly proportional)", False),
    "L2-reissue_4": ("bot state re-issues, as O7: no class; with O7 they give a dose ratio "
                     "(the simulated work is exactly proportional)", False),
    "L2-bots_2": ("2 bots against none: a base load, not work, as S13", False),
    "L2-append_long": ("array length has no class: the simulator counts the same work "
                       "for both arrays", False),
}

# Bots present in B minus A, for the pressure model.
BOTS: dict[str, float] = {"S13": 4.0, "L2-bots_2": 2.0}

# Counts the simulator keeps apart from the work vector (sim::proposed), as
# series columns: hypotheses that `--proposed` adds to the fit as classes of
# their own. A series written before they existed reads as 0.
PROPOSED = ["state_issue", "array_length", "bots_present"]
# The left-out experiments a proposed class describes: the --proposed fit
# uses their figures.
PROPOSED_COVERS = ("O7", "S13", "L2-reissue_2", "L2-reissue_4", "L2-bots_2", "L2-append_long")

# The work vector's classes, as the fit groups them. Conditions come from
# the chosen condition model; an entity pair is the mean of the creates and
# destroys (`differences` checks that they move together).
CLASSES = ["action", "value", "condition_check", "condition_value", "custom_string",
           "call_subroutine", "start_rule", "raycast", "array_element", "entity_pair",
           "reevaluation", "nearest_walkable"]
GENERIC = ["action", "value", "condition_check", "condition_value"]
PAIR_PARTS = ["entity_create", "entity_destroy"]
CONDITION_MODELS = ("every-tick", "on-change-strict")
PROFILE = 2.71  # one-sided 95% chi2 increase


# ------------------------------------------------------------ the series


def block_means(path: Path, model: str) -> dict[str, list[dict[str, float]]]:
    """Per kind ("1" A, "2" B), the mean work per tick of each block's kept
    window. A block is a run of consecutive ticks of one kind and, where the
    series has a `block` column, of one block index: the harness starts B
    then B as two blocks, each with its hook (bots rebuilt), and the game
    reads them as two. A series without the column splits by kind only."""
    with path.open(newline="") as f:
        rows = list(csv.DictReader(f, delimiter="\t"))
    blocks: list[tuple[str, list[dict[str, str]]]] = []
    prev: tuple[int, str, str | None] | None = None
    for r in rows:
        t, k, n = int(r["tick"]), r["kind"], r.get("block")
        if prev is None or k != prev[1] or t != prev[0] + 1 or n != prev[2]:
            blocks.append((k, []))
        blocks[-1][1].append(r)
        prev = (t, k, n)
    out: dict[str, list[dict[str, float]]] = {"1": [], "2": []}
    for k, b in blocks:
        kept = b[DROP:]
        if not kept:
            continue
        out[k].append({c: sum(work(r, c, model) for r in kept) / len(kept)
                       for c in CLASSES + PAIR_PARTS + PROPOSED})
    return out


def work(r: dict[str, str], c: str, model: str) -> float:
    if model == "on-change-strict" and c in ("condition_check", "condition_value"):
        return float(r["strict_check" if c == "condition_check" else "strict_value"])
    if c == "entity_pair":
        return (float(r["entity_create"]) + float(r["entity_destroy"])) / 2
    if c in PROPOSED:
        return float(r.get(c) or 0.0)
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
              for c in CLASSES + PAIR_PARTS + PROPOSED}
        dw = {c: v if abs(v) >= FLOOR else 0.0 for c, v in dw.items()}
        # One experiment in several sessions (X:team): the same paste, so
        # the same work; a difference would mean two experiments, one name.
        if exp in out and any(abs(out[exp][c] - dw[c]) >= FLOOR for c in dw):
            raise ValueError(f"{exp}: pastes of different sessions differ ({path.name})")
        out.setdefault(exp, dw)
    return out


def unpaired(dws: dict[str, dict[str, float]]) -> list[str]:
    """Experiments whose creates and destroys differ by more than the floor:
    an entity pair does not describe them."""
    return [e for e, d in sorted(dws.items())
            if abs(d["entity_create"] - d["entity_destroy"]) >= FLOOR]


# ------------------------------------------------------------ the fit


def solve(a: list[list[float]], b: list[float]) -> list[float] | None:
    """Gaussian elimination with partial pivoting; None if singular
    (a pivot below 1e-12 of the largest diagonal entry)."""
    n = len(b)
    m = [row[:] + [b[i]] for i, row in enumerate(a)]
    tiny = 1e-12 * max((abs(a[i][i]) for i in range(n)), default=0.0)
    for col in range(n):
        piv = max(range(col, n), key=lambda r: abs(m[r][col]))
        if abs(m[piv][col]) <= tiny:
            return None
        m[col], m[piv] = m[piv], m[col]
        for r in range(n):
            if r != col and m[r][col] != 0.0:
                f = m[r][col] / m[col][col]
                for c in range(col, n + 1):
                    m[r][c] -= f * m[col][c]
    return [m[i][n] / m[i][i] for i in range(n)]


def lstsq(x: list[list[float]], y: list[float], cols: list[int]) -> list[float] | None:
    """Least squares on the given columns (normal equations); None if they
    are collinear, which `nnls` resolves by leaving a column at 0."""
    ata = [[sum(row[i] * row[j] for row in x) for j in cols] for i in cols]
    aty = [sum(row[i] * yy for row, yy in zip(x, y)) for i in cols]
    return solve(ata, aty)


def nnls(x: list[list[float]], y: list[float], iters: int = 200) -> list[float]:
    """Lawson-Hanson non-negative least squares: min |y - x p|, p >= 0.
    A column that would make the active set singular (a combination of the
    others there) is left at 0. Warns if `iters` is reached."""
    n = len(x[0])
    p = [0.0] * n
    passive: list[int] = []
    blocked: set[int] = set()
    for _ in range(iters):
        resid = [yy - sum(r[j] * p[j] for j in range(n)) for r, yy in zip(x, y)]
        grad = [sum(r[j] * e for r, e in zip(x, resid)) for j in range(n)]
        free = [j for j in range(n)
                if j not in passive and j not in blocked and grad[j] > 1e-9 * (1 + abs(grad[j]))]
        if not free:
            return p
        passive.append(max(free, key=lambda j: grad[j]))
        while True:
            z = lstsq(x, y, passive)
            if z is None:
                blocked.add(passive.pop())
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
    warnings.warn(f"nnls stopped at its iteration cap ({iters})", RuntimeWarning, stacklevel=2)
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
    covers: tuple[str, ...] = ()  # left-out experiments this model describes

    def uses(self, exp: str) -> bool:
        """Whether the fit uses this experiment's figure."""
        return exp not in EXCLUDED or exp in self.covers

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


def models(proposed: bool = False) -> list[Model]:
    surcharges = [c for c in CLASSES if c not in GENERIC]
    out = [
        Model("generic+surcharge", ["generic"] + surcharges),
        Model("per-class", CLASSES),
        Model("per-class+bots", CLASSES + ["bots"], tuple(BOTS)),
    ]
    if proposed:
        out.append(Model("per-class+proposed", CLASSES + PROPOSED, PROPOSED_COVERS))
    return out


def fit(model: Model, dws: dict[str, dict[str, float]], obs: list[Obs]) -> list[float]:
    x = [[v / o.se for v in model.row(dws[o.exp], o.exp)] for o in obs]
    y = [o.y / o.se for o in obs]
    return nnls(x, y)


def predict(model: Model, p: list[float], dw: dict[str, float], exp: str) -> float:
    return sum(a * b for a, b in zip(p, model.row(dw, exp)))


def chi2_of(model: Model, p: list[float], dws: dict[str, dict[str, float]], obs: list[Obs]) -> float:
    return sum(((o.y - predict(model, p, dws[o.exp], o.exp)) / o.se) ** 2 for o in obs)


def fit_fixed(model: Model, dws: dict[str, dict[str, float]], obs: list[Obs], j: int,
              v: float) -> list[float]:
    """The fit with price `j` held at `v`."""
    x = [[0.0 if k == j else a / o.se for k, a in enumerate(model.row(dws[o.exp], o.exp))]
         for o in obs]
    y = [(o.y - v * model.row(dws[o.exp], o.exp)[j]) / o.se for o in obs]
    p = nnls(x, y)
    p[j] = v
    return p


def upper_bound(model: Model, dws: dict[str, dict[str, float]], obs: list[Obs], j: int,
                rise: float) -> float | None:
    """The largest price `j` whose profile chi2 is within `rise` of the
    best fit's; None if it is not bounded below 1e6 per unit."""
    best = chi2_of(model, fit(model, dws, obs), dws, obs)

    def over(v: float) -> bool:
        return chi2_of(model, fit_fixed(model, dws, obs, j, v), dws, obs) - best > rise

    hi = 1e-6
    while not over(hi):
        hi *= 4
        if hi > 1e6:
            return None
    lo = 0.0
    for _ in range(40):
        mid = (lo + hi) / 2
        lo, hi = (lo, mid) if over(mid) else (mid, hi)
    return hi


@dataclass
class Fit:
    model: Model
    used: list[Obs]
    left: list[Obs]
    p: list[float]
    chi2: float
    chi2_all: float  # with the left-out figures predicted too
    dof: int
    moved: dict[int, list[str]]  # term -> experiments that move it
    loo: list[float]
    alone: list[str]
    boot: list[list[float]]
    bounds: dict[int, float | None]  # one-sided upper bounds of zero prices

    def identified(self, j: int) -> bool:
        return self.p[j] > 0.0


def run(model: Model, dws: dict[str, dict[str, float]], all_obs: list[Obs], draws: int,
        rng: random.Random) -> Fit:
    used = [o for o in all_obs if model.uses(o.exp)]
    left = [o for o in all_obs if not model.uses(o.exp)]
    p = fit(model, dws, used)
    chi2 = chi2_of(model, p, dws, used)
    moved = {j: sorted({o.exp for o in used if model.row(dws[o.exp], o.exp)[j] != 0.0})
             for j in range(len(model.terms))}
    moved = {j: by for j, by in moved.items() if by}
    dof = len(used) - sum(1 for j in moved if p[j] > 0)
    loo, alone = [], []
    for exp in sorted({o.exp for o in used}):
        rest = [o for o in used if o.exp != exp]
        own = model.row(dws[exp], exp)
        if any(v != 0.0 and all(model.row(dws[o.exp], o.exp)[j] == 0.0 for o in rest)
               for j, v in enumerate(own)):
            alone.append(exp)
            continue
        q = fit(model, dws, rest)
        loo += [(o.y - predict(model, q, dws[exp], exp)) / o.se for o in used if o.exp == exp]
    boot = [fit(model, dws, [Obs(o.exp, o.session, rng.gauss(o.y, o.se), o.se) for o in used])
            for _ in range(draws)]
    rise = PROFILE * max(1.0, chi2 / dof) if dof > 0 else PROFILE
    bounds = {j: upper_bound(model, dws, used, j, rise) for j in moved if p[j] == 0.0}
    return Fit(model, used, left, p, chi2, chi2 + chi2_of(model, p, dws, left), dof, moved,
               loo, alone, boot, bounds)


def confounded(f: Fit) -> list[tuple[str, str, str]]:
    """Terms moved by a single figure that also moves another term moved by
    at most one other figure: (term, its figure, the other term)."""
    out = []
    for j, by in f.moved.items():
        if len(by) != 1:
            continue
        for k, other in f.moved.items():
            # A class many figures move (action, value) is fixed by them.
            if k != j and by[0] in other and len(other) <= 2:
                out.append((f.model.terms[j], by[0], f.model.terms[k]))
    return out


def quantile(xs: list[float], q: float) -> float:
    s = sorted(xs)
    i = q * (len(s) - 1)
    lo = int(math.floor(i))
    hi = min(lo + 1, len(s) - 1)
    return s[lo] + (s[hi] - s[lo]) * (i - lo)


# ------------------------------------------------------------ the report


def read_figures(path: Path) -> list[Figure]:
    """Figures written by decode.py --figures: exp, session, diff, low,
    high, pairs, how, n (tab-separated; `#` lines and later columns
    ignored). n is the dose as the screen showed it, or `fixed`; a file
    written before that column gives NOT_RECORDED."""
    rows = []
    for n, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        parts = line.split("\t")
        try:
            exp, session = parts[0], int(parts[1])
            y, lo, hi = (float(v) for v in parts[2:5])
            raw = parts[7].strip() if len(parts) > 7 else ""
            dose = NOT_RECORDED if not raw else None if raw == "fixed" else float(raw)
        except (IndexError, ValueError) as e:
            raise ValueError(f"{path}:{n}: not exp, session, diff, low, high, pairs, how, n ({e})") from None
        if not lo <= y <= hi:
            raise ValueError(f"{path}:{n}: {exp}: {y} is not inside [{lo}, {hi}]")
        rows.append((exp, session, y, lo, hi, dose))
    return rows


# ------------------------------------------------------------ doses

# A figure whose dose was not written with it (a figures file from before
# the n column): its paste's dose is assumed, and the report says so.
NOT_RECORDED = math.nan
PASTES = Path(__file__).resolve().parent
SECTIONS = ("calibration", "optimisations", "load2")
DOSE_TOLERANCE = 0.01  # a P: series' priced class may move by the dose +- 1%


def paste_dose(text: str) -> float | None:
    """The `n=` a paste shows for its experiment, None if it shows none."""
    m = re.search(r'Custom String\("[\w:]+ n=([\d.]+)"\)', text)
    return float(m.group(1)) if m else None


def pastes_of(exp: str) -> list[tuple[str, float | None]]:
    """(section/file, dose) of every committed paste of `exp`."""
    out = []
    for s in SECTIONS:
        p = PASTES / s / f"{exp}.ow"
        if p.exists():
            out.append((f"{s}/{p.name}", paste_dose(p.read_text(encoding="utf-8"))))
    return out


def dose_text(d: float | None) -> str:
    return "a fixed workload (no n=)" if d is None else f"n={d:g}"


def check_doses(figures: list[Figure], dws: dict[str, dict[str, float]]) -> list[str]:
    """Every way a figure's simulated work can be at another dose than the
    game ran: a committed paste whose `n=` is not the figure's, and a P:
    series (every-tick `dws`) whose priced class does not move by it."""
    out = []
    for exp, session, _, _, _, dose in figures:
        if dose is not None and math.isnan(dose):
            continue
        found = pastes_of(exp)
        if not found:
            out.append(f"{exp}, session {session}: no committed paste")
        for name, n in found:
            if (n is None) != (dose is None) or (n is not None and dose is not None and n != dose):
                out.append(f"{exp}, session {session}: measured at {dose_text(dose)}, "
                           f"but {name} is {dose_text(n)}")
        key = exp[2:]
        if exp.startswith("P-") and dose and exp in dws and key in dws[exp]:
            got = dws[exp][key]
            if abs(got - dose) > DOSE_TOLERANCE * dose:
                out.append(f"{exp}, session {session}: measured at n={dose:g}, but the series' {key} "
                           f"moves by {got:g} a tick (a series of another paste: rerun load_series.rs)")
    return out


def dose_summary(figures: list[Figure]) -> str:
    sized = sum(1 for f in figures if f[5] is not None and not math.isnan(f[5]))
    fixed = sum(1 for f in figures if f[5] is None)
    unknown = sorted({f[0] for f in figures if f[5] is not None and math.isnan(f[5])})
    return (f"Doses: {sized} figures at a recorded n per tick, each its paste's and its series'; "
            f"{fixed} fixed workloads"
            + (f"; not recorded with {len(unknown)} figures, their pastes' assumed: {', '.join(unknown)}"
               if unknown else "") + ".")


def observations(dws: dict[str, dict[str, float]],
                 figures: list[Figure] | None = None
                 ) -> tuple[list[Obs], list[str]]:
    used, notes = [], []
    seen = set()
    for exp, session, y, lo, hi, _ in PUBLISHED + (figures or []):
        if (exp, session) in seen:
            raise ValueError(f"{exp}, session {session}: two figures")
        seen.add((exp, session))
        if exp not in dws:
            notes.append(f"{exp}: no series (not simulated)")
            continue
        used.append(Obs(exp, session, y, max((hi - lo) / 2 / Z, 1e-3)))
    return used, notes


def report(series: Path, draws: int, seed: int,
           figures: list[Figure] | None = None,
           proposed: bool = False) -> str:
    """The refit's report; ValueError if a figure's dose is not its
    paste's or its series' (see check_doses)."""
    every = PUBLISHED + (figures or [])
    wrong = check_doses(every, differences(series, "every-tick"))
    if wrong:
        raise ValueError("doses do not match:\n  " + "\n  ".join(wrong))
    out: list[str] = []
    w = out.append
    w("# S7a refit from the published figures of 2026-12-01")
    w("")
    w("Provisional: refit from the B - A figures and intervals published in")
    w("docs/qualification/v0.9.0.md; the raw readings were lost. No prices file.")
    if figures:
        w(f"Also {len(figures)} figures from decode.py --figures (sessions "
          f"{', '.join(str(s) for s in sorted({f[1] for f in figures}))}).")
    w(f"Series: {series.name}; kept window: each block after its first {DROP} ticks.")
    w(f"Bootstrap: {draws} parametric draws, seed {seed}, centred on the published figures.")
    w(dose_summary(every))
    w("Condition counting on-change-strict is the simulator's assumption, supported only")
    w("qualitatively by A18/A19; both condition models are reported. chi2 ranks models;")
    w("a model with chi2 far above its degrees of freedom is rejected by these figures.")
    if proposed:
        w("--proposed: per-class+proposed adds the simulator's proposed counts")
        w(f"({', '.join(PROPOSED)}) as classes and fits {', '.join(PROPOSED_COVERS)} with them.")
        w("Their counts are hypotheses (sim::proposed), not measured classes.")
    w("")
    rng = random.Random(seed)
    for cmodel in CONDITION_MODELS:
        dws = differences(series, cmodel)
        all_obs, notes = observations(dws, figures)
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
        for exp, (why, after) in EXCLUDED.items():
            if exp not in {o.exp for o in all_obs}:
                continue
            when = "chosen after seeing the misfits" if after else "chosen before any figure"
            w(f"* {exp} left out of the fit ({when}; a hypothesis, not tested): {why}")
        for exp in unpaired(dws):
            w(f"* {exp}: creates and destroys differ; the entity pair is their mean")
        w(f"* A B - A below {FLOOR} work per tick counts as 0 (the harness's own work).")
        w("")
        if proposed:
            w("Simulated B - A of the proposed counts:")
            w("")
            w("| Exp | " + " | ".join(PROPOSED) + " |")
            w("|---|" + "---|" * len(PROPOSED))
            for exp in sorted(dws):
                if any(abs(dws[exp][c]) > 0.05 for c in PROPOSED):
                    w(f"| {exp} | " + " | ".join(f"{dws[exp][c]:.2f}" for c in PROPOSED) + " |")
            w("")
        for model in models(proposed):
            write_fit(w, run(model, dws, all_obs, draws, rng), dws)
    return "\n".join(out)


def write_fit(w, f: Fit, dws: dict[str, dict[str, float]]) -> None:
    model = f.model
    w(f"### {model.name}")
    w("")
    n_all = len(f.used) + len(f.left)
    w(f"Figures used: {len(f.used)} of {n_all}"
      + (f" (left out: {', '.join(sorted({o.exp for o in f.left}))})" if f.left else "") + ".")
    w(f"chi2 {f.chi2:.1f} on {f.dof} degrees of freedom"
      + (f"; {f.chi2_all:.1f} with the left-out figures kept" if f.left else "") + ".")
    rms = math.sqrt(sum(e * e for e in f.loo) / len(f.loo)) if f.loo else float("nan")
    w(f"Leave-one-experiment-out RMS error {rms:.1f} s.e. over {len(f.loo)} figures; not "
      f"predictable when held out (the only figure moving a term): {', '.join(f.alone) or 'none'}.")
    w("")
    w("| Term | Price per 1000 per tick | 95% | Moved by |")
    w("|---|---|---|---|")
    for j, t in enumerate(model.terms):
        if j not in f.moved:
            w(f"| {t} | unpriced | | no experiment moves it |")
            continue
        scale = 1.0 if t == "bots" else 1000.0
        unit = " (per bot)" if t == "bots" else ""
        by = ", ".join(f.moved[j])
        if f.identified(j):
            col = [b[j] for b in f.boot]
            lo, hi = quantile(col, 0.025), quantile(col, 0.975)
            w(f"| {t}{unit} | {f.p[j] * scale:.3f} | [{lo * scale:.3f}, {hi * scale:.3f}] "
              f"bootstrap | {by} |")
        else:
            ub = f.bounds.get(j)
            bound = "unbounded" if ub is None else f"<= {ub * scale:.3f}"
            w(f"| {t}{unit} | 0, not identified (at the bound) | {bound} profile | {by} |")
    w("")
    for t, exp, other in confounded(f):
        w(f"* {t} is moved only by {exp}, which also moves {other}: the two are partly confounded.")
    w("")
    w("| Exp | Session | Published | Predicted | (y - pred) / s.e. |")
    w("|---|---|---|---|---|")
    for o in f.used + f.left:
        pred = predict(model, f.p, dws[o.exp], o.exp)
        mark = " (left out)" if o in f.left else ""
        w(f"| {o.exp}{mark} | {o.session} | {o.y:+.1f} | {pred:+.1f} | {(o.y - pred) / o.se:+.1f} |")
    for exp in sorted(set(dws) - {o.exp for o in f.used + f.left}):
        row = model.row(dws[exp], exp)
        if any(v != 0.0 and (j not in f.moved or not f.identified(j)) for j, v in enumerate(row)):
            w(f"| {exp} (no figure) | | | not priced | |")
        else:
            w(f"| {exp} (no figure) | | | {predict(model, f.p, dws[exp], exp):+.1f} | |")
    w("")


def residual_share(col: list[float], others: list[list[float]]) -> float:
    """The share of `col`'s squared length that the span of `others` leaves
    unexplained, by modified Gram-Schmidt: a column the earlier ones
    already span adds no direction, whichever it is."""
    basis: list[list[float]] = []
    for v in others:
        w = v[:]
        for q in basis:
            d = sum(a * b for a, b in zip(w, q))
            w = [a - d * b for a, b in zip(w, q)]
        norm = math.sqrt(sum(a * a for a in w))
        if norm > 1e-9 * (1.0 + math.sqrt(sum(a * a for a in v))):
            basis.append([a / norm for a in w])
    r = col[:]
    for q in basis:
        d = sum(a * b for a, b in zip(r, q))
        r = [a - d * b for a, b in zip(r, q)]
    total = sum(a * a for a in col)
    return sum(a * a for a in r) / total


def inflation(dws: dict[str, dict[str, float]], terms: list[str], exps: list[str]) -> dict[str, float | None]:
    """For each term, how much the other terms' columns explain of its own
    over these experiments: the variance inflation 1 / (1 - R^2), None if
    no experiment moves it, inf if the others explain it entirely (it
    cannot be separated from them)."""
    cols = {t: [dws[e][t] for e in exps] for t in terms}
    out: dict[str, float | None] = {}
    for t in terms:
        if not any(cols[t]):
            out[t] = None
            continue
        share = residual_share(cols[t], [cols[k] for k in terms if k != t and any(cols[k])])
        out[t] = math.inf if share < 1e-9 else 1.0 / share
    return out


def inflation_cell(v: float | None) -> str:
    return "not moved" if v is None else ("inf" if math.isinf(v) else f"{v:.1f}")


DESIGN_HEAD = ["# Design check: what the pastes can separate (simulated work only)", "",
               "Variance inflation of each class's price over the experiments' B - A work:",
               "1 alone, larger when other classes move with it, inf when they explain it",
               "entirely (it cannot be priced apart from them). Classes the simulator does",
               "not count (bot state re-issues, array length, bots) are not in it: their",
               "L2 experiments test them through the residuals.", ""]


def design(series: Path, proposed: bool = False) -> str:
    """Which classes the experiments in `series` can separate, with and
    without load sitting 2's (experiments named L2-*), from simulated
    work alone; with `proposed`, the proposed counts as classes too."""
    out = DESIGN_HEAD[:]
    terms = CLASSES + PROPOSED if proposed else CLASSES
    if proposed:
        out += ["--proposed: the simulator's proposed counts are classes here too.", ""]
    for cmodel in CONDITION_MODELS:
        dws = differences(series, cmodel)
        first = sorted(e for e in dws if not e.startswith("L2-"))
        both = sorted(dws)
        a, b = inflation(dws, terms, first), inflation(dws, terms, both)
        out += [f"## Conditions counted {cmodel}", "",
                f"| Class | calibration and optimisations ({len(first)}) | with load2 ({len(both)}) |",
                "|---|---|---|"]
        out += [f"| {t} | {inflation_cell(a[t])} | {inflation_cell(b[t])} |" for t in terms]
        out.append("")
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("series", type=Path)
    ap.add_argument("--draws", type=int, default=2000)
    ap.add_argument("--seed", type=int, default=7)
    ap.add_argument("--design", action="store_true",
                    help="only say which classes the pastes can separate (no figures needed)")
    ap.add_argument("--figures", type=Path, action="append", default=[],
                    help="figures written by decode.py --figures, besides the published ones (repeatable)")
    ap.add_argument("--proposed", action="store_true",
                    help="also fit the simulator's proposed counts (state re-issues, array length, bots)")
    a = ap.parse_args(argv)
    if a.design:
        print(design(a.series, a.proposed))
        return 0
    try:
        figures = [row for path in a.figures for row in read_figures(path)]
        text = report(a.series, a.draws, a.seed, figures, a.proposed)
    except (OSError, ValueError) as e:
        print(f"refit.py: {e}", file=sys.stderr)
        return 1
    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
