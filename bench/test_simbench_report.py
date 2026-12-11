"""Tests of bench/simbench_report.py: python -m unittest bench/test_simbench_report.py"""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import simbench_report as sr  # noqa: E402

OLD_HEADER = ("program\tscenario\tcounting\tticks\tended\tactions\tvalues\tchecks\t"
              "condition_values\tmicros\tns_per_value\tfingerprint")
NEW_HEADER = ("program\tscenario\tcounting\tticks\tended\tactions\tvalues\tchecks\t"
              "condition_values\treevaluations\tarray_elements\tmicros\tns_per_value\tfingerprint")


class Report(unittest.TestCase):
    def write(self, text: str) -> Path:
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        p = Path(d.name) / "bench.tsv"
        p.write_text(text, encoding="utf-8")
        return p

    def new_file(self, print_a: str = "aaaa") -> Path:
        return self.write("\n".join([
            NEW_HEADER,
            f"0\tduel\tevery-tick\t625\tran\t10\t80\t5\t10\t900\t0\t2\t20.00\t{print_a}",
            "0\tduel\ton-change\t625\tWorkLimit { tick: 3 }\t1\t9\t0\t0\t0\t0\t1\t100.00\tbbbb",
            "7\t-\t-\t625\tparse error\t\t\t\t\t\t\t\t\t",
        ]) + "\n")

    def test_reads_runs_and_parse_errors(self):
        rows, unparsed = sr.read(self.new_file())
        self.assertEqual(unparsed, ["7"])
        self.assertEqual(len(rows), 2)
        r = rows[0]
        self.assertEqual(r.work, 90)  # actions + values (condition values are among them)
        self.assertEqual(r.reevaluations, 900)
        self.assertEqual(r.nanos, 2000)

    def test_files_without_the_reevaluation_column(self):
        p = self.write(OLD_HEADER + "\n0\tduel\tevery-tick\t625\tran\t10\t80\t5\t10\t2\t20.00\taaaa\n")
        rows, _ = sr.read(p)
        self.assertEqual(rows[0].reevaluations, 0)
        self.assertEqual(rows[0].work, 90)

    def test_rates(self):
        rows, _ = sr.read(self.new_file())
        self.assertAlmostEqual(sr.ns_per_value(rows), 3000 / 100)
        self.assertAlmostEqual(sr.ns_per_evaluation(rows), 3000 / 1000)
        self.assertEqual(sr.ns_per_value([]), 0.0)

    def test_baseline_comparison(self):
        new, _ = sr.read(self.new_file())
        same, _ = sr.read(self.new_file())
        self.assertEqual(sr.compare(new, same), ([], []))
        changed, _ = sr.read(self.new_file(print_a="cccc"))
        self.assertEqual(sr.compare(new, changed)[0], [("0", "duel", "every-tick")])
        longer = [r.__class__(**{**r.__dict__, "ticks": 100}) for r in same]
        self.assertEqual(len(sr.compare(new, longer)[0]), 2)

    def test_main_fails_when_outcomes_differ(self):
        a, b = self.new_file(), self.new_file(print_a="cccc")
        out = a.with_name("report.md")
        self.assertEqual(sr.main([str(a), "--baseline", str(a), "--out", str(out)]), 0)
        text = out.read_text(encoding="utf-8")
        self.assertIn("0 of 2 runs differ by fingerprint (byte-identical)", text)
        self.assertIn("not parsed (7)", text)
        self.assertEqual(sr.main([str(a), "--baseline", str(b), "--out", str(out)]), 1)
        # A baseline missing a run fails too: the check must not pass vacuously.
        short = self.write(NEW_HEADER + "\n0\tduel\tevery-tick\t625\tran\t10\t80\t5\t10\t900\t0\t2\t20.00\taaaa\n")
        self.assertEqual(sr.main([str(a), "--baseline", str(short), "--out", str(out)]), 1)


if __name__ == "__main__":
    unittest.main()
