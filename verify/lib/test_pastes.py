"""The committed pastes match their generator, MANIFEST.tsv and the rules
of the paste style (control rows, short headers, nothing decided on an
entity that was never made); P5's glue rules are the docs' own.

    python -I verify/lib/test_pastes.py
"""

from __future__ import annotations

import hashlib
import re
import subprocess
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from pastes import game, gen, p5  # noqa: E402
from pastes.glue_notes import as_written  # noqa: E402

PASTES = HERE / "pastes"
ROW_CALL = r'(?:report\(\d+, \d+|info\(\d+), '


def docs_glue(commit: str = "435897f") -> list:
    """The glue blocks of docs/std/entity.md at lib-entity `commit` (empty if git cannot show it)."""
    r = subprocess.run(["git", "-C", str(HERE), "show", f"{commit}:docs/std/entity.md"], capture_output=True,
                       text=True, encoding="utf-8")
    if r.returncode != 0:
        return []
    section = r.stdout.replace("\r\n", "\n").split("\n## Rules you write\n")[1].split("\n## ")[0]
    return [b for b in re.findall(r"```rust\n(.*?)```", section, re.S) if b.startswith("// E")]


class Pastes(unittest.TestCase):
    def test_sources_are_current(self):
        for name, src in gen.ALL_PASTES.items():
            self.assertEqual((PASTES / f"{name}.ovr").read_bytes(), as_written(src).encode("utf-8"), name)

    def test_manifest_names_the_builds_and_hashes(self):
        lines = (PASTES / "MANIFEST.tsv").read_text(encoding="utf-8").splitlines()
        self.assertRegex(lines[0], r"^# built and simulated with overrust \S+ \(sha256 [0-9a-f]{64}\)$")
        self.assertRegex(lines[1], r"^# p7-entity-facts: built and simulated with overrust lib-entity 435897f "
                                   r"\(sha256 [0-9a-f]{64}\)$")
        self.assertRegex(lines[2], r"^# p5-entity: built and simulated with overrust lib-ui-3 067ce5c "
                                   r"\(sha256 [0-9a-f]{64}\)$")
        self.assertRegex(lines[3], r"^# p5-ui: built and simulated with overrust lib-ui-3 067ce5c "
                                   r"\(sha256 [0-9a-f]{64}\)$")
        self.assertEqual(lines[4], "file\tbytes\tsha256")
        names = set()
        for row in lines[5:]:
            name, size, digest = row.split("\t")
            data = (PASTES / name).read_bytes()
            self.assertEqual(len(data), int(size), name)
            self.assertEqual(hashlib.sha256(data).hexdigest(), digest, name)
            names.add(name)
        self.assertEqual(names, {f"{n}.{ext}" for n in gen.ALL_PASTES for ext in ("ovr", "ow")})

    def test_paste_style(self):
        for name, src in gen.ALL_PASTES.items():
            with self.subTest(paste=name):
                self.assertIn("Game Mode Start: Immediately", src)
                self.assertIn("passed  {} failed", src)
                self.assertIn("report code", src)
                self.assertIn("stage = 99;", src)
                self.assertIn("small_message(", src)
                bits = re.findall(r"report\(\d+, (\d+),", src)
                self.assertEqual(len(bits), len(set(bits)))

    def test_headers_fit(self):
        """Every HUD header is a fixed label of at most 40 characters."""
        for name, src in gen.ALL_PASTES.items():
            with self.subTest(paste=name):
                self.assertNotRegex(src, ROW_CALL + "format!")
                labels = re.findall(ROW_CALL + r'"([^"]*)"', src)
                self.assertGreater(len(labels), 4)
                for label in labels:
                    self.assertLessEqual(len("PASS  " + label), gen.HEADER_MAX, label)
                title = re.search(r'header: format!\("(P\d [^"]*?)  \{\} passed  \{\} failed"', src).group(1)
                self.assertLessEqual(len(f"{title}  99 passed  99 failed"), gen.HEADER_MAX)

    def test_unmade_entities_decide_nothing(self):
        p3, p4 = gen.PASTES["p3-destroys"], gen.PASTES["p4-leave"]
        self.assertIn('"D4 the beam and icon were made", d4_made == 2', p3)
        self.assertEqual(p3.count('if d4_made != 2 { "not decided'), 2)
        for var, n in (("v1", 1), ("v2", 1), ("v3", 1), ("v4", 2), ("v5", 2), ("v6", 1)):
            self.assertIn(f'if {var}_made != {n} {{ "not decided', p4)
        self.assertEqual(p4.count('if v6_ran == 0 { "rule did not run: nothing decided" }'), 2)
        p6 = gen.PASTES["p6-leave-texts"]
        for var in ("w1", "w2", "w3", "w4"):
            self.assertIn(f'if {var}_made != 1 {{ "not decided', p6)
        self.assertEqual(p6.count('if a1_ok != 1 { "not decided'), 2)

    def test_p7_controls_make_its_readings_count(self):
        """(e)'s "no interleave" rows are not vacuous: a control row shows every
        stamping rule fired; (b) and (d) read only at a full pool."""
        p7 = gen.LIB_PASTES["p7-entity-facts"]
        self.assertIn('"E every other rule fired"', p7)
        self.assertIn("== 511", p7)
        self.assertIn('"B the pool was at 128", b_icon_full == 128 && b_beam_full == 128', p7)
        self.assertIn('"D the pool filled the 128", d_full == 128', p7)
        # Rule A's block has no wait between its actions.
        block = p7.split("    e_armed = 1;\n")[1].split("    // The control")[0]
        self.assertNotIn("wait(", block)
        self.assertEqual(block.count("stamp = 1;"), 8)

    def test_p5_uses_the_documented_glue_rules(self):
        """P5's E1-E4 are the docs' blocks with only the docs' rename (one more line per pool):
        the sheet's P5 at 067ce5c (the fix round's library), the first round's (an oracle only) at 435897f."""
        for commit, block, renamed, src in (("067ce5c", p5.GLUE, p5.RENAMED, gen.LIB_PASTES["p5-entity"]),
                                            ("435897f", p5.GLUE_435897F, p5.RENAMED_435897F,
                                             gen.BEFORE_PASTES["p5-entity@435897f"])):
            with self.subTest(commit=commit):
                glue = block
                for line in renamed:
                    self.assertEqual(glue.count(line), 1, line)
                    glue = glue.replace(line, "")
                self.assertIn(block, src)
                docs = docs_glue(commit)
                if not docs:
                    self.skipTest(f"git cannot show {commit}:docs/std/entity.md")
                self.assertEqual(as_written(glue).rstrip("\n"), "\n".join(docs).rstrip("\n"))

    def test_expected_has_hypotheses_and_simulator_columns(self):
        rows = (PASTES / "EXPECTED.tsv").read_text(encoding="utf-8").splitlines()
        head = rows[0].split("\t")
        self.assertEqual(head[:6], ["paste", "row", "reading", "contract", "parameter", "expected"])
        self.assertRegex(head[6], r"^simulator \S+ sha256:[0-9a-f]{64}$")
        self.assertEqual({r.split("\t")[0] for r in rows[1:]}, set(gen.ALL_PASTES))
        for r in rows[1:]:
            self.assertEqual(len(r.split("\t")), 8, r)
        self.assertEqual(len(rows) - 1, len(gen.EXPECTED))
        manifest = (PASTES / "MANIFEST.tsv").read_text(encoding="utf-8").splitlines()
        self.assertIn(head[6].split("sha256:")[1], manifest[0])
        # P7 comes from the lib-entity 435897f build, P5 from 067ce5c's, P5-ui from lib-ui's: each cell names its build.
        lib_sha = re.search(r"sha256 ([0-9a-f]{64})", manifest[1]).group(1)
        fix_sha = re.search(r"sha256 ([0-9a-f]{64})", manifest[2]).group(1)
        ui_sha = re.search(r"sha256 ([0-9a-f]{64})", manifest[3]).group(1)
        for r in rows[1:]:
            if r.split("\t")[0] in gen.FIX_PASTES:
                self.assertIn(f"[lib-ui-3 067ce5c sha256:{fix_sha[:12]}]", r.split("\t")[6], r)
            elif r.split("\t")[0] in gen.LIB_PASTES:
                self.assertIn(f"[lib-entity 435897f sha256:{lib_sha[:12]}]", r.split("\t")[6], r)
            if r.split("\t")[0] in gen.UI_PASTES:
                self.assertIn(f"sha256:{ui_sha[:12]}]", r.split("\t")[6], r)

    def test_expected_shows_the_game_reading_for_every_row(self):
        """The eighth column is game.py's, every reading has one, and none is left over."""
        rows = [r.split("\t") for r in (PASTES / "EXPECTED.tsv").read_text(encoding="utf-8").splitlines()]
        self.assertEqual(rows[0][7], game.COLUMN)
        used = set()
        for r in rows[1:]:
            self.assertEqual(r[7], game.game_for(*r[:3]), r[:3])
            used |= {tuple(r[:3]) if tuple(r[:3]) in game.GAME else tuple(r[:2])}
        self.assertEqual(used, set(game.GAME))

    def test_no_text_destroy_takes_a_literal_null(self):
        """The game refuses the import (runs 5 and 26 of 2026-12-13)."""
        for path in sorted(PASTES.glob("*.ow")):
            with self.subTest(paste=path.name):
                self.assertNotRegex(path.read_text(encoding="utf-8"), r"Destroy [A-Za-z -]*Text\(Null\)")

    def test_no_paste_holds_a_filtered_word(self):
        """The profanity filter refuses a rule title with this word (runs 18, 19)."""
        word = "F4" + "g"
        for path in sorted(PASTES.glob("*.ov*")) + sorted(PASTES.glob("*.ow")):
            with self.subTest(paste=path.name):
                self.assertNotIn(word.lower(), path.read_text(encoding="utf-8").lower())

    def test_p5_ui_uses_the_documented_glue_rules(self):
        """P5-ui's U1 is docs/std/ui.md's block at lib-ui-3 067ce5c verbatim, and its U2 the docs' U2 with
        the body's handle lines naming the paste's own (the docs' rename); the first round's U1 (2344486)
        is verbatim too."""
        from pastes import p5ui

        def blocks(commit):
            r = subprocess.run(["git", "-C", str(HERE), "show", f"{commit}:docs/std/ui.md"], capture_output=True,
                               text=True, encoding="utf-8")
            if r.returncode != 0:
                self.skipTest(f"git cannot show {commit}:docs/std/ui.md")
            section = r.stdout.replace("\r\n", "\n").split("\n## Rules you write\n")[1].split("\n## ")[0]
            return [b for b in re.findall(r"```rust\n(.*?)```", section, re.S) if b.startswith("// U")]

        self.assertIn(p5ui.GLUE, gen.UI_PASTES["p5-ui"])
        self.assertIn(p5ui.GLUE_2344486, gen.BEFORE_PASTES["p5-ui@2344486"])
        self.assertEqual([as_written(p5ui.GLUE_2344486).rstrip("\n")], [b.rstrip("\n") for b in blocks("2344486")])
        u1, u2 = blocks("067ce5c")
        self.assertEqual(as_written(p5ui.U1), u1)
        own = p5ui.U2
        for line in p5ui.U2_OWN:
            self.assertEqual(own.count(line), 1, line)
            own = own.replace(line, "")
        docs_u2 = "".join(line for line in u2.splitlines(keepends=True)
                          if not line.strip().endswith(".destroy();") and "hud_made" not in line)
        self.assertEqual(own, docs_u2)


if __name__ == "__main__":
    unittest.main()
