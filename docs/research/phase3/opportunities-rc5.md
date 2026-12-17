# Where rc.5 spends Workshop resources, and what the compiler could save

_2026-12-17. Branch `phase3/opt-study` from `main` (`f18f98b3`, the released
1.0.0-rc.5 and its documents). An independent, measurement-first study for
Session 1's M3 work (F1 variable sharing, F2 generic subroutines, F4 size
profile, F7 default-goal optimiser). Nothing here changes the shipping
compiler: every figure is from the **released binary** (`overrust 1.0.0-rc.5`,
`C:\OverRust-durable\bin\left-rounds\rc5.exe`), and the prototypes are a
separate measurement program that rewrites that binary's output. Raw numbers
and the exact commands: `C:\OverRust-durable\evidence\phase3-opt\2026-12-17\RESULT.md`._

## Summary

1. **Elements.** After the work already on the way (`--goal size` with
   outlining, -3.00% on the 48 corpus programs; Session 1's size-forms
   package, -4.94% together), the largest measured lever left is
   **outlining under the default goal** (F7): -2.91% on the corpus at +0.06%
   work units, with the existing pass and its existing price. Everything
   else measured here is below 0.25% of the corpus each.
2. **The size gap to OverPy is probably closed in total once size-forms
   lands** (estimate, not measured like for like): OverPy's size mode was
   0.7% smaller in total than `--goal size` on the 40 programs both compile
   (M1 qualification); size-forms adds 1.94 points on the 48. By geomean
   (OverPy 1.8% smaller) it is closer. Session 2 has to confirm on the same
   40 and on HO-1.
3. **Variables are the scarce resource on real programs, and the cheap
   automatic levers barely touch the programs that need them.** 8 of 48
   corpus programs use 120 or more global variables (four at 127), 7 use
   120 or more player variables. Removing variables nothing reads
   (`dead-vars`, prototyped) frees 40 globals and 38 player variables over
   26 programs and saves 0.19% of the elements, behaviour the same in the
   simulator on 25 of 26 (one unexplained difference, section 5); with
   `zero-vars` and `const-globals` added, the eight programs at 120+
   globals get 0, 0, 0, 0, 1, 1, 1 and 7 back. Constant globals (`const-globals`) free almost nothing. Only
   author-declared sharing (F1) can reach the rest.
4. **Server work in the corpus is 81% condition values** (registered work
   units, on-change-strict). The existing experimental `condition-order`
   pass cuts total work by 20.6% at +0.01% elements; it waits on the in-game
   question whether the game stops at the first false condition (S12, A21).
   No element-saving rewrite measured here moves work by more than 0.4%.
5. **Subroutines.** Two corpus programs use 100+ of the 128 subroutines;
   57% of the subroutines that are called have one call site. Inlining those
   (`inline-subs`, prototyped) frees 292 subroutines in 28 programs
   (112 to 74 and 113 to 75 on the two fullest) for outlining and F2, at a
   small element gain (-0.09%), behaviour the same on 28 of 28.
6. **F2 has a measurable case in library-heavy OverRust programs**: in the
   `std`-based examples, functions with statement bodies inlined two or
   more times hold up to half of the program (`examples/ui`: an upper bound
   of 369 of 679 elements), and outlining cannot share those copies because
   their arguments differ. Corpus programs (OverPy) cannot show this signal.
7. **Tooling defect found**: `overrust stats` of an OverPy source reports
   0 player variables and no subroutine line in rc.5 (its compiled text has
   them). Corpus resource figures below are counted on the compiled text.

## 1. Method

### Programs

| set | programs | compile (default goal) | notes |
|---|---:|---:|---|
| public | 170 | 130 | `examples/`, `verify/` (`.ovr` and `.opy`), `crates/overrust-compiler/tests/{behaviour,cases,overpy}`, `bench/modes/koth`, `bench/size-examples`, `docs/std`, `docs/rfcs/sketches`; the 40 that do not compile are refusal tests and package sketches without their dependencies |
| workloads | 23 | 23 | Session 2's hand-written and generated workloads (`bench/p3/gen/src` on `phase3/bench`) |
| corpus | 65 | 48 | the licensed OverPy corpus, selected as the benchmark harness does (`bench/opy_corpus.py main_files`, the pre-registered exclusions and de-duplication), from `C:\Projects\OverRust-bench\bench\competitors\opy-corpus`, where `bench/size-study/measure.py` and the bench harness find it; the 17 refusals are rc.5's documented `E09xx` refusals |

The corpus was a black box: tools ran on its paths, compiled text went to a
scratch folder that only the tools read and that was deleted after each
program, and only numbers came back. No corpus source or output was opened,
printed or diffed; programs appear below only as counts, sums, distribution
figures, or an anonymous index. The held-out sets were not touched.

### Measures

- **Elements, variables, subroutines**: `overrust stats --json` (rc.5).
  For OverPy sources the variable and subroutine figures are taken from
  `stats` of the compiled text, because `stats` of an `.opy` source reports
  no player variables and no subroutines in rc.5 (checked on the public
  `tests/overpy/features.opy`: source report 0 player variables, its output 2
  player variables and 1 subroutine).
- **Work**: `overrust cost --json`, **registered work units** (action +
  0.25 x (value + condition value)), on-change-strict, summed per second over
  skirmish, full and brawl, as P1 measured it. A program clipped by a
  simulator cap in any configuration is left out of every work figure (two
  corpus programs, as in the M1 qualification). `Call Subroutine` per second
  is reported apart: the work units count it as one plain action. The fitted
  price table (`--prices fitted-2026-12-13`, experimental, not validated) is
  a **secondary** column only.
- **Behaviour** (prototypes): `overrust simulate --json` of the rewritten
  text against the unchanged text, in five worlds (default, duel, skirmish,
  full, brawl, 10 s): the same effects (tick, action, arguments), the same
  stop (reason and tick), and the same final value of every variable both
  keep. A prototype that removes a variable is not judged on it.
- **Where elements go**: `opt_study census` attributes every element of the
  compiled text to the node that costs it, with the counter's own rules
  (`overrust_workshop::count`; the attribution adds up exactly: residual 0 on
  every program).

### Tools (on this branch)

- `crates/overrust-compiler/examples/opt_study.rs`: `census` (counts) and
  `proto VARIANT` (the prototypes, on Workshop text). Not a pass: the
  compiler never calls it, and the default output is untouched.
- `bench/opt-study/measure.py` (per program, outside the repository),
  `report.py` (aggregates), `diagnose.py` (the kind of a behaviour
  difference, without names or values).

Every prototype is measured against the same text **round-tripped** (read
and written again unchanged) by the same tool, so differences of emission
cancel: the round trip is byte-identical on 129 of 130 public programs, all
23 workloads and 34 of 48 corpus programs; on the other 14 corpus programs it
writes the same program differently (+0 elements on 10, +2 or +4 on 4) and
behaves identically in all five worlds.

### What was already measured, and is not repeated

- P1 size study (`size-study.md`): per default pass, the experimental flags,
  outlining, `const-forms`, `pack-strings`, `skip-if`, `f32-fold`,
  `const-tables`, OverPy's size techniques, 32 hoist temporaries a rule (C3:
  -0.014%, not worth it), cross-rule CSE (unsound). Re-measured here only as
  rc.5 configurations.
- P1b step 1 and G1 to G10 (`size-study.md` section 9): `--goal size`
  outlines, -3.00%, T1 missed; the depth cap and its in-game gating.
- P2 (`phase3-work-packages.md`): hoist temporaries, the 128-global programs
  now at 127.
- P7 (`resource-accounting.md`): variables and elements per function on our
  own programs; the std cost table (`docs/std-costs.md`).
- Session 1's size-forms package (`phase3/size-forms`: `const-forms` slot,
  `skip-if`, `pack-strings`, simulator Number-slot coercion) is **in
  progress elsewhere**: measured here only as rc.5's experimental flags
  (configuration `size-forms`), never prototyped.

## 2. Where the resources go (rc.5, default goal)

### Configurations

Elements and work against the default goal. Corpus: 48 programs; work on the
46 unclipped.

| configuration | corpus elements | vs default | programs smaller / larger | work units | vs default | `Call Subroutine`/s |
|---|---:|---:|---:|---:|---:|---:|
| default | 583,451 | | | 5,751,958 | | 5,574 |
| `--goal size` | 565,920 | -3.00% | 38 / 0 | 5,776,838 | +0.43% | 26,432 |
| default + `--experimental outline` | 566,463 | -2.91% | 37 / 0 | 5,755,617 | +0.06% | 9,233 |
| size-forms: `--goal size --experimental const-forms,skip-if,pack-strings` (Session 1, in progress) | 554,617 | -4.94% | 40 / 0 | 5,775,476 | +0.41% | 26,432 |
| `--goal speed` | 584,248 | +0.14% | 0 / 34 | 5,750,332 | -0.03% | 5,574 |
| default + `--experimental condition-order` | 583,488 | +0.01% | 0 / 8 | 4,569,467 | **-20.56%** | 5,574 |

Public (130 programs, 99,815 elements): size -3.52%, outline at the default
goal -3.50% (work +0.46%), size-forms -5.18%, speed +0.68% elements for -0.15%
work, condition-order -15.9% work. Workloads (23): size -35.5% and outline
-35.0%, dominated by the generated `rulesN` (not representative, as the M1
qualification says).

Fitted-table load (secondary, experimental): section 4.

### By pass not applied

Corpus, 45 programs that compile in every configuration (unchanged from the
size study's table, so rc.5's passes do what M1's did):

| configuration | elements | vs default | programs changed |
|---|---:|---:|---:|
| `--no-opt` | 515,852 | +5.54% | 37 |
| `--no-opt=fold` | 504,713 | +3.27% | 37 |
| `--no-opt=hoist` | 498,171 | +1.93% | 35 |
| `--no-opt=long-strings` | 489,855 | +0.23% | 7 |
| `inline-locals`, `living-players`, `loop-builtins` off | 488,755 | 0 | 0 |

Public (130): `--no-opt` +10.6%; `fold` 4.0%, `inline-locals` 3.8%, `hoist`
2.3%, the rest under 0.1%. On OverRust source `inline-locals` matters; on
OverPy source (untyped locals) it finds nothing, as P1 found.

### By category and construct (corpus, 48 programs, 583,451 elements)

Every element attributed to the node that costs it (top-level arguments
cost one less, as the counter says):

| category | elements | share |
|---|---:|---:|
| values other than operators, literals and variables (`Event Player`, `Value In Array`, `Team`, `Array`, `First Of`, ...) | 132,378 | 22.7% |
| variables: reads, references and `Set`/`Modify`/`For` actions | 130,207 | 22.3% |
| number literals other than 0 and 1 | 97,236 | 16.7% |
| enum literals | 41,668 | 7.1% |
| `True`, `False`, `Null` | 33,803 | 5.8% |
| control-flow actions (`If`, `End`, `Wait`, `Call Subroutine`, ...) | 27,294 | 4.7% |
| operators (`Compare`, arithmetic, `And`/`Or`/`Not`, `Min`/`Max`) | 27,025 | 4.6% |
| rule headers and conditions | 22,434 | 3.8% |
| the literal `0` | 19,017 | 3.3% |
| the literal `1` | 17,462 | 3.0% |
| game-effect actions | 16,625 | 2.8% |
| custom-string text | 10,685 | 1.8% |
| `Custom String`, `String` | 6,442 | 1.1% |
| the hero-pair surcharge | 1,175 | 0.2% |

The largest single kinds: number literals 16.7%, player-variable reads
8.8%, global-variable reads 8.0%, `Event Player` 7.9%, enum literals 7.1%,
`Null` 5.1%, the literals 0 (3.3%) and 1 (3.0%), conditions 2.5%,
`Value In Array` 1.7%, rule headers 1.4%.

What that says about levers:

- **0 and 1 are 6.3% of the corpus** (36,479 elements; each is 2 elements
  nested, 1 at top level). They are size-forms' territory: `const-forms`
  writes the Number-parameter slots among them (P1: -2.0%); the rest are
  arithmetic and comparison operands, which need number types (P1's typed
  contexts, -0.8%). In progress elsewhere.
- **Variable reads are 16.8%, `Event Player` 7.9%.** A player variable of
  `Event Player` costs 3 (read 2 + `Event Player` 1). The Workshop has no
  shorter form of either, so there is nothing to rewrite (negative finding).
  What could shrink them is fewer reads (hoisting already shares repeated
  reads in a rule: P1 C4).
- **Rule headers and conditions are 3.8%.** Rules with identical events and
  conditions could share one header: 566 such rules in 38 programs, 1,436
  elements (0.25%); only 146 rules, 250 elements, if the rules may not wait,
  abort or loop (estimate, not prototyped; section 3, O8).
- **Repeated constants** (vectors, constant arithmetic) of 5+ elements that
  appear twice or more: pooling each in a global saves 3,555 elements
  (0.61%) for 349 more global variables, plus 841 for 85 globals for
  constant arrays (B6's `const-tables` measured -456 with its own rules).
  Variables are what the programs near the limit lack, so this is a
  negative trade for them (estimate).

The public set has a different profile (tests and verification programs):
global reads 19.9%, number literals 15.7%, `Null` 11.0%, `Set Global
Variable` 5.2%, 0 and 1 9.4%.

### Variables (corpus, counted on the compiled text)

| scope | total | max | programs >= 100 | >= 120 | at 128 | median |
|---|---:|---:|---:|---:|---:|---:|
| global | 2,277 | 127 | 9 | 8 | 0 | 29 |
| player | 2,743 | 127 | 18 | 7 | 0 | 45 |

- The eight programs at 120+ globals hold 123 to 127, of which 3 or 4 are
  `_hoist` temporaries (P2's reserve keeps them at 127); the rest is OverPy
  `globalvar` declarations. Four of the eight are copies of one project
  (byte-different sources, the same counts).
- Across the corpus, per scope: 72 declared globals and 127 declared player
  variables are never used at all (the game does not charge a declared
  unused name against anything a program can run out of, but it takes a
  slot a later variable could have); 46 globals and 55 player variables are
  written and never read; 10 globals and 33 player variables are read and
  never written (always 0); 931 globals and 525 player variables are
  written exactly once.
- Public set: 1,120 of 2,144 globals are author declarations, 328 a rule's
  own locals, 257 pooled locals, 159 struct fields, 164 hoisted, 110
  subroutine slots. No public program passes 91 globals (`verify.ovr`),
  as P7 found.

### Subroutines (corpus, counted on the compiled text)

1,430 subroutines in 35 programs; max 113, two programs at 100+, median 12.
3,112 `Call Subroutine` sites and 298 `Start Rule` sites; **811 subroutines
(57% of those called) have exactly one `Call Subroutine` site and no `Start
Rule`**. Outlining (`--goal size`) stops at 128; on the two programs at
100+, at most 15 to 28 slots are left for it and for F2.

### Functions inlined more than once (OverRust sources only)

`stats --by-function`, functions with a statement body and two or more
inlined copies. "Upper bound" = what one subroutine per function would save
if parameters cost nothing: the copies minus one, minus a `Call Subroutine`
per call and a rule header (parameters cost a `Set` and a variable each,
so the real figure is lower):

| subset | programs | elements | such functions | their elements | upper bound |
|---|---:|---:|---:|---:|---:|
| examples, modes, docs | 10 | 4,342 | 25 (24 from `std`) | 1,373 | 817 (18.8%) |
| `verify/` | 36 | 40,854 | 63 | 20,006 | 17,449 |
| compiler tests | 64 | 40,789 | 143 | 26,040 | 22,609 |

Per program among the examples: `examples/ui` 369 of 679, `docs/rfcs/sketches/demo`
176 of 758, `examples/entity` and `docs/std/entity-template.ovr` 116 of 432
and 388. Outlining under `--goal size` saves 0 to 26 elements on these: the
copies differ in their arguments. This is the case F2 needs (section 3, O4);
corpus programs, written in OverPy, cannot show it.

### Server work (registered units)

| set | action | value (x0.25) | condition value (x0.25) |
|---|---:|---:|---:|
| corpus (46 unclipped) | 5.1% | 14.3% | **80.6%** |
| public (130) | 21.4% | 24.1% | 54.5% |
| workloads (23) | 17.9% | 19.9% | 62.2% |

Condition values dominate real programs. The element-saving rewrites move
work by fractions of a percent; the one measured lever of size is
`condition-order` (-20.6% total, about a quarter of the condition-value
work, at +37 elements over 8 programs).

## 3. Ranked opportunities

"Measured" = a prototype or an existing flag run on the programs, behaviour
checked; "estimated" = counted from the census, no rewrite run. Elements
and work are against the default goal on the 48 corpus programs (work: the
46 unclipped), unless a row says otherwise.

### Measured

| # | opportunity | programs affected (corpus) | elements | variables | subroutines | work units | behaviour | compile time | in-game question | package |
|---|---|---:|---:|---|---|---:|---|---|---|---|
| O1 | **Outline under the default goal** at the balanced rate (the existing pass, `--experimental outline`) | 37 | **-16,988 (-2.91%)** | 0 | +1 per outlined sequence, from the 128 | +3,659 (+0.06%); calls/s 5,574 to 9,233 | same (P1b step 1 and G1-G10) | profiles each program (rate > 0); size study: 1.27x the default goal under size; needs a quiet-machine timing | F3: the load of `Call Subroutine` (bound from v0.9: at most ~0.03 load per 1,000 calls/s, so <= ~0.11 load summed over the three scenarios) | F7 (P5) |
| O2 | **`condition-order`** (existing) | 8 changed in elements; work on all | +37 (+0.01%) | 0 | 0 | **-1,182,491 (-20.56%)** | unchanged by construction (only order of conditions that draw nothing) | profiles each program | S12/A21: does the game stop at the first false condition, and does it save load? | F7 / load |
| O3 | size-forms (Session 1, in progress) on top of `--goal size` | 40 | -11,303 more (-1.94 points; -4.94% in all) | 0 | 0 | -1,362 | (Session 1) | | F1, F2, F5 (size study section 8) | F4 (P1b 2-4) |
| O5 | **`dead-vars`**: drop every write of a variable nothing reads, and its name | 26 | -1,084 (-0.19%) | **-39 globals, -38 player** | 0 | -113.5 | same on 25 of 26; one unexplained difference (section 5) | one pass over the program per fixpoint round | none expected (an unread variable is unobservable in play), but the one difference must be explained first; the Inspector shows fewer variables | new (F1/F5 neighbour) |
| O6 | **`inline-subs`**: write a subroutine with one call site in place of the call | 28 | -535 (-0.09%) | 0 | **-292** (two fullest: 112 to 74, 113 to 75) | -597 | same on 28 of 28 | linear | none beyond A10 (a subroutine sees its caller's event values); guards below | F2 enabler |
| O7 | `const-settings`: a global set once in the first rule to a Workshop setting (or constant) is read as that value | 16 | +2,772 (+0.48%) | **-292 globals** | 0 | +24,845 (+0.43%) | same on 16 of 16 | linear | **Q-S1**: may one Workshop setting (same name and category) appear at several places, and does the lobby show it once with every place reading the lobby value? | F1 alternative |
| O9 | `zero-vars`: a variable read but never written is read as 0 | 18 | -103 (-0.02%) | -10 globals, -33 player | 0 | -1,901 | same on 18 of 18 | linear | none (initial value 0) | new |
| O10 | `const-globals` (pure constants, element-neutral only) | 7 | -24 (0.00%) | -9 globals | 0 | +57 | same on 7 of 7 | linear | none | negative |

Combined `dead-vars` + `zero-vars` + `const-globals`: 36 programs, -1,209
(-0.21%), -58 globals, -71 player variables, same on 35 of 36 (the same
program as O5).

Public set (130 programs, 99,815 elements): `dead-vars` -1,875 (-1.88%),
-131 globals, -22 player variables, same on 64 of 64 (on the examples:
`koth-std` -2 globals -1 player, `entity` -2 globals, `demo` -3 globals,
`ui` -1 global; most of the rest are tests); `inline-subs` -67, 34
subroutines;
`const-globals` -155 for -37 globals; `zero-vars` -76. Workloads: `dead-vars`
-27.2% is an artefact: the benchmark programs keep their results in
variables that only the harness reads.

### Estimated (no prototype)

| # | opportunity | corpus | variables | risks and questions | package |
|---|---|---:|---|---|---|
| O4 | **Parameterised (generic) subroutines** for statement-bodied functions inlined 2+ times | n/a (OverPy) | 1 per parameter per subroutine | upper bound in `std`-based examples 18.8% of their elements (up to 54% on `examples/ui`); parameters lower it; E0544 lifted only for generics; the 128 budget is shared with O1 | F2 |
| O8 | Merge rules with identical event and conditions | 1,436 (0.25%); 250 (0.04%) without waits, aborts or loops | 0 | rule order, a condition changed by the first rule's actions before the second checks it, `Abort` in the first now skips the second: in-game questions on per-tick rule order | new, low |
| O11 | Pool repeated constants into globals | 3,555 (0.61%) | +349 globals | trades the scarce resource for a small saving | negative for the corpus |
| O12 | Library state that a program never reads (std types' fields) | public: `koth-std` 2 globals + 1 player, `demo` 3 globals, `entity` 2 globals | | is O5 for packages; matters as programs adopt `std` (D1) | O5 + D |

### Negative findings

- `--goal speed` has nothing left to buy: +0.14% elements for -0.03% work on
  the corpus (hoisting for work is already taken by the default).
- No shorter Workshop form exists for the variable reads and `Event Player`
  that are a quarter of the corpus.
- Constant globals: only 12 corpus globals are set once to a pure constant
  in the first rule (292 if Workshop settings count, O7); inlining them is
  element-neutral at best.
- Constant pooling and rule merging (O11, O8) are small or trade variables.
- On the programs that need variables (120+ globals), `dead-vars`,
  `zero-vars` and `const-globals` together free 0, 0, 0, 0, 1, 1, 1 and 7
  globals, and O7 none: automatic analysis cannot replace F1 there.

## 4. Server cost on the fitted table (secondary)

Experimental and **not validated** (`--prices fitted-2026-12-13`, rev 2):
Server Load Average, on-change-strict, the estimate of the priced classes
only, summed over skirmish, full and brawl. Only the relative change means
anything. Registered work units beside it, as everywhere else in this
document.

| configuration | corpus (46) units | fitted | public (130) units | fitted |
|---|---:|---:|---:|---:|
| `--goal size` | +0.43% | 0.00% | +0.71% | -0.08% |
| outline at the default goal | +0.06% | 0.00% | +0.46% | 0.00% |
| size-forms (in progress) | +0.41% | -0.04% | +0.76% | -0.02% |
| `condition-order` | -20.56% | -21.95% | -15.92% | -9.91% |

| prototype (corpus, against the round trip) | units | fitted (load) |
|---|---:|---:|
| `dead-vars` | -113.5 | -0.012 |
| `zero-vars` | -1,901 | -0.94 |
| `const-globals` | +57 | +0.014 |
| `const-settings` | +24,845 | +15.3 (of 5,306) |
| `inline-subs` | -597 | 0.000 |

Reading: the two measures agree in sign and rank wherever both price
something. Where they differ, the difference is `Call Subroutine`: the
fitted table assumes it costs 0 (class `call_subroutine`, "assumed zero"),
the work units count it as one action. So outlining's +0.06% and
`inline-subs`' -597 units are the call actions and nothing else; F3 decides
which measure is right about them. `condition-order` comes out at least as
large on the fitted table (-22% on the corpus), so its rank does not depend
on the weight of a condition value. Workloads: `--goal size` +10.1% units
(calls of the outlined `rulesN` bodies), 0.00% fitted, the same split.

## 5. Prototypes: what they do, and why they are sound

The variants are in `opt_study.rs` (`proto`); each is behind its own name and
never runs by default. They rewrite the released compiler's output.

**`dead-vars`.** A global or player variable that no expression reads (no
`Global.x`, no `p.x`, anywhere, conditions and re-evaluated arguments
included) loses every `Set`, `Modify` and at-index write of it, then its
name; repeated until nothing more is dead (a variable read only to write a
dead one dies next).
- Sound in game: Workshop values have no side effects (`substitute.rs`
  relies on the same fact for W0108), so dropping the evaluation of a value
  changes nothing but the work; an unread variable is observable only in
  the Workshop Inspector.
- Kept: a rule that jumps by counting actions (`Skip`, `Skip If`, a bare
  `Else`: removing an action moves the target); a write in a `For` (the loop
  needs its variable); an `If` emptied by the removal goes only if its
  condition draws nothing random.
- Kept as well: a write whose value draws a random number (the simulator's
  random stream would move), and, as a precaution that turned out not to
  matter, one reading `Ammo`, `Max Ammo`, `Objective Position` or
  `Direction From Angles` (rc.5's stand-ins are hashed from the value and
  its arguments, not drawn in order: `sim/oracle.rs`). `Chase` and `Stop
  Chasing` of an unread variable are kept too (variant `dead-vars-chase`
  drops them: two corpus programs then differ only because the simulator
  lists a chase as an effect; the game cannot see one).
- **One unexplained difference** (corpus program #51 by the sorted
  anonymous index). What was established, without opening it: seven
  globals are removed (one write each); the difference needs all seven
  removals (any six give the same behaviour, any one alone too); it is not
  the names (with the names kept and only the writes removed, it stays); the
  effects are identical in all five worlds for the whole run; two kept
  global variables end as an empty array in the original and 0 in the
  rewrite, from tick 64 (just after 1 s) on. The removed values are
  constants (`Empty Array`, `Null`, `True`, a `Custom String` and a
  `Workshop Setting Integer`). The program draws random numbers (50
  `Random` values) and has 344 `Wait`s, 142 `Wait Until`s and `Skip If`s
  (its rules with counted jumps are left alone). rc.5 has no per-thread
  action quantum and no seed option, so the cause is open: a simulator
  artefact of how many actions a tick runs, or a real effect of action
  counts on order within a tick. A shipping `dead-vars` must explain this
  first (Session 1: `simulate` it against the original and bisect with
  `OPT_STUDY_DEAD_MASK`, which the tool supports).
- Trade-off: the Inspector, `simulate` and `compare` show fewer variables;
  a program that keeps results only for inspection (the workloads) loses
  them. A shipping version needs a note in `stats --variables` and a way to
  keep a variable (an attribute).

**`inline-subs`.** Result: 28 corpus programs, -535 elements, 292
subroutines freed, work -597 units (the calls), behaviour the same on 28
of 28. A subroutine with exactly one `Call Subroutine` site, no
`Start Rule`, not calling itself, is written where it is called; its rule
and name go.
- Sound: `Call Subroutine` runs the body to its end in the caller's thread
  (P1b's table), so waits and event values are the caller's either way
  (A10). Refused: a body with `Abort`/`Abort If`/`Loop`/`Loop If` (they
  return from or loop the subroutine, C2), `Break`/`Continue` outside a loop
  of its own, counted jumps in the body or in the caller; a body that reads
  event values goes only into a subroutine, or (reading `Event Player` alone)
  into a player rule: the game refuses event values in a global rule (G8)
  and the others are not available in every event. The condition actions
  (`Abort If Condition Is False`, ...) test the calling rule's conditions in
  a subroutine (G5), the same once inlined; they are refused anyway with the
  other `Abort`/`Loop` forms.

**`const-globals`, `const-settings`.** A global set exactly once, by
`Set Global Variable` at the top of the first non-subroutine rule (`Ongoing -
Global`, no conditions), before any wait, call, start, abort, loop, skip or
block, read nowhere earlier in that rule, to a constant (catalog `const`
values, no text; `const-settings` also a Workshop setting value), is
replaced by the constant wherever it is read. Global rules run in list order
(E9) and their first pass runs before any player is present
(`s1-init-order`), so no read can see the variable before the `Set`.

**`zero-vars`.** A variable read but never written reads the Workshop's
initial value, 0, everywhere: the reads become `0`.

## 6. In-game questions raised

- **Q-S1** (O7): one Workshop setting (same name, category, default, range)
  written at several places: accepted, shown once in the lobby, every place
  reading the lobby value?
- **Q-M1** (O8, only if merging is pursued): two rules with the same
  conditions in one tick: does the second check its conditions after the
  first's actions have run (so a merged rule would differ when the first
  rule's actions change them)?
- Existing, re-ranked by this study: **F3** (load of `Call Subroutine`)
  prices O1 under the default goal; **S12/A21** (conditions stop at the
  first false one, and save load) decides O2, the largest work lever; size
  study **F1/F2/F5** stay with Session 1.

Nothing here assumed an answer: O5, O6, O9 and O10 need none.

## 7. Recommendations for M3

1. **F7: enable outlining under the default goal** at the balanced rate
   once F3 bounds the call load (or keep the rate at 0.25 and report the
   calls). It is the largest default-goal element lever measured (-2.91%),
   costs +0.06% work units, and is already qualified under `--goal size`.
2. **Ask S12/A21 at the next sitting**: `condition-order` is the only
   measured lever on server work of any size (-20.6%).
3. **F1 stays author-declared**: the programs that are short of variables
   get almost nothing from the automatic analyses. Ship `dead-vars` (with an
   opt-out) for the general case and as the library-state answer, and
   report write-only and never-written variables in `stats --variables`
   now (cheap, report-only). The one unexplained difference (section 5)
   comes first.
4. **F2 with parameters, sized by the `std` examples**; prepare the 128
   budget with `inline-subs` where programs approach it.
5. Fix `stats` for OverPy sources (player variables, subroutines).
6. Do not build: constant pooling, constant globals, rule merging, more
   hoisting for speed.
