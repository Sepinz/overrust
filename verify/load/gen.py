"""Generates the pastes of load harness v2 (verify/load/).

Each session is one paste: `calibration.ow` (prices of constructs and how
the game evaluates conditions) and `optimisations.ow` (before and after
forms of the v0.9 passes). See experiments.py for what each experiment
compares and harness.py for how a session runs. verify/README.md
("Server-load sitting") says what to do in game.

Usage:
  python verify/load/gen.py                      write both sessions
  python verify/load/gen.py --list               experiments, sizes, lengths
  python verify/load/gen.py --check              fail if a written paste is out of date
  python verify/load/gen.py --session calibration --only P:raycast,S12 -o part.ow
  python verify/load/gen.py --session calibration --resume A18 -o rest.ow
  python verify/load/gen.py --prices prices.toml  rescale from a previous session

Options:
  --block S        seconds per block (default 20; 16 gives a shorter sitting)
  --noise X        s.d. of a block mean in load units (default 2.0, or the
                   prices file's); workloads aim at 10 times that
  --prices FILE    a prices file from decode.py: its noise, and its prices
                   instead of the first guesses
  --cap L          stop an experiment whose load passes L (default 180)
  --inspector on   leave Inspector recording on during the session (default
                   off: it is turned on at the end so the arrays can be read)
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from experiments import SESSIONS, session  # noqa: E402
from harness import Options, plan, program, seconds  # noqa: E402

DEFAULT_NOISE = 2.0
TARGET_TIMES_NOISE = 10


def sizing_price(price: float, low: float, high: float) -> float | None:
    """The price to size the next session by. A price whose interval
    includes 0 was below what its session could see (about the interval's
    half-width h): it is sized as if it were h / 2, or its estimate if that
    is smaller (but not below h / 10), which multiplies its occurrences by
    ten or more, so the next session repeats it more. A price below 0 is
    left to the first guess (None)."""
    if low > 0:
        return price
    if high < 0:
        return None
    half = (high - low) / 2
    return min(half / 2, max(price, half / 10))


def read_prices(path: Path) -> tuple[float | None, dict[str, float]]:
    """(noise, {key: price to size by}) of a prices file (see
    sizing_price)."""
    noise = None
    prices: dict[str, float] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        m = re.match(r"\s*noise\s*=\s*([-\d.eE+]+)", line)
        if m:
            noise = float(m.group(1))
        m = re.match(r"\s*(\w+)\s*=\s*\{\s*price\s*=\s*([-\d.eE+]+)\s*,\s*low\s*=\s*([-\d.eE+]+)\s*,"
                     r"\s*high\s*=\s*([-\d.eE+]+)", line)
        if m:
            sized = sizing_price(*(float(m.group(k)) for k in (2, 3, 4)))
            if sized is not None:
                prices[m.group(1)] = sized
    return noise, prices


def options(args: argparse.Namespace, name: str) -> Options:
    noise, prices = DEFAULT_NOISE, {}
    if args.prices:
        read_noise, prices = read_prices(Path(args.prices))
        noise = read_noise or noise
    if args.noise:
        noise = args.noise
    return Options(session=name, block=args.block, target=TARGET_TIMES_NOISE * noise, cap=args.cap,
                   inspector=args.inspector == "on", prices=prices)


def select(name: str, only: str | None, resume: str | None) -> list:
    exps = session(name)
    ids = [e.id for e in exps]
    if only:
        wanted = [s.strip() for s in only.split(",") if s.strip()]
        unknown = [w for w in wanted if w not in ids]
        if unknown:
            sys.exit(f"not in the {name} session: {', '.join(unknown)} (ids: {', '.join(ids)})")
        exps = [e for e in exps if e.id in wanted]
    if resume:
        if resume not in ids:
            sys.exit(f"not in the {name} session: {resume}")
        exps = exps[ids.index(resume):]
    return exps


def render(name: str, args: argparse.Namespace) -> tuple[str, list, Options]:
    opts = options(args, name)
    planned = plan(select(name, args.only, args.resume), opts)
    return program(planned, opts), planned, opts


def listing(args: argparse.Namespace) -> None:
    for name in SESSIONS:
        _, planned, opts = render(name, args)
        print(f"{name}: {len(planned)} experiments, about {seconds(planned, opts) / 60:.0f} min "
              f"(blocks of {opts.block} s, target {opts.target:g} load units)")
        for p in planned:
            expected = p.exp.prior * p.exp.per_tick(p.reps) * 62.5 / 1000
            size = f"n={p.exp.per_tick(p.reps):g}/tick, expect {expected:.1f}" if p.exp.prior else "fixed"
            print(f"  {p.exp.id:20} {size:28} {p.exp.what}")


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--session", choices=SESSIONS)
    ap.add_argument("--only")
    ap.add_argument("--resume")
    ap.add_argument("-o", "--output")
    ap.add_argument("--block", type=int, default=20)
    ap.add_argument("--noise", type=float)
    ap.add_argument("--prices")
    ap.add_argument("--cap", type=float, default=180.0)
    ap.add_argument("--inspector", choices=("on", "off"), default="off")
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    if args.block % 2 or args.block < 8:
        ap.error("--block must be an even number of seconds, at least 8")
    if args.list:
        listing(args)
        return 0
    names = [args.session] if args.session else list(SESSIONS)
    if (args.only or args.resume or args.output) and len(names) != 1:
        ap.error("--only, --resume and -o need --session")
    stale = []
    for name in names:
        text, planned, opts = render(name, args)
        out = Path(args.output) if args.output else HERE / f"{name}.ow"
        if args.check:
            have = out.read_text(encoding="utf-8").replace("\r\n", "\n") if out.exists() else ""
            if have != text:
                stale.append(out.name)
            continue
        out.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {out.name}: {len(planned)} experiments, about {seconds(planned, opts) / 60:.0f} min")
    if stale:
        print(f"out of date: {', '.join(stale)} (run python verify/load/gen.py)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
