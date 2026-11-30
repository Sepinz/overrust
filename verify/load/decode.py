"""Turns the numbers of a load-harness session into differences, prices and
verdicts.

Input is free text, typically transcribed from screenshots: one line per
experiment as the screen shows it,

    P:raycast n=160 | 23.4 30.2 31.0 25.1 | 24.0 29.9 30.5 24.7 | d 6.0

Ids, `n=` (occurrences per tick) and the block means are read; anything
else (bars, `d`, units, stray characters) is ignored. A block that was
disturbed (someone moved, a spike) can be written as `x`, `?` or `-`, and
its pair is left out. The baseline line (`baseline | 13.2 | 13.5`) is
read too. Lines after one containing `spread` are the spread view (max -
min of each block's samples) until one containing `means`; they are
reported, not used. `date: ...` and `source: ...` lines fill the prices
file's header.

Statistics. The blocks run A B B A A B B A, so the adjacent pairs (A, B),
(B, A), (A, B), (B, A) give four differences B - A whose mean cancels a
linear drift. The 95% interval is a bootstrap of that mean: the
residuals of all experiments' pairs are pooled (the noise is the game's,
the same for every experiment of a session), resampled onto each
experiment's mean, and the 2.5% and 97.5% points taken. A difference
counts only when its interval excludes 0. The noise reported is the
standard deviation of one block mean (pooled pair s.d. / sqrt 2), which
gen.py uses to size the next session.

Usage:
  python verify/load/decode.py results.txt [--markdown out.md] [--prices prices.toml]
                               [--date YYYY-MM-DD] [--source "build, map, hero"]
  python verify/load/decode.py --wrap results.txt     (pastes of wrap.py, in order A B B A ...)
"""

from __future__ import annotations

import argparse
import datetime
import math
import random
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

TICKS_PER_SECOND = 62.5
PATTERN = "ABBAABBA"
PAIRS = [(0, 1), (3, 2), (4, 5), (7, 6)]  # (A block, B block)
RESAMPLES = 4000
SEED = 20261130
TERMS = 11  # terms of the long conditions (experiments.TERMS)
A18_RULES = 100

ID = re.compile(r"\b(P:[a-z_]+|X:[a-z]+|A\d+[a-z]?|S\d+|O\d+)(?![\w:])", re.IGNORECASE)
NUMBER = re.compile(r"^[-+]?\d+(?:\.\d+)?$")
MISSING = {"x", "?", "-", "--", "–", "—", "na", "n/a"}
PRICE_KEYS = ["action", "value", "condition_check", "condition_value", "custom_string", "call_subroutine",
              "start_rule", "raycast", "array_element", "nearest_walkable", "entity_create", "entity_destroy"]


@dataclass
class Line:
    id: str
    values: list[float | None]
    n: float | None = None
    stopped: bool = False


@dataclass
class Session:
    lines: dict[str, Line] = field(default_factory=dict)
    spreads: dict[str, Line] = field(default_factory=dict)
    baseline: list[float | None] = field(default_factory=list)
    meta: dict[str, str] = field(default_factory=dict)


# ------------------------------------------------------------ reading


def canonical(raw: str) -> str:
    head, _, tail = raw.partition(":")
    return f"{head.upper()}:{tail.lower()}" if tail else raw.upper()


def tokens(text: str) -> list[float | None]:
    out: list[float | None] = []
    for t in re.split(r"[\s|,;]+", text):
        t = t.strip("()[]{}")
        if NUMBER.match(t):
            out.append(float(t))
        elif t.lower() in MISSING:
            out.append(None)
    return out


def parse_line(text: str) -> Line | None:
    m = ID.search(text)
    if not m:
        return None
    rest = text[m.end():]
    n = None
    nm = re.search(r"\bn\s*=\s*([\d.]+)", rest)
    if nm:
        n = float(nm.group(1))
        rest = rest[:nm.start()] + rest[nm.end():]
    stopped = "stop" in rest.lower()
    rest = re.sub(r"\bd\s*[:=]?\s*[-+]?\d+(?:\.\d+)?\s*$", "", rest.strip())
    rest = re.sub(r"true/pos/uef/ray", "", rest, flags=re.IGNORECASE)
    return Line(canonical(m.group(1)), tokens(rest)[:8], n, stopped)


def parse(text: str) -> Session:
    s = Session()
    spread = False
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        meta = re.match(r"(date|source|session|build|map|hero)\s*:\s*(.+)$", line, re.IGNORECASE)
        if meta:
            s.meta[meta.group(1).lower()] = meta.group(2).strip()
            continue
        low = line.lower()
        if any(w in low for w in ("overrust", "left in this block", "press interact")):
            continue  # the top lines
        if "spread" in low:
            spread = True
        elif "means" in low:
            spread = False
        if low.startswith("baseline") or low.startswith("base "):
            if not spread:
                s.baseline = tokens(line[line.lower().index("base") + 4:].replace("line", ""))[:2]
            continue
        parsed = parse_line(line)
        if parsed:
            (s.spreads if spread else s.lines)[parsed.id] = parsed
    return s


# ------------------------------------------------------------ statistics


def pair_diffs(values: list[float | None]) -> list[float]:
    out = []
    for a, b in PAIRS:
        if b < len(values) and values[a] is not None and values[b] is not None:
            out.append(values[b] - values[a])
    return out


def residual_pool(diffs: dict[str, list[float]]) -> list[float]:
    """Residuals of every experiment's pairs about its mean, scaled so their
    variance estimates the variance of one pair."""
    pool = []
    for d in diffs.values():
        if len(d) >= 2:
            mean = sum(d) / len(d)
            scale = math.sqrt(len(d) / (len(d) - 1))
            pool += [(x - mean) * scale for x in d]
    return pool


def noise(diffs: dict[str, list[float]]) -> float | None:
    """s.d. of one block mean: the pooled s.d. of a pair difference / sqrt 2."""
    ss = sum((x - sum(d) / len(d)) ** 2 for d in diffs.values() if len(d) >= 2 for x in d)
    df = sum(len(d) - 1 for d in diffs.values() if len(d) >= 2)
    return math.sqrt(ss / df) / math.sqrt(2) if df else None


@dataclass(frozen=True)
class Estimate:
    mean: float
    low: float
    high: float
    pairs: int

    @property
    def significant(self) -> bool:
        return self.low > 0 or self.high < 0

    def scaled(self, k: float) -> "Estimate":
        lo, hi = sorted((self.low * k, self.high * k))
        return Estimate(self.mean * k, lo, hi, self.pairs)


def bootstrap(terms: list[tuple[float, list[float]]], pool: list[float], rng: random.Random) -> Estimate | None:
    """Interval of sum(sign * mean(d)) over `terms` [(sign, diffs)], each
    mean's noise resampled from `pool` (or its own residuals if the pool is
    too small)."""
    if any(not d for _, d in terms):
        return None
    est = sum(sign * sum(d) / len(d) for sign, d in terms)
    draws = []
    for _ in range(RESAMPLES):
        total = 0.0
        for sign, d in terms:
            src = pool if len(pool) >= 6 else residual_pool({"own": d}) or [0.0]
            total += sign * (sum(d) / len(d) + sum(rng.choice(src) for _ in d) / len(d))
        draws.append(total)
    draws.sort()
    lo = draws[int(0.025 * RESAMPLES)]
    hi = draws[int(0.975 * RESAMPLES) - 1]
    return Estimate(est, lo, hi, min(len(d) for _, d in terms))


# ------------------------------------------------------------ verdicts


@dataclass
class Result:
    id: str
    diff: Estimate | None
    a: float | None
    b: float | None
    n: float | None
    note: str


def means(values: list[float | None], kind: str) -> float | None:
    xs = [v for k, v in zip(PATTERN, values) if k == kind and v is not None]
    return sum(xs) / len(xs) if xs else None


def per_thousand(n: float | None) -> float | None:
    """Factor from a difference to a price: load per 1000 occurrences a second."""
    return None if not n else 1000 / (n * TICKS_PER_SECOND)


def fmt(e: Estimate | None, digits: int = 1) -> str:
    if e is None:
        return "no pairs"
    return f"{e.mean:+.{digits}f} [{e.low:+.{digits}f}, {e.high:+.{digits}f}]"


def verdict(id_: str, e: Estimate | None) -> str:
    if e is None:
        return "not measured (no complete A/B pair)"
    if id_.startswith("O"):
        if e.high < 0:
            return f"B saves {-e.mean:.1f} load ({-e.high:.1f} to {-e.low:.1f})"
        return "B costs more than A" if e.low > 0 else "no saving shown (interval includes 0)"
    if id_.startswith("P:"):
        return "price shown" if e.significant else "below the noise: repeat with more repetitions"
    if id_ == "S12":
        return ("conditions stop at the first false one" if e.low > 0
                else "no sign of stopping at the first false condition")
    if id_ in ("A18", "A19s", "A19n"):
        what = {"A18": "never written", "A19s": "written with the same value every tick",
                "A19n": "written with a new value every tick"}[id_]
        if e.low > 0:
            return f"a condition on a global {what} is re-checked: it costs load"
        return f"no load from a condition on a global {what}: checked on change, or below the noise"
    return "difference shown" if e.significant else "no difference shown"


def decode(s: Session, rng: random.Random | None = None) -> tuple[list[Result], float | None]:
    rng = rng or random.Random(SEED)
    live = {k: v for k, v in s.lines.items() if not v.stopped and not k.startswith("A20")}
    diffs = {k: pair_diffs(v.values) for k, v in live.items()}
    pool = residual_pool(diffs)
    results: dict[str, Result] = {}
    for k, line in live.items():
        terms = [(1.0, diffs[k])]
        note = ""
        team = diffs.get("X:team")
        if k in ("P:condition_check", "O3") and team:
            terms.append((-1.0 if k == "P:condition_check" else 1.0, team))
            note = "corrected by X:team"
        est = bootstrap(terms, pool, rng)
        results[k] = Result(k, est, means(line.values, "A"), means(line.values, "B"), line.n, note)
    for k, line in s.lines.items():
        if line.stopped:
            results[k] = Result(k, None, None, None, line.n, "STOPPED by the load guard")
    return list(results.values()), noise(diffs)


def a20(line: Line) -> list[str]:
    out = []
    for block in range(2):
        v = line.values[block * 4:block * 4 + 4]
        if len(v) < 4 or v[0] in (None, 0) or any(x is None for x in v):
            continue
        true = v[0]
        out.append(f"block {block + 1}: {true:g} rises; seen by Position Of {v[1] / true:.2f}, "
                   f"Update Every Frame {v[2] / true:.2f}, raycast {v[3] / true:.2f} "
                   "(1.00: every tick)")
    return out


# ------------------------------------------------------------ output


def price_of(r: Result) -> Estimate | None:
    k = per_thousand(r.n)
    return r.diff.scaled(k) if r.diff and k else None


def markdown(s: Session, results: list[Result], sd: float | None) -> str:
    out = ["| id | A mean | B mean | B - A [95%] | pairs | price per 1000/s [95%] | verdict |",
           "|---|---:|---:|---|---:|---|---|"]
    by_id = {r.id: r for r in results}
    for r in results:
        price = fmt(price_of(r), 4) if r.id.startswith("P:") else ""
        a = f"{r.a:.1f}" if r.a is not None else ""
        b = f"{r.b:.1f}" if r.b is not None else ""
        pairs = r.diff.pairs if r.diff else 0
        note = f" ({r.note})" if r.note else ""
        out.append(f"| {r.id} | {a} | {b} | {fmt(r.diff)} | {pairs} | {price} | "
                   f"{verdict(r.id, r.diff)}{note} |")
    out.append("")
    if s.baseline:
        out.append("Baseline (harness only): " + ", ".join("-" if v is None else f"{v:.1f}" for v in s.baseline))
    out.append(f"Noise (s.d. of a block mean): {sd:.2f}" if sd else "Noise: not enough pairs to estimate")
    out += conditions_note(by_id)
    if "A20" in s.lines:
        out += ["", "A20 (how often a condition sees a moving player):", *(f"* {x}" for x in a20(s.lines["A20"]))]
    return "\n".join(out) + "\n"


def conditions_note(by_id: dict[str, Result]) -> list[str]:
    """A18/A19 per rule check next to P:condition_value's long condition."""
    cv = by_id.get("P:condition_value")
    rows = []
    if cv and cv.diff and cv.n:
        rules = cv.n / (2 * TERMS - 2)
        rows.append(f"* P:condition_value: {cv.diff.mean / (rules * TICKS_PER_SECOND) * 1000:.3f} per 1000 checks/s "
                    "of the long condition, read every tick (volatile input)")
    for k in ("A18", "A19s", "A19n"):
        r = by_id.get(k)
        if r and r.diff:
            per = r.diff.scaled(1000 / (A18_RULES * TICKS_PER_SECOND))
            rows.append(f"* {k}: {fmt(per, 3)} per 1000 rule-ticks/s")
    if rows:
        rows = ["", "Conditions (A18 to A19 against a condition that must be read every tick; "
                "the gated A sides rely on S12, conditions stopping at the first false one):", *rows]
    return rows


def prices_file(results: list[Result], sd: float | None, date: str, source: str) -> str:
    by_key = {}
    for r in results:
        if r.id.startswith("P:"):
            key = "entity_create" if r.id == "P:entity_pair" else r.id[2:]
            by_key[key] = price_of(r)
    lines = ["# Written by verify/load/decode.py from an in-game session. Do not edit.", "version = 1",
             f'measured = "{date}"', f'source = "{source.replace(chr(34), chr(39))}"',
             f"noise = {sd or 0:.2f}            # s.d. of a block mean, in load units", "[prices]",
             "# load per 1000 a second (Server Load Average), with a 95% interval"]
    for key in PRICE_KEYS:
        e = by_key.get(key)
        if key == "entity_destroy" and "entity_create" in by_key:
            lines.append("# entity_destroy: not measured apart; entity_create is a create and destroy pair")
            continue
        if e is None:
            continue
        comment = "" if e.significant else "  # interval includes 0"
        if key == "entity_create":
            comment += "  # a Create HUD Text and Destroy HUD Text pair"
        lines.append(f"{key} = {{ price = {e.mean:.4f}, low = {e.low:.4f}, high = {e.high:.4f} }}{comment}")
    return "\n".join(lines) + "\n"


# ------------------------------------------------------------ wrap.py sessions


def decode_wrap(text: str, rng: random.Random | None = None) -> str:
    """Pastes of wrap.py in the order they ran (A B B A ...): one line each,
    `A | m m m ...`. Each paste's mean is compared with its neighbour's."""
    rng = rng or random.Random(SEED)
    runs = []
    for raw in text.splitlines():
        m = re.match(r"\s*(?:build\s*)?([AB])\b(.*)$", raw, re.IGNORECASE)
        if m:
            vals = [v for v in tokens(m.group(2)) if v is not None]
            if vals:
                runs.append((m.group(1).upper(), sum(vals) / len(vals)))
    diffs = []
    for i in range(0, len(runs) - 1, 2):
        (k1, m1), (k2, m2) = runs[i], runs[i + 1]
        if {k1, k2} == {"A", "B"}:
            diffs.append(m2 - m1 if k1 == "A" else m1 - m2)
    est = bootstrap([(1.0, diffs)], [], rng) if len(diffs) >= 2 else None
    return (f"{len(runs)} pastes, {len(diffs)} A/B pairs\nB - A: {fmt(est)}\n"
            + ("B saves load\n" if est and est.high < 0 else "B costs more\n" if est and est.low > 0
               else "no difference shown\n"))


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("input")
    ap.add_argument("--markdown")
    ap.add_argument("--prices")
    ap.add_argument("--date")
    ap.add_argument("--source")
    ap.add_argument("--wrap", action="store_true")
    args = ap.parse_args(argv)
    text = Path(args.input).read_text(encoding="utf-8")
    if args.wrap:
        print(decode_wrap(text), end="")
        return 0
    s = parse(text)
    if not s.lines:
        sys.exit("no experiment lines found (lines start with an id such as P:raycast, A18, S12 or O2)")
    results, sd = decode(s)
    md = markdown(s, results, sd)
    print(md, end="")
    if args.markdown:
        Path(args.markdown).write_text(md, encoding="utf-8")
    if args.prices:
        if not any(r.id.startswith("P:") for r in results):
            sys.exit("no P: lines: no prices to write")
        date = args.date or s.meta.get("date") or datetime.date.today().isoformat()
        source = args.source or s.meta.get("source") or "unknown"
        Path(args.prices).write_text(prices_file(results, sd, date, source), encoding="utf-8", newline="\n")
        print(f"wrote {args.prices}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
