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
from refmodel.obs import Trace, compare, is_unknown  # noqa: E402
from refmodel.params import Params  # noqa: E402

M = Params.measured()

try:
    BINARY = sim.find_binary()
except FileNotFoundError:
    BINARY = None

POOL = 60  # candidate sequences: run.sequences(POOL, 1000), as the README run

# Model mutants the simulator is expected to agree with: the simulator
# itself differs from the measured row the mutant flips (README findings).
# None since 019ace8: C19 went with d5d1361 and T8 with sim-ledger, so
# no_left_event_on_bot_leave (EXTRA_MODEL_MUTANTS) must be killed too.
_LEFT = "only `game` sequences arm the left rule's readings; test_the_left_rule_reads_as_in_game kills it"
KNOWN_SURVIVORS: dict[str, str] = {"left_rule_reads_leaver_yes": _LEFT, "leaver_exists_yes": _LEFT}


def pick(seqs):
    """The first sequence of each MIX entry, then (greedy, in seed order)
    one sequence per model mutant on which the model itself tells the
    mutant apart, so every mutant has a chance to be killed."""
    allm = {**mutants.MODEL_MUTANTS, **mutants.EXTRA_MODEL_MUTANTS}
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
        good = P.run(s, M).obs[0]
        bad = good.__class__(**{**good.__dict__, field: value})
        _, _, fs = run.classify(s, Trace(obs=(bad,)))
        return {f.cls for f in fs if f.field == field}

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

    def test_no_measured_findings(self):
        """The simulator agrees with every measured row (phase3/main since
        019ace8; README). On d5d1361 this failed with T8: the bots world
        fired no Player Left Match. Any measured finding is a regression."""
        found = [(res.seed, f.field, f.rows) for res in self.results for f in res.findings if f.cls == "measured"]
        self.assertEqual(found, [])

    def test_player_left_match_fires_as_measured(self):
        """T8, positively: on every checkpoint where the model has the left
        rule fired at least once, the simulator shows the same count. It
        needs such checkpoints to exist, so it cannot pass vacuously."""
        checked = 0
        for seq, trace in self.pairs:
            for mo, so in zip(P.run(seq, M).obs, trace.obs):
                if mo.halted or so.halted or not mo.lifecycle:
                    continue
                want = dict(mo.lifecycle).get("left_fired")
                if want is None or is_unknown(want) or want < 1:
                    continue
                checked += 1
                self.assertEqual(dict(so.lifecycle).get("left_fired"), want, (seq.seed, mo.label))
        self.assertGreater(checked, 0, "no checkpoint after a leave was compared")

    def test_model_mutants_are_killed_by_the_simulator(self):
        kills = run.mutant_kills(self.pairs)
        for name in {**mutants.MODEL_MUTANTS, **mutants.EXTRA_MODEL_MUTANTS}:
            if name in KNOWN_SURVIVORS:
                continue
            with self.subTest(mutant=name):
                self.assertTrue(kills[name], f"{name} agrees with the simulator as well as the model")

    def test_the_left_rule_reads_as_in_game(self):
        """C32, C33: the leaver's tag reads 0, it does not exist, it equals the
        stored reference; and both model mutants of those rows are killed."""
        s = P.Seq(ops=(P.Join("b1"), P.LeftRuleReads("b1"), P.Checkpoint("pre"), P.Leave("b1"), P.Checkpoint("k")),
                  players=("host", "b1"), vars=())
        res, r = run.run_one(s, BINARY)
        self.assertEqual(res.findings, [])
        life = dict(r.trace.obs[-1].lifecycle)
        self.assertEqual((life["left_fired"], life["left_tag"], life["left_exists"], life["left_eq"]), (1, 0, 0, 1))
        kills = run.mutant_kills([(P.lower(s), r.trace)])
        for name in KNOWN_SURVIVORS:
            self.assertTrue(kills[name], name)

    def test_emitted_program_is_a_pure_function_of_the_sequence(self):
        s = P.lower(generate(1001, "sim", "lib", "regression"))
        self.assertEqual(emit.ovr(s), emit.ovr(P.lower(generate(1001, "sim", "lib", "regression"))))


if __name__ == "__main__":
    unittest.main()
