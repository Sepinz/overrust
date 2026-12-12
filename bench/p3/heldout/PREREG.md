# Held-out evaluation corpus HO-1: pre-registration

Registered 2026-12-12. This document was committed before any held-out program was fetched,
compiled or inspected. Changes made after that commit are recorded in "Deviations" at the
end, each with its reason; the text above it is not edited.

## Why

The Phase III baseline's real-program results come from OverRust's own development corpus
(`bench/opy_corpus.tsv`). Those results are in-sample for OverRust and for nobody else (baseline
section 1). HO-1 is a set of real programs that OverRust has not been developed against, chosen
by a rule fixed in advance, so that the in-sample results can be checked.

## What was known before registration

- **Repository metadata only.** Before registering, I surveyed which public repositories exist,
  through GitHub code search and repository search. The snapshots are in
  `evidence/phase3-heldout/survey/`.
- **Feasibility.** The survey showed that almost every OverPy repository with an open-source
  licence is already in the development corpus. Most of the eligible material is therefore
  Workshop text (the game's own format), and the plan has a Workshop-text stratum for that
  reason.
- **No file contents.** No program content was opened or compiled before this commit.
- **Pipeline smoke test.** Each tool's Workshop-text path was checked on a ten-line program
  written for the test.

## Sources (frozen)

- **Candidate repositories:** the union of
  - `survey/code-extension-opy.json` (GitHub code search `extension:opy`, all size buckets), and
  - `survey/repo-search.json` (15 fixed repository-search queries, listed in the file).
- **Default branch:** each candidate is read at the head of its default branch, as fetched by
  `select_ho.py`. The commit is recorded in the manifest.

## Eligibility, per repository

1. **Licence.** GitHub's licence detection at that commit reports one of these, and the licence
   file is recorded by hash: MIT, MIT-0, Apache-2.0, BSD-2-Clause, BSD-3-Clause, 0BSD, ISC, Zlib,
   BSL-1.0, GPL-2.0, GPL-3.0, LGPL-2.1, LGPL-3.0, AGPL-3.0, MPL-2.0, EPL-2.0, Artistic-2.0,
   Unlicense, CC0-1.0. These are OSI-approved or public-domain dedications, the same principle as
   the development corpus. A repository without a licence is not used, even locally.
2. **Not a fork.** A fork's code is usually its parent's.
3. **Not development material.**
   - The repository is not in `bench/opy_corpus.tsv`.
   - It is not named (as `github.com/owner/name`) in any file tracked by the OverRust
     repository at the registration commit, in `C:/OverRust-durable/evidence/`, or in the
     sessions' shared notes folder. `select_ho.py` builds and stores this list.
4. **Not owned by a compared tool or by OverRust:** the `wrightkit`, `ItsDeltin` and `Sepinz`
   owners are excluded. Their files are tool fixtures or our own code.

## Programs, per eligible repository

- **Stratum O (OverPy source).** `.opy` files chosen by the development corpus's own rule,
  `opy_corpus.main_files`: a file that is not a `#!mainFile` part, preferring files that
  include others or carry settings. The main file must be at least 500 bytes.
- **Stratum W (Workshop text).** Files with extension `.ow`, `.txt`, `.workshop` or `.owc`, at
  most 2 MB, UTF-8, that contain
  - `rule(` followed by a quoted name;
  - an `event {` block and an `actions {` or `conditions {` block;
  - at least one English event name (`Ongoing - `, `Player `, or `Subroutine`); and
  - at least 3 rules.

  English is required because each tool reads Workshop text in its default language, and
  non-English text would test locale handling instead of compilation.
- **Duplicates.**
  - **Normalisation.** Text is normalised by stripping each line, collapsing whitespace and
    dropping empty lines.
  - **Exact duplicates.** A program whose normalised text hashes the same as any text file in
    the development corpus clones, or as a program ranked earlier, is dropped.
  - **Near duplicates.** A program is dropped if 50% or more of its distinct normalised lines of
    at least 20 characters appear in a single development corpus file or in a single program
    ranked earlier.
- **Rank and cap.**
  - Programs are ranked by `sha256("owner/name:path")`, ascending.
  - At most 6 programs per repository per stratum are kept, the lowest-ranked first, so that no
    single repository dominates.
- **Manifest.** The manifest gives each program
  - an identifier, `h` followed by the first 8 hex digits of its rank hash;
  - its stratum, repository, commit, path, file hash and licence.

  The manifest stays outside Git, in `evidence/phase3-heldout/`. Its SHA-256 is committed in
  `bench/p3/heldout/FROZEN.md` before anything is compiled.

## Tools (fixed, as in the baseline)

- OverRust rc.4 (`overrust-rc4.exe`, sha 27112256…cf34c5f);
- OverPy 9.7.21;
- WrightKit 0.50.3 with opy-provider 0.4.19.

OSTW reads neither OverPy nor Workshop text, so it is not part of HO-1.

## Configurations

| stratum | id | command |
|---|---|---|
| O | `or-opy` | `overrust compile X.opy -q` |
| O | `opy` | `node overpy/cli.js compile -i X.opy` |
| O | `wk-nc` | `wright compile --kind opy --opy-provider P X.opy -o - --force --no-cache --color never` |
| W | `or-ws` | `overrust compile X -q` (Workshop text, detected automatically) |
| W | `wk-ws` | `wright compile --kind workshop X -o - --force --no-cache --color never` |
| W | `opy-rt` | `overpy decompile -i X -o X.opy`, then `overpy compile -i X.opy` (OverPy has no direct Workshop-text optimiser; the round trip is its path) |

## Outcomes and analysis (fixed)

### Primary

- **P1. Compile success.**
  - Success means exit code 0, non-empty output, and output that `wsstats` parses.
  - Per configuration: the success count and a Wilson 95% interval.
  - Paired comparison of OverRust against each other tool: exact McNemar test, Holm-corrected
    over the comparisons in the stratum.
  - Failures are counted by first diagnostic code or class. Only the counts are reported.
- **P2. Behaviour**, using `overrust compare REF OUT --seconds 20` and `overrust simulate`,
  with the same levels as the baseline (same, same up to coercion, same up to Null-as-White,
  differs, not run).
  - **Stratum W:** the reference is the original Workshop text, a ground truth that no tool
    produced. The control `compare REF REF` must report the same behaviour, and the reference
    must simulate with exit code 0; otherwise the program counts as "not run" for every
    configuration.
  - **Stratum O:** the reference is OverPy's output, as in the baseline.
  - The simulator is OverRust's own, and this is stated with the results.
- **P3. Output elements** (`wsstats`), on programs where every configuration in the stratum
  succeeds.
  - Ratio of each configuration to the reference: for stratum W the original text, for stratum
    O OverPy's output.
  - Reported as a geometric mean with a bootstrap 95% interval (10,000 resamples, seed 1),
    weighting each program equally, and again weighting each repository equally.

### Secondary

- **S1. Cold compile time.**
  - Process pinned to the P-cores, 2 warm-up runs and 7 measured runs per cell, rounds
    interleaved across configurations, background CPU sampled as in the baseline.
  - Ratios of medians, with paired bootstrap intervals.
  - Run once, with Session 1's builds paused.
- **S2. Peak commit and peak working set**, from one run per cell.

### Reporting rules

- Every metric is reported both alone and next to the in-sample baseline figure.
- Disagreements between held-out and in-sample results are stated, whichever tool they favour.
- No program content, path or repository name goes into Git.
- Committed results use program identifiers and aggregates only.

## Independence after evaluation ("spent" set)

- HO-1 is an evaluation set, not a development corpus.
- Session 1 (compiler work) does not search for, fetch or open HO-1 sources or outputs.
- The bench session reports aggregates and diagnostic-code counts.
- **When a program becomes spent.** If a failure on a held-out program is to be fixed, the
  bench session writes a fresh, hand-made reproduction, as for E0944. From then on that
  program is "spent":
  - it is listed by identifier in `bench/p3/heldout/SPENT.md` with the date and the reason;
  - its rc.4 result stays in this evaluation;
  - it is excluded from every later held-out score.
- **Reporting later scores.** Later evaluations report results on the remaining set, and give
  the rc.4 figure on that same remaining set alongside.

## Deviations

1. **Behaviour levels (2026-12-12; before any held-out program was fetched or compiled).**
   - **Finding.** The self-noise work on the development corpus found two things. First,
     `simulate` lists only the first 200 or so actions, so the baseline's action comparison
     was a prefix. Second, some differences appear only in `simulate`'s default world, and
     there OverPy's own variants differ too. See the baseline doc, section 6, "Equivalence
     oracle".
   - **Change.** For HO-1, P2's verdict comes from `compare`, which covers all four scenarios
     for the whole run. A difference that appears only in `simulate`'s world is reported as
     its own level, "differs only in simulate's world", and is not counted as "differs". The
     baseline's levels are still recorded next to it, unchanged, so both readings can be
     checked.
2. **Checkout fallback (2026-12-12; before any program was selected).** One candidate
   repository has a path Windows cannot create, which stopped the first selection run. When a
   full checkout fails, the script now checks out only the candidate file types and licence
   files, which is everything the rule reads. GitHub API answers are cached in the evidence
   folder, so any later rerun sees the same metadata. The second run re-read the metadata, minutes after the first. The rule itself is unchanged.
3. **Selection fallback, recorded after the fact (2026-12-12, from the independent review).**
   - After deviation 2, the fallback was rewritten twice: commit 13b266f, then a version that
     writes candidate files straight from git's object store.
   - The selection ran five times in total. Runs 1–4 stopped on the same repository, and run 4
     started seconds before its code was committed.
   - The final fallback skips any file whose path is invalid on Windows. The selection log does
     not record which repositories used the fallback.
   - The rule is unchanged, but the last point could have excluded a candidate file.
   - Also recorded here: deviation 1 was implemented with the baseline's level logic, which
     also needs `simulate` to agree. No result fell into the "differs only in `simulate`'s
     world" level, so no verdict depends on this.
