"""Tests of the generator (gen/): determinism, format, constraints, oracles.

    python -I verify/lib/test_gen.py
"""

from __future__ import annotations

import subprocess
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from gen import oracles  # noqa: E402
from gen.generate import TARGETS, generate, score  # noqa: E402
from gen.ops import seq_from_json, seq_hash, seq_to_json  # noqa: E402
from gen.shrink import shrink, valid  # noqa: E402
from refmodel import pools as P  # noqa: E402
from refmodel.obs import Trace  # noqa: E402
from refmodel.params import Params  # noqa: E402

M = Params.measured()
COMBOS = [(t, l, k) for t in ("sim", "game") for l in ("game", "lib") for k in ("regression", "probe")]

_SNIPPET = (
    "import sys; sys.path.insert(0, sys.argv[1]);"
    "from gen.generate import generate; from gen.ops import seq_to_json;"
    "print(seq_to_json(generate(int(sys.argv[2]), sys.argv[3], sys.argv[4], sys.argv[5])))"
)


def verdicts(seq):
    ref = oracles.reference(seq, M)
    return sorted((v.oracle, v.label, v.detail) for v in oracles.check(seq, ref.trace, ref))


class Determinism(unittest.TestCase):
    def test_same_seed_same_bytes_and_verdicts_in_process(self):
        for t, l, k in COMBOS:
            for seed in (0, 7, 4127):
                with self.subTest(t=t, l=l, k=k, seed=seed):
                    a, b = generate(seed, t, l, k), generate(seed, t, l, k)
                    self.assertEqual(seq_to_json(a), seq_to_json(b))
                    self.assertEqual(verdicts(a), verdicts(b))
                    self.assertEqual(P.run(a, M), P.run(b, M))

    def test_same_seed_same_bytes_across_processes(self):
        for t, l, k in (("sim", "lib", "regression"), ("game", "game", "probe")):
            outs = {subprocess.run([sys.executable, "-I", "-c", _SNIPPET, str(HERE), "4127", t, l, k],
                                   capture_output=True, text=True, check=True).stdout for _ in range(2)}
            self.assertEqual(len(outs), 1)
            self.assertEqual(outs.pop().strip(), seq_to_json(generate(4127, t, l, k)))

    def test_different_seeds_differ(self):
        self.assertNotEqual(seq_hash(generate(1)), seq_hash(generate(2)))


class Format(unittest.TestCase):
    def test_json_round_trip(self):
        for t, l, k in COMBOS:
            s = generate(11, t, l, k)
            back = seq_from_json(seq_to_json(s))
            self.assertEqual(back, s)
            self.assertEqual(seq_hash(back), seq_hash(s))

    def test_canonical_json(self):
        j = seq_to_json(generate(3))
        self.assertTrue(j.startswith('{"kind":'))
        self.assertNotIn(", ", j)


class Constraints(unittest.TestCase):
    def test_limits_by_target(self):
        for t, l, k in COMBOS:
            cfg = TARGETS[t]
            for seed in range(25):
                s = generate(seed, t, l, k)
                with self.subTest(t=t, l=l, k=k, seed=seed):
                    self.assertLessEqual(len(s.ops), cfg["max_ops"])
                    if t == "game":
                        self.assertLessEqual(sum(isinstance(o, P.Checkpoint) for o in s.ops), cfg["max_cp"])
                    heavy = most = 0
                    for o in P.lower(s).ops:
                        if isinstance(o, (P.Tick, P.Checkpoint, P.Join, P.Die, P.Respawn, P.Leave, P.CreateN)) or (
                                isinstance(o, P.Create) and o.maker != "global"):
                            heavy = 0
                        heavy += P.heavy(o)
                        most = max(most, heavy)
                    self.assertLessEqual(most, cfg["per_tick"])
                    self.assertLessEqual(sum(1 for p in s.players[1:]), cfg["max_bots"])

    def test_regression_sequences_never_taint(self):
        for t, l, _ in COMBOS:
            for seed in range(25):
                tr = P.run(generate(seed, t, l, "regression"), M)
                self.assertEqual((tr.taint, tr.halted), ((), None), (t, l, seed))

    def test_probes_end_in_a_null_wrong_or_dead_destroy(self):
        hit = sum(any(isinstance(o, P.Checkpoint) and o.label.startswith("probe:")
                      for o in generate(seed, "sim", "game", "probe").ops) for seed in range(20))
        self.assertGreaterEqual(hit, 15)

    def test_probes_touch_a_state_unknown(self):
        """A dead id's destroy under id reuse, or a leave whose outcome was never read."""
        hit = sum(bool(P.run(generate(seed, "sim", "game", "probe"), M).taint) for seed in range(20))
        self.assertGreaterEqual(hit, 5)

    def test_phases_reach_caps_and_lifecycle(self):
        caps = leaves = 0
        for seed in range(20):
            s = generate(seed, "sim", "game", "regression")
            labels = [o.label for o in s.ops if isinstance(o, P.Checkpoint)]
            caps += any(x.startswith("refused:") for x in labels)
            leaves += any(x.startswith("leave:") for x in labels)
            self.assertTrue(labels[-1].startswith("final"))
        self.assertGreaterEqual(caps, 15)
        self.assertGreaterEqual(leaves, 10)

    def test_probe_score_positive(self):
        self.assertGreater(score(generate(5, "game", "game", "probe")), 0)


class Oracles(unittest.TestCase):
    def test_model_trace_satisfies_game_oracles(self):
        for seed in range(30):
            s = generate(seed, "sim", "game", "regression")
            self.assertEqual(verdicts(s), [], seed)

    def test_each_game_oracle_fires_on_a_broken_trace(self):
        s = generate(2, "sim", "game", "regression")
        ref = oracles.reference(s, M)
        obs = list(ref.trace.obs)
        i = next(n for n, o in enumerate(obs) if o.label.startswith("final"))
        bad = obs[:i] + [obs[i].__class__(**{**obs[i].__dict__, "entity_count": 200})]
        got = {v.oracle for v in oracles.check(s, Trace(obs=tuple(bad)), ref)}
        self.assertTrue({"O1", "O2", "O8"} <= got)

    def test_shrink_keeps_failure_and_validity(self):
        s = generate(4, "sim", "game", "regression")
        target = next(o for o in s.ops if isinstance(o, P.Leave))

        def fails(x):
            return target in x.ops

        small = shrink(s, fails)
        self.assertTrue(valid(small))
        self.assertIn(target, small.ops)
        self.assertLess(len(small.ops), len(s.ops))


if __name__ == "__main__":
    unittest.main()
