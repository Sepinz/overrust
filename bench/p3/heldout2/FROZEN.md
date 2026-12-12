# HO-2 frozen (2026-12-12)

`select_ho2.py` wrote the held-out manifest by the rule in PREREG-HO2.md. It is kept outside Git
at `C:/OverRust-durable/evidence/phase3-heldout2/manifest.json`.

manifest sha256: 0cf7d7056de15d81391ceba4c1e695d17d29917a808fd3c8996ced8e538b4e66

| stratum | programs | repositories |
|---|---|---|
| O (OverPy source) | 0 | 0 |
| W (Workshop text) | 2 | 2 |

**Selection funnel.**
- **Candidate repositories:** 46 (survey repositories that were not HO-1 candidates).
- **Excluded:**
  - 35: no licence, or a licence outside the list;
  - 3: no candidate files;
  - 1: named in development material;
  - 1: owned by a compared tool or by OverRust.
- **Eligible:** 6 repositories.
- **Programs dropped:**
  - 4 near duplicates of an earlier program;
  - 2 exact duplicates of an earlier program.

**Result.** HO-2 adds 2 Workshop-text programs to HO-1's 15, so pooled stratum W has 17 programs
from 12 repositories. This shows that the licensed pool outside the development corpus is
essentially exhausted by these two searches. HO-2 alone is too small to report on its own beyond
its counts. The pooled figure is the useful one, as PREREG-HO2.md registers.

This file was committed before any HO-2 program was compiled.
