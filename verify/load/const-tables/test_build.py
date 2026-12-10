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


class Decode(unittest.TestCase):
    def test_lines_are_split_by_tag_in_their_order(self):
        text = ("U2 load v2 build A | 30 | block 4 of 4, players 5\n"
                "noise\n"
                "U10 load v2 build B | 31 | block 4 of 4, players 5\n"
                "U2 load v2 build B | 29 | block 4 of 4, players 5\n")
        series = build.split_by_tag(text)
        self.assertEqual(sorted(series), ["U10", "U2"])
        self.assertEqual(series["U2"].splitlines()[1][:18], "U2 load v2 build B")


if __name__ == "__main__":
    unittest.main()
