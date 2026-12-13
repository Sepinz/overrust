"""Library mode (diff/libemit.py, diff/librun.py) and the library mutants.

    python -I verify/lib/test_libemit.py

Without a binary: the glue rules are the docs' blocks, the adaptation puts
E1/E2 with their events and E3 over every pool, and the program calls the
library. With $OVERRUST_ENTITY (a lib-entity build): the programs compile,
and on two sequences the library agrees with the control.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE / "gen"))

import lib_mutants  # noqa: E402
from diff import libemit, librun  # noqa: E402
from gen.generate import generate  # noqa: E402
from pastes.glue_notes import as_written  # noqa: E402
from refmodel import libspec as L  # noqa: E402
from refmodel import pools as P  # noqa: E402
from test_pastes import docs_glue  # noqa: E402

ENTITY = os.environ.get("OVERRUST_ENTITY")


def lib_seqs(n=6):
    return [libemit.adapt(generate(1000 + i, "sim", "lib", "regression" if i % 2 == 0 else "probe")) for i in range(n)]


class Adapter(unittest.TestCase):
    def test_no_glue_calls_the_leavers_variables_unmeasured(self):
        for f in ("diff/libemit.py", "pastes/p5.py", "pastes/p5ui.py"):
            text = " ".join((HERE / f).read_text(encoding="utf-8").replace("//", " ").split())
            self.assertNotRegex(text, r"leaver's variables is not measured", f)

    def test_glue_is_the_docs_blocks(self):
        docs = docs_glue()
        if not docs:
            self.skipTest("git cannot show 435897f:docs/std/entity.md")
        self.assertEqual([as_written(b) for b in libemit.GLUE], docs[:3])

    def test_fix_round_glue_is_the_docs_blocks(self):
        docs = docs_glue(libemit.FIX_COMMIT)
        if not docs:
            self.skipTest("git cannot show 0fb6ad6:docs/std/entity.md")
        self.assertEqual([as_written(b) for b in libemit.GLUE_FIX], docs[:3])

    def test_fix_round_makes_texts_through_create_and_declares_auras(self):
        seen = False
        for i in range(12):
            seq = libemit.adapt(generate(1000 + i, "sim", "lib", "regression" if i % 2 == 0 else "probe"), libemit.FIX)
            self.assertFalse(any(isinstance(o, L.UiLine) for o in seq.ops))
            src = libemit.ovr(seq, libemit.FIX)
            self.assertIn("global auras: Pool<Fx> = Pool::empty();", src)
            self.assertNotIn("player aura", src)
            self.assertNotIn("::adopt()", src.split("glue rules")[1].replace("Fx::adopt()", "").replace("Marker::adopt()", ""))
            for block in libemit.glue(seq.pools, libemit.FIX):
                self.assertIn(block.rstrip("\n"), src)
            if any(isinstance(o, L.UiLineGuarded) for o in seq.ops):
                seen = True
                self.assertRegex(src, r"= (Hud|WorldText|HudBar|WorldBar)::create\(\|\| create_")
        self.assertTrue(seen)

    def test_every_fix_round_mutant_applies_once(self):
        r = subprocess.run(["git", "-C", str(HERE), "show", "0fb6ad6:crates/overrust-compiler/std/entity.ovr"],
                           capture_output=True, text=True, encoding="utf-8")
        if r.returncode != 0:
            self.skipTest("git cannot show the library at 0fb6ad6")
        text = r.stdout.replace("\r\n", "\n")
        self.assertIn("checked_text_no_rise_check", lib_mutants.MUTANTS_FIX)
        for name, edits in lib_mutants.MUTANTS_FIX.items():
            with self.subTest(mutant=name):
                self.assertNotEqual(lib_mutants.apply(text, edits), text)

    def test_per_pool_rename_repeats_only_the_trails_lines(self):
        out = libemit.per_pool(libemit.E1, (("P0", "effect", 3), ("P1", "hud", 2)))
        self.assertIn("    pool0.release(event_player());\n    pool1.release(event_player());\n", out)
        self.assertEqual(out.replace("    pool1.release(event_player());\n", "").replace("pool0.", "trails."), libemit.E1)

    def test_glue_follows_every_death_and_leave(self):
        for seq in lib_seqs():
            ops = seq.ops
            for i, op in enumerate(ops):
                if isinstance(op, P.Die):
                    self.assertEqual(ops[i + 1], L.GlueDeath(op.player))
                if isinstance(op, P.Leave):
                    self.assertEqual(ops[i + 1], L.GlueLeave(op.player))
            deaths = sum(isinstance(o, P.Die) for o in ops)
            self.assertEqual(sum(isinstance(o, L.GlueDeath) for o in ops), deaths)

    def test_a_death_waits_for_nothing_of_its_own(self):
        """The bots world no longer kills bots by itself (phase3/sim-died), so a
        `Die` is the control's lines and no `Is Alive` wait."""
        for seq in lib_seqs():
            self.assertNotIn("is_alive(", libemit.ovr(seq))

    def test_the_audit_clear_is_every_pool(self):
        for seq in lib_seqs():
            names = [n for n, _, _ in seq.pools]
            k = next(i for i, o in enumerate(seq.ops) if isinstance(o, P.Checkpoint) and o.label.startswith("glue:clear"))
            self.assertEqual([o.pool for o in seq.ops[k - len(names):k]], names)

    def test_the_program_calls_the_library(self):
        seq = lib_seqs(1)[0]
        src = libemit.ovr(seq)
        self.assertIn("use std::entity::{", src)
        self.assertIn("pool0: Pool<", src)
        self.assertIn(".keep(", src)
        self.assertIn("reset_requested = true;", src)
        for block in libemit.GLUE:
            self.assertIn(libemit.per_pool(block, seq.pools), src)
        self.assertNotIn("pool0_ids", src)

    def test_u1_is_the_docs_block(self):
        r = subprocess.run(["git", "-C", str(HERE), "show", f"{libemit.UI_COMMIT}:docs/std/ui.md"],
                           capture_output=True, text=True, encoding="utf-8")
        if r.returncode != 0:
            self.skipTest("git cannot show 2344486:docs/std/ui.md")
        self.assertIn(as_written(libemit.U1), r.stdout.replace("\r\n", "\n"))

    def test_ui_mode_guards_ui_lines_and_sweeps_hud_pools_with_u1(self):
        seen_hud = seen_line = False
        for i in range(12):
            seq = libemit.adapt(generate(1000 + i, "sim", "lib", "regression" if i % 2 == 0 else "probe"), "ui")
            self.assertFalse(any(isinstance(o, L.UiLine) for o in seq.ops))
            src = libemit.ovr(seq, "ui")
            self.assertIn("use std::ui::{", src)
            huds = [k for k, (_, kind, _) in enumerate(seq.pools) if kind == "hud"]
            for k in huds:
                seen_hud = True
                self.assertIn(f"    ui_sweep = false;\n    // A tick later the leaver no longer exists (facts paste F5e).\n"
                              f"    wait(0.016);\n    pool{k}.release_gone();", src)
                self.assertNotIn(f"    sweep = false;\n    // A tick later the leaver no longer exists (facts paste F5e).\n"
                                 f"    wait(0.016);\n    pool{k}.release_gone();", src)
            if any(isinstance(o, L.UiLineGuarded) for o in seq.ops):
                seen_line = True
                self.assertIn("if text_count() > t_before {", src)
        self.assertTrue(seen_hud and seen_line)

    def test_the_guarded_ui_line_is_none_at_the_cap(self):
        w = P.lower(P.Seq(seed=0, kind="t", target="sim", pools=(), vars=(("a", "hud"),),
                          ops=(P.CreateN("hud", 128, 20), L.UiLineGuarded("hud", "a"))))
        self.assertIn(P.SetNone("a"), w.ops)

    def test_every_ui_mutant_applies_once(self):
        r = subprocess.run(["git", "-C", str(HERE), "show", f"{libemit.UI_COMMIT}:{lib_mutants.UI_LIB.as_posix()}"],
                           capture_output=True, text=True, encoding="utf-8")
        if r.returncode != 0:
            self.skipTest("git cannot show std/ui.ovr at 2344486")
        text = r.stdout.replace("\r\n", "\n")
        for name, edits in lib_mutants.UI_MUTANTS.items():
            with self.subTest(mutant=name):
                self.assertNotEqual(lib_mutants.apply(text, edits), text)

    def test_ui2_glue_is_the_docs_blocks(self):
        r = subprocess.run(["git", "-C", str(HERE), "show", f"{libemit.UI2_COMMIT}:docs/std/ui.md"],
                           capture_output=True, text=True, encoding="utf-8")
        if r.returncode != 0:
            self.skipTest("git cannot show 067ce5c:docs/std/ui.md")
        docs = r.stdout.replace("\r\n", "\n")
        self.assertIn(as_written(libemit.U1_UI2), docs)
        self.assertIn(libemit.U2_UI2, docs)
        entity = docs_glue(libemit.UI2_COMMIT)
        self.assertEqual(entity[:3], [libemit.E1_FIX, as_written(libemit.E2_FIX), libemit.E3_UI2])

    def test_ui2_mode_sweeps_resets_and_checks_every_ui_line(self):
        seen = False
        for i in range(12):
            seq = libemit.adapt(generate(1000 + i, "sim", "lib", "regression" if i % 2 == 0 else "probe"),
                                libemit.UI2)
            src = libemit.ovr(seq, libemit.UI2)
            self.assertIn("use std::ui::{", src)
            self.assertNotIn("player aura", src)
            for k, (_, kind, _) in enumerate(seq.pools):
                if kind != "hud":
                    continue
                seen = True
                # U1 sweeps the HUD pool and U2 clears it, each once; E2 and E3 leave it to them.
                self.assertEqual(src.count(f"    pool{k}.release_gone();\n"), 1)
                self.assertEqual(src.count(f"    pool{k}.clear();\n"), 1)
                self.assertIn('rule "ui: reset" when ui_reset {', src)
                self.assertIn("    ui_reset = true;\n", src)
        self.assertTrue(seen)

    def test_every_ui2_mutant_applies_once(self):
        r = subprocess.run(["git", "-C", str(HERE), "show", f"{libemit.UI2_COMMIT}:{lib_mutants.UI_LIB.as_posix()}"],
                           capture_output=True, text=True, encoding="utf-8")
        if r.returncode != 0:
            self.skipTest("git cannot show std/ui.ovr at 067ce5c")
        text = r.stdout.replace("\r\n", "\n")
        for name, edits in lib_mutants.UI2_MUTANTS.items():
            with self.subTest(mutant=name):
                self.assertNotEqual(lib_mutants.apply(text, edits), text)

    def test_every_library_mutant_applies_once(self):
        r = subprocess.run(["git", "-C", str(HERE), "show", "435897f:crates/overrust-compiler/std/entity.ovr"],
                           capture_output=True, text=True, encoding="utf-8")
        if r.returncode != 0:
            self.skipTest("git cannot show the library at 435897f")
        for name, edits in lib_mutants.MUTANTS.items():
            with self.subTest(mutant=name):
                self.assertNotEqual(lib_mutants.apply(r.stdout, edits), r.stdout)


@unittest.skipUnless(os.environ.get("OVERRUST_ENTITY_FIX"), "set OVERRUST_ENTITY_FIX to a lib-entity 0fb6ad6 build")
class WithFixRound(unittest.TestCase):
    def test_the_fix_round_agrees_with_the_control(self):
        for seq in [libemit.adapt(generate(1000 + i, "sim", "lib", "regression"), libemit.FIX) for i in range(2)]:
            out = librun.compare_one(seq, Path(os.environ["OVERRUST_ENTITY_FIX"]), libemit.FIX)
            self.assertTrue(out["lib_finished"], out["lib_error"])
            self.assertEqual(out["library"], [], out["library"][:3])


@unittest.skipUnless(ENTITY, "set OVERRUST_ENTITY to a lib-entity build")
class WithLibrary(unittest.TestCase):
    def test_programs_compile(self):
        for seq in lib_seqs(4):
            with tempfile.TemporaryDirectory() as d:
                p = Path(d) / "lib.ovr"
                p.write_text(libemit.ovr(seq), encoding="utf-8", newline="\n")
                r = subprocess.run([ENTITY, "check", str(p)], capture_output=True, text=True)
                self.assertEqual(r.returncode, 0, r.stderr[-2000:])

    def test_the_library_agrees_with_the_control(self):
        for seq in lib_seqs(2):
            out = librun.compare_one(seq, Path(ENTITY))
            self.assertTrue(out["lib_finished"], out["lib_error"])
            self.assertEqual(out["library"], [], out["library"][:3])


if __name__ == "__main__":
    unittest.main()
