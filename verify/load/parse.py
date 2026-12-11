"""Reads the transcribed screen lines of a load-harness session for
decode.py.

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
calibration and the optimisations sessions separately. Load sitting 2 is
one session: its load2 lines are decoded together with the re-runs it
includes (experiments.LOAD2_RERUNS), whichever session those come from.

"""

from __future__ import annotations

import difflib
import re
from dataclasses import dataclass, field
from pathlib import Path

import stats
from experiments import EXPERIMENTS, LOAD2_RERUNS

PATTERN = "ABBAABBA"
CHECK_TOLERANCE = 0.15  # rounding of 8 shown means and of d: 0.05 + 0.05 + 0.05

BY_ID = {}
for _e in EXPERIMENTS:
    BY_ID.setdefault(_e.id, _e)
KNOWN = {k.lower(): k for k in BY_ID}
SESSIONS_OF: dict[str, set[str]] = {}
for _e in EXPERIMENTS:
    SESSIONS_OF.setdefault(_e.id, set()).add(_e.session)

ID_LIKE = re.compile(r"(?<![\w:])([PX]:[a-z_]+|L2:[a-z0-9_]+|[ASO]\d+[a-z]?)(?![\w:])", re.IGNORECASE)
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
    """The `n=` of an experiment line's head (any case: the HUD shows `N=`);
    anything else is an error."""
    if head[:m.start()].strip():
        raise ValueError(f"unexpected `{head[:m.start()].strip()}` before the id")
    rest = head[m.end():]
    n = None
    nm = re.search(r"\bn\s*=\s*(\S+)", rest, flags=re.IGNORECASE)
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
    only = {sess for id_ in out.lines for sess in sessions_of(id_, out.lines) if len(sessions_of(id_, out.lines)) == 1}
    if len(only) > 1:
        errors.append(f"lines of several sessions ({', '.join(sorted(only))}): decode each session on its own "
                      f"(load sitting 2 may include {', '.join(LOAD2_RERUNS)})")
    if errors:
        raise InputError(errors)
    return out




def sessions_of(id_: str, lines: dict) -> set[str]:
    """The sessions an experiment's line may belong to here: a re-run of
    load sitting 2 counts as load2 when load2 lines are present."""
    if id_ in LOAD2_RERUNS and any("load2" in SESSIONS_OF[k] for k in lines):
        return {"load2"}
    return SESSIONS_OF[id_]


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
