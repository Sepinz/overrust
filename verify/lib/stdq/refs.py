"""Reference values for std::math and std::vec, written from the docs' wording
(docs/std.md), not from the library source. Each function names the contract
row it implements (contracts/math.md, contracts/vec.md).

A reference returns None where the contract does not define the result: the
generator never asks for a value there (those inputs are probes, gen_limits).
"""

from __future__ import annotations

import math
from typing import Optional

Vec = tuple[float, float, float]


# std::math -------------------------------------------------------------- M rows

def clamp(x: float, lo: float, hi: float) -> Optional[float]:
    if lo > hi:  # M1: undefined (question Q-M1)
        return None
    return min(max(x, lo), hi)


def lerp(a: float, b: float, t: float) -> float:  # M2
    return a + (b - a) * t


def inverse_lerp(a: float, b: float, x: float) -> Optional[float]:  # M3
    return None if a == b else (x - a) / (b - a)


def remap(x, a, b, c, d) -> Optional[float]:  # M4
    return None if a == b else c + (x - a) * (d - c) / (b - a)


def approach(x: float, target: float, amount: float) -> Optional[float]:  # M5
    if amount < 0:  # undefined (Q-M2)
        return None
    if x < target:
        return min(x + amount, target)
    return max(x - amount, target)


def wrap(x: float, n: float) -> Optional[float]:  # M6: into 0..n
    if n <= 0:  # undefined (Q-M3)
        return None
    return x % n  # Python's % is the floored modulo: [0, n)


def sign(x: float) -> float:  # M7
    return 1.0 if x > 0 else -1.0 if x < 0 else 0.0


def snap(x: float, amount: float) -> Optional[float]:  # M8: nearest multiple
    if amount == 0:
        return None
    q = x / amount
    if abs(q - math.floor(q) - 0.5) < 1e-3:  # a tie: rounding direction is Q-M4
        return None
    return round(q) * amount


def percent(part: float, whole: float) -> Optional[float]:  # M9
    if whole == 0:
        return 0.0  # documented: 0 when whole is 0
    q = part * 100 / whole
    if abs(q - math.floor(q) - 0.5) < 1e-3:
        return None
    return float(round(q))


def between(x: float, lo: float, hi: float) -> bool:  # M10, both included
    return lo <= x <= hi


# std::vec --------------------------------------------------------------- V rows

def flat(v: Vec) -> Vec:  # V1
    return (v[0], 0.0, v[2])


def _dist(a: Vec, b: Vec) -> float:
    return math.sqrt(sum((p - q) ** 2 for p, q in zip(a, b)))


def flat_distance(a: Vec, b: Vec) -> float:  # V2
    return _dist(flat(a), flat(b))


def flat_direction(a: Vec, b: Vec) -> Optional[Vec]:  # V3: a unit vector on the ground
    d = flat_distance(a, b)
    if d < 1e-3:
        return None  # direction of a zero vector: Q-V1
    return ((b[0] - a[0]) / d, 0.0, (b[2] - a[2]) / d)


def midpoint(a: Vec, b: Vec) -> Vec:  # V4
    return tuple((p + q) / 2 for p, q in zip(a, b))  # type: ignore[return-value]


def within(p: Vec, center: Vec, radius: float) -> bool:  # V5
    return _dist(p, center) <= radius


def in_box(p: Vec, lo: Vec, hi: Vec) -> bool:  # V6, lo the smaller on every axis
    return all(l <= x <= h for x, l, h in zip(p, lo, hi))


def dist(a: Vec, b: Vec) -> float:
    return _dist(a, b)


def flat_len(v: Vec) -> float:
    return math.hypot(v[0], v[2])


def flat_angle(a: Vec, b: Vec) -> float:
    """Unsigned angle in degrees between the ground projections of a and b."""
    la, lb = flat_len(a), flat_len(b)
    c = (a[0] * b[0] + a[2] * b[2]) / (la * lb)
    return math.degrees(math.acos(max(-1.0, min(1.0, c))))


def folded_angle(degrees: float) -> float:
    """|degrees| folded to [0, 180]: the unsigned turn a rotation makes."""
    d = abs(degrees) % 360
    return 360 - d if d > 180 else d
