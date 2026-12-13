"""Tests of the reference model (refmodel/), one or more per contract row.

    python -I -m unittest discover -s verify/lib -p "test_*.py"
"""

from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from refmodel import contract  # noqa: E402
from refmodel import libspec as L  # noqa: E402
from refmodel import pools as P  # noqa: E402
from refmodel.obs import UNKNOWN, Trace, compare, is_unknown  # noqa: E402
from refmodel.params import Params, hypotheses  # noqa: E402

M = Params.measured()


def seq(*ops, vars=(), players=("host", "b1"), pools=()):
    return P.Seq(ops=tuple(ops), players=players, vars=tuple(sorted(vars)), pools=tuple(pools))


def last(s, p=M):
    return P.run(s, p).obs[-1]


class ContractCoverage(unittest.TestCase):
    def test_every_known_row_is_implemented_or_out_of_scope(self):
        src = (HERE / "refmodel" / "pools.py").read_text() + (HERE / "refmodel" / "libspec.py").read_text()
        marked = set(re.findall(r'"((?:C|T|X)\d+[a-z]?)"', src))
        for row, (status, _, _) in contract.ROWS.items():
            if status == "unknown":
                continue
            with self.subTest(row=row):
                self.assertTrue(row in marked or row in contract.OUT_OF_MODEL, f"{row} is neither modelled nor out of scope")

    def test_status_words(self):
        for row, (status, _, _) in contract.ROWS.items():
            self.assertIn(status, ("measured", "derived", "assumed", "unknown"), row)

    def test_unknown_params_default_unknown(self):
        keys = M.unknown_keys()
        self.assertEqual(keys, ["id_reuse", "exists_after_leave.beam", "exists_after_leave.effect",
                                "leave_removes_own.world_bar", "leave_removes_viewer_only.beam",
                                "leave_removes_viewer_only.hud_bar", "leave_removes_viewer_only.world",
                                "leave_removes_viewer_only.world_bar"])

    def test_the_2026_12_13_readings(self):
        """What the sitting measured, as the game showed it (NOTES.md runs 1-9, 21, 25)."""
        for key, value in (("exists_after_destroy.icon", "no"), ("exists_after_destroy.beam", "yes"),
                           ("destroy_null", "noop"), ("destroy_dead", "noop"), ("destroy_wrong_kind", "noop"),
                           ("lce_after_wait", "global_last"), ("leave_removes_own.beam", "yes"),
                           ("leave_removes_own.world", "yes"), ("leave_removes_own.hud_bar", "yes"),
                           ("leave_removes_viewer_only.icon", "no"), ("left_rule_reads_leaver", "no"),
                           ("leaver_exists_in_left_tick", "no"), ("leaver_equals_stored", "yes")):
            self.assertEqual(M.get(key), value, key)


class Pools(unittest.TestCase):
    def test_c1_entity_kinds_share_one_cap(self):
        o = last(seq(P.CreateN("effect", 100, 20), P.CreateN("icon", 100, 20), P.CreateN("beam", 10, 20), P.Checkpoint("k")))
        self.assertEqual(o.entity_count, 128)

    def test_c2_texts_have_their_own_cap(self):
        o = last(seq(P.CreateN("effect", 128, 20), P.CreateN("hud", 130, 20), P.Checkpoint("k")))
        self.assertEqual((o.entity_count, o.text_count), (128, 128))

    def test_c3_bars_share_the_text_cap_and_param_no(self):
        s = seq(P.CreateN("hud", 100, 20), P.CreateN("hud_bar", 100, 20), P.Checkpoint("k"))
        self.assertEqual(last(s).text_count, 128)
        self.assertEqual(last(s, M.with_value("bars_share_text_cap", "no")).text_count, 200)

    def test_c4_c5_one_slot_per_text_whatever_visible_to(self):
        s = seq(P.Create("hud", None, "global", "all"), P.Create("hud", None, "global", "none"), P.Checkpoint("k"))
        self.assertEqual(last(s).text_count, 2)

    def test_c10_refused_entity_is_null(self):
        s = seq(P.CreateN("effect", 128, 20), P.Create("icon", "h"), P.Checkpoint("k"), vars=[("h", "icon")])
        self.assertEqual(last(s).handle("h"), -1)

    def test_c11_refused_text_keeps_previous_lti(self):
        s = seq(P.CreateN("hud", 127, 20), P.Create("hud", "a"), P.Create("world", "b"), P.Checkpoint("k"),
                vars=[("a", "hud"), ("b", "world")])
        o = last(s)
        self.assertEqual(o.handle("a"), o.handle("b"))
        self.assertEqual(o.handle("a"), 127)
        self.assertEqual(last(s, M.with_value("text_refused_lti", "null")).handle("b"), -1)

    def test_c12_codes_are_first_creation_index(self):
        s = seq(P.Create("effect", "a"), P.Create("hud", "b"), P.Checkpoint("k"), vars=[("a", "effect"), ("b", "hud")])
        o = last(s)
        self.assertEqual((o.handle("a"), o.handle("b"), o.handle("@lce"), o.handle("@lti")), (0, 1, 0, 1))

    def test_c7_c8_destroy_frees_a_slot_in_the_same_tick(self):
        s = seq(P.CreateN("effect", 127, 20), P.Create("effect", "a"), P.Destroy("effect", "a"),
                P.Create("effect", "b"), P.Checkpoint("k"), vars=[("a", "effect"), ("b", "effect")])
        o = last(s, M.with_value("id_reuse", "never"))
        self.assertEqual(o.entity_count, 128)
        self.assertEqual(o.handle("b"), 128)

    def test_c7_c14_measured_for_effects_only(self):
        """C7 and C14 were measured on effects (and C14 on texts); the other
        kinds rest on the assumed rows C7b and C14b. C8 was measured on
        effects, then (C8b, P7 B) on icons and beams."""
        def rows_after(kind):
            s = seq(P.Create(kind, "a"), P.Destroy("effect" if kind in ("effect", "beam") else kind, "a"),
                    P.Checkpoint("k"), vars=[("a", kind)])
            return set(last(s).rows)
        self.assertTrue({"C7", "C8"} <= rows_after("effect"))
        self.assertFalse({"C7b", "C8b"} & rows_after("effect"))
        self.assertTrue({"C7b", "C8b"} <= rows_after("icon"))
        self.assertNotIn("C7", rows_after("icon"))
        self.assertIn("C7b", rows_after("hud"))
        for kind, extra in (("icon", {("h:a", ("C14b",)), ("h:@lce", ("C14b",))}), ("effect", set())):
            o = last(seq(P.Create(kind, "a"), P.Checkpoint("k"), vars=[("a", kind)]))
            self.assertEqual(set(o.extra), extra, kind)
        for row, status in (("C7b", "assumed"), ("C8b", "measured"), ("C14b", "assumed")):
            self.assertEqual(contract.status(row), status, row)

    def test_c9_measured_for_hud_texts_only(self):
        def rows(first, then):
            s = seq(P.CreateN("hud", 127, 20), P.Create(first, "a"), P.Destroy(first, "a"), P.Create(then, "b"),
                    P.Checkpoint("k"), vars=[("a", first), ("b", then)])
            return {"C9", "C9b"} & set(last(s).rows)
        self.assertEqual(rows("hud", "hud"), {"C9"})
        self.assertEqual(rows("hud", "world"), {"C9b"})
        self.assertEqual(rows("world", "hud"), {"C9b"})
        self.assertEqual(contract.status("C9b"), "assumed")

    def test_c9_text_slot_same_tick_param(self):
        s = seq(P.CreateN("hud", 127, 20), P.Create("hud", "a"), P.Destroy("hud", "a"), P.Create("hud", "b"),
                P.Checkpoint("k"), vars=[("a", "hud"), ("b", "hud")])
        self.assertEqual(last(s).text_count, 128)
        self.assertEqual(last(s, M.with_value("text_slot_same_tick", "no")).text_count, 127)
        s2 = seq(*(s.ops[:3] + (P.Tick(1),) + s.ops[3:]), vars=s.vars)
        self.assertEqual(last(s2, M.with_value("text_slot_same_tick", "no")).text_count, 128)

    def test_c13_new_ids_after_a_death_are_unknown_codes(self):
        s = seq(P.Create("effect", "a"), P.Destroy("effect", "a"), P.Create("effect", "b"), P.Checkpoint("k"),
                vars=[("a", "effect"), ("b", "effect")])
        self.assertTrue(is_unknown(last(s).handle("b")))
        self.assertEqual(last(s, M.with_value("id_reuse", "never")).handle("b"), 1)
        self.assertIn("id_reuse", P.run(s, M).touched)

    def test_c17_c18_exists_after_destroy(self):
        s = seq(P.Create("effect", "a"), P.Create("icon", "b"), P.Destroy("effect", "a"), P.Destroy("icon", "b"),
                P.Checkpoint("k"), vars=[("a", "effect"), ("b", "icon")])
        e = dict(last(s).exists)
        self.assertEqual((e["a"], e["b"]), (1, 0))
        s = seq(P.Create("beam", "a"), P.Destroy("effect", "a"), P.Checkpoint("k"), vars=[("a", "beam")])
        self.assertEqual(dict(last(s).exists)["a"], 1)

    def test_c19_c26_c28_leave_removes_own_and_icon_reads_false(self):
        s = seq(P.Join("b1"), P.Create("icon", "i", "b1", "all"), P.Create("hud", "t", "b1", "all"),
                P.Create("effect", "f", "b1", "none"), P.Checkpoint("in"), P.Leave("b1"), P.Checkpoint("out"),
                vars=[("f", "effect"), ("i", "icon"), ("t", "hud")])
        a, b = P.run(s, M).obs
        self.assertEqual((a.entity_count, a.text_count), (2, 1))
        self.assertEqual((b.entity_count, b.text_count), (0, 0))
        self.assertEqual(dict(b.exists)["i"], 0)
        self.assertEqual(dict(b.lifecycle)["left_fired"], 1)

    def test_c27_c29_x1_others_stay(self):
        s = seq(P.Join("b1"), P.Create("hud", None, "global", "b1"), P.Create("effect", None, "global", "b1"),
                P.Create("icon", None, "global", "all"), P.Leave("b1"), P.Checkpoint("k"))
        o = last(s)
        self.assertEqual((o.entity_count, o.text_count), (2, 1))

    def test_c30_unknown_leave_taints_and_hypotheses_decide(self):
        s = seq(P.Join("b1"), P.Create("world_bar", None, "b1", "all"), P.Leave("b1"), P.Checkpoint("k"))
        self.assertTrue(is_unknown(last(s).text_count))
        self.assertEqual(P.run(s, M).taint, ("C30b",))
        counts = {a["leave_removes_own.world_bar"]: P.run(s, p).obs[-1].text_count
                  for a, p in hypotheses(P.run(s, M).touched)}
        self.assertEqual(counts, {"yes": 0, "no": 1})

    def test_c30_the_leavers_own_beam_text_and_bar_go(self):
        s = seq(P.Join("b1"), P.Create("beam", None, "b1", "all"), P.Create("world", None, "b1", "all"),
                P.Create("hud_bar", None, "b1", "all"), P.Leave("b1"), P.Checkpoint("k"))
        self.assertEqual((last(s).entity_count, last(s).text_count), (0, 0))

    def test_c32_c33_the_left_rule(self):
        """The leaver's tag reads 0 (not 42), it does not exist, it equals the stored reference."""
        s = seq(P.Join("b1"), P.LeftRuleReads("b1"), P.Leave("b1"), P.Checkpoint("k"))
        life = dict(last(s).lifecycle)
        self.assertEqual((life["left_tag"], life["left_exists"], life["left_eq"]), (0, 0, 1))

    def test_c20_destroy_null(self):
        s = seq(P.Destroy("effect", "a"), P.Checkpoint("k"), vars=[("a", "effect")])
        self.assertEqual(last(s).entity_count, 0)
        self.assertTrue(last(s, M.with_value("destroy_null", "fault")).halted)

    def test_c21_wrong_kind(self):
        s = seq(P.Create("icon", "a"), P.Destroy("effect", "a"), P.Checkpoint("k"), vars=[("a", "icon")])
        self.assertEqual(last(s).entity_count, 1)
        self.assertIn("C21", last(s).rows)
        other = seq(P.Create("icon", "a"), P.Destroy("hud", "a"), P.Checkpoint("k"), vars=[("a", "icon")])
        self.assertIn("C21b", last(other).rows)
        self.assertEqual(last(s, M.with_value("destroy_wrong_kind", "destroys")).entity_count, 0)

    def test_c22_destroy_effect_removes_beams(self):
        s = seq(P.Create("beam", "a"), P.Destroy("effect", "a"), P.CreateN("beam", 3, 8), P.DestroyAll("effect"),
                P.Checkpoint("k"), vars=[("a", "beam")])
        self.assertEqual(last(s).entity_count, 0)

    def test_c24_c25_death_and_respawn_remove_nothing(self):
        s = seq(P.Join("b1"), P.Create("effect", None, "b1", "all"), P.Die("b1"), P.Checkpoint("d"),
                P.Respawn("b1"), P.Checkpoint("r"))
        self.assertEqual([o.entity_count for o in P.run(s, M).obs], [1, 1])

    def test_x2_join_sets_lce_to_the_bot(self):
        s = seq(P.Create("effect", None), P.Join("b1"), P.Checkpoint("k"))
        self.assertEqual(last(s).handle("@lce"), -2)

    def test_c16_own_rule_creation_and_main_lce(self):
        s = seq(P.Join("b1"), P.Create("effect", None, "b1", "all"), P.Checkpoint("k"))
        self.assertEqual(last(s).handle("@lce"), 0)
        self.assertEqual(last(s, M.with_value("lce_after_wait", "own_last")).handle("@lce"), -2)

    def test_state_is_immutable(self):
        w = P.initial(("host", "b1"), {"a": "effect"})
        w2, _ = P.step(w, P.Create("effect", "a"), M)
        self.assertEqual(w.live, ())
        self.assertEqual(len(w2.live), 1)

    def test_compare_skips_unknown_and_counts(self):
        s = seq(P.Create("effect", "a"), P.Destroy("effect", "a"), P.Create("effect", "b"), P.Checkpoint("k"),
                vars=[("a", "effect"), ("b", "effect")])
        model = P.run(s, M)
        other = P.run(s, M.with_value("id_reuse", "never"))
        c = compare(model, other)
        self.assertTrue(c.agree)
        self.assertGreater(c.skipped, 0)
        self.assertIn("C13", c.skipped_rows)
        bad = Trace(obs=(other.obs[0].__class__(**{**other.obs[0].__dict__, "entity_count": 5}),))
        self.assertFalse(compare(model, bad).agree)


class LibSpec(unittest.TestCase):
    POOLS = [("P", "effect", 2)]

    def test_keep_appends_and_destroys_when_full(self):
        s = seq(P.Create("effect", "a"), L.Keep("P", "a", "global"), P.Create("effect", "b"), L.Keep("P", "b", "global"),
                P.Create("effect", "c"), L.Keep("P", "c", "global"), P.Checkpoint("k"),
                vars=[("a", "effect"), ("b", "effect"), ("c", "effect")], pools=self.POOLS)
        o = last(s)
        self.assertEqual(dict(o.pool_len)["P"], 2)
        self.assertEqual(o.entity_count, 2)

    def test_keep_of_none_destroys_null(self):
        s = seq(P.CreateN("effect", 128, 20), P.Create("effect", "a"), L.Keep("P", "a", "global"), P.Checkpoint("k"),
                vars=[("a", "effect")], pools=self.POOLS)
        lowered = P.lower(s, M.with_value("destroy_null", "noop"))
        self.assertIn(P.Destroy("effect", "a"), lowered.ops)
        self.assertIn("C20", P.run(s, M).obs[-1].rows)

    def test_release_gone_and_recycle_oldest(self):
        s = seq(P.Join("b1"), P.Create("effect", "a"), L.Keep("P", "a", "b1"), P.Create("effect", "b"),
                L.Keep("P", "b", "global"), P.Leave("b1"), L.GlueLeave("b1"), P.Checkpoint("k"),
                L.RecycleOldest("P"), P.Checkpoint("r"),
                vars=[("a", "effect"), ("b", "effect")], pools=self.POOLS)
        k, r = P.run(s, M).obs
        self.assertEqual(dict(k.pools)["P"], ((1, -1),))
        self.assertEqual((k.entity_count, r.entity_count), (1, 0))

    def test_handle_destroy_resets_and_free(self):
        s = seq(P.Create("hud", "a"), L.HandleDestroy("a"), L.TextsFree("f", 8), L.TextsFit("g", 121, 8),
                P.Checkpoint("k"), vars=[("a", "hud")])
        o = last(s)
        self.assertEqual(o.handle("a"), -1)
        life = dict(o.lifecycle)
        self.assertEqual((life["n:f"], life["n:g"]), (120, 0))

    def test_ui_line_at_the_cap_names_another_text(self):
        s = seq(P.CreateN("hud", 127, 20), L.UiLine("hud", "a"), L.UiLine("world", "b"), P.Checkpoint("k"),
                vars=[("a", "hud"), ("b", "world")])
        o = last(s)
        self.assertEqual(o.handle("a"), o.handle("b"))  # design finding 1


if __name__ == "__main__":
    unittest.main()
