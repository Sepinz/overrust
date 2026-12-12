"""Reads what `overrust cost` says about clipping, for scripts that compare
simulated work.

The simulator stops a run at the first tick that passes one of its caps
(the action cap, the provisional work budget, a call depth, memory
bounds; see docs/fidelity.md). The run's figures then cover only the ticks
that ran, so two builds that both clip can report identical work whatever
their real difference (two corpus programs gave exactly 2,584,000 actions
a second on both builds, while an older simulator saw -11.6%). A script that
compares work must not compare a clipped run: it refuses it, or marks the
row "clipped" and leaves the figure out.

`overrust cost` says so (a build of phase3/clip-report or later):
  * text: a `clipping: none` line, or one `WARNING: clipped in the NAME
    scenario: ...` line for each scenario clipped;
  * `--json`: a `clipped` object in each scenario (`clipped`, `ticks`,
    `by_cap`, `cap`, `limit`, `first_tick`, `ticks_run`, `ticks_requested`)
    and `clipped` at the top.
A build older than that says nothing, and that is not "not clipped": these
functions raise `OldBuild`.
"""

from __future__ import annotations

import re


class OldBuild(Exception):
    """The `overrust` build does not report clipping."""


def refuse_old(exe: str) -> SystemExit:
    return SystemExit(
        f"{exe}: this build does not say whether a run was clipped by a simulator cap "
        "(no `clipping:` line in `cost`); use a build of phase3/clip-report or later, "
        "or its figures cannot be trusted where a cap cut the run"
    )


_WARNING = re.compile(r"^WARNING: clipped(?: in the (\S+) scenario)?:", re.M)
_NONE = re.compile(r"^clipping: none$", re.M)
_COMPARE = re.compile(r"^.* was clipped in the (\S+) world by (\S+) at tick (\d+)", re.M)
_COMPARE_LINE = re.compile(r"^clipping: (none|clipped in .*)$", re.M)


def text_clips(stdout: str) -> list[str]:
    """The scenarios a `cost` text report says were clipped (empty: none).

    Raises OldBuild when the report says neither.
    """
    found = [m.group(1) or "" for m in _WARNING.finditer(stdout)]
    if found:
        return found
    if _NONE.search(stdout):
        return []
    raise OldBuild("no `clipping:` line")


def json_clips(report: dict) -> list[str]:
    """The scenarios a `cost --json` report says were clipped.

    Raises OldBuild when a scenario has no `clipped` object.
    """
    out = []
    for s in report.get("scenarios", []):
        k = s.get("clipped")
        if not isinstance(k, dict):
            raise OldBuild("a scenario has no `clipped` object")
        if k.get("clipped"):
            out.append(s.get("name", ""))
    return out


def compare_clips(stdout: str) -> list[tuple[str, str, int]]:
    """The (world, cap, tick) of each run `overrust compare` says a cap cut:
    it compared only the ticks before. Empty: none (or a build that does not say)."""
    return [(m.group(1), m.group(2), int(m.group(3))) for m in _COMPARE.finditer(stdout)]


def work_clipped(work: dict | None) -> bool:
    """Whether a stored work measurement (`{"clipped": [scenarios], ...}`, as
    the size-study scripts keep it) was clipped. `None`: not measured, so
    not clipped. Raises OldBuild for a measurement that does not say (a
    result file from before the build reported clipping)."""
    if work is None:
        return False
    if "clipped" not in work:
        raise OldBuild("the stored work has no `clipped` field")
    return bool(work["clipped"])


def compare_verdict(returncode: int, stdout: str) -> str:
    """What `overrust compare` found, with clipping told apart: `same`,
    `clipped` (no difference, but a simulator cap cut a run short, so only
    the ticks before the cut or the stop were compared: not "same"),
    `different` (a difference is a difference, clipped or not) or `error`.

    Raises OldBuild when a verdict of 0 or 1 has no `clipping:` line."""
    if returncode not in (0, 1):
        return "error"
    m = _COMPARE_LINE.search(stdout)
    if not m:
        raise OldBuild("no `clipping:` line in the compare output")
    if returncode == 1:
        return "different"
    return "same" if m.group(1) == "none" else "clipped"


def mark(before: list[str], after: list[str]) -> dict:
    """The `clipped` field of a result row that compares two runs."""
    return {"before": sorted(set(before)), "after": sorted(set(after))}


def is_clipped(marks: dict) -> bool:
    return bool(marks["before"] or marks["after"])
