"""The committed pastes match their generator, MANIFEST.tsv and the rules
of the paste style (control rows, short headers, nothing decided on an
entity that was never made).

    python -I verify/lib/test_pastes.py
"""

from __future__ import annotations

import hashlib
import re
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from pastes import gen  # noqa: E402

PASTES = HERE / "pastes"
ROW_CALL = r'(?:report\(\d+, \d+|info\(\d+), '


class Pastes(unittest.TestCase):
    def test_sources_are_current(self):
        for name, src in gen.PASTES.items():
            self.assertEqual((PASTES / f"{name}.ovr").read_bytes(), src.encode("utf-8"), name)

    def test_manifest_names_the_build_and_hashes(self):
        lines = (PASTES / "MANIFEST.tsv").read_text(encoding="utf-8").splitlines()
        self.assertRegex(lines[0], r"^# built and simulated with overrust \S+ \(sha256 [0-9a-f]{64}\)$")
        self.assertEqual(lines[1], "file\tbytes\tsha256")
        names = set()
        for row in lines[2:]:
            name, size, digest = row.split("\t")
            data = (PASTES / name).read_bytes()
            self.assertEqual(len(data), int(size), name)
            self.assertEqual(hashlib.sha256(data).hexdigest(), digest, name)
            names.add(name)
        self.assertEqual(names, {f"{n}.{ext}" for n in gen.PASTES for ext in ("ovr", "ow")})

    def test_paste_style(self):
        for name, src in gen.PASTES.items():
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
        for name, src in gen.PASTES.items():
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

    def test_expected_has_hypotheses_and_a_simulator_column(self):
        rows = (PASTES / "EXPECTED.tsv").read_text(encoding="utf-8").splitlines()
        head = rows[0].split("\t")
        self.assertEqual(head[:6], ["paste", "row", "reading", "contract", "parameter", "expected"])
        self.assertRegex(head[6], r"^simulator \S+ sha256:[0-9a-f]{64}$")
        self.assertEqual({r.split("\t")[0] for r in rows[1:]}, set(gen.PASTES))
        for r in rows[1:]:
            self.assertEqual(len(r.split("\t")), 7, r)
        self.assertEqual(len(rows) - 1, len(gen.EXPECTED))
        build = (PASTES / "MANIFEST.tsv").read_text(encoding="utf-8").splitlines()[0]
        self.assertIn(head[6].split("sha256:")[1], build)


if __name__ == "__main__":
    unittest.main()
