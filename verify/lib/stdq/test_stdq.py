"""Tests of the std qualification harness.

    python -I verify/lib/stdq/test_stdq.py            # offline tests
    OVERRUST=<exe> python -I verify/lib/stdq/test_stdq.py   # also the end-to-end ones
"""

from __future__ import annotations

import os
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from stdq import common, gen_limits, gen_props, refs  # noqa: E402

HERE = Path(__file__).resolve().parent
EXE = os.environ.get("OVERRUST")


class Determinism(unittest.TestCase):
    def test_same_seed_same_bytes(self):
        for name, make in gen_props.ALL.items():
            self.assertEqual(make(7).source, make(7).source, name)

    def test_other_seed_other_program(self):
        for name, make in gen_props.ALL.items():
            self.assertNotEqual(make(7).source, make(8).source, name)

    def test_limit_programs_fixed(self):
        a = [p.source for p in gen_limits.programs()]
        b = [p.source for p in gen_limits.programs()]
        self.assertEqual(a, b)

    def test_every_case_described(self):
        for name, make in gen_props.ALL.items():
            prog = make(3)
            for test in prog.cases:
                self.assertIn(f"fn {test}()", prog.source)


class References(unittest.TestCase):
    def test_wrap_into_0_n(self):
        for x in (-7.5, -0.1, 0, 3, 13.25):
            self.assertTrue(0 <= refs.wrap(x, 4) < 4)
        self.assertIsNone(refs.wrap(3, 0))

    def test_folded_angle(self):
        self.assertEqual(refs.folded_angle(-90), 90)
        self.assertEqual(refs.folded_angle(270), 90)
        self.assertEqual(refs.folded_angle(720), 0)

    def test_undefined_inputs_are_none(self):
        self.assertIsNone(refs.clamp(1, 5, 0))
        self.assertIsNone(refs.inverse_lerp(2, 2, 3))
        self.assertIsNone(refs.approach(0, 1, -1))
        self.assertEqual(refs.percent(3, 0), 0.0)


class Traceability(unittest.TestCase):
    """Every probe names a contract row that the contracts define."""

    def test_probe_rows_exist_in_contracts(self):
        text = "".join(p.read_text(encoding="utf-8") for p in (HERE / "contracts").glob("*.md"))
        for prog in gen_limits.programs():
            for name in re.findall(r"fn ((?:probe|limit)_[a-z]\d+)_", prog.source):
                row = name.split("_")[1].upper()
                self.assertRegex(text, rf"\| {row} \|", f"{prog.name}: {name} names no contract row {row}")

    def test_questions_cited_in_contracts_are_listed(self):
        questions = (HERE / "QUESTIONS.md").read_text(encoding="utf-8")
        for path in (HERE / "contracts").glob("*.md"):
            for q in set(re.findall(r"Q-[A-Z]+\d+", path.read_text(encoding="utf-8"))):
                self.assertIn(f"**{q}**", questions, f"{path.name} cites {q}")


class Pastes(unittest.TestCase):
    def test_no_forbidden_string(self):
        for path in (HERE / "pastes").glob("*"):
            if path.suffix in (".ovr", ".ow", ".txt", ".md"):
                for bad in common.FORBIDDEN_IN_PASTES:
                    self.assertNotIn(bad, path.read_text(encoding="utf-8"), path.name)

    def test_manifest_matches(self):
        lines = (HERE / "pastes" / "MANIFEST.tsv").read_text(encoding="utf-8").splitlines()
        for line in lines[1:]:
            name, ow_hash, src_hash = line.split("\t")
            self.assertEqual(common.sha256_file(HERE / "pastes" / name), ow_hash, name)
            self.assertEqual(common.sha256_file(HERE / "pastes" / name.replace(".ow", ".ovr")), src_hash, name)


@unittest.skipUnless(EXE, "set OVERRUST to run the end-to-end tests")
class CheckingTheChecker(unittest.TestCase):
    """Mutate the expected side of generated programs: each mutant must fail."""

    MUTANTS = {
        "timer": [(r"se = total_time_elapsed\(\) \+ ", "se = total_time_elapsed() + 0.3 + "),
                  (r"sc = total_time_elapsed\(\) \+ ", "sc = total_time_elapsed() + 0.2 + ")],
        "round": [(r"ph = 2;", "ph = 1;"), (r"rn \+= 1;", "rn += 2;")],
        "zone": [(r"(c = Circle::at\(vector\([^)]*\)), ([0-9.]+)\);", r"\1, \2 + 3);")],
        "math": [(r"    if abs\(\(wrap\(", "    if abs((0.01 + wrap(")],
        "vec": [(r"    if distance_between\(midpoint\(", "    if distance_between(vector(0.5, 0, 0) + midpoint(")],
        "array": [(r"x \* 2 \+ g0\)", "x * 2 + g0 + 0.01)")],
    }

    def test_mutants_fail(self):
        tmp = tempfile.TemporaryDirectory(prefix="stdq-mut-")
        self.addCleanup(tmp.cleanup)
        folder = Path(tmp.name)
        for name, pairs in self.MUTANTS.items():
            src = gen_props.ALL[name](1).source
            for i, (pat, rep) in enumerate(pairs):
                mutated, n = re.subn(pat, rep, src)
                self.assertGreater(n, 0, f"{name} mutant {i} did not apply")
                path = common.write_temp(mutated, f"m_{name}_{i}.ovr", folder)
                run = common.run_tests(EXE, path)
                self.assertTrue(run.failed, f"{name} mutant {i} survived")

    def test_identity_detects_a_mode_change(self):
        # control: a global beside the tests is part of the mode, so the output must change
        mode = (HERE / "modes" / "arena.ovr").read_text(encoding="utf-8")
        tmp = tempfile.TemporaryDirectory(prefix="stdq-id-")
        self.addCleanup(tmp.cleanup)
        folder = Path(tmp.name)
        a = common.compile_text(EXE, common.write_temp(mode, "a.ovr", folder))
        b = common.compile_text(EXE, common.write_temp(mode + "\nglobal extra_probe: Number = 3;\n", "b.ovr", folder))
        self.assertNotEqual(a, b)


if __name__ == "__main__":
    unittest.main()
