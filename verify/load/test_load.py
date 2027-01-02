"""Tests of the load harness scripts (standard library only).

    python -m unittest discover -s verify/load -p "test_*.py"

The decoding data here is synthetic: generated with a known effect and
known noise, never presented as a measurement.
"""

from __future__ import annotations

import contextlib
import io
import math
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
import probe  # noqa: E402
import refit  # noqa: E402
import stats  # noqa: E402
import wrap  # noqa: E402
from experiments import LOAD2, LOAD2_RERUNS, SESSIONS, session  # noqa: E402
from harness import Options, plan, program  # noqa: E402

PATTERN = "ABBAABBA"
LOOPS = ["P:action", "P:value", "P:custom_string", "P:call_subroutine", "P:start_rule", "P:raycast",
         "P:array_element", "P:entity_pair", "P:condition_value", "A18", "A19s", "A19n", "S12"]
BOTS = ["X:team", "P:condition_check", "S13", "S14"]


def synthetic_values(rng: random.Random, effect: float, sd: float) -> list[float]:
    """Block means with a linear drift, `effect` added to the B blocks and
    Gaussian noise of s.d. `sd`, rounded as the screen shows them."""
    base = 20 + rng.uniform(-3, 3)
    drift = rng.uniform(-0.5, 0.5)
    return [round(base + drift * k + (effect if kind == "B" else 0) + rng.gauss(0, sd), 1)
            for k, kind in enumerate(PATTERN)]


def screen_line(id_: str, vals: list[float], n: int | None = 100) -> str:
    a = [v for k, v in zip(PATTERN, vals) if k == "A"]
    b = [v for k, v in zip(PATTERN, vals) if k == "B"]
    d = round(sum(b) / 4 - sum(a) / 4, 1)
    size = f" n={n}" if n else ""
    return (f"{id_}{size} | {' '.join(f'{v:g}' for v in vals[:4])} | {' '.join(f'{v:g}' for v in vals[4:])} "
            f"| d {d:g}")


def synthetic_session(seed: int, effects: dict[str, float], sd: float, sds: dict[str, float] | None = None,
                      ids: list[str] | None = None) -> str:
    rng = random.Random(seed)
    lines = ["date: 2026-01-01", "source: synthetic test data", "baseline | 13.0 | 13.4   (means)"]
    for id_ in ids or LOOPS + BOTS:
        lines.append(screen_line(id_, synthetic_values(rng, effects.get(id_, 0.0), (sds or {}).get(id_, sd))))
    return "\n".join(lines) + "\n"


def run(text: str):
    s = decode.parse(text)
    results, nz = decode.decode(s)
    return s, {r.id: r for r in results}, nz


class TDistribution(unittest.TestCase):
    def test_quantiles_match_the_table(self):
        for df, t in ((1, 12.7062), (2, 4.3027), (3, 3.1824), (6, 2.4469), (12, 2.1788), (30, 2.0423),
                      (1000, 1.9623)):
            self.assertAlmostEqual(stats.t_quantile(0.975, df), t, places=3)
        self.assertAlmostEqual(stats.t_quantile(0.80, 3), 0.9785, places=3)
        self.assertAlmostEqual(stats.t_cdf(0, 5), 0.5)
        self.assertAlmostEqual(stats.t_quantile(0.025, 4), -stats.t_quantile(0.975, 4))

    def test_holm(self):
        out = stats.holm({"a": 0.01, "b": 0.04, "c": 0.03, "d": 0.005})
        self.assertEqual(out["d"], (0.02, True))
        self.assertEqual(out["a"], (0.03, True))
        self.assertFalse(out["c"][1])  # 0.03 > 0.05 / 2
        self.assertFalse(out["b"][1])  # Holm stops at the first acceptance
        self.assertAlmostEqual(out["c"][0], 0.06)
        self.assertAlmostEqual(out["b"][0], 0.06)  # adjusted p-values never decrease


class DecodeStatistics(unittest.TestCase):
    def test_known_effect_is_recovered(self):
        _, by_id, nz = run(synthetic_session(1, {"P:raycast": 8.0, "P:action": 5.0}, sd=1.5))
        for id_, effect in (("P:raycast", 8.0), ("P:action", 5.0)):
            e = by_id[id_].est
            self.assertTrue(e.low <= effect <= e.high, f"{id_}: {e}")
            self.assertTrue(e.significant, f"{id_}: {e}")
            self.assertEqual(e.how, "pooled")
        self.assertAlmostEqual(nz.block_sd("loops"), 1.5, delta=0.6)

    def test_interval_coverage_and_false_positives(self):
        """t-intervals cover the true effect about 95% of the time, with
        equal noise and with experiments with bots three times noisier."""
        for sds in (None, {k: 6.0 for k in BOTS}):
            covered = total = 0
            for seed in range(120):
                text = synthetic_session(seed, {"S12": 4.0}, sd=2.0, sds=sds)
                _, by_id, _ = run(text)
                for id_, r in by_id.items():
                    truth = 4.0 if id_ == "S12" else 0.0
                    total += 1
                    covered += r.est.low <= truth <= r.est.high
            self.assertGreater(covered / total, 0.92, sds)
            self.assertLess(covered / total, 0.98, sds)

    def test_noisy_experiment_uses_the_wider_interval(self):
        text = synthetic_session(3, {}, sd=1.0, sds={"S12": 8.0})
        _, by_id, _ = run(text)
        e = by_id["S12"].est
        self.assertIn("noisy", e.how)
        self.assertEqual(e.df, 3)

    def test_small_pool_gives_no_pooled_interval(self):
        _, by_id, _ = run(synthetic_session(4, {}, sd=1.0, ids=["P:raycast"]))
        self.assertEqual(by_id["P:raycast"].est.how, "own s")
        text = "A18 | 20 21 - - | - - - - | d 1\n"
        _, by_id, _ = run(text)
        self.assertIsNone(by_id["A18"].est)
        self.assertEqual(by_id["A18"].why, "not enough pairs")

    def test_team_control_is_subtracted(self):
        rng = random.Random(5)
        text = "\n".join([screen_line("P:condition_check", synthetic_values(rng, 12.0, 0.01), 544),
                          screen_line("X:team", synthetic_values(rng, 3.0, 0.01), None),
                          screen_line("S13", synthetic_values(rng, 0.0, 0.01), None)])
        _, by_id, _ = run(text)
        cc = by_id["P:condition_check"]
        self.assertAlmostEqual(cc.est.mean, 9.0, delta=0.1)
        self.assertIn("X:team", cc.note)

    def test_holm_adjusts_the_family_only(self):
        text = synthetic_session(6, {"S12": 6.0, "P:raycast": 6.0}, sd=1.0)
        s, by_id, nz = run(text)
        self.assertIsNotNone(by_id["S12"].holm)
        self.assertIsNone(by_id["P:raycast"].holm)
        self.assertTrue(by_id["S12"].holm[1])
        self.assertGreaterEqual(by_id["A18"].holm[0], by_id["A18"].est.p)
        md = decode.markdown(s, list(by_id.values()), nz)
        self.assertIn("conditions stop at the first false one", md)
        self.assertIn("Holm-Bonferroni over 6 hypotheses", md)
        self.assertRegex(md, r"A18 .*smallest detectable after adjustment: \d")

    def test_deterministic(self):
        text = synthetic_session(7, {"P:value": 3.0}, sd=1.0)
        a = decode.markdown(*run(text)[0:1], *decode.decode(decode.parse(text)))
        b = decode.markdown(*run(text)[0:1], *decode.decode(decode.parse(text)))
        self.assertEqual(a, b)


class Prices(unittest.TestCase):
    def test_price_is_per_thousand_a_second(self):
        s, by_id, nz = run(synthetic_session(8, {"P:value": 10.0}, sd=0.5))
        price, _ = decode.prices(s, nz)["value"]
        # 100 a tick = 6250 a second; 10 load / 6.25 thousand a second.
        self.assertAlmostEqual(price.mean, by_id["P:value"].est.mean / 6.25, places=6)

    def test_generic_work_is_taken_off(self):
        """P:raycast's B adds five values over A; P:action's one value."""
        s, by_id, nz = run(synthetic_session(9, {"P:value": 4.0, "P:raycast": 9.0, "P:action": 6.0}, sd=0.5))
        ps = decode.prices(s, nz)
        value = ps["value"][0].mean
        raw = by_id["P:raycast"].est.mean / 6.25
        self.assertAlmostEqual(ps["raycast"][0].mean, raw - 5 * value, places=6)
        action = by_id["P:action"].est.mean / 6.25 - value
        self.assertAlmostEqual(ps["action"][0].mean, action, places=6)
        # A sum of two differences is less certain than either.
        self.assertGreater(ps["raycast"][0].se, by_id["P:raycast"].est.se / 6.25)

    def test_correction_needs_the_value_price(self):
        s, _, nz = run(synthetic_session(10, {"P:raycast": 9.0}, sd=0.5, ids=LOOPS[5:]))
        price, why = decode.prices(s, nz)["raycast"]
        self.assertIsNone(price)
        self.assertIn("P:value", why)
        self.assertIn("# raycast: not written", decode.prices_file(s, nz, "2026-01-01", "x"))

    def test_condition_value_has_an_interval(self):
        s, by_id, nz = run(synthetic_session(11, {"P:condition_value": 5.0}, sd=0.5))
        md = decode.markdown(s, list(by_id.values()), nz)
        self.assertRegex(md, r"P:condition_value: \+[\d.]+ \[\+[\d.]+, \+[\d.]+\] per 1000 checks")

    def test_format_and_round_trip(self):
        s, _, nz = run(synthetic_session(12, {"P:raycast": 8.0, "P:entity_pair": 9.0, "P:value": 0.2,
                                              "P:action": 2.0, "P:custom_string": 3.0}, sd=0.2))
        out = decode.prices_file(s, nz, "2026-01-01", "synthetic")
        lines = out.splitlines()
        self.assertEqual(lines[0], "# Written by verify/load/decode.py from an in-game session. Do not edit.")
        self.assertEqual(lines[1:4], ["version = 1", 'measured = "2026-01-01"', 'source = "synthetic"'])
        self.assertRegex(lines[4], r"^noise = \d+\.\d\d ")
        self.assertIn("# baseline: 13.0 to 13.4, drift +0.4", out)
        self.assertRegex(out, r"(?m)^raycast = \{ price = [-\d.]+, low = [-\d.]+, high = [-\d.]+ \}")
        self.assertRegex(out, r"(?m)^entity_create = ")
        self.assertNotRegex(out, r"(?m)^entity_destroy = ")
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "prices.toml"
            p.write_text(out, encoding="utf-8")
            noise, prices = gen.read_prices(p)
        self.assertAlmostEqual(noise, round(nz.block_sd("loops"), 2))
        self.assertIn("raycast", prices)

    def test_strings_are_toml_basic_strings(self):
        s, _, nz = run(synthetic_session(13, {"P:value": 4.0}, sd=1.0))
        source = r'session C:\temp\run1 build\new "quoted"'
        out = decode.prices_file(s, nz, "2026-01-01", source)
        self.assertIn(r'source = "session C:\\temp\\run1 build\\new \"quoted\""', out)
        try:
            import tomllib
        except ImportError:
            return
        data = tomllib.loads(out)
        self.assertEqual(data["source"], source)
        self.assertEqual(data["measured"], "2026-01-01")
        for bad in ("line\nbreak", "tab\there", "bell\x07"):
            with self.assertRaises(ValueError):
                decode.prices_file(s, nz, "2026-01-01", bad)
            with self.assertRaises(ValueError):
                decode.prices_file(s, nz, bad, "x")

    def test_prices_needs_date_and_source(self):
        with tempfile.TemporaryDirectory() as d:
            inp = Path(d) / "r.txt"
            inp.write_text(synthetic_session(14, {"P:value": 4.0}, sd=1.0), encoding="utf-8")
            for extra in (["--date", "2026-01-01"], ["--source", "x"]):
                with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
                    decode.main([str(inp), "--prices", str(Path(d) / "p.toml"), *extra])

    def test_non_significant_price_raises_reps(self):
        """A price whose interval includes 0 sizes the next session larger
        than its point estimate or its upper end would."""
        exp = next(e for e in session("calibration") if e.id == "P:custom_string")
        self.assertIsNone(gen.sizing_price(-0.5, -0.9, -0.1))
        sized = gen.sizing_price(0.3, -0.4, 1.0)
        self.assertLessEqual(sized, 0.3)
        self.assertAlmostEqual(gen.sizing_price(0.01, -0.69, 0.71), 0.07)  # not below h / 10
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "prices.toml"
            p.write_text("version = 1\nnoise = 2.00\n[prices]\n"
                         "custom_string = { price = 0.3000, low = -0.4000, high = 1.0000 }\n"
                         "raycast = { price = 0.5000, low = 0.2000, high = 0.8000 }\n", encoding="utf-8")
            _, prices = gen.read_prices(p)
        self.assertEqual(prices["raycast"], 0.5)
        target = 20.0
        self.assertGreaterEqual(exp.reps(target, prices["custom_string"]), exp.reps(target, 0.3))
        self.assertGreater(exp.reps(target, prices["custom_string"]), exp.reps(target, 1.0))
        self.assertGreater(exp.reps(target, prices["custom_string"]), exp.reps(target))


class Compare(unittest.TestCase):
    def test_compare(self):
        with tempfile.TemporaryDirectory() as d:
            a, b = Path(d) / "a.toml", Path(d) / "b.toml"
            head = 'version = 1\nmeasured = "2026-01-01"\nsource = "s"\nnoise = 1.00\n'
            a.write_text(head + "# baseline: 13.0 to 13.4, drift +0.4\n[prices]\n"
                         "raycast = { price = 0.5000, low = 0.4000, high = 0.6000 }\n"
                         "value = { price = 0.0050, low = 0.0040, high = 0.0060 }\n"
                         "action = { price = 0.1000, low = 0.0500, high = 0.1500 }\n", encoding="utf-8")
            b.write_text(head + "[prices]\nraycast = { price = 0.9000, low = 0.8000, high = 1.0000 }\n"
                         "value = { price = 0.0052, low = 0.0040, high = 0.0064 }\n", encoding="utf-8")
            out = decode.compare(a, b)
        self.assertRegex(out, r"\| raycast \| 0\.5000 \| 0\.9000 \| \+0\.4000 \[.*\] \| DISAGREE \|")
        self.assertRegex(out, r"\| value .* \| agree \|")
        self.assertIn("in one file only", out)
        self.assertIn("drift +0.4", out)
        self.assertIn("1 price(s) disagree", out)


class DecodeParsing(unittest.TestCase):
    MESSY = """
    # transcribed from two screenshots
    OverRust load v2: calibration   P:raycast (6 of 19)   block 3 of 8: B
    map: Workshop Expanse
    baseline | 13.2 | 13.5   (means)
      p:Raycast  n = 160 |  23.4 30.2  31.0 25.1 | 24.0 29.9 30.5 24.7 | d 6.0 ~
    P:action n=1000 | 20.1 x 22.5 19.9 | 20.0 22.1 22.6 ? | d 2.3
    S12|21.0 26.9 27.1 20.8|21.2 27.0 26.6 21.4|d 5.9
    A18 | 20 20.5 - - | - - - - | d .5
    O3 n=544 | 30 25 - - | - - - - | d STOPPED
    A20 true/pos/uef/ray | 300 150 300 150 | 310 155 310 150 | d 0
    bf: 0.3 0.1 -0.2
    baseline | 1.1 | 1.2   (spread: max - min)
    P:raycast n=160 | 1 1 1 1 | 1 1 1 1 | d 6
    """

    def parse_error(self, text: str) -> str:
        with self.assertRaises(decode.InputError) as cm:
            decode.parse(text, "r.txt")
        return "\n".join(cm.exception.messages)

    def test_messy_input(self):
        s = decode.parse(self.MESSY)
        self.assertEqual(s.baselines[0][1], [13.2, 13.5])
        ray = s.lines["P:raycast"]
        self.assertEqual(ray.n, 160)
        self.assertEqual(ray.values, [23.4, 30.2, 31.0, 25.1, 24.0, 29.9, 30.5, 24.7])
        self.assertEqual(s.lines["P:action"].values[1], None)
        self.assertEqual(s.lines["P:action"].marks[1], "x")
        self.assertEqual(s.lines["P:action"].values[7], None)
        self.assertEqual(s.lines["S12"].values[0], 21.0)
        self.assertEqual(s.lines["A18"].marks, ["", "", "-", "-", "-", "-", "-", "-"])
        self.assertTrue(s.lines["O3"].stopped)
        self.assertEqual(s.lines["A20"].values[:4], [300, 150, 300, 150])
        self.assertEqual(s.spreads["P:raycast"].values, [1.0] * 8)
        self.assertEqual(s.meta["map"], "Workshop Expanse")
        self.assertTrue(any("Inspector arrays ignored (bf)" in w for w in s.warnings))
        self.assertFalse(any("typo" in w for w in s.warnings), s.warnings)

    def test_capital_n_as_the_hud_shows_it(self):
        # The HUD draws every letter upper-case (load sitting 2, 2026-12-09).
        s = decode.parse("P:action N=1000 | 20.1 22.5 19.9 20 | 20.0 22.1 22.6 21 | d 2.3\n")
        self.assertEqual(s.lines["P:action"].n, 1000)
        s = decode.parse("P:raycast  N = 160 | 1 2 3 4 | 1 2 3 4 | d 0\n")
        self.assertEqual(s.lines["P:raycast"].n, 160)

    def test_number_forms(self):
        s = decode.parse("S12 | .5 \u22121 -0.5 +2 | 1 2 3 4 | d \u22120.1\n")
        self.assertEqual(s.lines["S12"].values[:4], [0.5, -1.0, -0.5, 2.0])
        self.assertEqual(s.lines["S12"].d, -0.1)

    def test_letter_o_is_an_error(self):
        msg = self.parse_error("P:raycast n=160 | 23.4 3O.2 31.0 25.1 | 24.0 29.9 30.5 24.7 | d 6.0\n")
        self.assertIn("r.txt:1", msg)
        self.assertIn("did you mean 30.2", msg)
        self.assertIn("3O.2", msg)

    def test_comma_decimal_is_an_error(self):
        msg = self.parse_error("baseline | 13 | 13\nP:raycast n=160 | 23,4 30.2 31.0 25.1 | 24.0 29.9 30.5 24.7\n")
        self.assertIn("r.txt:2", msg)
        self.assertIn("write 23.4", msg)

    def test_group_sizes_are_checked(self):
        for line in ("P:raycast n=160 | 23.4 30.2 25.1 | 24.0 29.9 30.5 24.7 | d 6.0",
                     "P:raycast n=160 | 23.4 30.2 31.0 25.1 7 | 24.0 29.9 30.5 24.7 | d 6.0",
                     "P:raycast n=160 | 23.4 30.2 31.0 25.1 24.0 29.9 30.5 24.7"):
            self.assertIn("two groups of 4", self.parse_error(line))

    def test_unknown_id_suggests_the_closest(self):
        self.assertIn("did you mean P:raycast", self.parse_error("P:raycst n=160 | 1 2 3 4 | 5 6 7 8\n"))

    def test_duplicate_and_bare_ids_are_errors(self):
        msg = self.parse_error("S12 | 1 2 3 4 | 5 6 7 8\nS12 | 1 2 3 4 | 5 6 7 9\n")
        self.assertIn("appears twice", msg)
        self.assertIn("no numbers", self.parse_error("note: S13 was disturbed\n"))
        self.assertIn("unexpected", self.parse_error("S12 extra | 1 2 3 4 | 5 6 7 8\n"))

    def test_skipped_lines_are_listed(self):
        s = decode.parse("S12 | 1 2 3 4 | 5 6 7 8\nsomething | 1 2 3 4 | 5\n", "r.txt")
        self.assertTrue(any(w.startswith("r.txt:2: skipped") for w in s.warnings), s.warnings)

    def test_checksum_finds_a_typo(self):
        s = decode.parse("P:raycast n=160 | 23.4 30.2 31.0 25.1 | 24.0 29.9 35.0 24.7 | d 6.0\n", "r.txt")
        self.assertTrue(any("r.txt:1" in w and "likely typo" in w for w in s.warnings), s.warnings)
        self.assertIn("TYPO?", decode.readback(s))
        s = decode.parse("P:raycast n=160 | 23.4 30.2 31.0 25.1 | 24.0 29.9 30.5 24.7 | d 6.1\n")
        self.assertEqual(s.warnings, [])

    def test_missing_blocks_drop_their_pairs(self):
        s = decode.parse(self.MESSY)
        self.assertEqual(len(decode.pair_diffs(s.lines["P:action"].values)), 2)
        self.assertEqual(decode.pair_diffs(s.lines["A18"].values), [0.5])

    def test_report_survives(self):
        s = decode.parse(self.MESSY)
        results, nz = decode.decode(s)
        md = decode.markdown(s, results, nz)
        self.assertIn("STOPPED", md)
        self.assertIn("Position Of 0.50", md)
        self.assertIn("P:action block 2 (B): marked disturbed", md)
        self.assertIn("Baseline (harness only), start to end: 13.2 to 13.5, drift +0.3", md)

    def test_high_spread_is_flagged_not_dropped(self):
        text = synthetic_session(15, {}, sd=1.0) + "baseline | 1 | 1 (spread: max - min)\n"
        text += "S12 | 1 1 1 1 | 1 9 1 1 | d 0\nA18 | 1 1 1 1 | 1 1 1 1 | d 0\n"
        s, by_id, nz = run(text)
        flags = decode.flagged_blocks(s)
        self.assertEqual(flags, ["S12 block 6 (B): spread 9 over 3 x the median 1: flagged, kept"])
        self.assertEqual(by_id["S12"].est.pairs, 4)


class Merging(unittest.TestCase):
    FIRST = "baseline | 13.2 | -\nS12 | 21 27 27 21 | 21 27 27 21 | d 6\nA18 | 20 20 - - | - - - - | d 0\n"
    SECOND = "baseline | 13.4 | 13.6\nA18 | 20 21 21 20 | 20 21 21 20 | d 1\nA19s | 20 20 20 20 | 20 20 20 20 | d 0\n"

    def write(self, d: str, **files: str) -> list[str]:
        out = []
        for name, text in files.items():
            p = Path(d) / f"{name}.txt"
            p.write_text(text, encoding="utf-8")
            out.append(str(p))
        return out

    def test_conflicting_duplicate_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            paths = self.write(d, first=self.FIRST, second=self.SECOND)
            with self.assertRaises(decode.InputError) as cm:
                decode.read_inputs(paths)
        msg = "\n".join(cm.exception.messages)
        self.assertIn("A18 is in", msg)
        self.assertIn("delete the incomplete line", msg)

    def test_resumed_session_merges(self):
        first = self.FIRST.replace("A18 | 20 20 - - | - - - - | d 0\n", "")
        with tempfile.TemporaryDirectory() as d:
            paths = self.write(d, first=first, second=self.SECOND + "S12 | 21 27 27 21 | 21 27 27 21 | d 6\n")
            s = decode.read_inputs(paths)
            results, nz = decode.decode(s)
            md = decode.markdown(s, results, nz)
        self.assertEqual(set(s.lines), {"S12", "A18", "A19s"})
        self.assertIn("first.txt", s.lines["S12"].where)
        self.assertIn("second.txt", s.lines["A18"].where)
        self.assertIn("Sources: S12 from", md)
        self.assertTrue(any("read once" in w for w in s.warnings))
        self.assertEqual(len(s.baselines), 2)

    def test_sessions_are_not_mixed(self):
        with tempfile.TemporaryDirectory() as d:
            paths = self.write(d, cal="S12 | 1 2 3 4 | 5 6 7 8\n", opt="O2 | 1 2 3 4 | 5 6 7 8\n")
            with self.assertRaises(decode.InputError):
                decode.read_inputs(paths)

    def test_errors_of_all_files_are_reported(self):
        with tempfile.TemporaryDirectory() as d:
            paths = self.write(d, a="S12 | 1 2 3 4 | 5 6 7 8,5\n", b="A18 | 1 2 3 | 5 6 7 8\n")
            with self.assertRaises(decode.InputError) as cm:
                decode.read_inputs(paths)
        self.assertEqual(len(cm.exception.messages), 2)


class Generator(unittest.TestCase):
    def test_committed_pastes_are_current(self):
        self.assertEqual(gen.main(["--check"]), 0)

    def test_deterministic(self):
        exps = session("calibration")
        a = program(plan(exps, Options()), Options())
        b = program(plan(exps, Options()), Options())
        self.assertEqual(a, b)

    @staticmethod
    def committed():
        return [p for name in SESSIONS for p in sorted((HERE / name).glob("*.ow"))]

    def test_one_paste_per_experiment(self):
        names = {f"{p.parent.name}/{p.name}" for p in self.committed()}
        want = {f"{s}/{gen.file_name(e.id)}" for s in SESSIONS for e in session(s)}
        self.assertEqual(names, want)

    def test_rule_budget(self):
        for p in self.committed():
            n = gen.rule_count(p.read_text(encoding="utf-8"))
            self.assertLessEqual(n, gen.RULE_BUDGET, p.name)
        # the largest experiments, at their caps, stay under the budget
        for name in SESSIONS:
            for e in session(name):
                text = program(plan([e], Options(target=1e9)), Options(target=1e9))
                self.assertLessEqual(gen.rule_count(text), gen.RULE_BUDGET, e.id)

    def test_over_budget_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "big.ow"
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                code = gen.main(["--session", "calibration", "--only", "P:condition_value,P:condition_check", "-o", str(out)])
            self.assertEqual(code, 1)
            self.assertIn("over the budget", err.getvalue())
            self.assertFalse(out.exists())

    def test_every_block_applies_its_kind(self):
        text = (HERE / "calibration" / "P-action.ow").read_text(encoding="utf-8")
        self.assertNotIn("pkind", text)
        self.assertRegex(text, r"Global\.gk = Global\.hk \* 4 \+ Global\.kind;\n\t+Call Subroutine\(apply\);")

    def test_map_hero_and_settle_diagnostic(self):
        for p in self.committed():
            text = p.read_text(encoding="utf-8")
            self.assertIn("\t\tSkirmish\n\t\t{\n\t\t\tenabled maps\n\t\t\t{\n\t\t\t\tWorkshop Expanse\n", text)
            self.assertIn("Start Forcing Player To Be Hero(Host Player, Hero(Soldier: 76));", text)
            self.assertIn("Global.bf[Global.hk * 8 + Global.hb] = Global.fb;", text)
            self.assertIn("Global.bf = Global.bf;", text)

    def test_hud_stays_in_the_left_column(self):
        # Nothing at the top of the screen, where the game's banners are.
        for p in self.committed():
            text = p.read_text(encoding="utf-8")
            places = re.findall(r"Create HUD Text\(All Players\(All Teams\), .*?, (Left|Top|Right), ", text)
            self.assertTrue(places, p.name)
            self.assertEqual(set(places), {"Left"}, p.name)
            self.assertIn("harness: highest load", text)

    def test_subsets_and_resume(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "part.ow"
            gen.main(["--session", "calibration", "--only", "S12,P:raycast", "-o", str(out)])
            text = out.read_text(encoding="utf-8")
            self.assertIn('Custom String("P:raycast n=', text)
            self.assertIn('Custom String("S12")', text)
            self.assertNotIn("P:action", text)
            gen.main(["--session", "calibration", "--resume", "S12", "-o", str(out)])
            text = out.read_text(encoding="utf-8")
            self.assertNotIn("P:action", text)
            self.assertIn("S14", text)

    def test_noise_rescales(self):
        quiet = plan(session("calibration"), Options(target=10))
        loud = plan(session("calibration"), Options(target=40))
        ray = [p.reps for p in quiet + loud if p.exp.id == "P:raycast"]
        self.assertLess(ray[0], ray[1])

    def test_workshop_limits(self):
        for p in self.committed():
            text = p.read_text(encoding="utf-8")
            for fmt in re.findall(r'Custom String\("([^"]*)"', text):
                self.assertLessEqual(len(fmt), 128, fmt)
                self.assertLessEqual(len(re.findall(r"\{\d\}", fmt)), 3, fmt)
            globals_ = re.search(r"global:\n(.*?)\n\}", text, re.DOTALL).group(1).splitlines()
            self.assertLessEqual(len(globals_), 128)


class Probe(unittest.TestCase):
    def build(self, *argv):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "p.ow"
            self.assertEqual(probe.main([*argv, "-o", str(out)]), 0)
            return out.read_text(encoding="utf-8")

    def test_rules_probe_has_its_rules(self):
        text = self.build("rules", "40", "--event", "player", "--cond", "gate+sum")
        self.assertEqual(gen.rule_count(text), 40 + 2)
        self.assertIn("Global.gate == 1;", text)

    def test_every_kind_builds_and_reads_the_load(self):
        for argv in (["load", "50"], ["spike", "500", "--period", "10"], ["churn", "hud"], ["churn", "bots"]):
            text = self.build(*argv)
            self.assertEqual(gen.rule_count(text), 3, argv)
            self.assertIn("Global.mp = Max(Global.mp, Server Load Peak);", text)
            self.assertNotIn(", Top, ", text)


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
        self.assertIn("\t\t3: olh_s\n", out)
        self.assertNotIn("Subroutine", out)

    def test_wrap_needs_one_free_slot(self):
        full = "variables\n{\n\tglobal:\n" + "".join(f"\t\t{k}: v{k}\n" for k in range(127)) + "}\n"
        out = wrap.wrap(full, "B", peaks=True)
        self.assertIn("\t\t127: olh_s\n", out)
        with self.assertRaises(ValueError):
            wrap.wrap(full.replace("}\n", "\t\t127: v127\n}\n"), "B")

    def test_wrap_tag_and_bots(self):
        out = wrap.wrap(self.PROGRAM, "A", tag="U3", bots=4, bot_team="teams")
        self.assertIn("U3 load v2 build A", out)
        self.assertEqual(out.count("Create Dummy Bot("), 4)
        self.assertEqual(out.count("Team 1, -1"), 2)
        self.assertEqual(out.count("Team 2, -1"), 2)
        self.assertIn("players", out)
        ffa = wrap.wrap(self.PROGRAM, "B", bots=3, bot_team="ffa")
        self.assertEqual(ffa.count("All Teams, -1"), 3)
        # The bots exist before the warm-up, so every block sees them.
        self.assertLess(ffa.index("Create Dummy Bot("), ffa.index("Wait(30"))
        # Without bots or a tag the sampler is as before.
        plain = wrap.wrap(self.PROGRAM, "A")
        self.assertNotIn("Create Dummy Bot", plain)
        self.assertIn('Custom String("load v2 build A")', plain)

    def test_wrap_peaks(self):
        out = wrap.wrap(self.PROGRAM, "A", tag="U1", peaks=True)
        # A second rule samples Server Load Peak every quarter second from the start.
        self.assertEqual(out.count("rule("), 3)
        self.assertIn("Server Load Peak", out)
        self.assertIn("Wait(0.250, Ignore Condition);", out)
        self.assertIn("peak {", out)
        self.assertIn("Global.olh_s[6] = Max(Global.olh_s[6], Server Load Peak);", out)
        self.assertNotIn("Server Load Peak", wrap.wrap(self.PROGRAM, "A"))

    def test_wrap_keeps_one_variables_list(self):
        # The game refuses a program with two lists (pilot of 2 January 2027).
        rules = self.PROGRAM[self.PROGRAM.index("rule("):]
        lists = {
            "brace on its own line": "variables\n{\n\tglobal:\n\t\t0: score\n\t\t1: B\n\n\tplayer:\n\t\t0: P\n}\n\n",
            "one line, four spaces": "variables {\n    global:\n        0: score\n        1: B\n    player:\n        0: P\n}\n\n",
            "no space": "variables{\n\tglobal:\n\t\t0: score\n\t\t1: B\n\tplayer:\n\t\t0: P\n}\n\n",
            "indented": "  variables {\n    global:\n        0: score\n        1: B\n    player:\n        0: P\n  }\n\n",
            "empty global": "variables {\n\tglobal:\n\tplayer:\n\t\t0: P\n}\n\n",
            "no global": "variables {\n    player:\n        0: P\n}\n\n",
            "empty": "variables {\n}\n\n",
            "none": "",
        }
        for name, head in lists.items():
            for end in ("\n", "\r\n"):
                for call in (wrap.wrap, lambda t, _: wrap.with_variables(t, wrap.free_slots(t, 1)).replace("\r\n", "\n")):
                    with self.subTest(name, end=end):
                        out = call((head + rules).replace("\n", end), "B")
                        self.assertEqual(len(re.findall(r"^\s*variables\b", out, re.MULTILINE)), 1)
                        block = wrap.variables_block(out)[1]
                        had = wrap.declared_globals(head)
                        new = {k: v for k, v in wrap.declared_globals(block).items() if k not in had}
                        self.assertEqual(list(new.values()), ["olh_s"])
                        self.assertLessEqual(had.items(), wrap.declared_globals(block).items())
                        self.assertEqual(block.count("global:"), 1)
                        if "player:" in head:
                            self.assertRegex(block, r"player:\n\s*0: P\n")
                            self.assertEqual(block.count("player:"), 1)

    def test_wrap_refuses_a_list_it_cannot_read(self):
        with self.assertRaises(ValueError):
            wrap.wrap("variables { global: 0: score }\n" + self.PROGRAM[self.PROGRAM.index("rule("):], "B")

    def test_wrap_puts_a_new_list_before_everything_it_must_precede(self):
        rules = self.PROGRAM[self.PROGRAM.index("rule("):]
        for head in ("subroutines {\n    0: s\n}\n\n", "subroutines\n{\n\t0: s\n}\n\n", "disabled "):
            with self.subTest(head):
                out = wrap.wrap(head + rules, "B")
                self.assertLess(out.index("variables"), out.index(head + "rule(" if head == "disabled " else "subroutines"))

    def test_wrap_ignores_the_word_in_a_rule(self):
        text = self.PROGRAM[self.PROGRAM.index("rule("):].replace("Global.olh_x;", 'Global.olh_x;\n\t\tBig Message(Null, Custom String("variables {"));')
        self.assertEqual(wrap.wrap(text, "B").count("olh_s\n}"), 1)

    def test_wrap_makes_bots_after_the_host_has_spawned(self):
        # Made in the first pass, a bot holds the host's slot and is gone when the host joins: the pilot had 5 players, not 6.
        for team in wrap.BOT_TEAMS:
            out = wrap.wrap(self.PROGRAM, "A", bots=5, bot_team=team, peaks=True)
            wait = out.index("Wait Until(Has Spawned(Host Player), 99999);")
            self.assertLess(wait, out.index("Create Dummy Bot("))
            self.assertLess(out.rindex("Create Dummy Bot("), out.index("Wait(30, Ignore Condition);"))
        self.assertNotIn("Has Spawned", wrap.wrap(self.PROGRAM, "A"))

    def test_wrap_peaks_change_over_when_the_warm_up_ends(self):
        # The warm-up starts when the host has spawned, so counting from the start of the match would end it too soon.
        out = wrap.wrap(self.PROGRAM, "A", bots=5, peaks=True)
        self.assertIn("Wait(30, Ignore Condition);\n\t\tGlobal.olh_s[7] = 1;\n", out)
        self.assertIn("If(Global.olh_s[7] == 0);", out)
        self.assertEqual(out.count("Global.olh_s[7]"), 2)

    def test_decode_wrap_skips_the_peaks(self):
        line = "U1 load v2 build {} | 30 31 30 | 30 | block 4 of 4, players 5, peak 41.0 start 88.5\n"
        self.assertIn("8 pastes, 4 A/B pairs", decode.decode_wrap("".join(line.format(k) for k in "ABBAABBA")))

    def test_decode_wrap_reads_tagged_lines_and_skips_the_status(self):
        line = "U3 load v2 build {} | 30 31 30 | 30 31 30 | block 6 of 6, players 5\n"
        eight = "".join(line.format(k) for k in "ABBAABBA")
        self.assertIn("8 pastes, 4 A/B pairs", decode.decode_wrap(eight))

    def test_decode_wrap_needs_eight_pastes(self):
        four = "A | 30 31 30\nB | 26 27 26\nB | 26 26 27\nA | 31 30 30\n"
        self.assertIn("not enough pastes", decode.decode_wrap(four))
        eight = ("load v2 build A | 30 31 30 | 30 31 30 | block 6 of 6\nload v2 build B | 26 27 26 | 26 27 26 | "
                 "block 6 of 6\nB | 26 26 27\nA | 31 30 30\nA | 30 30 31\nB | 27 26 26\nB | 26 27 26\nA | 31 31 30\n")
        out = decode.decode_wrap(eight)
        self.assertIn("8 pastes, 4 A/B pairs", out)
        self.assertRegex(out, r"B - A: -4\.\d \[-\d\.\d, -\d\.\d\] \(t, df 3\)")
        self.assertIn("B saves load", out)
        self.assertIn("server-to-server", out)

    def test_decode_wrap_is_strict(self):
        with self.assertRaises(decode.InputError):
            decode.decode_wrap("A | 30 3O 30\n")


class Refit(unittest.TestCase):
    def test_nnls_matches_least_squares_when_the_answer_is_positive(self):
        x = [[1.0, 0.0], [0.0, 1.0], [1.0, 1.0]]
        y = [2.0, 3.0, 5.0]
        p = refit.nnls(x, y)
        self.assertAlmostEqual(p[0], 2.0, places=9)
        self.assertAlmostEqual(p[1], 3.0, places=9)

    def test_nnls_holds_a_price_at_zero_instead_of_going_negative(self):
        # Unconstrained: p = (3, -1). Non-negative: p1 = 0, p0 fits alone.
        x = [[1.0, 1.0], [1.0, 0.0]]
        y = [2.0, 3.0]
        p = refit.nnls(x, y)
        self.assertEqual(p[1], 0.0)
        self.assertAlmostEqual(p[0], 2.5, places=9)

    def test_nnls_survives_a_column_no_row_moves(self):
        p = refit.nnls([[1.0, 0.0], [2.0, 0.0]], [1.0, 2.0])
        self.assertAlmostEqual(p[0], 1.0, places=9)
        self.assertEqual(p[1], 0.0)

    def test_block_means_drop_each_blocks_start_and_split_runs(self):
        cols = refit.CLASSES
        head = ["tick", "kind", "gk"] + [c for c in cols if c != "entity_pair"] + [
            "entity_create", "entity_destroy", "strict_check", "strict_value"]
        rows = []
        # A: ticks 0..299 with 1 action, then B: 300..599 with 1 action
        # until tick 549 and 5 after; then A again at 1000.., 3 actions.
        for t, kind, act in ([(t, 1, 1) for t in range(300)]
                             + [(t, 2, 1 if t < 550 else 5) for t in range(300, 600)]
                             + [(t, 1, 3) for t in range(1000, 1300)]):
            r = {h: "0" for h in head}
            r.update(tick=str(t), kind=str(kind), gk=str(kind), action=str(act), strict_check="7")
            rows.append("\t".join(r[h] for h in head))
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "calibration-T.tsv"
            path.write_text("\t".join(head) + "\n" + "\n".join(rows) + "\n")
            m = refit.block_means(path, "every-tick")
            self.assertEqual([b["action"] for b in m["1"]], [1.0, 3.0])
            self.assertEqual([b["action"] for b in m["2"]], [5.0])  # only ticks 550..599 kept
            strict = refit.block_means(path, "on-change-strict")
            self.assertEqual(strict["1"][0]["condition_check"], 7.0)
            dw = refit.differences(Path(d), "every-tick")
            self.assertEqual(dw["T"]["action"], 3.0)  # 5 - (1 + 3) / 2

    @staticmethod
    def _dw(**moved: float) -> dict[str, float]:
        d = {c: 0.0 for c in refit.CLASSES + refit.PAIR_PARTS}
        d.update(moved)
        return d

    def test_a_fit_recovers_known_prices_and_pins_a_collinear_column(self):
        # raycast moves exactly as value does: the data cannot tell them
        # apart, so one of them is held at 0 and reported as not identified.
        dws = {
            "E1": self._dw(action=1000.0),
            "E2": self._dw(value=1000.0, raycast=1000.0),
            "E3": self._dw(action=500.0, value=500.0, raycast=500.0),
            "E4": self._dw(action=200.0, value=800.0, raycast=800.0),
        }
        price = {"action": 0.002, "value": 0.004}
        obs = [refit.Obs(e, 1, sum(price.get(c, 0.0) * v for c, v in d.items()), 1.0)
               for e, d in dws.items()]
        model = refit.Model("t", ["action", "value", "raycast"])
        f = refit.run(model, dws, obs, draws=20, rng=random.Random(1))
        self.assertAlmostEqual(f.p[0], 0.002, places=9)
        self.assertAlmostEqual(f.p[1] + f.p[2], 0.004, places=9)
        self.assertEqual(sorted(f.identified(j) for j in (1, 2)), [False, True])
        self.assertAlmostEqual(f.chi2, 0.0, places=9)
        self.assertEqual(f.dof, 4 - 2)
        pinned = 1 if f.p[1] == 0.0 else 2
        # Its upper bound: it can take over the other's whole price.
        self.assertGreaterEqual(f.bounds[pinned], 0.004)
        self.assertEqual(f.left, [])

    def test_a_left_out_figure_is_kept_in_the_second_chi2_only(self):
        dws = {"E1": self._dw(value=1000.0), "O7": self._dw(value=10.0)}
        obs = [refit.Obs("E1", 1, 4.0, 1.0), refit.Obs("O7", 1, -90.0, 1.0)]
        f = refit.run(refit.Model("t", ["value"]), dws, obs, draws=5, rng=random.Random(1))
        self.assertEqual([o.exp for o in f.left], ["O7"])
        self.assertAlmostEqual(f.chi2, 0.0, places=9)
        self.assertAlmostEqual(f.chi2_all, (90.0 + 0.04) ** 2, places=6)

    def test_inflation_says_which_classes_can_be_separated(self):
        dws = {
            "E1": self._dw(action=1000.0, value=1000.0),
            "E2": self._dw(action=500.0, value=500.0, raycast=10.0),
            "E3": self._dw(raycast=100.0),
        }
        got = refit.inflation(dws, ["action", "value", "raycast", "start_rule"], sorted(dws))
        self.assertTrue(math.isinf(got["action"]))  # moves exactly as value does
        self.assertTrue(math.isinf(got["value"]))
        self.assertLess(got["raycast"], 1.1)
        self.assertIsNone(got["start_rule"])
        # One experiment that moves action without value separates them.
        dws["E4"] = self._dw(action=1000.0, value=-1000.0)
        got = refit.inflation(dws, ["action", "value"], sorted(dws))
        self.assertLess(got["action"], 2.0)

    def test_one_experiment_in_two_sessions_must_have_one_work(self):
        cols = refit.CLASSES
        head = ["tick", "kind", "gk"] + [c for c in cols if c != "entity_pair"] + [
            "entity_create", "entity_destroy", "strict_check", "strict_value"]

        def paste(path: Path, act: int) -> None:
            rows = []
            for t, kind, a in [(t, 1, 0) for t in range(300)] + [(t, 2, act) for t in range(300, 600)]:
                r = {h: "0" for h in head}
                r.update(tick=str(t), kind=str(kind), gk=str(kind), action=str(a))
                rows.append("\t".join(r[h] for h in head))
            path.write_text("\t".join(head) + "\n" + "\n".join(rows) + "\n")

        with tempfile.TemporaryDirectory() as d:
            paste(Path(d) / "calibration-X-team.tsv", 0)
            paste(Path(d) / "optimisations-X-team.tsv", 0)
            self.assertEqual(refit.differences(Path(d), "every-tick")["X-team"]["action"], 0.0)
            paste(Path(d) / "optimisations-X-team.tsv", 5)
            with self.assertRaises(ValueError):
                refit.differences(Path(d), "every-tick")

    def test_creates_and_destroys_that_differ_are_reported(self):
        dws = {"E1": self._dw(entity_create=96.0, entity_destroy=96.0),
               "E2": self._dw(entity_create=96.0, entity_destroy=0.0)}
        self.assertEqual(refit.unpaired(dws), ["E2"])


class SeriesBlocksAndProposed(unittest.TestCase):
    """The series' block column and the proposed classes (sim::proposed)."""

    HEAD = (["tick", "kind", "gk", "block"] + [c for c in refit.CLASSES if c != "entity_pair"]
            + ["entity_create", "entity_destroy", "strict_check", "strict_value"] + refit.PROPOSED)

    def write(self, d: str, rows: list[dict[str, str]], head: list[str] | None = None) -> Path:
        head = head or self.HEAD
        path = Path(d) / "calibration-T.tsv"
        lines = ["\t".join(head)]
        for r in rows:
            full = {h: "0" for h in head}
            full.update(r)
            lines.append("\t".join(full[h] for h in head))
        path.write_text("\n".join(lines) + "\n")
        return path

    def test_two_blocks_of_one_kind_in_a_row_are_two_blocks(self):
        # B, B (blocks 1 and 2, consecutive ticks): each starts with 300
        # ticks of 9 actions (a hook's transient), then 1 action.
        rows = []
        t = 0
        for block in ("1", "2"):
            for k in range(600):
                rows.append({"tick": str(t), "kind": "2", "block": block, "action": "9" if k < 300 else "1"})
                t += 1
        with tempfile.TemporaryDirectory() as d:
            m = refit.block_means(self.write(d, rows), "every-tick")
            self.assertEqual(len(m["2"]), 2)
            # Each block drops its own first 250 ticks: 50 of 9, 300 of 1.
            for b in m["2"]:
                self.assertAlmostEqual(b["action"], (50 * 9 + 300 * 1) / 350)
            # Without the block column the run is one block: the second
            # block's transient is kept.
            head = [h for h in self.HEAD if h != "block"]
            m = refit.block_means(self.write(d, [{k: v for k, v in r.items() if k != "block"} for r in rows], head),
                                  "every-tick")
            self.assertEqual(len(m["2"]), 1)

    def test_proposed_columns_are_read_and_default_to_zero(self):
        rows = ([{"tick": str(t), "kind": "1", "block": "0"} for t in range(300)]
                + [{"tick": str(t), "kind": "2", "block": "1", "state_issue": "4", "bots_present": "2"}
                   for t in range(300, 600)])
        with tempfile.TemporaryDirectory() as d:
            self.write(d, rows)
            dw = refit.differences(Path(d), "every-tick")["T"]
            self.assertEqual((dw["state_issue"], dw["array_length"], dw["bots_present"]), (4.0, 0.0, 2.0))
            head = [h for h in self.HEAD if h not in refit.PROPOSED]
            self.write(d, [{k: v for k, v in r.items() if k not in refit.PROPOSED} for r in rows], head)
            dw = refit.differences(Path(d), "every-tick")["T"]
            self.assertEqual([dw[c] for c in refit.PROPOSED], [0.0, 0.0, 0.0])

    def test_proposed_model_is_opt_in_and_covers_its_experiments(self):
        self.assertEqual([m.name for m in refit.models()], ["generic+surcharge", "per-class", "per-class+bots"])
        extra = refit.models(proposed=True)[-1]
        self.assertEqual(extra.name, "per-class+proposed")
        self.assertEqual(extra.terms[-3:], refit.PROPOSED)
        # Whatever the default models leave out, the proposed model fits
        # the experiments its classes describe; the default models' own
        # choices are theirs.
        per_class = refit.models()[1]
        for exp in refit.PROPOSED_COVERS:
            self.assertTrue(extra.uses(exp))
            self.assertEqual(extra.uses(exp) and not per_class.uses(exp), exp in refit.EXCLUDED)
        self.assertEqual(refit.models(proposed=True)[:3], refit.models())


GOLDEN = HERE / "testdata" / "golden"
GOLDEN_DRAWS = 40


def golden_series(d: Path) -> None:
    """A small fixed series: a few published experiments with known work,
    in the old layout (no `block` column), with the proposed columns
    filled so that a default fit is seen to ignore them."""
    head = (["tick", "kind", "gk"] + [c for c in refit.CLASSES if c != "entity_pair"]
            + ["entity_create", "entity_destroy", "strict_check", "strict_value"] + refit.PROPOSED)
    moved = {
        "calibration-P-value": {"value": 3200},
        "calibration-P-action": {"action": 1000, "value": 1000},
        "calibration-P-condition_value": {"condition_value": 1760, "strict_value": 1760},
        "calibration-P-raycast": {"value": 800, "raycast": 160},
        "calibration-A18": {"action": 3, "value": 3, "condition_value": 600},
        "calibration-S12": {"condition_value": 1200},
        "calibration-S13": {"bots_present": 4},
        "optimisations-O7": {"action": -4, "value": -24, "state_issue": -16},
        "optimisations-O6": {"action": -488, "value": -968, "array_element": 400},
    }
    rng = random.Random(3)
    for name, b in moved.items():
        rows = ["\t".join(head)]
        t = 0
        for kind in "1221":
            for _ in range(400):
                r = {h: "0" for h in head}
                r.update(tick=str(t), kind=kind, gk=kind, value=str(50 + rng.randrange(3)),
                         action=str(20 + rng.randrange(2)), strict_check="5", condition_check="5")
                if kind == "2":
                    for c, v in b.items():
                        r[c] = str(int(float(r[c]) + v))
                rows.append("\t".join(r[h] for h in head))
                t += 1
            t += 7  # a gap: blocks of one kind in a row are split by tick
        (d / f"{name}.tsv").write_text("\n".join(rows) + "\n")


class GoldenOutput(unittest.TestCase):
    """refit.py's default output on a fixed series, byte for byte, as
    phase2/main c414e6a (before the proposed classes) wrote it."""

    def test_default_refit_and_design_are_unchanged(self):
        with tempfile.TemporaryDirectory() as d:
            golden_series(Path(d))
            for args, name in [([d, "--draws", str(GOLDEN_DRAWS), "--seed", "7"], "refit.md"),
                               ([d, "--design"], "design.md")]:
                with self.subTest(name), contextlib.redirect_stdout(io.StringIO()) as out:
                    self.assertEqual(refit.main(args), 0)
                got = out.getvalue().replace(Path(d).name, "SERIES")
                self.assertEqual(got, (GOLDEN / name).read_text(encoding="utf-8"))


class LoadSitting2(unittest.TestCase):
    """Load sitting 2 (verify/GUIDE.md row 8): parsing its ids, decoding it
    with its re-runs, and handing its figures to refit.py."""

    def write(self, d: str, **files: str) -> list[str]:
        out = []
        for name, text in files.items():
            p = Path(d) / f"{name}.txt"
            p.write_text(text, encoding="utf-8")
            out.append(str(p))
        return out

    def test_every_load2_id_parses(self):
        rng = random.Random(8)
        for e in LOAD2:
            with self.subTest(id=e.id):
                s = decode.parse(screen_line(e.id, synthetic_values(rng, 1.0, 0.1)))
                self.assertIn(e.id, s.lines)
                # as transcribed in lower case too
                s = decode.parse(screen_line(e.id.lower(), synthetic_values(rng, 1.0, 0.1)))
                self.assertIn(e.id, s.lines)

    def test_row_8_decodes_with_its_reruns(self):
        rng = random.Random(9)
        ids = ["L2:action_value", "X:team", "L2:checks_values"] + list(LOAD2_RERUNS)
        with tempfile.TemporaryDirectory() as d:
            paths = self.write(d, one="\n".join(screen_line(i, synthetic_values(rng, 1.0, 0.1)) for i in ids[:4]),
                               two="\n".join(screen_line(i, synthetic_values(rng, 1.0, 0.1)) for i in ids[4:]))
            s = decode.read_inputs(paths)
        self.assertEqual(set(s.lines), set(ids))

    def test_reruns_without_load2_lines_are_still_two_sessions(self):
        with tempfile.TemporaryDirectory() as d:
            paths = self.write(d, cal="S12 | 1 2 3 4 | 5 6 7 8\n", opt="O7 | 1 2 3 4 | 5 6 7 8\n")
            with self.assertRaises(decode.InputError) as cm:
                decode.read_inputs(paths)
        self.assertIn("calibration, optimisations", "\n".join(cm.exception.messages))

    def test_checks_values_is_corrected_by_x_team(self):
        rng = random.Random(10)
        text = "\n".join([screen_line("L2:checks_values", synthetic_values(rng, 5.0, 0.01), None),
                          screen_line("X:team", synthetic_values(rng, 3.0, 0.01), None)])
        _, by_id, _ = run(text)
        cv = by_id["L2:checks_values"]
        self.assertAlmostEqual(cv.est.mean, 8.0, delta=0.1)  # its B has the bots in team 2
        self.assertIn("X:team", cv.note)

    def test_figures_reach_refit(self):
        rng = random.Random(11)
        text = "\n".join(screen_line(i, synthetic_values(rng, eff, 0.05), None)
                         for i, eff in [("L2:action_value", 2.0), ("X:team", 1.0), ("L2:checks_values", 4.0)])
        s = decode.parse(text)
        results, _ = decode.decode(s)
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "load2.tsv"
            path.write_text(decode.figures_file(results, 3), encoding="utf-8")
            rows = refit.read_figures(path)
            dup = Path(d) / "dup.tsv"
            dup.write_text(path.read_text(encoding="utf-8") + "L2-action_value\t3\t1\t0\t2\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                refit.observations({}, refit.read_figures(dup))
        by_exp = {r[0]: r for r in rows}
        self.assertEqual(set(by_exp), {"L2-action_value", "X-team", "L2-checks_values"})
        self.assertTrue(all(r[1] == 3 for r in rows))
        self.assertAlmostEqual(by_exp["L2-checks_values"][2], 5.0, delta=0.2)
        self.assertTrue(all(r[5] is None for r in rows))  # L2 lines without n= are fixed workloads
        for _, _, y, lo, hi, _ in rows:
            self.assertLessEqual(lo, y)
            self.assertLessEqual(y, hi)

    def test_figures_outside_their_interval_are_refused(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "bad.tsv"
            path.write_text("L2-action_value\t3\t5\t0\t2\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                refit.read_figures(path)

    def test_depth_2_writes_as_overrust_writes_them(self):
        text = (HERE / "load2" / "L2-index_write2.ow").read_text(encoding="utf-8")
        for line in ["Global.t2 = Global.arr2[3];", "Global.t2[7] = Global.a;", "Global.arr2[3] = Global.t2;"]:
            self.assertIn(line, text)
        declared = re.findall(r"^\t\t\d+: (\w+)$", text, re.MULTILINE)
        self.assertIn("arr2", declared)
        self.assertIn("t2", declared)

    def test_residual_share_does_not_depend_on_column_order(self):
        u, v, w = [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]
        # A repeated column first or last: the span is the same.
        self.assertAlmostEqual(refit.residual_share(w, [u, [2.0, 0.0, 0.0], w]), 0.0)
        self.assertAlmostEqual(refit.residual_share(w, [w, u, [2.0, 0.0, 0.0]]), 0.0)
        self.assertAlmostEqual(refit.residual_share(v, [u, [2.0, 0.0, 0.0], w]), 1.0)
        mixed = [1.0, 1.0, 0.0]
        self.assertAlmostEqual(refit.residual_share(mixed, [u, u]), 0.5)


class Doses(unittest.TestCase):
    """Every figure's simulated work is at the dose the game ran: its
    committed paste shows that `n=`, and a P: series moves its priced class
    by it (docs/qualification/errata-entity-pair-dose.md)."""

    @staticmethod
    def _dw(**moved: float) -> dict[str, float]:
        d = {c: 0.0 for c in refit.CLASSES + refit.PAIR_PARTS + refit.PROPOSED}
        d.update(moved)
        return d

    def test_every_published_dose_is_its_pastes(self):
        self.assertEqual(refit.check_doses(refit.PUBLISHED, {}), [])

    def test_every_published_row_has_a_paste_and_its_dose(self):
        for exp, session, *_, dose in refit.PUBLISHED:
            with self.subTest(exp=exp, session=session):
                found = refit.pastes_of(exp)
                self.assertTrue(found)
                self.assertEqual({n for _, n in found}, {dose})

    def test_entity_pair_is_at_its_measured_dose(self):
        row = [f for f in refit.PUBLISHED if f[0] == "P-entity_pair"]
        self.assertEqual([f[5] for f in row], [9])
        self.assertEqual(refit.pastes_of("P-entity_pair"), [("calibration/P-entity_pair.ow", 9.0)])
        exp = next(e for e in session("calibration") if e.id == "P:entity_pair")
        self.assertEqual(plan([exp], Options(session="calibration"))[0].reps, 9)

    def test_a_row_at_another_dose_than_its_paste_is_refused(self):
        wrong = [("P-entity_pair", 1, 22.6, 21.9, 23.4, 96), ("O7", 1, -91.8, -93.2, -90.3, 136),
                 ("A18", 1, -0.2, -1.0, 0.6, 100), ("P-value", 1, 12.6, 11.9, 13.4, None)]
        got = refit.check_doses(wrong, {})
        self.assertEqual(len(got), 4)
        self.assertIn("P-entity_pair, session 1: measured at n=96, but calibration/P-entity_pair.ow is n=9", got[0])
        self.assertIn("a fixed workload", got[2])
        self.assertIn("a fixed workload", got[3])

    def test_a_series_of_another_dose_is_refused(self):
        row = [("P-entity_pair", 1, 22.6, 21.9, 23.4, 9)]
        stale = {"P-entity_pair": self._dw(entity_pair=96.0, entity_create=96.0, entity_destroy=96.0)}
        got = refit.check_doses(row, stale)
        self.assertEqual(len(got), 1)
        self.assertIn("moves by 96 a tick", got[0])
        fresh = {"P-entity_pair": self._dw(entity_pair=9.0, entity_create=9.0, entity_destroy=9.0)}
        self.assertEqual(refit.check_doses(row, fresh), [])

    def test_refit_stops_on_a_stale_series(self):
        with tempfile.TemporaryDirectory() as d:
            golden_series(Path(d))
            src = (Path(d) / "calibration-P-value.tsv").read_text()
            # P:value's series at twice its dose: value moves by 6400.
            lines = src.splitlines()
            head = lines[0].split("\t")
            col = head.index("value")
            out = [lines[0]]
            for line in lines[1:]:
                f = line.split("\t")
                if f[1] == "2":
                    f[col] = str(int(f[col]) + 3200)
                out.append("\t".join(f))
            (Path(d) / "calibration-P-value.tsv").write_text("\n".join(out) + "\n")
            err = io.StringIO()
            with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(refit.main([d, "--draws", "2"]), 1)
        self.assertIn("P-value, session 1: measured at n=3200, but the series' value moves by 6400", err.getvalue())

    def test_figures_carry_their_dose(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "f.tsv"
            path.write_text("# exp\tsession\tdiff\tlow\thigh\tpairs\thow\tn\n"
                            "L2-index_read\t3\t14.1\t9.7\t18.5\t4\town s\t1000\n"
                            "L2-S12_sum\t3\t-0.55\t-1.8\t0.7\t4\tpooled\tfixed\n"
                            "L2-bots_2\t3\t3.4\t2.2\t4.6\t4\tpooled\n", encoding="utf-8")
            rows = refit.read_figures(path)
        self.assertEqual(rows[0][5], 1000.0)
        self.assertIsNone(rows[1][5])
        self.assertTrue(math.isnan(rows[2][5]))  # an old file: not recorded
        self.assertEqual(refit.check_doses(rows, {}), [])
        self.assertIn("not recorded with 1 figures, their pastes' assumed: L2-bots_2", refit.dose_summary(rows))
        bad = [("L2-index_read", 3, 14.1, 9.7, 18.5, 500.0)]
        self.assertEqual(len(refit.check_doses(bad, {})), 1)

    def test_decode_writes_the_screens_dose(self):
        rng = random.Random(12)
        text = "\n".join([screen_line("L2:index_read", synthetic_values(rng, 4.0, 0.05), 1000),
                          screen_line("L2:S12_sum", synthetic_values(rng, 0.0, 0.05), None)])
        results, _ = decode.decode(decode.parse(text))
        lines = decode.figures_file(results, 3).splitlines()
        self.assertTrue(lines[0].endswith("\tn"))
        by = {ln.split("\t")[0]: ln.split("\t")[-1] for ln in lines[1:]}
        self.assertEqual(by, {"L2-index_read": "1000", "L2-S12_sum": "fixed"})


if __name__ == "__main__":
    unittest.main()
