"""End-to-end differential run against the simulator (needs `overrust`).

The binary is $OVERRUST (diff/sim.py has no default path: name the
build); without it the end-to-end tests are skipped. The classifier
tests need no binary.

    python -I verify/lib/test_diff.py
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from diff import emit, run, sim  # noqa: E402
from gen import mutants  # noqa: E402
from gen.generate import generate  # noqa: E402
from refmodel import pools as P  # noqa: E402
from refmodel.obs import Trace, compare  # noqa: E402
from refmodel.params import Params  # noqa: E402

M = Params.measured()
HYP = M.with_value("exists_after_destroy.icon", "yes")  # a concrete simulator reading

try:
    BINARY = sim.find_binary()
except FileNotFoundError:
    BINARY = None

POOL = 60  # candidate sequences: run.sequences(POOL, 1000), as the README run

# Model mutants the simulator is expected to agree with: the simulator
# itself differs from the measured row the mutant flips (README findings).
# None among MODEL_MUTANTS on phase3/main d5d1361; the C19 survivor of the
# 2026-12-12 build is gone. (EXTRA_MODEL_MUTANTS' no_left_event_on_bot_leave
# survives by T8 and is not checked here.)
KNOWN_SURVIVORS: dict[str, str] = {}


def pick(seqs):
    """The first sequence of each MIX entry, then (greedy, in seed order)
    one sequence per model mutant on which the model itself tells the
    mutant apart, so every mutant has a chance to be killed."""
    allm = dict(mutants.MODEL_MUTANTS)
    chosen = list(seqs[: len(run.MIX)])
    for name, mp in allm.items():
        if any(not compare(P.run(P.lower(s), M), P.run(P.lower(s), mp)).agree for s in chosen):
            continue
        hit = next((s for s in seqs if not compare(P.run(P.lower(s), M), P.run(P.lower(s), mp)).agree), None)
        if hit is not None:
            chosen.append(hit)
    return chosen


class Classifier(unittest.TestCase):
    """The classifier alone, on made-up simulator traces (no binary)."""

    def _cls(self, kind, field, value):
        s = P.Seq(ops=(P.Create(kind, "a"), P.Destroy("effect" if kind == "effect" else kind, "a"),
                       P.Checkpoint("k")), players=("host",), vars=(("a", kind),))
        good = P.run(s, HYP).obs[0]
        bad = good.__class__(**{**good.__dict__, field: value})
        _, _, fs = run.classify(s, Trace(obs=(bad,)))
        return {f.cls for f in fs}

    def test_unmeasured_kinds_are_assumed_not_discrepancies(self):
        self.assertEqual(self._cls("icon", "entity_count", 1), {"assumed"})   # C7b
        self.assertEqual(self._cls("hud", "text_count", 1), {"assumed"})      # C7b
        self.assertEqual(self._cls("effect", "entity_count", 1), {"measured"})  # C7

    def test_icon_handles_rest_on_c14b(self):
        s = P.Seq(ops=(P.Create("icon", "a"), P.Checkpoint("k")), players=("host",), vars=(("a", "icon"),))
        good = P.run(s, M).obs[0]
        bad = good.__class__(**{**good.__dict__, "handles": tuple((v, -1 if v == "a" else c) for v, c in good.handles)})
        _, _, fs = run.classify(s, Trace(obs=(bad,)))
        self.assertEqual([(f.cls, f.field) for f in fs], [("assumed", "h:a")])


@unittest.skipIf(BINARY is None, "no overrust binary")
class EndToEnd(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.results = []
        cls.pairs = []
        for seq in pick(list(run.sequences(POOL, 1000))):
            res, r = run.run_one(seq, BINARY)
            cls.results.append(res)
            if r.trace is not None:
                cls.pairs.append((P.lower(seq), r.trace))

    def test_every_run_finishes_and_decodes(self):
        for res in self.results:
            self.assertFalse([f for f in res.findings if f.cls == "runner"], res.seed)
            self.assertGreater(res.compared, 100, res.seed)

    def test_every_difference_is_explained(self):
        for res in self.results:
            for f in res.findings:
                self.assertNotEqual(f.cls, "unexplained", (res.seed, f))

    def test_known_simulator_differences_are_classed_measured(self):
        """The one simulator difference from a measured row on phase3/main
        d5d1361 (README): Player Left Match is not fired in the
        `--scenario bots` world (T8; sim/script.rs fires it only when
        script.on). Any other measured difference is new."""
        known = {("life:left_fired", ("T8",))}
        for res in self.results:
            for f in res.findings:
                if f.cls == "measured":
                    family = f.field if f.field.startswith("life:") else f.field.split(":")[0]
                    self.assertIn((family, f.rows), known, (res.seed, f))

    def test_model_mutants_are_killed_by_the_simulator(self):
        kills = run.mutant_kills(self.pairs)
        for name in mutants.MODEL_MUTANTS:
            if name in KNOWN_SURVIVORS:
                continue
            with self.subTest(mutant=name):
                self.assertTrue(kills[name], f"{name} agrees with the simulator as well as the model")

    def test_emitted_program_is_a_pure_function_of_the_sequence(self):
        s = P.lower(generate(1001, "sim", "lib", "regression"))
        self.assertEqual(emit.ovr(s), emit.ovr(P.lower(generate(1001, "sim", "lib", "regression"))))


if __name__ == "__main__":
    unittest.main()
