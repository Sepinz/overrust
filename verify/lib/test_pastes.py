"""The committed pastes match their generator and MANIFEST.tsv.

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


class Pastes(unittest.TestCase):
    def test_sources_are_current(self):
        for name, src in gen.PASTES.items():
            self.assertEqual((PASTES / f"{name}.ovr").read_bytes(), src.encode("utf-8"), name)

    def test_manifest_hashes(self):
        rows = (PASTES / "MANIFEST.tsv").read_text(encoding="utf-8").splitlines()[1:]
        names = set()
        for row in rows:
            name, size, digest = row.split("\t")
            data = (PASTES / name).read_bytes()
            self.assertEqual(len(data), int(size), name)
            self.assertEqual(hashlib.sha256(data).hexdigest(), digest, name)
            names.add(name)
        want = {f"{n}.{ext}" for n in gen.PASTES for ext in ("ovr", "ow")}
        self.assertEqual(names, want)

    def test_paste_style(self):
        for name, src in gen.PASTES.items():
            with self.subTest(paste=name):
                self.assertIn("Game Mode Start: Immediately", src)
                self.assertIn("passed   {} failed", src)
                self.assertIn("report code", src)
                self.assertIn("stage = 99;", src)
                self.assertIn("small_message(", src)
                # every control row has its own bit
                bits = re.findall(r"report\(\d+, (\d+),", src)
                self.assertEqual(len(bits), len(set(bits)))

    def test_expected_rows_cover_every_paste(self):
        rows = (PASTES / "EXPECTED.tsv").read_text(encoding="utf-8").splitlines()
        self.assertEqual(rows[0].split("\t"), ["paste", "row", "reading", "contract", "parameter", "expected"])
        pastes = {r.split("\t")[0] for r in rows[1:]}
        self.assertEqual(pastes, set(gen.PASTES))
        for r in rows[1:]:
            self.assertEqual(len(r.split("\t")), 6, r)


if __name__ == "__main__":
    unittest.main()
