"""Tests of the load harness scripts (standard library only).

    python -m unittest discover -s verify/load -p "test_*.py"

The decoding data here is synthetic: generated with a known effect and
known noise, never presented as a measurement.
"""

from __future__ import annotations

import random
import re
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import decode  # noqa: E402
import gen  # noqa: E402
import wrap  # noqa: E402
from experiments import session  # noqa: E402
from harness import Options, plan, program  # noqa: E402

PATTERN = "ABBAABBA"


def synthetic_line(rng: random.Random, id_: str, effect: float, sd: float, n: int | None = None) -> str:
    """One screen line: block means with a linear drift, `effect` added to
    the B blocks and Gaussian noise of s.d. `sd`."""
    base = 20 + rng.uniform(-3, 3)
    drift = rng.uniform(-0.5, 0.5)
    vals = [base + drift * k + (effect if kind == "B" else 0) + rng.gauss(0, sd) for k, kind in enumerate(PATTERN)]
    shown = " ".join(f"{v:.1f}" for v in vals)
    size = f" n={n}" if n else ""
    return f"{id_}{size} | {shown} | d 0"


def synthetic_session(seed: int, effects: dict[str, float], sd: float, noise_only: int) -> str:
    rng = random.Random(seed)
    lines = ["date: 2026-01-01", "source: synthetic test data", "baseline | 13.0 | 13.4   (means)"]
    for id_, effect in effects.items():
        lines.append(synthetic_line(rng, id_, effect, sd, 100))
    for k in range(noise_only):
        lines.append(synthetic_line(rng, f"O{k + 20}", 0.0, sd))
    return "\n".join(lines) + "\n"


class DecodeStatistics(unittest.TestCase):
    def test_known_effect_is_recovered(self):
        text = synthetic_session(1, {"P:raycast": 8.0, "P:action": 5.0}, sd=1.5, noise_only=10)
        results, sd = decode.decode(decode.parse(text))
        by_id = {r.id: r for r in results}
        for id_, effect in (("P:raycast", 8.0), ("P:action", 5.0)):
            e = by_id[id_].diff
            self.assertTrue(e.low <= effect <= e.high, f"{id_}: {e}")
            self.assertTrue(e.significant, f"{id_}: {e}")
        self.assertAlmostEqual(sd, 1.5, delta=0.6)

    def test_noise_only_gives_intervals_around_zero(self):
        text = synthetic_session(2, {}, sd=2.0, noise_only=20)
        results, _ = decode.decode(decode.parse(text))
        covering = sum(r.diff.low <= 0 <= r.diff.high for r in results)
        self.assertGreaterEqual(covering, 17, [str(r.diff) for r in results])
        for r in results:
            self.assertLess(abs(r.diff.mean), 6.0)

    def test_price_is_per_thousand_a_second(self):
        text = synthetic_session(3, {"P:value": 10.0}, sd=0.5, noise_only=5)
        results, _ = decode.decode(decode.parse(text))
        r = next(r for r in results if r.id == "P:value")
        # 100 a tick = 6250 a second; 10 load / 6.25 thousand a second.
        self.assertAlmostEqual(decode.price_of(r).mean, r.diff.mean / 6.25, places=6)

    def test_team_control_is_subtracted(self):
        lines = [synthetic_line(random.Random(4), "P:condition_check", 12.0, 0.01, 544),
                 synthetic_line(random.Random(5), "X:team", 3.0, 0.01)]
        results, _ = decode.decode(decode.parse("\n".join(lines)))
        cc = next(r for r in results if r.id == "P:condition_check")
        self.assertAlmostEqual(cc.diff.mean, 9.0, delta=0.1)
        self.assertIn("X:team", cc.note)

    def test_deterministic(self):
        text = synthetic_session(6, {"O2": -6.0}, sd=1.0, noise_only=4)
        a = decode.markdown(decode.parse(text), *decode.decode(decode.parse(text)))
        b = decode.markdown(decode.parse(text), *decode.decode(decode.parse(text)))
        self.assertEqual(a, b)
        self.assertIn("B saves", a)


class DecodeParsing(unittest.TestCase):
    MESSY = """
    # transcribed from two screenshots
    OverRust load v2: calibration   P:raycast (6 of 19)   block 3 of 8: B
    baseline | 13.2 | 13.5   (means)
      p:Raycast  n = 160 |  23.4 30.2  31.0 25.1 | 24.0 29.9 30.5 24.7 | d 6.0 ~
    P:action n=1000 | 20.1 x 22.5 19.9 | 20.0 22.1 22.6 ? | d 2.3
    S12|21.0 26.9 27.1 20.8|21.2 27.0 26.6 21.4|d 5.9
    A18 | 20 20.5 - - | - - - - | d 0
    O3 n=544 | 30 25 | STOPPED
    A20 true/pos/uef/ray | 300 150 300 150 | 310 155 310 150 | d 0
    baseline | 1.1 | 1.2   (spread: max - min)
    P:raycast n=160 | 1 1 1 1 | 1 1 1 1 | d 0
    """

    def test_messy_input(self):
        s = decode.parse(self.MESSY)
        self.assertEqual(s.baseline, [13.2, 13.5])
        ray = s.lines["P:raycast"]
        self.assertEqual(ray.n, 160)
        self.assertEqual(ray.values, [23.4, 30.2, 31.0, 25.1, 24.0, 29.9, 30.5, 24.7])
        self.assertEqual(s.lines["P:action"].values[1], None)
        self.assertEqual(s.lines["P:action"].values[7], None)
        self.assertEqual(s.lines["S12"].values[0], 21.0)
        self.assertEqual(len(s.lines["A18"].values), 8)
        self.assertTrue(s.lines["O3"].stopped)
        self.assertEqual(s.lines["A20"].values[:4], [300, 150, 300, 150])
        self.assertEqual(s.spreads["P:raycast"].values, [1.0] * 8)

    def test_missing_blocks_drop_their_pairs(self):
        s = decode.parse(self.MESSY)
        self.assertEqual(len(decode.pair_diffs(s.lines["P:action"].values)), 2)
        self.assertEqual(decode.pair_diffs(s.lines["A18"].values), [0.5])

    def test_report_survives(self):
        s = decode.parse(self.MESSY)
        results, sd = decode.decode(s)
        md = decode.markdown(s, results, sd)
        self.assertIn("STOPPED", md)
        self.assertIn("A20", md)
        self.assertIn("Position Of 0.50", md)


class PricesFile(unittest.TestCase):
    def test_format_and_round_trip(self):
        text = synthetic_session(7, {"P:raycast": 8.0, "P:entity_pair": 4.0, "P:action": 0.0}, sd=1.0,
                                 noise_only=6)
        results, sd = decode.decode(decode.parse(text))
        out = decode.prices_file(results, sd, "2026-01-01", "synthetic")
        lines = out.splitlines()
        self.assertEqual(lines[0], "# Written by verify/load/decode.py from an in-game session. Do not edit.")
        self.assertEqual(lines[1:4], ["version = 1", 'measured = "2026-01-01"', 'source = "synthetic"'])
        self.assertRegex(lines[4], r"^noise = \d+\.\d\d            # s\.d\. of a block mean, in load units$")
        self.assertEqual(lines[5:7], ["[prices]", "# load per 1000 a second (Server Load Average), with a 95% interval"])
        self.assertRegex(out, r"(?m)^raycast = \{ price = [-\d.]+, low = [-\d.]+, high = [-\d.]+ \}$")
        self.assertRegex(out, r"(?m)^entity_create = ")
        self.assertNotRegex(out, r"(?m)^entity_destroy = ")
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "prices.toml"
            p.write_text(out, encoding="utf-8")
            noise, prices = gen.read_prices(p)
        self.assertAlmostEqual(noise, round(sd, 2))
        self.assertIn("raycast", prices)


class Generator(unittest.TestCase):
    def test_committed_pastes_are_current(self):
        self.assertEqual(gen.main(["--check"]), 0)

    def test_deterministic(self):
        exps = session("calibration")
        a = program(plan(exps, Options()), Options())
        b = program(plan(exps, Options()), Options())
        self.assertEqual(a, b)

    def test_subsets_and_resume(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "part.ow"
            gen.main(["--session", "calibration", "--only", "S12,P:raycast", "-o", str(out)])
            text = out.read_text(encoding="utf-8")
            self.assertIn('Custom String("P:raycast n=', text)
            self.assertIn('Custom String("S12")', text)
            self.assertNotIn("P:action", text)
            gen.main(["--session", "calibration", "--resume", "A18", "-o", str(out)])
            text = out.read_text(encoding="utf-8")
            self.assertNotIn("P:action", text)
            self.assertIn("A19n", text)

    def test_noise_rescales(self):
        quiet = plan(session("calibration"), Options(target=10))
        loud = plan(session("calibration"), Options(target=40))
        ray = [p.reps for p in quiet + loud if p.exp.id == "P:raycast"]
        self.assertLess(ray[0], ray[1])

    def test_workshop_limits(self):
        for name in ("calibration", "optimisations"):
            text = (HERE / f"{name}.ow").read_text(encoding="utf-8")
            for fmt in re.findall(r'Custom String\("([^"]*)"', text):
                self.assertLessEqual(len(fmt), 128, fmt)
                self.assertLessEqual(len(re.findall(r"\{\d\}", fmt)), 3, fmt)
            globals_ = re.search(r"global:\n(.*?)\n\}", text, re.DOTALL).group(1).splitlines()
            self.assertLessEqual(len(globals_), 128)


class Wrap(unittest.TestCase):
    PROGRAM = """variables
{
\tglobal:
\t\t0: score
\t\t1: B
}

rule("game")
{
\tevent
\t{
\t\tOngoing - Global;
\t}

\tactions
\t{
\t\tGlobal.score = Global.C + Global.olh_x;
\t}
}
"""

    def test_default_names(self):
        self.assertEqual([wrap.default_name(k) for k in (0, 25, 26, 51, 52, 127)], ["A", "Z", "AA", "AZ", "BA", "DX"])

    def test_free_slots_avoid_used_names(self):
        slots = wrap.free_slots(self.PROGRAM, 6)
        used = {s for s, _ in slots}
        self.assertNotIn(0, used)
        self.assertNotIn(1, used)
        self.assertNotIn(2, used)  # Global.C is slot 2's default name
        self.assertEqual(len(used), 6)

    def test_wrapped_program(self):
        out = wrap.wrap(self.PROGRAM, "B")
        self.assertTrue(out.startswith(self.PROGRAM.split("}\n")[0]))
        self.assertIn("load v2 build B", out)
        self.assertIn('rule("game")', out)
        self.assertIn("\t\t3: olh_m", out)
        self.assertNotIn("Subroutine", out)

    def test_decode_wrap(self):
        text = "A | 30 31 30\nB | 26 27 26\nB | 26 26 27\nA | 31 30 30\n"
        self.assertIn("B - A: -4", decode.decode_wrap(text))


if __name__ == "__main__":
    unittest.main()
