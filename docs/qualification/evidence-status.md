# Evidence status

The qualification reports record what was measured: numbers, verdicts,
and the in-game observations in `verify/`. All of that is committed and
unchanged. Several reports also point to raw files kept outside Git
under `bench/out/` of the main checkout. Those files were on the drive
that failed on 2026-12-02 and are unavailable until it is recovered.

The measurements in the reports stand as recorded. What can no longer
be done is to re-examine the raw files behind them. Any new run is a new
measurement, dated and reported as such, and never a replacement for
the original.

| Raw evidence (git-ignored) | Report | Status | Can it be reproduced? |
|---|---|---|---|
| `bench/out/opy_bench.json` | [v0.6.0](v0.6.0.md) | unavailable | Yes, with a new run of `bench/opy_bench.py` |
| `bench/out/opy_diff*/` (migrated corpus, translations) | [v0.6.0](v0.6.0.md) and later OverPy comparisons | unavailable | Yes, with a new run (regenerated inputs are renumbered) |
| `bench/out/opy_snippets.json` | [v0.6.0](v0.6.0.md) | unavailable | Yes, with a new run of `bench/opy_snippets.py` |
| `bench/out/opy_v09/` | [v0.9.0](v0.9.0.md) | unavailable | Yes, with a new run at the same commit |
| `bench/out/v09-phase3/` | [v0.9.0](v0.9.0.md) | unavailable | Yes, with a new run at the same commit |
| `bench/out/promo-2026-12-01/` | [v0.9.0](v0.9.0.md) | unavailable | The simulated part, yes; the in-game part, no |
| `bench/out/ingame-2026-12-01/` (screenshots) | [v0.9.0](v0.9.0.md) | unavailable | No; only a new in-game session |
| `bench/out/load-2026-12-01/` (A/B runs, diagnostic pastes) | [v0.9.0](v0.9.0.md) | unavailable | No; only a new in-game load session |

Still available: every committed report, the committed benchmark
reports in `bench/results/`, and the in-game observations in `verify/`
(`*-observed.txt`, `observed.txt`, `calibration/`).

The OverPy corpus and the comparison compilers were rebuilt from their
pinned sources on 2026-12-02. All 20 projects match `bench/opy_corpus.tsv`,
and every download matched its recorded hash. On the rebuilt corpus, the
rc.1 binary reproduces the rc.1 compile snapshots of 2026-12-01 byte for
byte. That holds for all 100 corpus programs and 34 golden cases, both
optimised and with `--no-opt`. The snapshots survived outside drive A:.
Only the regenerated OverPy translations differ, because they are new
inputs. No simulator or calibration data existed only on the drive:
calibration is committed under `verify/`.

How evidence is kept from now on: [backups.md](../backups.md).
