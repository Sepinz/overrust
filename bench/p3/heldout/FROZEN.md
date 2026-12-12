# HO-1 frozen (2026-12-12)

The held-out manifest was written by `select_ho.py` (rule: PREREG.md, deviations 1–2) and is
kept outside Git at `C:/OverRust-durable/evidence/phase3-heldout/manifest.json`.

manifest sha256: 75bee064474b71b33c7d5b42eb38f4b2750152154e09610bc86574d00c552bc4

| stratum | programs | repositories |
|---|---|---|
| O (OverPy source) | 6 | 1 |
| W (Workshop text) | 15 | 10 |

**Selection funnel.**
- **Candidate repositories:** 1,739.
- **Excluded:**
  - 1,223: no licence, or a licence outside the list;
  - 311: no candidate files;
  - 19: in the development corpus;
  - 16: named in development material;
  - 13: owned by a compared tool or by OverRust.
- **Eligible:** 157 repositories.
- **Programs dropped:**
  - 2 near duplicates of the development corpus;
  - 9 near duplicates of an earlier program;
  - 2 exact duplicates of an earlier program;
  - 3 over the repository cap.

**Note on size.** HO-1 is small, and its OverPy stratum comes from a single repository. That
is the whole licensed pool outside the development corpus. Its results are reported with their
intervals and are not extrapolated.

This file was committed before any HO-1 program was compiled.
