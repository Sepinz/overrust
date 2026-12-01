"""Small statistics for decode.py (standard library only): Student's t
distribution, t-intervals on paired differences, and Holm's adjustment.

The t distribution comes from the regularised incomplete beta function
(a continued fraction, as in Numerical Recipes); its quantiles are found
by bisection. Both accept a fractional number of degrees of freedom
(Welch-Satterthwaite).
"""

from __future__ import annotations

import math
from dataclasses import dataclass

ALPHA = 0.05
POWER = 0.80
MIN_POOL = 6  # residuals a pooled s.d. needs
NOISY = 2.0  # an experiment whose own s.d. passes this times the pool's is "noisy"


# ------------------------------------------------------------ the t distribution


def _beta_fraction(a: float, b: float, x: float) -> float:
    """Continued fraction of the incomplete beta function (modified Lentz)."""
    tiny = 1e-300
    c, d = 1.0, 1.0 - (a + b) * x / (a + 1.0)
    d = 1.0 / (d if abs(d) > tiny else tiny)
    h = d
    for m in range(1, 300):
        m2 = 2 * m
        for num in (m * (b - m) * x / ((a + m2 - 1) * (a + m2)),
                    -(a + m) * (a + b + m) * x / ((a + m2) * (a + m2 + 1))):
            d = 1.0 + num * d
            d = 1.0 / (d if abs(d) > tiny else tiny)
            c = 1.0 + num / c
            c = c if abs(c) > tiny else tiny
            h *= d * c
        if abs(d * c - 1.0) < 1e-14:
            break
    return h


def incomplete_beta(a: float, b: float, x: float) -> float:
    """The regularised incomplete beta function I_x(a, b)."""
    if x <= 0:
        return 0.0
    if x >= 1:
        return 1.0
    ln = math.lgamma(a + b) - math.lgamma(a) - math.lgamma(b) + a * math.log(x) + b * math.log(1 - x)
    if x < (a + 1) / (a + b + 2):
        return math.exp(ln) * _beta_fraction(a, b, x) / a
    return 1.0 - math.exp(ln) * _beta_fraction(b, a, 1 - x) / b


def t_cdf(t: float, df: float) -> float:
    """P(T <= t) for Student's t with `df` degrees of freedom."""
    tail = 0.5 * incomplete_beta(df / 2, 0.5, df / (df + t * t))
    return 1.0 - tail if t >= 0 else tail


def t_quantile(p: float, df: float) -> float:
    """The `p` quantile of Student's t with `df` degrees of freedom."""
    if not 0 < p < 1:
        raise ValueError(f"quantile of {p}")
    if p < 0.5:
        return -t_quantile(1 - p, df)
    lo, hi = 0.0, 1.0
    while t_cdf(hi, df) < p:
        hi *= 2
    for _ in range(200):
        mid = (lo + hi) / 2
        if t_cdf(mid, df) < p:
            lo = mid
        else:
            hi = mid
    return (lo + hi) / 2


def two_sided_p(t: float, df: float) -> float:
    return min(1.0, 2 * (1 - t_cdf(abs(t), df)))


# ------------------------------------------------------------ pooling


def mean(xs: list[float]) -> float:
    return sum(xs) / len(xs)


def sd(xs: list[float]) -> float | None:
    """Sample standard deviation (n - 1), or None below two values."""
    if len(xs) < 2:
        return None
    m = mean(xs)
    return math.sqrt(sum((x - m) ** 2 for x in xs) / (len(xs) - 1))


@dataclass(frozen=True)
class Pool:
    """A pooled standard deviation of pair differences: `residuals` values
    about their experiments' means, `df` degrees of freedom."""

    s: float
    df: int
    residuals: int

    @property
    def usable(self) -> bool:
        return self.residuals >= MIN_POOL and self.df > 0


def pool(groups: list[list[float]]) -> Pool | None:
    """Pools the residuals of each list (of two values or more) about its
    own mean."""
    ss, df, n = 0.0, 0, 0
    for xs in groups:
        if len(xs) >= 2:
            m = mean(xs)
            ss += sum((x - m) ** 2 for x in xs)
            df += len(xs) - 1
            n += len(xs)
    return Pool(math.sqrt(ss / df), df, n) if df else None


def welch_df(parts: list[tuple[float, float]]) -> float:
    """Welch-Satterthwaite degrees of freedom of a sum of independent
    variance estimates [(variance, df)]."""
    total = sum(v for v, _ in parts)
    denom = sum(v * v / df for v, df in parts if df > 0)
    return total * total / denom if denom > 0 else min(df for _, df in parts)


# ------------------------------------------------------------ intervals


@dataclass(frozen=True)
class Interval:
    mean: float
    se: float
    df: float
    how: str  # "pooled", "own s" or "own s, noisy"
    pairs: int

    @property
    def half(self) -> float:
        return t_quantile(1 - ALPHA / 2, self.df) * self.se

    @property
    def low(self) -> float:
        return self.mean - self.half

    @property
    def high(self) -> float:
        return self.mean + self.half

    @property
    def significant(self) -> bool:
        return self.low > 0 or self.high < 0

    @property
    def p(self) -> float:
        if self.se == 0:
            return 0.0 if self.mean else 1.0
        return two_sided_p(self.mean / self.se, self.df)

    def mde(self, alpha: float = ALPHA) -> float:
        """The smallest |difference| this interval's noise detects with 80%
        probability in a two-sided test at level `alpha`."""
        return (t_quantile(1 - alpha / 2, self.df) + t_quantile(POWER, self.df)) * self.se

    def scaled(self, k: float) -> "Interval":
        return Interval(self.mean * k, self.se * abs(k), self.df, self.how, self.pairs)


def holm(ps: dict[str, float], alpha: float = ALPHA) -> dict[str, tuple[float, bool]]:
    """Holm-Bonferroni: {id: (adjusted p, rejected)} for a family of
    p-values."""
    order = sorted(ps, key=lambda k: ps[k])
    m = len(order)
    out: dict[str, tuple[float, bool]] = {}
    running, rejecting = 0.0, True
    for i, k in enumerate(order):
        running = max(running, min(1.0, (m - i) * ps[k]))
        rejecting = rejecting and ps[k] <= alpha / (m - i)
        out[k] = (running, rejecting)
    return out
