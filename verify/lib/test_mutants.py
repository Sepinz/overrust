"""Checking the checker (design 3.6): every mutant must be killed.

Library mutants are killed in the model alone, by an oracle violation the
correct library expansion does not produce. They run on library
regression sequences generated under `destroy_null = noop`: `keep` of a
none handle destroys Null (design finding 6), so without that hypothesis
no regression sequence reaches the none path.

Model mutants (each measured parameter flipped) are killed by the
simulator backend: see test_diff.py (needs the overrust binary).

    python -I verify/lib/test_mutants.py
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from gen import mutants  # noqa: E402
from gen.generate import generate  # noqa: E402
from refmodel import libspec as L  # noqa: E402
from refmodel.params import Params  # noqa: E402

HYP = Params.measured().with_value("destroy_null", "noop")
SEEDS = range(40)


class LibraryMutants(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.seqs = [generate(s, t, "lib", "regression", HYP) for s in SEEDS for t in ("sim", "game")]

    def test_every_library_mutant_is_killed(self):
        for name in mutants.LIB_MUTANTS:
            with self.subTest(mutant=name):
                by = set()
                for s in self.seqs:
                    by |= {o for o, _ in mutants.lib_kills(s, name, HYP)}
                self.assertTrue(by, f"{name} survives every sequence")

    def test_expected_killers(self):
        want = {
            "keep_stores_none": "O10",
            "release_gone_no_destroy": "O12",
            "recycle_oldest_takes_newest": "O12",
            "texts_free_uses_127": "O13",
            "destroy_does_not_reset": "O12",
            "ui_adopts_lce": "O12",
        }
        for name, oracle in want.items():
            by = set()
            for s in self.seqs:
                by |= {o for o, _ in mutants.lib_kills(s, name, HYP)}
            self.assertIn(oracle, by, name)

    def test_correct_library_violates_only_o9_o14_finding_1(self):
        """The RFC library fails O14 (and O9) at the text cap under C11 =
        keep: design finding 1. Nothing else."""
        found = set()
        for s in self.seqs:
            found |= {o for o, _ in mutants.lib_violations(s, L.expand, HYP)}
        self.assertEqual(found, {"O9", "O14"})
        under_null = set()
        nul = HYP.with_value("text_refused_lti", "null")
        for s in self.seqs[:20]:
            under_null |= {o for o, _ in mutants.lib_violations(s, L.expand, nul)}
        self.assertNotIn("O14", under_null)


if __name__ == "__main__":
    unittest.main()
