"""Turns the numbers of a load-harness session into differences, prices and
verdicts.

Input. Text transcribed from the screenshots, one line per experiment as
the screen shows it:

    P:raycast n=160 | 23.4 30.2 31.0 25.1 | 24.0 29.9 30.5 24.7 | d 6.0

Reading is strict, so that a transcription error stops the run instead
of changing a result. A line with an experiment id has the id (and `n=`),
then exactly two groups of four entries between `|`, then `d` and the
screen's B - A. An entry is a number (`23.4`, `.5`, `-1`, `−1`), `-` (a
block not run yet, as the screen shows it) or `x` (a block you marked as
disturbed: its pair is left out). `3O.2` (a letter O), `23,4` (a comma),
an unknown id (the closest known id is suggested), an id twice, or an id
with no numbers is an error with its line number. Lines with no id and
four numbers or more are listed as skipped. The `d` is a checksum: when
the eight numbers' B - A differs from it by more than rounding allows
(0.15), the line is reported as a likely typo. The parsed table is
printed back first, to compare with the screenshot.

The `baseline` line (`baseline | 13.2 | 13.5`) is read too. Lines after
the baseline line of the spread view (`(spread: max - min)`) are the
spread view until one with `(means)`. `date:`, `source:`, `map:`,
`hero:`, `region:` and `build:` lines are kept for the report. Lines
copied from the Inspector (`bf`, `bm`, `bs`, `lg`, `lt`) are ignored.
Lines starting with `#` are notes.

Several input files are one session cut short and resumed (gen.py
--resume): each experiment must come from one file. A line that appears
in two files with different numbers is refused (delete the incomplete
one); the report says which file each experiment came from. Decode the
calibration and the optimisations sessions separately.

Statistics. The blocks run A B B A A B B A, so the pairs (A, B), (B, A),
(A, B), (B, A) give four differences B - A whose mean cancels a linear
drift. Each experiment's 95% interval is a t-interval: mean +- t(df) *
s / sqrt(k) over its k pairs, where s is pooled over the pairs of its
noise group (experiments with bots, and the rest; see
experiments.noise_group) and df is the pool's. The experiment's own s
(df = k - 1) gives a second interval; when its own s is over twice the
pooled s the experiment is flagged "noisy" and the wider interval is
used. A pool of fewer than 6 residuals is never used; an experiment
without one has its own interval (3 pairs or more) or none ("not enough
pairs"). Sums of experiments (X:team corrections, generic work taken off
prices) add variances, with Welch-Satterthwaite degrees of freedom
across groups.

The hypotheses (A18, A19s, A19n, S12 to S14, O2 to O10) are one family:
their p-values are adjusted by Holm-Bonferroni, and their verdicts use
the adjusted result. A null result gives the minimum detectable effect
(80% power at the family's strictest level, 0.05 / m). The P: prices are
estimates with plain 95% intervals; each has the generic actions and
values of its B over A taken off (experiments.Exp.extra), so that the
cost model does not count them twice.

The spread view (max - min of each block's kept samples) flags blocks
whose spread is over 3 times the session's median spread. They are
listed next to the blocks marked `x`, and kept: only your notes drop a
block.

Usage:
  python verify/load/decode.py results.txt [more.txt ...] [--markdown out.md]
                               [--prices prices.toml --date YYYY-MM-DD --source "build, map, hero, region"]
  python verify/load/decode.py --compare old.toml new.toml
  python verify/load/decode.py --wrap pastes.txt     (wrap.py pastes, in order A B B A ...)
"""

from __future__ import annotations

import argparse
import datetime
import difflib
import math
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import stats  # noqa: E402
from experiments import EXPERIMENTS, TERMS, noise_group  # noqa: E402

TICKS_PER_SECOND = 62.5
PATTERN = "ABBAABBA"
PAIRS = [(0, 1), (3, 2), (4, 5), (7, 6)]  # (A block, B block)
A18_RULES = 100
CHECK_TOLERANCE = 0.15  # rounding of 8 shown means and of d: 0.05 + 0.05 + 0.05
SPREAD_FLAG = 3.0
MIN_OWN_PAIRS = 3
FAMILY = ["A18", "A19s", "A19n", "S12", "S13", "S14", "O2", "O3", "O4", "O6", "O7", "O8", "O9", "O10"]
PRICE_KEYS = ["action", "value", "condition_check", "condition_value", "custom_string", "call_subroutine",
              "start_rule", "raycast", "array_element", "nearest_walkable", "entity_create", "entity_destroy"]

BY_ID = {}
for _e in EXPERIMENTS:
    BY_ID.setdefault(_e.id, _e)
KNOWN = {k.lower(): k for k in BY_ID}
SESSIONS_OF: dict[str, set[str]] = {}
for _e in EXPERIMENTS:
    SESSIONS_OF.setdefault(_e.id, set()).add(_e.session)
GROUP = {k: noise_group(e) for k, e in BY_ID.items()}

ID_LIKE = re.compile(r"(?<![\w:])([PX]:[a-z_]+|[ASO]\d+[a-z]?)(?![\w:])", re.IGNORECASE)
NUMBER = re.compile(r"^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$")
DISTURBED = {"x", "?"}
NOT_RUN = {"-", "–", "—"}
TOP_LINE = ("overrust", "left in this block", "press interact", "one screenshot per view")
INSPECTOR = re.compile(r"^(bf|bm|bs|lg|lt|nv|dd|hl)\s*[:=|]", re.IGNORECASE)
META = re.compile(r"^(date|source|session|build|map|hero|region)\s*:\s*(.+)$", re.IGNORECASE)


class InputError(Exception):
    """Errors in the input, one message each."""

    def __init__(self, messages: list[str]):
        super().__init__("\n".join(messages))
        self.messages = messages


# ------------------------------------------------------------ reading


@dataclass
class Line:
    id: str
    values: list[float | None]
    marks: list[str]  # "" a number, "x" disturbed, "-" not run
    n: float | None
    d: float | None
    stopped: bool
    where: str
    check: float | None = None  # B - A of the numbers, when it can be compared with d


@dataclass
class Session:
    lines: dict[str, Line] = field(default_factory=dict)
    spreads: dict[str, Line] = field(default_factory=dict)
    baselines: list[tuple[str, list[float | None]]] = field(default_factory=list)
    meta: dict[str, str] = field(default_factory=dict)
    warnings: list[str] = field(default_factory=list)
    files: list[str] = field(default_factory=list)


def entry(token: str) -> tuple[float | None, str]:
    """One entry of a group: (value, mark). Raises ValueError with a
    message naming the problem."""
    t = token.replace("−", "-")
    if t.lower() in DISTURBED:
        return None, "x"
    if t in NOT_RUN:
        return None, "-"
    if NUMBER.match(t):
        return float(t), ""
    if re.fullmatch(r"[+-]?\d+,\d+", t):
        raise ValueError(f"comma decimal `{token}`: write {t.replace(',', '.')}")
    if "," in t:
        raise ValueError(f"comma in `{token}`: separate numbers with spaces, write decimals with a point")
    if re.fullmatch(r"[+-]?[\doO]*\.?[\doO]*", t) and re.search(r"[oO]", t):
        raise ValueError(f"letter O in `{token}`: did you mean {re.sub('[oO]', '0', t)}?")
    raise ValueError(f"not a number: `{token}`")


def number(token: str) -> float:
    value, mark = entry(token)
    if value is None:
        raise ValueError(f"a number is needed here, not `{token}`")
    return value


def suggest(raw: str) -> str:
    close = difflib.get_close_matches(raw.lower(), list(KNOWN), n=1, cutoff=0.5)
    return f" (did you mean {KNOWN[close[0]]}?)" if close else ""


def head_of(head: str, m: re.Match) -> float | None:
    """The `n=` of an experiment line's head; anything else is an error."""
    if head[:m.start()].strip():
        raise ValueError(f"unexpected `{head[:m.start()].strip()}` before the id")
    rest = head[m.end():]
    n = None
    nm = re.search(r"\bn\s*=\s*(\S+)", rest)
    if nm:
        n = number(nm.group(1))
        rest = rest[:nm.start()] + rest[nm.end():]
    rest = re.sub(r"true/pos/uef/ray", "", rest, flags=re.IGNORECASE).strip()
    if rest:
        raise ValueError(f"unexpected `{rest}` after the id")
    return n


def d_field(seg: str) -> tuple[float | None, bool]:
    """(d, stopped) of the last segment `d 6.0` or `d STOPPED`."""
    if "stopped" in seg.lower():
        return None, True
    m = re.match(r"(?i)^d\s*(\S+)(.*)$", seg)
    if not m:
        raise ValueError(f"`{seg}`: expected `d` and a number")
    if re.search(r"\w", m.group(2)):
        raise ValueError(f"unexpected `{m.group(2).strip()}` after d")
    return number(m.group(1)), False


def is_d(seg: str) -> bool:
    return bool(re.match(r"(?i)^d(?=[\s+\-−\d.]|$)", seg)) or "stopped" in seg.lower()


def experiment_line(id_: str, line: str, m: re.Match, where: str) -> Line:
    parts = [p.strip() for p in line.split("|")]
    n = head_of(parts[0], m)
    segs = parts[1:]
    d, stopped = (None, False)
    if segs and is_d(segs[-1]):
        d, stopped = d_field(segs[-1])
        segs = segs[:-1]
    groups = [seg.split() for seg in segs]
    if len(groups) != 2 or any(len(g) != 4 for g in groups):
        sizes = ", ".join(str(len(g)) for g in groups) or "none"
        raise ValueError(f"expected two groups of 4 entries between `|`, found {len(groups)} ({sizes})")
    values, marks = [], []
    for tok in groups[0] + groups[1]:
        v, mk = entry(tok)
        values.append(v)
        marks.append(mk)
    return Line(id_, values, marks, n, d, stopped, where)


def checksum(line: Line) -> str | None:
    """A warning when the numbers' B - A is not the screen's d."""
    if line.d is None or line.stopped or line.id == "A20" or "x" in line.marks:
        return None
    a = [v for k, v in zip(PATTERN, line.values) if k == "A" and v is not None]
    b = [v for k, v in zip(PATTERN, line.values) if k == "B" and v is not None]
    if not a or not b:
        return None
    line.check = stats.mean(b) - stats.mean(a)
    if abs(line.check - line.d) > CHECK_TOLERANCE:
        return (f"{line.where}: {line.id}: the numbers give B - A = {line.check:+.2f} but the screen's d is "
                f"{line.d:+.1f}: a likely typo in this line")
    return None


def baseline_values(line: str) -> list[float | None]:
    body = re.sub(r"\(.*\)\s*$", "", line).split("|")[1:]
    out = []
    for seg in body:
        toks = seg.split()
        if len(toks) != 1:
            raise ValueError(f"expected one number per baseline group, found `{seg.strip()}`")
        out.append(entry(toks[0])[0])
    if len(out) != 2:
        raise ValueError(f"expected `baseline | start | end`, found {len(out)} groups")
    return out


def parse(text: str, name: str = "input") -> Session:
    s = Session(files=[name])
    errors: list[str] = []
    spread = False
    inspector = []
    for lineno, raw in enumerate(text.splitlines(), 1):
        where = f"{name}:{lineno}"
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        meta = META.match(line)
        low = line.lower()
        try:
            if meta:
                s.meta[meta.group(1).lower()] = meta.group(2).strip()
            elif any(w in low for w in TOP_LINE):
                continue
            elif INSPECTOR.match(line):
                inspector.append(line.split()[0].rstrip(":=|"))
            elif low.startswith("baseline"):
                spread = "spread" in low
                if not spread:
                    s.baselines.append((where, baseline_values(line)))
            elif "|" not in line and re.fullmatch(r"\(?\s*(spread[^|]*|means)\s*\)?", low):
                spread = low.strip("( )").startswith("spread")
            else:
                read_line(s, line, where, spread)
        except ValueError as e:
            errors.append(f"{where}: {e}\n    {raw.strip()}")
    if inspector:
        s.warnings.append(f"{name}: Inspector arrays ignored ({', '.join(sorted(set(inspector)))})")
    if errors:
        raise InputError(errors)
    return s


def read_line(s: Session, line: str, where: str, spread: bool) -> None:
    head = line.split("|")[0]
    m = ID_LIKE.search(head)
    if not m:
        count = sum(bool(NUMBER.match(t.replace("−", "-"))) for t in re.split(r"[\s|]+", line))
        if count >= 4:
            s.warnings.append(f"{where}: skipped (no experiment id): {line}")
        return
    id_ = KNOWN.get(m.group(1).lower())
    if id_ is None:
        raise ValueError(f"unknown experiment id `{m.group(1)}`{suggest(m.group(1))}")
    if "|" not in line:
        raise ValueError(f"{id_} has no numbers (write notes after a #)")
    parsed = experiment_line(id_, line, m, where)
    table = s.spreads if spread else s.lines
    if id_ in table:
        raise ValueError(f"{id_} appears twice in this file (also {table[id_].where})")
    table[id_] = parsed
    if not spread:
        warning = checksum(parsed)
        if warning:
            s.warnings.append(warning)


def same(a: Line, b: Line) -> bool:
    return a.values == b.values and a.marks == b.marks and a.stopped == b.stopped and a.n == b.n


def merge(sessions: list[Session]) -> Session:
    """One session from several files of a session cut short and resumed."""
    out = Session()
    errors = []
    for s in sessions:
        out.files += s.files
        out.warnings += s.warnings
        out.baselines += s.baselines
        for k, v in s.meta.items():
            out.meta.setdefault(k, v)
        for mine, theirs in ((s.lines, out.lines), (s.spreads, out.spreads)):
            for id_, line in mine.items():
                have = theirs.get(id_)
                if have is None:
                    theirs[id_] = line
                elif not same(have, line):
                    errors.append(f"{id_} is in {have.where} and {line.where} with different numbers: keep one "
                                  "(a resumed session shows the experiment it stopped in twice: delete the "
                                  "incomplete line)")
                else:
                    out.warnings.append(f"{id_}: the same line in {have.where} and {line.where}: read once")
    only = {sess for id_ in out.lines for sess in SESSIONS_OF[id_] if len(SESSIONS_OF[id_]) == 1}
    if len(only) > 1:
        errors.append("lines of both sessions (calibration and optimisations): decode each session on its own")
    if errors:
        raise InputError(errors)
    return out


# ------------------------------------------------------------ statistics


def pair_diffs(values: list[float | None]) -> list[float]:
    out = []
    for a, b in PAIRS:
        if b < len(values) and values[a] is not None and values[b] is not None:
            out.append(values[b] - values[a])
    return out


@dataclass
class Noise:
    diffs: dict[str, list[float]]
    pools: dict[str, stats.Pool | None]

    def block_sd(self, group: str) -> float | None:
        """s.d. of one block mean: the pooled s.d. of a pair difference / sqrt 2."""
        p = self.pools.get(group)
        return p.s / math.sqrt(2) if p and p.usable else None


def noise_of(lines: dict[str, Line]) -> Noise:
    live = {k: v for k, v in lines.items() if not v.stopped and k != "A20"}
    diffs = {k: pair_diffs(v.values) for k, v in live.items()}
    pools = {g: stats.pool([d for k, d in diffs.items() if GROUP[k] == g]) for g in ("loops", "bots")}
    return Noise(diffs, pools)


def estimate(combo: dict[str, float], nz: Noise) -> tuple[stats.Interval | None, str]:
    """Interval of sum(coef * mean pair difference) over `combo`, and why
    there is none."""
    ds = {k: nz.diffs.get(k) or [] for k in combo}
    if any(not d for d in ds.values()):
        return None, "no complete A/B pair"
    m = sum(c * stats.mean(ds[k]) for k, c in combo.items())
    pairs = min(len(d) for d in ds.values())
    pooled = None
    if all(nz.pools.get(GROUP[k]) and nz.pools[GROUP[k]].usable for k in combo):
        by_group: dict[str, float] = {}
        for k, c in combo.items():
            by_group[GROUP[k]] = by_group.get(GROUP[k], 0.0) + c * c / len(ds[k])
        parts = [(nz.pools[g].s ** 2 * w, nz.pools[g].df) for g, w in by_group.items()]
        var = sum(v for v, _ in parts)
        df = parts[0][1] if len(parts) == 1 else stats.welch_df(parts)
        pooled = stats.Interval(m, math.sqrt(var), df, "pooled", pairs)
    own = None
    if all(len(d) >= MIN_OWN_PAIRS for d in ds.values()):
        parts = [(c * c * stats.sd(ds[k]) ** 2 / len(ds[k]), len(ds[k]) - 1) for k, c in combo.items()]
        var = sum(v for v, _ in parts)
        df = parts[0][1] if len(parts) == 1 else stats.welch_df(parts)
        own = stats.Interval(m, math.sqrt(var), df, "own s", pairs)
    if pooled is None:
        if own is None:
            return None, "not enough pairs"
        return own, ""
    noisy = any(stats.sd(ds[k]) > stats.NOISY * nz.pools[GROUP[k]].s for k in combo if len(ds[k]) >= 2)
    if noisy and own is not None:
        wide = own if own.half > pooled.half else pooled
        return stats.Interval(wide.mean, wide.se, wide.df, f"{wide.how}, noisy", pairs), ""
    if noisy:
        return stats.Interval(m, pooled.se, pooled.df, "pooled, noisy", pairs), ""
    return pooled, ""


@dataclass
class Result:
    id: str
    est: stats.Interval | None
    a: float | None
    b: float | None
    n: float | None
    note: str
    why: str = ""
    holm: tuple[float, bool] | None = None


def means(values: list[float | None], kind: str) -> float | None:
    xs = [v for k, v in zip(PATTERN, values) if k == kind and v is not None]
    return stats.mean(xs) if xs else None


def combo_of(id_: str, nz: Noise) -> tuple[dict[str, float], str]:
    team = nz.diffs.get("X:team")
    if id_ in ("P:condition_check", "O3") and team:
        return {id_: 1.0, "X:team": -1.0 if id_ == "P:condition_check" else 1.0}, "corrected by X:team"
    return {id_: 1.0}, ""


def decode(s: Session) -> tuple[list[Result], Noise]:
    nz = noise_of(s.lines)
    results: list[Result] = []
    for k, line in s.lines.items():
        if line.stopped:
            results.append(Result(k, None, None, None, line.n, "STOPPED by the load guard", "stopped"))
            continue
        if k == "A20":
            continue
        combo, note = combo_of(k, nz)
        est, why = estimate(combo, nz)
        results.append(Result(k, est, means(line.values, "A"), means(line.values, "B"), line.n, note, why))
    family = {r.id: r.est.p for r in results if r.id in FAMILY and r.est}
    adjusted = stats.holm(family)
    for r in results:
        r.holm = adjusted.get(r.id)
    return results, nz


def family_size(results: list[Result]) -> int:
    return sum(1 for r in results if r.holm is not None)


# ------------------------------------------------------------ prices


def per_thousand(n: float | None) -> float | None:
    """Factor from a difference to a price: load per 1000 occurrences a second."""
    return None if not n else 1000 / (n * TICKS_PER_SECOND)


def price_id(key: str) -> str:
    return "P:entity_pair" if key == "entity_create" else f"P:{key}"


def price_combo(key: str, s: Session, nz: Noise, seen: tuple[str, ...] = ()) -> tuple[dict[str, float] | None, str]:
    """The price of `key` as a sum over experiments' differences: its own
    difference per 1000 a second, less the prices of the generic work its
    B adds over A."""
    id_ = price_id(key)
    line = s.lines.get(id_)
    k = per_thousand(line.n) if line and not line.stopped else None
    if not k or key in seen:
        return None, f"{id_} not measured"
    raw, _ = combo_of(id_, nz)
    combo = {e: c * k for e, c in raw.items()}
    for ref, count in BY_ID[id_].extra:
        sub, why = price_combo(ref, s, nz, seen + (key,))
        if sub is None:
            return None, f"its generic {ref} work needs {why.split()[0]}"
        for e, c in sub.items():
            combo[e] = combo.get(e, 0.0) - count * c
    return combo, ""


def prices(s: Session, nz: Noise) -> dict[str, tuple[stats.Interval | None, str]]:
    out = {}
    for key in PRICE_KEYS:
        if key == "entity_destroy" or price_id(key) not in s.lines:
            continue
        combo, why = price_combo(key, s, nz)
        out[key] = estimate(combo, nz) if combo else (None, why)
    return out


# ------------------------------------------------------------ verdicts


def fmt(e: stats.Interval | None, digits: int = 1) -> str:
    if e is None:
        return "no interval"
    return f"{e.mean:+.{digits}f} [{e.low:+.{digits}f}, {e.high:+.{digits}f}]"


def verdict(r: Result, m: int) -> str:
    e = r.est
    if e is None:
        return f"not measured ({r.why})" if r.why != "stopped" else "not measured"
    if r.holm is None:
        if r.id.startswith("P:"):
            return "price shown" if e.significant else \
                f"below the noise (smallest detectable {e.mde():.1f}): repeat with more repetitions"
        return "difference shown" if e.significant else "no difference shown"
    sig = r.holm[1]
    small = f"smallest detectable after adjustment: {e.mde(stats.ALPHA / m):.1f}"
    if r.id.startswith("O"):
        if sig:
            return (f"B saves {-e.mean:.1f} load ({-e.high:.1f} to {-e.low:.1f})" if e.mean < 0
                    else "B costs more than A")
        return f"no saving shown after adjustment ({small})"
    if r.id == "S12":
        if sig:
            return "conditions stop at the first false one" if e.mean > 0 else "B below A: not expected"
        return f"no sign of stopping at the first false condition ({small})"
    if r.id in ("A18", "A19s", "A19n"):
        what = {"A18": "never written", "A19s": "written with the same value every tick",
                "A19n": "written with a new value every tick"}[r.id]
        if sig:
            return f"a condition on a global {what} is re-checked: it costs load" if e.mean > 0 else \
                "B below A: not expected"
        return f"no load shown from a condition on a global {what} ({small})"
    return "difference shown" if sig else f"no difference shown ({small})"


# ------------------------------------------------------------ output


def row(line: Line) -> str:
    vals = ["-" if mk == "-" else "x" if mk == "x" else f"{v:g}" for v, mk in zip(line.values, line.marks)]
    n = f" n={line.n:g}" if line.n is not None else ""
    d = "STOPPED" if line.stopped else ("-" if line.d is None else f"{line.d:g}")
    check = ""
    if line.check is not None:
        check = " ok" if abs(line.check - (line.d or 0)) <= CHECK_TOLERANCE else " TYPO?"
    return (f"{line.id}{n} | {' '.join(vals[:4])} | {' '.join(vals[4:])} | d {d}{check}"
            f"   [{line.where}]")


def readback(s: Session) -> str:
    out = ["Read from the input (compare with the screenshots):"]
    out += [f"  {row(v)}" for v in s.lines.values()]
    if s.spreads:
        out.append("  spread view:")
        out += [f"  {row(v)}" for v in s.spreads.values()]
    for where, b in s.baselines:
        out.append("  baseline | " + " | ".join("-" if v is None else f"{v:g}" for v in b) + f"   [{where}]")
    return "\n".join(out) + "\n"


def flagged_blocks(s: Session) -> list[str]:
    """Blocks marked x, and blocks whose spread is over 3 times the
    session's median spread (flagged, kept)."""
    out = []
    for id_, line in s.lines.items():
        for j, mk in enumerate(line.marks):
            if mk == "x":
                out.append(f"{id_} block {j + 1} ({PATTERN[j]}): marked disturbed, its pair left out")
    spreads = [v for k, line in s.spreads.items() if k != "A20" for v in line.values if v is not None]
    if spreads:
        med = sorted(spreads)[len(spreads) // 2] if len(spreads) % 2 else \
            sum(sorted(spreads)[len(spreads) // 2 - 1:len(spreads) // 2 + 1]) / 2
        for id_, line in s.spreads.items():
            if id_ == "A20":
                continue
            for j, v in enumerate(line.values):
                if v is not None and med > 0 and v > SPREAD_FLAG * med:
                    out.append(f"{id_} block {j + 1} ({PATTERN[j]}): spread {v:g} over {SPREAD_FLAG:g} x the "
                               f"median {med:g}: flagged, kept")
    return out


def markdown(s: Session, results: list[Result], nz: Noise) -> str:
    m = family_size(results)
    out = []
    if s.meta:
        out += [", ".join(f"{k}: {v}" for k, v in s.meta.items()), ""]
    if len(s.files) > 1:
        out += ["Sources: " + "; ".join(f"{id_} from {line.where.rsplit(':', 1)[0]}"
                                         for id_, line in s.lines.items()), ""]
    out += ["| id | A mean | B mean | B - A [95%] | pairs | interval | p | Holm p | verdict |",
            "|---|---:|---:|---|---:|---|---:|---:|---|"]
    for r in results:
        a = f"{r.a:.1f}" if r.a is not None else ""
        b = f"{r.b:.1f}" if r.b is not None else ""
        pairs = r.est.pairs if r.est else 0
        how = f"{r.est.how}, df {r.est.df:.0f}" if r.est else r.why
        p = f"{r.est.p:.3f}" if r.est else ""
        hp = f"{r.holm[0]:.3f}" if r.holm else ""
        note = f" ({r.note})" if r.note else ""
        out.append(f"| {r.id} | {a} | {b} | {fmt(r.est)} | {pairs} | {how} | {p} | {hp} | {verdict(r, m)}{note} |")
    if m:
        out += ["", f"Holm-Bonferroni over {m} hypotheses ({', '.join(r.id for r in results if r.holm)}); "
                "the P: prices are estimates with plain 95% intervals."]
    out += price_table(s, nz)
    out.append("")
    for g in ("loops", "bots"):
        sd = nz.block_sd(g)
        out.append(f"Noise, {g} (s.d. of a block mean): {sd:.2f}" if sd else
                   f"Noise, {g}: not enough pairs to estimate")
    for where, b in s.baselines:
        text = " to ".join("-" if v is None else f"{v:.1f}" for v in b)
        drift = f", drift {b[1] - b[0]:+.1f}" if None not in b else ""
        out.append(f"Baseline (harness only), start to end: {text}{drift} [{where}]")
    out += conditions_note({r.id: r for r in results})
    if "A20" in s.lines:
        out += ["", "A20 (how often a condition sees a moving player):", *(f"* {x}" for x in a20(s.lines["A20"]))]
    flags = flagged_blocks(s)
    if flags:
        out += ["", "Blocks to look at (your x marks, and spreads over 3 x the median):", *(f"* {f}" for f in flags)]
    if s.warnings:
        out += ["", "Warnings:", *(f"* {w}" for w in s.warnings)]
    return "\n".join(out) + "\n"


def price_table(s: Session, nz: Noise) -> list[str]:
    ps = prices(s, nz)
    if not ps:
        return []
    out = ["", "| price | per 1000 a second [95%] | generic work taken off | verdict |", "|---|---|---|---|"]
    for key, (e, why) in ps.items():
        extra = ", ".join(f"{c:g} {ref}" for ref, c in BY_ID[price_id(key)].extra) or "none"
        v = why if e is None else ("price shown" if e.significant else "interval includes 0")
        out.append(f"| {key} | {fmt(e, 4)} | {extra} | {v} |")
    return out


def conditions_note(by_id: dict[str, Result]) -> list[str]:
    """A18/A19 per rule check next to P:condition_value's long condition."""
    cv = by_id.get("P:condition_value")
    rows = []
    if cv and cv.est and cv.n:
        rules = cv.n / (2 * TERMS - 2)
        per = cv.est.scaled(1000 / (rules * TICKS_PER_SECOND))
        rows.append(f"* P:condition_value: {fmt(per, 3)} per 1000 checks/s of the long condition, read every "
                    "tick (volatile input)")
    for k in ("A18", "A19s", "A19n"):
        r = by_id.get(k)
        if r and r.est:
            per = r.est.scaled(1000 / (A18_RULES * TICKS_PER_SECOND))
            rows.append(f"* {k}: {fmt(per, 3)} per 1000 rule-ticks/s")
    if rows:
        rows = ["", "Conditions (A18 to A19 against a condition that must be read every tick; "
                "the gated A sides rely on S12, conditions stopping at the first false one):", *rows]
    return rows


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


def toml_string(text: str) -> str:
    """A TOML basic string; control characters are refused."""
    bad = [c for c in text if ord(c) < 0x20 or ord(c) == 0x7F]
    if bad:
        raise ValueError(f"control character {bad[0]!r} in {text!r}")
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def prices_file(s: Session, nz: Noise, date: str, source: str) -> str:
    noise = nz.block_sd("loops")
    bots = nz.block_sd("bots")
    lines = ["# Written by verify/load/decode.py from an in-game session. Do not edit.", "version = 1",
             f"measured = {toml_string(date)}", f"source = {toml_string(source)}",
             f"noise = {noise or 0:.2f}            # s.d. of a block mean, in load units (experiments without bots)"]
    if bots:
        lines.append(f"# noise of the experiments with bots: {bots:.2f}")
    for where, b in s.baselines:
        if None not in b:
            lines.append(f"# baseline: {b[0]:.1f} to {b[1]:.1f}, drift {b[1] - b[0]:+.1f}")
    lines += ["[prices]", "# load per 1000 a second (Server Load Average), with a 95% interval;",
              "# a surcharge class is priced over the generic work it also counts"]
    ps = prices(s, nz)
    for key in PRICE_KEYS:
        if key == "entity_destroy" and "entity_create" in ps:
            lines.append("# entity_destroy: not measured apart; entity_create is a create and destroy pair")
            continue
        e, why = ps.get(key, (None, ""))
        if e is None:
            if why:
                lines.append(f"# {key}: not written: {why}")
            continue
        comment = "" if e.significant else "  # interval includes 0"
        if key == "entity_create":
            comment += "  # a Create HUD Text and Destroy HUD Text pair"
        lines.append(f"{key} = {{ price = {e.mean:.4f}, low = {e.low:.4f}, high = {e.high:.4f} }}{comment}")
    return "\n".join(lines) + "\n"


# ------------------------------------------------------------ comparing prices files


PRICE_LINE = re.compile(r"^\s*(\w+)\s*=\s*\{\s*price\s*=\s*([-\d.eE+]+)\s*,\s*low\s*=\s*([-\d.eE+]+)\s*,"
                        r"\s*high\s*=\s*([-\d.eE+]+)\s*\}")


def read_prices_file(path: Path) -> tuple[dict[str, tuple[float, float, float]], list[str]]:
    """({key: (price, low, high)}, header notes) of a prices file."""
    out, notes = {}, []
    for line in path.read_text(encoding="utf-8").splitlines():
        m = PRICE_LINE.match(line)
        if m:
            out[m.group(1)] = tuple(float(m.group(k)) for k in (2, 3, 4))
        elif re.match(r"\s*(measured|source|noise)\s*=", line) or line.startswith("# baseline"):
            notes.append(line.strip())
    return out, notes


def compare(a: Path, b: Path) -> str:
    """Per-key differences b - a of two prices files, with a combined 95%
    interval (each file's half-width taken as 1.96 standard errors, which
    overstates its error when its interval used t)."""
    pa, na = read_prices_file(a)
    pb, nb = read_prices_file(b)
    out = [f"{a}: " + "; ".join(na), f"{b}: " + "; ".join(nb), "",
           "| price | first | second | second - first [95%] | |", "|---|---|---|---|---|"]
    disagree = 0
    for key in [k for k in PRICE_KEYS if k in pa or k in pb]:
        if key not in pa or key not in pb:
            out.append(f"| {key} | {pa.get(key, ('-',))[0]} | {pb.get(key, ('-',))[0]} | in one file only | |")
            continue
        (xa, la, ha), (xb, lb, hb) = pa[key], pb[key]
        se = math.hypot((ha - la) / 2 / 1.96, (hb - lb) / 2 / 1.96)
        diff = xb - xa
        lo, hi = diff - 1.96 * se, diff + 1.96 * se
        flag = "DISAGREE" if lo > 0 or hi < 0 else "agree"
        disagree += flag == "DISAGREE"
        out.append(f"| {key} | {xa:.4f} | {xb:.4f} | {diff:+.4f} [{lo:+.4f}, {hi:+.4f}] | {flag} |")
    out += ["", f"{disagree} price(s) disagree: their difference's interval excludes 0."]
    return "\n".join(out) + "\n"


# ------------------------------------------------------------ wrap.py sessions

MIN_PASTES = 8


def decode_wrap(text: str) -> str:
    """Pastes of wrap.py in the order they ran (A B B A ...): one line each,
    `load v2 build A | m m m | m m m | block 6 of 6`. Each paste's mean is
    compared with its neighbour's; the interval is a t-interval with the
    pairs' own df. The pastes run on different servers, so this noise
    includes server-to-server variation: expect inconclusive results."""
    runs, errors = [], []
    for lineno, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = [p.strip() for p in line.split("|")]
        m = re.search(r"(?i)(?:^|build\s+)([AB])$", parts[0])
        if not m or len(parts) < 2:
            continue
        try:
            vals = []
            for seg in parts[1:]:
                if seg.lower().startswith("block"):
                    continue
                vals += [v for v, mk in map(entry, seg.split()) if v is not None]
        except ValueError as e:
            errors.append(f"line {lineno}: {e}\n    {line}")
            continue
        if vals:
            runs.append((m.group(1).upper(), stats.mean(vals)))
    if errors:
        raise InputError(errors)
    diffs = []
    for i in range(0, len(runs) - 1, 2):
        (k1, m1), (k2, m2) = runs[i], runs[i + 1]
        if {k1, k2} == {"A", "B"}:
            diffs.append(m2 - m1 if k1 == "A" else m1 - m2)
    head = f"{len(runs)} pastes, {len(diffs)} A/B pairs\n"
    if len(runs) < MIN_PASTES or len(diffs) < 4:
        return head + f"not enough pastes: {MIN_PASTES} (4 A/B pairs, A B B A A B B A) are needed\n"
    e = stats.Interval(stats.mean(diffs), stats.sd(diffs) / math.sqrt(len(diffs)), len(diffs) - 1, "own s",
                       len(diffs))
    verdict_ = ("B saves load" if e.high < 0 else "B costs more" if e.low > 0 else "no difference shown")
    return (head + f"B - A: {fmt(e)} (t, df {len(diffs) - 1})\n{verdict_}\n"
            "between-paste noise includes server-to-server variation: a null result is likely\n")


# ------------------------------------------------------------ command line


def read_inputs(paths: list[str]) -> Session:
    sessions, errors = [], []
    for p in paths:
        try:
            sessions.append(parse(Path(p).read_text(encoding="utf-8"), p))
        except InputError as e:
            errors += e.messages
    if errors:
        raise InputError(errors)
    return merge(sessions)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("inputs", nargs="*")
    ap.add_argument("--markdown")
    ap.add_argument("--prices")
    ap.add_argument("--date", help="required with --prices: the session's date, YYYY-MM-DD")
    ap.add_argument("--source", help="required with --prices: game build, map, hero, region")
    ap.add_argument("--wrap", action="store_true")
    ap.add_argument("--compare", nargs=2, metavar=("FIRST", "SECOND"))
    args = ap.parse_args(argv)
    if args.compare:
        print(compare(Path(args.compare[0]), Path(args.compare[1])), end="")
        return 0
    if not args.inputs:
        ap.error("give the transcribed results (one file, or several for a resumed session)")
    if args.prices:
        if not args.date or not args.source:
            ap.error("--prices needs --date and --source")
        try:
            datetime.date.fromisoformat(args.date)
            toml_string(args.source)
        except ValueError as e:
            ap.error(f"--date/--source: {e}")
    try:
        if args.wrap:
            if len(args.inputs) != 1:
                ap.error("--wrap reads one file")
            print(decode_wrap(Path(args.inputs[0]).read_text(encoding="utf-8")), end="")
            return 0
        s = read_inputs(args.inputs)
    except InputError as e:
        print("decode.py: the input has errors; nothing was decoded:", file=sys.stderr)
        for msg in e.messages:
            print(f"  {msg}", file=sys.stderr)
        return 1
    if not s.lines:
        print("decode.py: no experiment lines (they start with an id such as P:raycast, A18, S12 or O2)",
              file=sys.stderr)
        return 1
    print(readback(s))
    results, nz = decode(s)
    md = markdown(s, results, nz)
    print(md, end="")
    if args.markdown:
        Path(args.markdown).write_text(md, encoding="utf-8")
    if args.prices:
        if not any(r.id.startswith("P:") for r in results):
            print("decode.py: no P: lines: no prices to write", file=sys.stderr)
            return 1
        Path(args.prices).write_text(prices_file(s, nz, args.date, args.source), encoding="utf-8", newline="\n")
        print(f"wrote {args.prices}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
