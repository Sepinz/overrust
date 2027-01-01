# Phase III: Proof of Superiority

_Draft 3, approved by the owner on 2026-12-12. Starting point: v1.0.0-rc.4
(`b28c11e`). Branch `phase3/main`. Evidence:
[docs/research/phase3/](../research/phase3/) and the competitive baseline
(`bench/results/2026-12-12-phase3-baseline.md` on `phase3/bench`,
`2cccb6b`). Draft 1 was reviewed by four independent reviewers
(adversarial, feasibility, product, scope); draft 3 adds the baseline's
findings and the owner's decisions. Section 10 lists what changed and why.
What is left after 1.0.0-rc.10: [phase3-after-rc10.md](phase3-after-rc10.md)._

## 1. Thesis

Phase II made OverRust the most capable Workshop compiler. Phase III must make
it the tool mode authors **choose**, and prove it with evidence that does not
come only from us.

Two groups of authors, two promises:

1. **Hobbyist and new authors** (most of the Workshop): from install to a
   mode in game and a passing test **in 15 minutes**, from the tools they
   already use, with official libraries that do the hard parts (entities,
   HUD, flow, stats) correctly and within the game's limits.
2. **Experienced OverPy authors who hit the limits**: "bring your mode,
   make it fit". `migrate` plus measured savings in variables and elements,
   plus tests and a debugger no other tool has.

"Superiority" is claimed only where measured, with pre-registered metrics,
including the results where OverRust loses. Evidence counts in this order:
outside authors' own modes and words; measurements on third-party code
(Session 2's baseline, migrated corpus projects); our own flagship modes.

## 2. What the surveys found

Details: [architecture](../research/phase3/architecture-and-debt.md),
[std and packages](../research/phase3/std-and-packages.md),
[real-world usage](../research/phase3/real-world-usage.md),
[developer experience](../research/phase3/developer-experience.md),
[CI](../research/phase3/ci-duration.md).

- **Strengths:** tests, simulator and debugger unique among Workshop tools;
  precise diagnostics; 54 ms checks on 800 rules; a broad language server; a
  secure package system; no external dependencies; almost no unmarked debt.
- **std is thin and under-used**: 8 modules, ~500 lines. Our own koth example
  hand-rolls what `Countdown`, `Circle::holders` and `Round` already do; why
  is unknown (discoverability, ergonomics or cost).
- **Real modes hand-build** (projects of 18, about 14 independent lineages):
  entity handles and pools 15, stacking modifiers 14, HUD/UI 14–17 (progress
  bars 11), stats and
  leaderboards 13, spawn handling 13, health pools 11, server-load guards 11.
  Kit (14) and health are inflated by one shared hero-rework template. The
  corpus is OSI-licensed OverPy projects on GitHub: large, team-built and PvE
  modes are over-represented; small casual modes and workshop.codes are not
  covered.
- **Variable pressure is the most-evidenced compiler pain** (one project
  declares 127 globals and aliases 174 slots by macro; others declare
  124–266 global and 174–294 player variables, unions across each project's
  programs; per-program counts not yet measured). Element budgeting shows up
  only as `#!debugElementCount` in 2 projects. 6,584 `#!define` macros (319 with parameters) stand
  in for typed reusable helpers.
- **The first hour loses people**: sideloaded `.vsix` (no Marketplace),
  Workshop names differ from ours (and the guide says they don't), getting
  started skips `overrust new` (whose template pins `0.7`), three small
  examples, no whole-mode tutorial, key pages missing from the site menu,
  no path to publishing on workshop.codes.
- **CI takes 77–144 minutes per platform** (rc.3: 27–32), and release
  repeats it: debug builds, serial binaries and seed loops, 83 compile modes
  per generated program.
- **The competitive baseline** (rc.4 against OverPy 9.7.21, OSTW 3.5.0 and
  WrightKit 0.50.3; two timed passes an hour apart, 1,175 outputs
  byte-identical between them; 23 hand-written workloads and 65 corpus
  programs, which are in-sample for OverRust):
  - *editor latency*: 123–148 ms from an edit to diagnostics, against
    1.8–22.8 ms for WrightKit's server; a 120 ms debounce is most of it;
  - *optimiser effectiveness*: our passes remove 4.8% of elements on the
    corpus, OverPy's 11.2%; `--goal size` produces the default's output on
    all 23 workloads; OverPy's size + strict mode is 5.1% smaller than our
    default. Our unoptimised lowering is already 8% smaller than OverPy's,
    so the gap is in the optimiser;
  - *variable pressure*: `_hoist` temporaries add 1–8 globals on 40 of 65
    programs, and four programs end at exactly 128 globals (OverPy: 124);
  - *large-program scaling*: 3–7.6 µs per element on the largest real
    programs, against 0.7 µs on rules1000;
  - *possible defects*: one program ends with a global whose final value
    differs from OverPy's output although `compare` finds no difference in
    four worlds (a defect, or a blind spot of `compare`); one program is
    refused with E0944.

## 3. Principles

1. **Evidence first.** Every library and feature cites the usage it serves.
   No feature without a user; nothing designed for a hypothetical author.
2. **Outside users decide.** Design partners see API drafts before
   implementation; library APIs freeze only after modes by outside authors
   use them.
3. **Libraries are proved.** Each ships with simulator tests, an in-game
   sheet, a per-function cost table checked in CI, documentation with
   examples, and a mode that uses it.
4. **Measure before building compiler features.** Code-generation work starts
   from a measurement on real programs that shows the pain, and waits for
   the competitive performance baseline that Session 2 (the parallel
   benchmarking session, branch `phase3/bench`) is sealing, expected around
   2026-12-14.
5. **Verification never gets weaker.** CI gets faster by running the same
   checks more efficiently: the same tests, counts and assertions in a
   faster build and runner (C.1–C.5). Any change to *which* checks run per
   commit (C.6) is proposed to the owner explicitly.
6. **Branches only.** Nothing merges into main or is published without the
   owner's approval; the published rc.4 stays as it is.

## 4. Workstreams

### A. Adoption (starts at M0)

- **A1 Marketplace and Open VSX**: publish the extension from the release
  workflow, with the matching compiler bundled per platform (owner's
  publisher accounts).
- **A2 Design partners**: recruit 3–5 outside mode authors (OverPy users and
  newcomers) through workshop.codes and Workshop communities; a feedback
  channel (GitHub Discussions; a Discord if the owner wants one); library
  API drafts shared as RFCs before implementation.
- **A3 First-hour test**: a scripted first hour run by 3–5 people who have
  never used OverRust, recorded and timed, before and after the M0 fixes.
  Pre-registered: time to first mode in game, time to first passing test,
  steps, where they got stuck.
- **A4 Publish path**: `overrust publish-notes` (or a documented template)
  producing what a workshop.codes listing needs (description, changelog,
  credits, "made with OverRust" link), so shared modes lead back to the tool.
- **A5 "AI writes, OverRust checks"**: a guide for using the existing MCP
  server (check, simulate, test before pasting) and library examples
  suitable for assistants. Small; no new compiler work.

### B. Developer experience quick wins (M0)

- **editor latency**: parse diagnostics published at once, the full check
  debounced; target under 30 ms to first diagnostics on rules1000
  (baseline: 140 ms), measured on a release build;
- getting started leads with `overrust new`; fix the template's `0.7` pin;
  template gets `settings`, `.gitignore`, a README;
- `compile --copy` (clipboard) and `overrust watch`;
- Workshop and OverPy names accepted in "did you mean" (E0443), completion
  and the reference; correct the guide's claim;
- site menu: std, packages, fidelity, optimisation; retire stale pages;
- grammar (`trait`, `where`, `subroutine`, `Option`/`Some`/`None`) and
  snippets (struct, impl, trait, match, test, settings);
- group repeated diagnostics ("and 799 more like this");
- Phase II cosmetic items when touching those files (bare `rests on `, raw
  JSON in the playground Tests tab, installer comments).

### C. Fast CI with the same checks (M0)

Plan from the [CI survey](../research/phase3/ci-duration.md), corrected by the
feasibility review:

1. A `ci` profile (optimised, `debug-assertions` and `overflow-checks` on,
   `lto = false`, `codegen-units = 16`); all tests and `perf_baseline` run
   under it once; `--locked`. `perf_baseline` checks deterministic figures
   (elements and simulated work per program and goal), not timings, so the build profile does not change
   what it checks; timings stay with Session 2's release-profile benchmark.
2. cargo-nextest with a `.config/nextest.toml` test group (`threads-required`)
   for the heavy generators so internal threads and processes do not
   oversubscribe; doctests as their own `cargo test --doc` step.
3. Parallel seed loops in `conditions`, `structs_differential`,
   `debug_neutral`, `accounting_neutral`, `differential`,
   `payload_differential`: collect every failure, report and minimise the
   lowest seed, so results stay deterministic. (`serverload_patterns`
   already runs its programs in threads.) Proof: planted faults are still
   caught and minimised to the same file.
4. Release reuses CI: `verify` (with `actions: read`) requires a successful
   `push` CI run for exactly the tagged SHA with every required job (three
   test jobs, MSRV, VS Code, website, installers); otherwise it waits up to
   a limit, then runs the suite itself. Pull-request runs never count.
5. CI on pushes to `phase3/**`; superseded pull-request runs cancelled.
6. **Mode growth** (the cause that will return: every new pass doubles the
   subsets of `PASSES`): proposed to the owner, not assumed — per commit,
   every pass alone and every pair across all seeds; the full subset sweep on
   pushes to main and on tags. Until approved, the full sweep stays per
   commit.

**Target:** p90 under 20 minutes per platform on equal tests, counts and
assertions (listed before and after); under 15 minutes per tag when CI has
finished.

### D. Official libraries

**D0 Prerequisites (before any new library):**

1. **Port koth onto the existing std** and log every friction point: why the
   example did not use `Countdown`, `Circle::holders` or `Round`. The log
   shapes D1 and the docs.
2. **Decide how libraries own state and rules.** std declares no variables
   and no rules; packages' rules always run once mentioned; no library rule
   can act on state the mode declares. Options: (a) official packages for
   stateful libraries, with documented glue rules the author writes;
   (b) a small hook mechanism (a library rule over a type the mode
   registers); (c) relaxing std's rule. Decided by a design note and the
   koth port, before D1.
3. **Per-function cost table** for std (elements, variables, texts,
   entities), generated and checked in CI; it is also F's element
   measurement.
4. **In-game measurement** of the limits libraries depend on: rule size
   (~98 KB), the server cost of `Call Subroutine`, and what is still open
   about the entity and text caps. Effects, beams and icons each stop at
   128 when created alone (`verify/entities-observed.txt` N4–N6,
   2026-12-09), and **share one 128** (pools.ow E2a, measured 2026-12-12,
   game 2.26.0.0), separate from the texts' 128 (E2b). Texts form one pool
   of 128 counted per text, not per viewer (E1a, E1c, same sitting). A
   freed slot is reusable in the same tick (E3a, E3b; that the id is new was not tested), and a
   creation at the cap sets `Last Created Entity` to Null (E3c). When a
   dummy bot leaves, an icon made for it no longer exists (E5d; the effect's reading carries no information).

**D1 Wave A** (after D0; APIs as RFCs to design partners first):

| Library | Evidence (projects of 18) | Scope |
|---|---|---|
| `entity` | 15 | typed handles for effects, beams, icons, texts; pools within measured budgets; cleanup on death, leave or reset; a server-load throttle (the 17-line guard shared by 5 projects) |
| `ui` | 14–17 | HUD and screen-space text with named arguments, aligned columns, panels, progress and objective bars, scoreboards; text-budget helpers (shared Local Player texts). The 128-text limit is **one server-wide pool, counted per text, not per viewer** (pools.ow E1a, E1c, 2026-12-12, game 2.26.0.0: 100 texts for the host, 100 for a bot and 100 more gave ids 100, 28, 0 and a count of 128; a text for everyone counted once). W0606 and the simulator assumed this; it is now measured. |

`modifiers` (stacking damage, healing and knockback multipliers; 14
projects) follows in M3, earlier only if a design partner's or the flagship
mode needs it; custom health pools (11 projects, 31–96 lines each) are a few
functions in it, not a library.

APIs are designed to be subroutine-friendly where state is involved (take
and return values, no closures on hot paths), so later cost work can help
them.

**D2 Wave B** (ranked again with design partners' feedback before it starts):
extensions to `round`/`timer`/`zone` that the koth port showed missing
(phases with time limits, win conditions, overtime, best-of-N) rather than a
parallel `flow` library; `stats` (counters, streaks, top-N HUD; 13 projects);
`spawn` (13). `kit` (14, mostly one template), `motion`, `menu`, `shop` and
`bot` only when an outside author's mode needs them.

**Where libraries live:** new libraries ship as official packages
(`overrust-lib/*`) or as std modules marked unstable, and move into stable
std only after two outside modes use them (owner decision).

**Maintenance:** each library has an owner, a response target after an
Overwatch patch, and a CI job that checks it against the current catalog.

### E. Proof

- **E1 Flagship mode** (M2): an original team objective mode built on the
  koth port, `entity` and `ui`, played in game, the basis of the tutorial
  and published on workshop.codes.
- **E2 Migration studies** (from M2): `overrust migrate` on permissively
  licensed corpus projects (MIT, Apache-2.0, BSD, Unlicense, CC0), refactored
  onto the libraries; variables, elements and defects found, before and
  after; licences and attribution kept; aggregate results published, the
  projects only if licence and owner allow.
- **E3 Design partners' modes** (M3 on): their own modes or ports, measured
  the same way, published by them where they choose.
- **E4 Proof page** (M5): Session 2's baseline, E1–E3 and the first-hour
  results, each number linked to raw evidence and a reproduction command,
  including where OverRust loses. Metrics and modes are registered before
  the work they measure.

A second flagship (PvE waves) follows only if E3 does not cover that genre.

### F. Compiler: correctness, size, fit and scale

**F0 Correctness first (M0).** Explain the program whose final global
differs from OverPy's output (an OverRust defect, an OverPy defect, or a
blind spot of `compare`); close any blind spot with a regression test.
Classify E0944 on the refused program with Session 2 (compatibility gap,
correct refusal or defect); fix it with a test, or document the refusal.

For F1–F3, measure first:

1. **Where variables go** in real OverRust programs (migrated corpus
   projects, E1, design partners' modes): `overrust stats` reports declared,
   pooled and struct-field variables, report-only.
2. **Where elements go** per library call (D0.3) on the same programs.

Then, only what the measurements justify:

- **F1 Explicit variable sharing**: an author declaration (for example state
  scoped to a phase or enum value) that the compiler checks and the
  simulator verifies, reported in `stats`. Locals are already pooled; global
  and player state cannot be proved disjoint automatically, so this is not
  automatic.
- **F2 Generic subroutines**: `#[subroutine]` on generic functions (one
  subroutine per instantiation, lowered by a worklist), only if real modes
  hit the element limit through library calls. Built with the existing
  experimental `outline` pass, not beside it, sharing the 128-subroutine
  budget and the measured `Call Subroutine` cost. Lifts E0544 (generic
  subroutines) only; `&mut self` methods and closure parameters stay
  inlined (E0337, E0534), and calls in conditions, closures and
  expression arms stay refused as subroutine calls.
- **F3 Rule-size check** against the in-game measurement (D0.4). Done as
  a provisional model (`overrust_workshop::rule_size`, W0503): the game's
  figure was 2.5x the rule's text on the outline probe. Two earlier models
  (by elements and actions; by numbers, values and literals only) were
  refuted by readings; the third has a cost per kind and is fitted to 22
  readings (2026-12-12) within 2%. Narrower probes `k2-*` (question 9 in
  [phase3-work-packages.md](phase3-work-packages.md)) would settle the
  global-read and bare-name costs.
- **F4 A size profile that works** (`--goal size`, which today changes
  nothing). *Study (M1)*: for every pass and candidate rewrite, the
  elements it saves on the 23 workloads and the 65 corpus programs, and
  the server work it costs. Candidates: rewrites the default goal declines
  for speed, techniques seen in OverPy's size-mode output (studied
  black-box, from outputs only), and `_hoist` temporaries the size goal
  can drop. The study registers the target before implementation; the
  stretch goal is at least OverPy size + strict's reduction on the same
  programs. *Implementation (M1–M3)*: what the study justifies.
  *Qualification*: every rewrite through the generator suites in every
  mode, a size-goal sweep, an independent review of each rewrite's
  soundness argument, in-game sheets for new action shapes, and a
  held-out set of programs not used during development.
- **F5 Hoist temporaries**: `_hoist` temporaries stop taking globals where
  variables are scarce (shared with the temporary pool, or no hoisting
  near the limit).
- **F6 Large-program scaling**: profile the three corpus programs with the
  highest cost per element and remove super-linear work; target: real
  programs within 2× of rules1000's cost per element.
- **F7 Optimiser effectiveness for the default goal**: rewrites from the F4
  study that also pay off without `--goal size`, qualified the same way.

Every code-generation change: measured against the baseline, the
differential and generator suites, and an in-game sheet.

### G. Language (only what libraries and partners need)

- **G1** `match` / `if let` producing enum and struct values (extends the
  two-way struct merge to n arms; still refused in conditions and closures).
- **G2** `Option` beyond `Player`, when `entity` needs it: choose the
  representation from the `nulls.ow` readings (read 2026-12-09 and
  2026-12-10, `verify/nulls-observed.txt`) (Null is 0 and False, so
  numbers and vectors need a tag, which is not free).
- **G3** Associated constants, only if a library's tunables need them (one
  mechanism for tunables, not two).

Not planned: `{param}` in strings (changes existing strings), typed
settings (needs new in-game probes in 14 languages), `dyn`, generic enums,
associated types, `where`, const generics.

### H. Debt that blocks this work

- Shared test helpers (root, compile, modes, RNG) for the generator suites
  and library tests.
- One JSON module for CLI, LSP and debugger.
- `docs/ARCHITECTURE.md` sections that C, D and F touch.
- Retire the no-op `global-rules` flag.

## 5. Milestones

| Milestone | Contents | Exit criteria (all checkable) |
|---|---|---|
| **M0 Open the door** | A1–A5, B (with editor latency), C, F0, H (test helpers, retire `global-rules`) | CI p90 over ten runs under 20 min per platform, with test lists and counts equal before and after; every item of B on `phase3/main`; first diagnostics under 30 ms on rules1000; F0's two cases explained, each fixed with a regression test or documented; first-hour test run with ≥3 newcomers (before numbers); ≥3 design partners recruited; A1 published, or recorded as waiting on the owner's accounts |
| **M1 Baseline and size study** | Session 2's sealed baseline (done: `2cccb6b`); `p2/compile-speed` measured against it; F4 study; F5; F6 profile | baseline reviewed independently (done); F4 study with registered targets; F5 merged or rejected with numbers; F6 profile and findings; compile-speed merged to `phase3/main` or rejected with numbers |
| **M2 First libraries** | D0, D1 (`entity`, `ui`), G1, G2 if `entity` needs it, E1, first E2 study, F measurements, H (JSON module, architecture sections) | koth port and its friction log; library design note decided; per-library checklist (Principle 3) met; flagship mode played in game and published; one migrated project with before/after numbers; ≥2 design partners used a library and their feedback is recorded |
| **M3 Fit and size** | F1–F3 as justified; F4 and F7 implementation; F6 fixes; `modifiers`; E3 | each compiler change: baseline comparison, suites, in-game sheet; at least one partner's mode measured |
| **M4 Wave B** | D2 as re-ranked; tutorial on E1; first-hour test again | tutorial timed by ≥3 newcomers; libraries moved into stable std only when used by ≥2 outside modes |
| **M5 Proof release** | E4; release candidate qualified like rc.4 | proof page reviewed against the registered metrics by a reviewer who did not build the work (named when M5 starts) |

The baseline is sealed (`2cccb6b`) and stays as published: later
comparisons are new runs, reported against it, never edits to it. They
use the release profile, never the `ci` test profile (whose checks make
OverRust slower than it is).

## 6. Measures

- **Adoption**: Marketplace installs, design partners active, modes published
  with OverRust, issues and discussions by outside users. Partner counts are
  milestone targets (M0, M2, M4); installs and published modes are tracked
  without targets until there is a first month of data.
- **First hour**: newcomers' time and steps (A3).
- **CI**: p90 minutes per platform and per tag; tests, counts and assertions
  (equal or more).
- **Libraries**: costs per function; in-game sheets passed; outside modes
  using each.
- **Fit**: variables and elements of migrated and partner modes before and
  after, on the baseline's methodology.

## 7. Risks

- **No outside author engages.** Mitigation: recruit at M0, small asks
  (try a template, review an RFC), credit in docs and on the proof page; if
  recruitment fails by M2, the owner decides whether to continue wave B.
- **Library state and rules** may need a language mechanism (D0.2) that grows
  into a feature. Mitigation: decide with the smallest option that works for
  koth and E1.
- **In-game time is the critical path** (D0.4, every library, F, G2).
  Mitigation: the owner sets the available sittings before M2; sheets are
  batched per sitting.
- **Corpus bias.** Mitigation: rank by lineages; partners' modes and
  workshop.codes listings re-rank wave B.
- **Simulator and optimiser share assumptions** (fidelity assumptions A24
  and A25 in `docs/optimisation.md`). Mitigation:
  in-game sheets for every code-generation change; F1 is checked by the
  simulator and in game.
- **Library maintenance after Overwatch patches.** Mitigation: owners,
  catalog CI job, few libraries.
- **CI target on Windows** (variance 77–144 min for equal work). Mitigation:
  p90 target, measured over ten runs.

## 8. Releases and versioning

- 1.0.0 final is an owner decision. Proposal: 1.0.0 after an external
  feedback window on rc.4 plus M0's fixes, with no new language features;
  Phase III libraries ship as packages or unstable std, so 1.0's stability
  promise covers only what has outside users.
- Phase III releases follow 1.0 as minor versions, each qualified as rc.4 was.

## 9. Decisions

The owner approved this roadmap on 2026-12-12. Adopted as proposed:

- new libraries ship as official packages or unstable std modules until
  two outside modes use them (section 4.D);
- CI mode growth (section 4.C.6): every pass alone and every pair per
  commit, the full subset sweep on pushes to main and on tags, but only
  once C.1–C.5 are measured and miss the target; until then the full
  sweep stays per commit;
- the size profile (F4) is a Phase III goal, justified by measurements and
  independently verified.

Still with the owner, because they need the owner's accounts, time or
publication: Marketplace and Open VSX publisher accounts; publishing
migration studies; in-game sittings per milestone; a community channel
beyond GitHub Discussions; the date of 1.0.0 final. Nothing merges into
main or is published without the owner's approval.

## 10. Changes from draft 1 (and why)

Draft 3 (owner's approval and the competitive baseline):

- the baseline's findings ranked into the plan: editor latency into M0
  (B), possible defects first (F0), a size profile that works (F4) and the
  default optimiser's gap (F7), hoist temporaries (F5) and large-program
  scaling (F6);
- M1 becomes "Baseline and size study"; M3 "Fit and size";
- section 9 records the owner's decisions.

Draft 2:

- **Adoption moved from M4 to M0** (product, adversarial): the Marketplace
  gap, newcomers' first hour and outside authors decide whether anyone
  chooses OverRust; compiler work does not.
- **"Proof" no longer self-administered** (adversarial, product): outside
  authors, third-party code and pre-registered metrics come before our own
  modes; losses are published; the comparison "written by us in the
  competitor tool" was dropped.
- **Shared library code demoted and re-scoped** (adversarial, scope,
  feasibility): element pressure is weakly evidenced; many library calls
  cannot be subroutine calls (calls in conditions, closures and expression
  arms; `&mut self` methods, E0337; closure parameters, E0534); the existing
  `outline` pass already outlines. Now measured first and built with
  `outline`.
- **Automatic variable overlay dropped** (adversarial, feasibility): global
  and player state cannot be proved disjoint; locals are already pooled. Now
  an explicit, checked declaration, after measuring.
- **Libraries narrowed and grounded** (scope, adversarial, feasibility):
  koth port first; library state/rules design decided first; wave A is
  `entity` and `ui`; `load` folded into `entity`, `health` into
  `modifiers`; `flow` replaced by
  extensions to existing modules; wave B re-ranked by partners; libraries
  stay unstable until outside modes use them.
- **Cut or deferred** (scope): playground language server, in-game output
  mapping, `{param}` in strings, typed settings, package index and API-break
  checks, third flagship mode, cheaper world hashing.
- **CI plan completed** (feasibility, adversarial): nextest test groups,
  deterministic minimisation, doctests, `perf_baseline` under the `ci`
  profile, `actions: read`, required jobs and fallback, a p90 target, and a
  proposal for the growth in compile modes.
- **Added**: workshop.codes publish path, AI-assistant guide, library
  maintenance, release and versioning plan.
