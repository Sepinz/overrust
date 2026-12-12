"""Regression case for erratum E2: a constant fold one 32-bit unit away must not read as "differs".

fold.opy is a hand-written reproduction (Session 1, 2026-12-12; not corpus material). OverPy's
default optimiser folds -0.15 * 7 to the literal -1.05; OverRust computes it in 32-bit. The
two-decimal printout differs (-0.91 against -0.92); the full-precision comparison must not.

Run: python -I bench/p3/regress/test_fold.py
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import simjson as S  # noqa: E402
import tools3 as T  # noqa: E402

OPY_CLI = HERE.parent.parent / "competitors" / "overpy" / "node_modules" / "overpy" / "cli.js"


def main() -> int:
    # The tolerance must still catch a difference of one printed unit.
    assert not S.close(-0.915, -0.925) and not S.close([0, 1.0, 0], [0, 1.01, 0])
    assert S.close(-0.9149999618530273, -0.9150000810623169)
    with tempfile.TemporaryDirectory() as td:
        d = Path(td)
        opy, orw = d / "opy.ow", d / "or.ow"
        opy.write_bytes(subprocess.run(["node", str(OPY_CLI), "compile", "-i", str(HERE / "fold.opy")],
                                       capture_output=True, check=True).stdout)
        orw.write_bytes(subprocess.run([str(T.OVERRUST), "compile", str(HERE / "fold.opy"), "-q"],
                                       capture_output=True, check=True).stdout)
        a, b = S.simulate_json(opy, seconds=1), S.simulate_json(orw, seconds=1)
        assert a["rc"] == 0 and b["rc"] == 0, (a["rc"], b["rc"])
        c = S.globals_compare(a, b)
        print(c)
        assert "folded_n" in c["text_differs"], "the case no longer triggers printed rounding"
        assert c["n_differ"] == 0, "full-precision comparison reports a difference"
        assert "folded_n" in c["within_tolerance"]
    print("ok: fold.opy differs in print only")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
