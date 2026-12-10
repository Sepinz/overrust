"""Tests of build.py's pure parts: python -m unittest discover -s verify/load/const-tables"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import build  # noqa: E402


class Units(unittest.TestCase):
    def test_goals_with_the_same_pair_are_one_unit(self):
        same = {g: ("a", "b") for g in build.GOALS}
        units = build.units_of("src", same, 1)
        self.assertEqual([(u.tag, u.goals) for u in units], [("U1", ("size", "balanced", "speed"))])

    def test_a_goal_whose_flag_output_differs_is_a_unit_of_its_own(self):
        out = {"size": ("a", "b"), "balanced": ("a", "b"), "speed": ("a2", "b2")}
        units = build.units_of("src", out, 4)
        self.assertEqual([(u.tag, u.goals) for u in units], [("U4", ("size", "balanced")), ("U5", ("speed",))])

    def test_goals_where_the_flag_changes_nothing_are_left_out(self):
        out = {"size": ("a", "a"), "balanced": ("a", "b"), "speed": ("c", "c")}
        self.assertEqual([u.goals for u in build.units_of("src", out, 1)], [("balanced",)])
        self.assertEqual(build.units_of("src", {g: ("a", "a") for g in build.GOALS}, 1), [])


class Order(unittest.TestCase):
    def test_each_unit_runs_abba_per_two_pairs(self):
        self.assertEqual(build.order(["U1", "U2"], 4),
                         ["U1-A", "U1-B", "U1-B", "U1-A", "U1-A", "U1-B", "U1-B", "U1-A",
                          "U2-A", "U2-B", "U2-B", "U2-A", "U2-A", "U2-B", "U2-B", "U2-A"])

    def test_the_first_goal_runs_first(self):
        units = [build.Unit("U1", "s", ("speed",), "a", "b"), build.Unit("U2", "s", ("size", "balanced"), "a", "c")]
        lines = build.order_file(units, 4, "size").splitlines()
        self.assertEqual(lines[0], "# priority 1: the units of goal size")
        self.assertEqual(lines[1:9], ["U2-A", "U2-B", "U2-B", "U2-A"] * 2)
        self.assertEqual(lines[9], "# priority 2: the other goals")
        self.assertEqual(lines[10], "U1-A")

    def test_pairs_must_be_even_and_at_least_four(self):
        for bad in (2, 5):
            with self.assertRaises(ValueError):
                build.order(["U1"], bad)


class Settings(unittest.TestCase):
    def lobby(self, *modes):
        body = "".join(f"\t\t{m}\n\t\t{{\n\t\t\tenabled maps\n\t\t\t{{\n\t\t\t}}\n\t\t}}\n" for m in modes)
        return f"settings\n{{\n\tmodes\n\t{{\n{body}\t\tGeneral\n\t\t{{\n\t\t}}\n\t}}\n}}\n"

    def test_free_for_all_only_when_every_enabled_mode_is_deathmatch(self):
        self.assertTrue(build.free_for_all(self.lobby("Deathmatch")))
        self.assertFalse(build.free_for_all(self.lobby("Team Deathmatch")))
        self.assertFalse(build.free_for_all(self.lobby("Deathmatch", "Control")))
        self.assertTrue(build.free_for_all(self.lobby("Deathmatch", "disabled Control")))
        self.assertFalse(build.free_for_all("rule(\"r\") {}\n"))

    def test_settings_added_only_when_missing(self):
        text, added = build.with_settings('rule("r")\n{\n}\n')
        self.assertTrue(added)
        self.assertTrue(text.startswith("settings"))
        own = self.lobby("Control")
        self.assertEqual(build.with_settings(own), (own, False))


def series(tag, a, b, a_start=(50, 52, 51, 53), b_start=(51, 52, 52, 53), closed=""):
    """8 pastes A B B A A B B A with constant block means a and b."""
    out, ia, ib = [], iter(a_start * 2), iter(b_start * 2)
    for k in "ABBAABBA":
        if closed == k:
            out.append(f"{tag} load v2 build {k} | closed")
            closed = ""
            continue
        m = a if k == "A" else b
        s = next(ia) if k == "A" else next(ib)
        out.append(f"{tag} load v2 build {k} | {m:.1f} {m + 0.2:.1f} {m - 0.2:.1f} | {m:.1f} | "
                   f"block 4 of 4, players 8, peak {m + 5:.1f} start {s:.1f}")
    return out


class Classify(unittest.TestCase):
    def test_the_classes(self):
        d = 1.0  # delta for an A level of 100
        self.assertEqual(build.classify(-0.5, 0.5, d, 4), "neutral")
        self.assertEqual(build.classify(-3.0, 0.8, d, 4), "no rise")
        self.assertEqual(build.classify(0.2, 3.0, d, 4), "rise")
        self.assertEqual(build.classify(-3.0, 3.0, d, 4), "inconclusive: rerun 4 pairs")
        self.assertEqual(build.classify(-3.0, 3.0, d, 8), "inconclusive after rerun: not demonstrated")
        # Within [-d, +d] is neutral even when the whole interval is above 0.
        self.assertEqual(build.classify(0.1, 0.9, d, 4), "neutral (rise < delta)")

    def test_a_unit_from_its_lines(self):
        r = build.analyse("U3", "\n".join(series("U3", 100.0, 100.0)))
        self.assertEqual(r.pairs, 4)
        self.assertAlmostEqual(r.a_level, 100.0, places=6)
        self.assertAlmostEqual(r.delta, 1.0, places=6)
        self.assertEqual(r.a_start, [50, 52, 51, 53])
        self.assertTrue(r.startup_ok)
        self.assertEqual(r.closures, [])

    def test_startup_fails_when_b_rises_past_a_spread(self):
        r = build.analyse("U1", "\n".join(series("U1", 100, 100, b_start=(60, 61, 60, 62))))
        self.assertFalse(r.startup_ok)

    def test_a_closure_with_b_fails_the_unit(self):
        r = build.analyse("U1", "\n".join(series("U1", 100, 100, closed="B")))
        self.assertEqual(r.closures, ["B"])
        self.assertIn("fails", build.report([r]))

    def test_report_table(self):
        text = build.report([build.analyse("U8", "\n".join(series("U8", 40.0, 40.1)))])
        self.assertIn("| U8 | 4 |", text)
        self.assertIn("| class |", text)


class Decode(unittest.TestCase):
    def test_lines_are_split_by_tag_in_their_order(self):
        text = ("U2 load v2 build A | 30 | block 4 of 4, players 5\n"
                "noise\n"
                "U10 load v2 build B | 31 | block 4 of 4, players 5\n"
                "U2 load v2 build B | 29 | block 4 of 4, players 5\n")
        series = build.split_by_tag(text)
        self.assertEqual(sorted(series), ["U10", "U2"])
        self.assertEqual(series["U2"].splitlines()[1][:18], "U2 load v2 build B")


class Modes(unittest.TestCase):
    def args_of(self, mode, flag):
        from unittest import mock
        done = mock.Mock(returncode=0, stdout="x")
        with mock.patch.object(build.subprocess, "run", return_value=done) as run:
            build.compile_one("exe", Path("p.ovr"), "size", flag, mode)
        return run.call_args.args[0]

    def test_experimental_mode_adds_the_flag_to_b_only(self):
        self.assertNotIn("--experimental", self.args_of("experimental", False))
        self.assertEqual(self.args_of("experimental", True)[-4:-2], ["--experimental", "const-tables"])

    def test_default_mode_turns_the_pass_off_in_a_only(self):
        self.assertIn("--no-opt=const-tables", self.args_of("default", False))
        b = self.args_of("default", True)
        self.assertFalse(any(a.startswith("--no-opt") or a == "--experimental" for a in b))


if __name__ == "__main__":
    unittest.main()
