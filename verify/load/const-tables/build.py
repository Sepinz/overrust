"""The const-tables server-load A/B (Phase II B6): pastes, run order and
decoding.

    python verify/load/const-tables/build.py pastes LIST OUTDIR [--pairs 4] [--blocks 4] [--block 20] [--bots 4]
    python verify/load/const-tables/build.py decode RESULTS [MANIFEST]

`pastes` reads LIST (one program path per line; `#` starts a comment),
compiles each program for every goal (size, balanced, speed) without and
with `--experimental const-tables`, and keeps the goals where the flag
changes the output. Goals whose two outputs are the same as another
goal's are one unit, so a program gives one unit when the flag's output
is the same for every goal, and more when it differs between goals. Each
unit's A (flag off) and B (flag on) are wrapped by wrap.py with the tag
U<n>, the same dummy bots and the same lobby settings, and written to
OUTDIR/pastes/U<n>-A.ow and U<n>-B.ow, with OUTDIR/manifest.tsv (hashes,
goals, sizes) and OUTDIR/order.txt (the run order: per unit A B B A,
repeated `--pairs` / 2 times; the units of `--first-goal`, size by
default, first).

The program text is never printed: corpus programs and everything
compiled from them stay in OUTDIR, outside the repository (licences), and
the manifest holds only hashes and sizes. A program without a settings
block gets the harness's lobby settings (wtext.settings), as the
manifest says, because the game offers the import only for a paste with
one.

`decode` reads the screen lines of a sitting (`U3 load v2 build A | ...`,
in the order they ran, units in any order; a rerun's lines after the
first 8 of its unit, so they pool), splits them by tag and writes one
table row per unit: B - A with the 95% t-interval over the unit's own
pairs, its class (`classify`) against delta = 1% of the unit's A load,
and the start-up check: B's mean warm-up peak may exceed A's by no more
than the spread of A's, and a server the game closed with B fails the
unit. A paste the game closed is transcribed `U3 load v2 build B | closed`.
"""

from __future__ import annotations

import argparse
import hashlib
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

HERE = Path(__file__).resolve().parent
LOAD = HERE.parent
sys.path.insert(0, str(LOAD))

import decode  # noqa: E402
import stats  # noqa: E402
from parse import entry  # noqa: E402
import wrap  # noqa: E402
from wtext import settings  # noqa: E402

GOALS = ("size", "balanced", "speed")
FLAG = ["--experimental", "const-tables"]
PATTERN = "ABBA"
TAG = re.compile(r"^\s*(U\d+)\s+load v2 build\b")


@dataclass(frozen=True)
class Unit:
    tag: str
    source: str  # sha256 of the program file
    goals: tuple[str, ...]
    a: str  # output text without the flag
    b: str  # output text with it


def sha(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def units_of(source: str, outputs: dict[str, tuple[str, str]], first: int) -> list[Unit]:
    """The units of one program: its goals grouped by their (A, B) pair,
    without the goals where the flag changes nothing. Tags count from
    `first`."""
    groups: dict[tuple[str, str], list[str]] = {}
    for goal in GOALS:
        if goal not in outputs:
            continue
        a, b = outputs[goal]
        if a == b:
            continue
        groups.setdefault((a, b), []).append(goal)
    return [Unit(f"U{first + i}", source, tuple(goals), a, b) for i, ((a, b), goals) in enumerate(groups.items())]


def order(tags: list[str], pairs: int) -> list[str]:
    """Pastes in the order they run: each unit's A B B A, `pairs` / 2
    times, unit after unit (each unit's pairs are its own)."""
    if pairs < 4 or pairs % 2:
        raise ValueError("pairs is an even number, at least 4 (decode.py needs 4 A/B pairs)")
    return [f"{t}-{k}" for t in tags for _ in range(pairs // 2) for k in PATTERN]


def order_file(units: list[Unit], pairs: int, first_goal: str) -> str:
    """The run order: the units that measure `first_goal` (priority 1),
    then the others (priority 2), each unit's pastes together."""
    one = [u.tag for u in units if first_goal in u.goals]
    two = [u.tag for u in units if first_goal not in u.goals]
    out = [f"# priority 1: the units of goal {first_goal}"] + (order(one, pairs) if one else [])
    if two:
        out += ["# priority 2: the other goals"] + order(two, pairs)
    return "\n".join(out) + "\n"


def free_for_all(text: str) -> bool:
    """Whether the lobby settings enable only free-for-all modes: dummy
    bots are then made in All Teams, otherwise in Team 1 and Team 2."""
    m = re.search(r"^\tmodes\n\t\{\n(.*?)^\t\}\n", text, re.MULTILINE | re.DOTALL)
    if not m:
        return False
    names = [s.strip() for s in m.group(1).splitlines() if s.startswith("\t\t") and not s.startswith("\t\t\t")]
    enabled = [n for n in names if n not in ("{", "}", "General") and not n.startswith("disabled")]
    return bool(enabled) and all(n == "Deathmatch" for n in enabled)


def with_settings(text: str) -> tuple[str, bool]:
    if re.match(r"\s*settings\b", text):
        return text, False
    return settings("OverRust const-tables load A/B") + "\n" + text, True


def split_by_tag(text: str) -> dict[str, str]:
    out: dict[str, list[str]] = {}
    for raw in text.splitlines():
        m = TAG.match(raw)
        if m:
            out.setdefault(m.group(1), []).append(raw.strip())
    return {t: "\n".join(lines) + "\n" for t, lines in out.items()}


# How A (flag off) and B (flag on) are compiled. "experimental": const-tables
# is opt-in, so B adds the flag. "default": const-tables is on by default
# under goal size, so A turns it off and B is the plain build.
MODES = {
    "experimental": ([], FLAG),
    "default": (["--no-opt=const-tables"], []),
}


def compile_one(exe: str, program: Path, goal: str, flag: bool, mode: str = "experimental") -> str:
    extra = MODES[mode][1 if flag else 0]
    args = [exe, "compile", str(program), "--goal", goal, *extra, "-o", "-"]
    r = subprocess.run(args, capture_output=True, text=True, encoding="utf-8")
    if r.returncode != 0:
        # The diagnostics name lines and rules, not the program's text.
        raise SystemExit(f"build.py: compiling {program.name} ({goal}, flag {'on' if flag else 'off'}) failed")
    return r.stdout.replace("\r\n", "\n")


def cmd_pastes(args) -> int:
    programs = [Path(s.split("#")[0].strip()) for s in Path(args.list).read_text(encoding="utf-8").splitlines()
                if s.split("#")[0].strip()]
    out = Path(args.outdir)
    (out / "pastes").mkdir(parents=True, exist_ok=True)
    units: list[Unit] = []
    rows = ["unit\tsource_sha256\tgoals\ta_sha256\tb_sha256\ta_bytes\tb_bytes\tbots\tsettings"]
    for program in programs:
        source = hashlib.sha256(program.read_bytes()).hexdigest()
        goals = [g for g in GOALS if g in args.goals.split(",")]
        outputs = {g: (compile_one(args.exe, program, g, False, args.mode),
                       compile_one(args.exe, program, g, True, args.mode))
                   for g in goals}
        found = units_of(source, outputs, args.start + len(units))
        if not found:
            print(f"{source[:12]}: the flag changes no goal's output; no unit")
        units += found
    for u in units:
        team = "ffa" if free_for_all(u.a) else "teams"
        added = False
        for label, text in (("A", u.a), ("B", u.b)):
            text, added = with_settings(text)
            body = wrap.wrap(text, label, args.blocks, args.block, args.warmup, u.tag, args.bots, team, peaks=True)
            (out / "pastes" / f"{u.tag}-{label}.ow").write_text(body, encoding="utf-8", newline="\n")
        rows.append(f"{u.tag}\t{u.source}\t{','.join(u.goals)}\t{sha(u.a)}\t{sha(u.b)}\t{len(u.a.encode())}\t"
                    f"{len(u.b.encode())}\t{args.bots} {team}\t{'added' if added else 'own'}")
    (out / "manifest.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8", newline="\n")
    text = order_file(units, args.pairs, args.first_goal)
    (out / "order.txt").write_text(text, encoding="utf-8", newline="\n")
    runs = [s for s in text.splitlines() if not s.startswith("#")]
    per = args.warmup + args.blocks * args.block + args.overhead
    print(f"{len(units)} units, {len(runs)} pastes, about {per} s each: about {len(runs) * per / 60:.0f} min")
    return 0


STATUS = re.compile(r"peak\s+(\S+)\s+start\s+(\S+)")
LABEL = re.compile(r"build\s+([AB])$")


@dataclass
class Result:
    tag: str
    pairs: int
    a_level: float
    delta: float
    diff: stats.Interval | None
    a_start: list[float]
    b_start: list[float]
    a_peak: list[float]
    b_peak: list[float]
    closures: list[str]
    startup_ok: bool
    cls: str


def classify(low: float, high: float, delta: float, pairs: int) -> str:
    """The user's classes (2026-12-10), delta 1% of the unit's A load, on
    the 95% t-interval of B - A."""
    if -delta <= low and high <= delta:
        # A real rise smaller than delta stays visible.
        return "neutral (rise < delta)" if low > 0 else "neutral"
    if low > 0:
        return "rise"
    if high <= delta:
        return "no rise"
    return "inconclusive after rerun: not demonstrated" if pairs >= 8 else "inconclusive: rerun 4 pairs"


def analyse(tag: str, text: str) -> Result:
    """One unit's pastes in the order they ran (A B B A ..., 8 or, after a
    rerun, 16). A paste the game closed is written `... build B | closed`."""
    runs: list[tuple[str, float | None, float | None, float | None]] = []
    closures: list[str] = []
    for raw in text.splitlines():
        parts = [s.strip() for s in raw.split("|")]
        m = LABEL.search(parts[0])
        if not m:
            continue
        label = m.group(1)
        if any("closed" in s.lower() for s in parts[1:]):
            closures.append(label)
            runs.append((label, None, None, None))
            continue
        vals, peak, start = [], None, None
        for seg in parts[1:]:
            if seg.lower().startswith("block"):
                s = STATUS.search(seg)
                if s:
                    peak, start = float(s.group(1)), float(s.group(2))
                continue
            vals += [v for v, _ in map(entry, seg.split()) if v is not None]
        runs.append((label, stats.mean(vals) if vals else None, peak, start))
    diffs = []
    for i in range(0, len(runs) - 1, 2):
        (k1, m1, _, _), (k2, m2, _, _) = runs[i], runs[i + 1]
        if {k1, k2} == {"A", "B"} and m1 is not None and m2 is not None:
            diffs.append(m2 - m1 if k1 == "A" else m1 - m2)
    a_means = [m for k, m, _, _ in runs if k == "A" and m is not None]
    a_level = stats.mean(a_means) if a_means else 0.0
    delta = 0.01 * a_level
    of = lambda k, i: [r[i] for r in runs if r[0] == k and r[i] is not None]  # noqa: E731
    a_start, b_start = of("A", 3), of("B", 3)
    startup_ok = "B" not in closures and bool(a_start) and bool(b_start) and (
        stats.mean(b_start) - stats.mean(a_start) <= max(a_start) - min(a_start))
    diff = None
    if len(diffs) >= 2:
        diff = stats.Interval(stats.mean(diffs), (stats.sd(diffs) or 0.0) / len(diffs) ** 0.5, len(diffs) - 1,
                              "own s", len(diffs))
    if "B" in closures:
        cls = "fails: B closed the server"
    elif diff is None:
        cls = "not enough pairs"
    else:
        cls = classify(diff.low, diff.high, delta, len(diffs))
    return Result(tag, len(diffs), a_level, delta, diff, a_start, b_start, of("A", 2), of("B", 2), closures,
                  startup_ok, cls)


def report(results: list[Result]) -> str:
    def nums(xs: list[float]) -> str:
        return " ".join(f"{x:.1f}" for x in xs) or "-"

    rows = ["| unit | pairs | A level | delta | B - A | 95% interval | class | A start | B start | startup | "
            "A peak | B peak |", "|" + "---|" * 12]
    for r in results:
        d = r.diff
        est = f"{d.mean:+.2f}" if d else "-"
        ci = f"[{d.low:+.2f}, {d.high:+.2f}] (df {d.df:g})" if d else "-"
        start = "ok" if r.startup_ok else "fails"
        rows.append(f"| {r.tag} | {r.pairs} | {r.a_level:.2f} | {r.delta:.2f} | {est} | {ci} | {r.cls} | "
                    f"{nums(r.a_start)} | {nums(r.b_start)} | {start} | {nums(r.a_peak)} | {nums(r.b_peak)} |")
    return "\n".join(rows) + "\n"


def cmd_decode(args) -> int:
    series = split_by_tag(Path(args.results).read_text(encoding="utf-8"))
    if not series:
        raise SystemExit("build.py: no `U<n> load v2 build` lines")
    tags = sorted(series, key=lambda t: int(t[1:]))
    print(report([analyse(t, series[t]) for t in tags]), end="")
    return 0


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("pastes")
    p.add_argument("list")
    p.add_argument("outdir")
    p.add_argument("--exe", default="overrust")
    p.add_argument("--pairs", type=int, default=4)
    p.add_argument("--blocks", type=int, default=4)
    p.add_argument("--block", type=int, default=20)
    p.add_argument("--warmup", type=int, default=30)
    p.add_argument("--bots", type=int, default=4)
    p.add_argument("--first-goal", default="size", choices=GOALS)
    p.add_argument("--goals", default=",".join(GOALS), help="comma-separated goals to compile")
    p.add_argument("--mode", default="experimental", choices=sorted(MODES),
                   help="experimental: B adds --experimental const-tables; "
                        "default: A adds --no-opt=const-tables, B is plain")
    p.add_argument("--start", type=int, default=1, help="number of the first unit tag")
    p.add_argument("--overhead", type=int, default=75, help="seconds to import, start and leave a paste")
    d = sub.add_parser("decode")
    d.add_argument("results")
    args = ap.parse_args(argv)
    return cmd_pastes(args) if args.cmd == "pastes" else cmd_decode(args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
