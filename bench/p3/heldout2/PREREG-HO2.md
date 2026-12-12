# Held-out evaluation corpus HO-2: pre-registration

Registered 2026-12-12. This document was committed before any HO-2 program was fetched, compiled
or inspected. Later changes go under "Deviations", each with its reason; the text above it is not
edited.

## Why

HO-1 (bench/p3/heldout/PREREG.md) has two strata:
- **Workshop text (W):** 15 programs from 10 repositories.
- **OverPy source (O):** 6 programs, all from one repository. All three tools reject all of
  them, so stratum O gives no information.

HO-1's candidate sources were `.opy` code search plus 15 repository-search queries. Those miss
repositories that hold only Workshop text and are not described as Overwatch projects. HO-2 adds
those repositories with a new source, under HO-1's eligibility, program and analysis rules.
This roughly doubles the Workshop-text evidence.

HO-2 is an evaluation set, as HO-1 is. Its independence rules are HO-1's, and its spent set is
`bench/p3/heldout2/SPENT.md`.

## What was known before registration (metadata only)

- **Survey.** `bench/p3/heldout2/survey_ho2.py` ran GitHub code search for Workshop-text markers:
  - `"Ongoing - Global"` with extensions txt, ow, workshop, owc and md, and with no extension;
  - `"Ongoing - Each Player"` with extensions txt and ow;
  - each in six file-size ranges.

  It saved the repository names, paths and fork flags to `evidence/phase3-heldout2/survey/` as
  `code-workshop.json`.
- **Repositories.** The survey found 102 non-fork repositories. 46 of them were not HO-1
  candidates.
- **Licence feasibility.** For those 46, the repository's licence key, fork flag and owner were
  read through the GitHub API (`new-repos-meta.json`). 10 have a licence on HO-1's list.
- **No file contents.** No program was fetched, opened or compiled.

## Sources (frozen)

- **Candidates:** the repositories in `evidence/phase3-heldout2/survey/code-workshop.json`,
  minus every repository that was an HO-1 candidate. HO-1 candidates were judged under HO-1's
  rule and are not judged again.
- **Commit:** each candidate's default branch head, as fetched by `select_ho2.py`. The commit
  is recorded in the manifest.

## Eligibility, programs, duplicates, rank and cap

These are HO-1's rules, unchanged (PREREG.md, "Eligibility" and "Programs"):
- the licence list, no forks, no development material;
- no repository named in development material. The scan now skips every `phase3-heldout*`
  evidence folder, because the HO-2 survey itself names every candidate;
- the excluded owners;
- the stratum O and stratum W file rules;
- normalisation, and exact and near-duplicate removal;
- the `sha256("owner/name:path")` rank;
- at most 6 programs per repository per stratum.

One addition: duplicates and near duplicates of HO-1's selected programs are dropped, counted
under the development corpus reason.

The manifest is kept outside Git at `evidence/phase3-heldout2/manifest.json`. Its SHA-256 goes
in `bench/p3/heldout2/FROZEN.md` before anything is compiled.

## Tools, configurations and outcomes

These are HO-1's, unchanged:
- **Tools:** rc.4, OverPy 9.7.21, WrightKit 0.50.3 with opy-provider 0.4.19.
- **Configurations:** `or-ws`, `wk-ws` and `opy-rt` for stratum W; `or-opy`, `opy` and `wk-nc`
  for stratum O.
- **Primary outcomes P1–P3.**
  - P2 uses HO-1's deviation 1 levels.
- **Secondary outcomes S1–S2.**
- **Reporting rules.**

HO-2 is run with `bench/p3/heldout/run_ho.py`, pointed at HO-2's folders.

## Analysis

- **HO-2 alone:** every HO-1 outcome, by stratum.
- **Pooled stratum W (HO-1 W + HO-2 W):**
  - P1 with Wilson intervals, and McNemar with Holm correction.
  - P3 geometric means with bootstrap intervals, resampling programs and repositories.
  - The pooled figure is the headline for stratum W. HO-1 alone and HO-2 alone are reported
    beside it. If HO-1 and HO-2 disagree in direction, that is stated.
- **Later evaluations** (M1 builds; bench/p3/m1/PLAN.md) report the pooled set minus every spent
  program, alongside HO-1. rc.4's figure is given on the same remaining set.
  - T1 and T2 remain judged on HO-1, as the size study registered them. The HO-2 and pooled
    figures for T1 and T2 are reported as a supplement and do not change the verdict.

## Deviations

(none yet)
