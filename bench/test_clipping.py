"""Tests of bench/clipping.py and the scripts that refuse a clipped run:
python -m unittest bench/test_clipping.py"""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import clipping  # noqa: E402
import load_corpus  # noqa: E402
import load_errata  # noqa: E402
import load_estimate  # noqa: E402

ROWS = "  actions                       100.0       200.0\n  values in actions               10.0        20.0\n"
CLEAN = f"mode: as written\nclipping: none\n\n{ROWS}"
CLIPPED = (
    "mode: as written\n"
    "WARNING: clipped in the full scenario: stopped at tick 0 (0.000 s) of 1250 by "
    "sched.tick-budget (100000 work units in a tick); the work figures cover 1 of 1250 "
    f"ticks and must not be compared with another build's\n\n{ROWS}"
)
OLD = f"mode: as written\n\n{ROWS}"


def scenario(name: str, clipped: bool) -> dict:
    return {"name": name, "clipped": {"clipped": clipped, "ticks": int(clipped)},
            "per_second": {"every-tick": {"action": 1.0, "value": 2.0}}}


class Reading(unittest.TestCase):
    def test_text(self):
        self.assertEqual(clipping.text_clips(CLEAN), [])
        self.assertEqual(clipping.text_clips(CLIPPED), ["full"])
        with self.assertRaises(clipping.OldBuild):
            clipping.text_clips(OLD)

    def test_json(self):
        self.assertEqual(clipping.json_clips({"scenarios": [scenario("a", False)]}), [])
        self.assertEqual(clipping.json_clips({"scenarios": [scenario("a", False), scenario("b", True)]}), ["b"])
        with self.assertRaises(clipping.OldBuild):
            clipping.json_clips({"scenarios": [{"name": "a"}]})

    def test_stored_work(self):
        self.assertFalse(clipping.work_clipped(None))
        self.assertFalse(clipping.work_clipped({"units": 1, "clipped": []}))
        self.assertTrue(clipping.work_clipped({"units": 1, "clipped": ["full"]}))
        with self.assertRaises(clipping.OldBuild):
            clipping.work_clipped({"units": 1})

    def test_compare(self):
        out = "same behaviour in a (1 s each)\n`x.ow` was clipped in the duel world by sched.action-cap at tick 3 of 63: compared only before that tick\n"
        self.assertEqual(clipping.compare_clips(out), [("duel", "sched.action-cap", 3)])
        self.assertEqual(clipping.compare_clips("same behaviour\n"), [])

    def test_compare_verdict_never_calls_a_clipped_comparison_same(self):
        none = "same behaviour in a (1 s each)\nclipping: none\n"
        clipped = ("same behaviour in a (1 s each)\nclipping: clipped in duel\n"
                   "`x.ow` was clipped in the duel world by sim.array-len at tick 3 of 63: compared through tick 3\n")
        self.assertEqual(clipping.compare_verdict(0, none), "same")
        self.assertEqual(clipping.compare_verdict(0, clipped), "clipped")
        self.assertEqual(clipping.compare_verdict(1, "different in `duel`: x\nclipping: none\n"), "different")
        self.assertEqual(clipping.compare_verdict(1, "different in `duel`: x\n" + clipped), "different")
        self.assertEqual(clipping.compare_verdict(2, ""), "error")
        with self.assertRaises(clipping.OldBuild):
            clipping.compare_verdict(0, "same behaviour in a (1 s each)\n")

    def test_mark(self):
        m = clipping.mark(["b", "a"], [])
        self.assertEqual(m, {"before": ["a", "b"], "after": []})
        self.assertTrue(clipping.is_clipped(m))
        self.assertFalse(clipping.is_clipped(clipping.mark([], [])))


def completed(stdout: str, code: int = 0) -> subprocess.CompletedProcess:
    return subprocess.CompletedProcess([], code, stdout, "")


class Scripts(unittest.TestCase):
    def test_load_corpus_leaves_a_clipped_figure_out(self):
        with mock.patch("subprocess.run", return_value=completed(CLIPPED)):
            value, clipped = load_corpus.work("overrust", Path("x.ow"), 20)
        self.assertEqual(clipped, ["full"])
        with mock.patch("subprocess.run", return_value=completed(CLEAN)):
            value, clipped = load_corpus.work("overrust", Path("x.ow"), 20)
        self.assertEqual((value, clipped), (330.0, []))

    def test_scripts_count_a_clipped_compare_apart_from_same(self):
        import opy_diff
        import tempfile as _t  # noqa: F401

        out = "same behaviour in a (1 s each)\nclipping: clipped in duel\n"
        with mock.patch.object(opy_diff, "run", return_value=completed(out)):
            ok, why = opy_diff.same(Path("a"), Path("b"), 1.0)
        self.assertFalse(ok)
        self.assertTrue(why.startswith("clipped:"))
        with mock.patch.object(opy_diff, "run", return_value=completed("same behaviour\nclipping: none\n")):
            self.assertEqual(opy_diff.same(Path("a"), Path("b"), 1.0)[0], True)
        with mock.patch.object(opy_diff, "run", return_value=completed("same behaviour\n")):
            with self.assertRaises(SystemExit):
                opy_diff.same(Path("a"), Path("b"), 1.0)

    def test_load_corpus_refuses_a_build_that_does_not_say(self):
        with mock.patch("subprocess.run", return_value=completed(OLD)):
            with self.assertRaises(SystemExit) as e:
                load_corpus.work("overrust", Path("x.ow"), 20)
        self.assertIn("clipped", str(e.exception))

    def test_load_errata_old_builds_may_be_silent_but_the_new_one_may_not(self):
        with mock.patch("subprocess.run", return_value=completed(OLD)):
            self.assertEqual(load_errata.run_cost(["old", "cost"], False), (330.0, []))
            with self.assertRaises(SystemExit):
                load_errata.run_cost(["new", "cost"], True)

    def test_load_estimate_marks_the_row_and_refuses_an_old_report(self):
        report = {"elements": 5, "scenarios": [scenario("full", True), scenario("duel", False)]}
        row = load_estimate.summarise("p.ow", report, "every-tick", ["full"])
        self.assertIs(row["best"]["clipped"], row["best"]["scenario"] == "full")
        out = load_estimate.table([row], False)
        self.assertEqual(out.count("!"), 1 if row["best"]["clipped"] else 0)
        proc = completed(json.dumps({"elements": 1, "scenarios": [{"name": "a", "per_second": {"every-tick": {}}}]}))
        args = mock.Mock(conditions="every-tick", prices=None, scenario=None, seconds=1, timeout=5)
        with mock.patch("subprocess.run", return_value=proc):
            with self.assertRaises(SystemExit):
                load_estimate.cost(Path("overrust"), Path("p.ow"), args)

    def test_aggregate_leaves_a_clipped_program_out_of_the_work_sums(self):
        def prog(units, clipped):
            return {"elements": 10, "work": {"units": units, "clipped": clipped}, "gvars": 0}

        result = {
            "a": {"set": "corpus", "default": prog(100, []), "noopt": prog(90, [])},
            "b": {"set": "corpus", "default": prog(1000, []), "noopt": prog(1000, ["full"])},
        }
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "r.json"
            f.write_text(json.dumps(result), encoding="utf-8")
            r = subprocess.run(
                [sys.executable, "-I", str(HERE / "size-study" / "aggregate.py"), str(f),
                 "--sets", "corpus", "--work"],
                capture_output=True, text=True,
            )
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("work: 1 programs left out", r.stdout)
        noopt = next(l for l in r.stdout.splitlines() if l.startswith("noopt"))
        self.assertIn("90.0", noopt)
        self.assertNotIn("1090", noopt)


if __name__ == "__main__":
    unittest.main()
