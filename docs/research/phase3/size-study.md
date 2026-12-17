# Size study (P1, F4)

_2026-12-12. Branch `phase3/size-study` from `phase3/main` (`3bee01c`).
Question: how many elements can `--goal size` remove beyond the default, and
at what server cost? The owner wants "a genuinely effective size
optimisation profile during Phase III, justified by measurements and
independently verified for correctness". Everything below is measured with
the **release** profile (`cargo build --release`, fat LTO), by the scripts in
`bench/size-study/`; tables are sums and counts._

## Summary

1. `--goal size` is a no-op because **no size-only rewrite exists**, not
   because one never triggers. The goal is read in three places: hoisting's
   price of a move (rate 0 for `size`), outlining's price of a call, and the
   fallback that picks `size` when another goal went over the limit. Hoisting
   differs from the default only where a loop-invariant move costs elements
   and saves work (13 of 48 corpus programs, -168 elements, 0.03%); outlining
   is not a default pass, so no goal reaches it.
2. The default optimiser removes 5.2% of the elements on the corpus (45
   programs, against the unoptimised build): constant folding 3.2%, hoisting
   2.2%, everything else under 0.3% (OverPy sources carry no typed locals).
3. What is left is large. Measured on the 48 corpus programs that compile
   (default = 583,482 elements): outlining -3.8% (`--goal size`: -3.9% with
   +0.45% simulated work), shorter forms of 0 and 1 in `Number` parameters
   -2.0%, packing string tables -0.05%, `If` of one action as `Skip If`
   -0.12%. Together `--goal size` plus those: **-5.8%**, behaviour identical
   in `compare` on all 71 programs. (An earlier version of the packing and
   number-form passes also rewrote the arguments of Workshop settings, which
   the game refuses; the review caught it and these are the figures after
   the fix. Packing fell from -0.19% to -0.05%.) OverPy's size modes are
   not compared like for like here (section 4).
4. Every one of the prototypes rests on an in-game fact not yet measured
   (a `Bool` where a parameter wants a `Number`, `Call Subroutine`'s load,
   `String Split` on letters); the registered target is in two tiers for
   that reason (section 6).
5. The 16 programs in `bench/size-examples/` are **development examples,
   not a held-out test** (section 7): the study's author wrote them to cover
   the candidates and measured them 44 seconds after committing the targets.
   They are reported (`size` + outline -0.28%, with the prototypes -11.2%,
   -3.1% without string packing) but prove nothing. The targets are restated
   in section 6 for Session 2's HO-1.

## 1. Method

- **Workloads**: the 23 hand-written programs of Session 2's baseline
  (`bench/p3/gen/src/*/main.ovr` in the bench worktree: `trivial`, `rules1` to
  `rules1000`, probes `c01` to `c07` and `p00` to `p06`, `koth`). Ours, not
  licensed. The `rulesN` programs are generated and repeat the same shapes,
  so totals over all 23 are dominated by `rules1000` (24,710 of 37,249
  elements); every claim below says which total it uses, and a 15-program
  total without `rulesN` and `trivial` is given where it matters.
- **Corpus**: the 65 licensed OverPy programs, a black box. Tools ran on
  their paths; only counts were read. 48 compile with OverRust (the other
  17 are refused with `E09xx` codes of the OverPy migration: scripts,
  unsupported names; only the codes were looked at); 45 compile in every pass
  configuration (3 more only fit the 32,768-element limit when optimised).
  No corpus source or compiled output was opened, printed or diffed, ours or
  OverPy's; the per-program numbers never left a scratch folder, only sums,
  counts and the largest figure of a distribution are here.
- **Elements**: `overrust stats` (the cost model of `overrust_workshop::count`).
- **Work**: `overrust cost --json`, on-change-strict conditions, summed over
  the three default scenarios (skirmish, full, brawl), per second: actions +
  0.25 x (values + condition values), the goals' own exchange weight.
  `Call Subroutine` per second is listed apart. This is the simulator's
  model, not server load; no price of `Call Subroutine` is measured in game.
- **Behaviour**: `overrust compare` (simulator, four worlds, 10 s each) of
  the default build against each configuration, on every program; only the
  exit code was kept. "Same" means the same in the model.
- **OverPy** (reference only): its CLI with `#!optimizeForSize` and
  `#!optimizeForSizeAggressive` (and `#!optimizeStrict`), as the bench harness
  does (`bench/p3/tools3.py`, read only for this). Its output on the
  workloads was read; its output on the corpus went to a scratch file that
  only `overrust stats --no-opt` read.
- Scripts: `measure.py` (elements, work, per configuration),
  `aggregate.py`, `tables.py`, `behaviour.py`, and the development examples are `bench/size-examples/`. (The scripts that
  counted OverPy's output on the corpus were removed from the branch: they
  copied corpus files, which the black-box rule does not allow; their copies
  and outputs were deleted.)

## 2. Inventory: passes and where the goal matters

Default passes, in the order they run (`crate::passes::PASSES`), then the
experimental ones. "Goal" says whether `Goal` changes a decision.

| pass | where | what it does | goal | what it declines, and why |
|---|---|---|---|---|
| `fold` | `opt.rs` | constant folding (only where one literal is exact in 32- and 64-bit), identities (`x+0`, `x*1`, `x/1` for known numbers), `!` rewrites (`!Is Alive`, `!(a==b)`, `!!x` for Bools), `And`/`Or` with a known Bool, `If-Then-Else` on a constant, constant comparisons, named vectors, `Value In Array` of a literal, `x[0]` as `First Of`, `Count Of` of a list; statements: dead code after `Abort`, constant branches, `if c {} else B`, swapped `if !c`, `Abort If`/`Loop If`, `&&` conditions split | no | mixed-type folds, results not exact in both precisions (the `f32-fold` flag relaxes that), identities that need a type it does not have, `x && x` on random values: all for soundness. It never declines for speed |
| `long-strings` | `strmerge.rs` | nested custom strings merged up to 128 characters and 3 arguments | no | merges that would pass 128 characters or 3 arguments |
| `inline-locals` | `substitute.rs` | a local set once and read once is written where it is read | no | reads in a loop, a lambda or a re-evaluating action; statements between that are not plain assignments; a value that reads a variable written between; random values |
| `living-players` | `serverload/living.rs` | `Filtered Array(All Players, Is Alive ...)` as the built-in list, `Count Of` as `Number Of` | no | other filters |
| `loop-builtins` | `serverload/loops.rs` | `For` loops that filter, map, count or test as array functions | no | a global known to be an array only from the first rule (flag `loop-builtins` takes it) |
| `hoist` | `hoist.rs` | loop-invariant and repeated values evaluated once into a `_hoist` temporary (at most 8 live) | **yes** | priced by `elements + rate x work`: `size` rate 0 and no profile; `balanced` 0.25 with the simulator's profile, asked only if a loop-invariant move would cost elements; `speed` 1e9, always profiled. Never across a wait, loop or subroutine call, over a write to a variable it reads, a world read past a world action, random values, lambda bodies, viewer-dependent strings |
| (always) `unnest` | `unnest.rs` | moves an array function out of another's closure | no | refuses inside rules with counted jumps |
| `outline` _(experimental)_ | `outline/` | repeated action sequences into `_outlineN` subroutines | **yes** | profile price of the added `Call Subroutine`s: `size` rate 0, `balanced` 0.25 elements per call per second, `speed` 1e9; never a sequence with `Wait`, `Abort`, `Loop`, `Skip`, `Continue`; at most 128 subroutines |
| `condition-order`, `operand-order`, `event-filter`, `no-churn`, `reevaluation`, `inspector-off` _(experimental)_ | `condorder.rs`, `serverload/` | load passes | no | built for load, not size |
| `loop-builtins` full, `living-players`, `long-strings` flags | | the same passes as the defaults | no | |
| `f32-fold` _(experimental)_ | `opt.rs` | folds results exact in 32-bit only | no | check A16 pending |
| `packed-structs`, `const-tables` _(experimental)_ | `lower/`, `tables.rs` | one array per struct; shared constant arrays | no (`tables.rs` uses `Goal::Size` only to estimate) | `const-tables`: kept only if the program is smaller |

Every place `Goal` is read (`grep Goal` in `crates/`):

- `hoist.rs:1005-1009`: `rate` of the pass (0 without a profile);
- `lib.rs:1044-1067` (`optimize_passes`): `speed` always profiles;
  `balanced` re-runs hoisting with a profile only when the first pass saw a
  loop-invariant move that costs elements (`wants_profile`); under `size`
  the profile is never taken; `outline::outline(.., goal.rate())`;
- `lib.rs:909-935` (`optimize_within_limit`): a program over 8,192 elements
  under a goal other than `size` is optimised, unnested and counted; if it
  is over 32,768 it is redone with `Goal::Size` and warning W0502;
- `tables.rs:307`: `Goal::Size` as the estimate of what hoisting leaves;
- `outline/mod.rs`: `rate` per added call.

## 3. Measurement

### Why `--goal size` is a no-op

The decisions that depend on the goal are the two above. Under `size`,
hoisting never asks for a profile, so it takes every move that saves
elements and refuses every move that only saves work. Under the default it
takes the same element-saving moves, and, when a loop-invariant move costs
elements, re-runs with the profile and takes it if the work it saves pays at
0.25. The two differ only on programs with such a move.
Outlining, the one rewrite that trades work for elements, is not a default
pass (`--experimental outline`), so the default goal never meets it, and
`size` is a price for a pass that is off. Nothing else in the compiler
reads the goal. In numbers:

| | 23 workloads | 48 corpus programs |
|---|---|---|
| default | 37,249 | 583,482 |
| `--goal size` | 37,249 (same on all 23) | 583,314: -168 (0.03%), 13 programs smaller, work +0.08% |
| `--goal speed` | +6 (2 programs) | +718 (31 programs larger) |

So the size-only rewrites are **absent**. The 13 programs are hoists the
default makes for work (a loop-invariant temporary that costs elements).

### Per default pass

Corpus: 45 programs that compile in every configuration. "Alone" = only
that pass on (`--no-opt=` the others) against `--no-opt`; "taken off" =
`--no-opt=NAME` against the default. Work/s added is in the model's units.

| pass | alone: elements removed | alone: work/s | taken off: elements added | taken off: work/s | programs changed |
|---|---:|---:|---:|---:|---:|
| fold | 16,577 | -251,510 | 15,946 | +250,659 | 37 |
| long-strings | 0 | 0 | 1,100 | +22 | 7 |
| inline-locals | 0 | 0 | 0 | 0 | 0 |
| living-players | 12 | -622 | 0 | 0 | 0 |
| loop-builtins | 0 | 0 | 0 | 0 | 0 |
| hoist | 11,108 | -349 | 9,385 | +99 | 35 |
| **all** | 27,066 (5.2% of 515,852) | -251,631 | | | |

(`long-strings` alone removes nothing because it runs inside `fold`; its
"taken off" figure is its own. `inline-locals` and `loop-builtins` find
nothing in OverPy code: untyped locals and no typed arrays.) Hoisting's
default-goal moves cost +99 work/s taken off, so hoisting is a free pass
here.

23 workloads (total, dominated by `rules1000`, which no pass touches) and
the 15 without `rulesN` and `trivial`:

| pass | 23: alone | 23: taken off | 15: alone | 15: taken off |
|---|---:|---:|---:|---:|
| fold | 141 | 140 | 141 | 140 |
| inline-locals | 9 | 9 | 9 | 9 |
| living-players | 6 | 6 | 6 | 6 |
| hoist | 34 | 33 | 34 | 33 |

Default removes 189 of 37,438 (0.5%) over the 23 and 189 of 1,559 (12.1%)
over the 15.

### Experimental flags, default goal and `size`

48 corpus programs; elements against the same goal without the flag; work
in model units per second (default 6,732,498; the prototypes of section 4
are the last three rows).

| flag | default goal: elements | work/s | programs | `--goal size`: elements | work/s |
|---|---:|---:|---:|---:|---:|
| outline | -22,000 | +5,306 | 37 | -22,358 | +24,740 |
| f32-fold | -2,220 | -533 | 15 | -2,220 | -533 |
| const-tables | -456 | -148 | 17 | -456 | -148 |
| event-filter | -6 | -5,250 | 2 | -6 | -5,250 |
| condition-order | +29 | -1,249,571 | 6 | 0 | -1,248,953 |
| inspector-off | +28 | +5 | 17 | +28 | +5 |
| operand-order, loop-builtins, no-churn, reevaluation, packed-structs | 0 | 0 | 0 | 0 | 0 |
| const-forms (slot) | -11,883 | 0 | 38 | -11,871 | 0 |
| pack-strings | -263 | -20 | 11 | -263 | -20 |
| skip-if | -699 | -1,400 | 35 | -699 | -1,400 |

(`condition-order` is a load pass: the 20% fewer model work is condition
checks, which is not what this study is about.) `outline` under `size` adds
`Call Subroutine`s at 24,742 a second over the three scenarios (default
goal 5,306): the load of a call is the open question.

## 4. Candidates

Savings are counted, not guessed: each is a prototype behind
`--experimental`, run on the same programs (the three prototypes) or the
existing flag. Server cost is the model's work and `Call Subroutine`s;
nothing is measured in game. Percentages are of the default's 583,482
(corpus) and 37,249 / 1,370 (23 / 15 workloads). "Behaviour" is `compare`.

| # | candidate | corpus | workloads (23 / 15) | server cost (model) | behaviour | soundness |
|---|---|---:|---:|---|---|---|
| C1 | rewrites the default declines for speed: `--goal size` hoists | -168 (0.03%) | 0 / 0 | work +0.08% | same on 71 | the hoisting rules, unchanged: no wait, no write, no random |
| C2 | hoist temporaries the size goal drops (loop-invariant moves that cost elements) | = C1 (it is the same 13 programs, the other way) | 0 / 0 | the work those moves saved is C1's +0.08% | same | n/a, measure only |
| C3 | more hoisting: 32 temporaries a rule instead of 8 | -82 (0.014%) | 0 / 0 | none | not run | the same rules; not a candidate |
| C4 | CSE across statements (existing `hoist`) | -9,385 taken off (1.6%) | 33 / 33 | work -99 | same | already in the default; more would need to cross waits and rules, where another rule can change a value: unsound, not measured |
| C5 | repeated action sequences: `outline` | -22,000 default goal, -22,358 `size` (3.8%) | -13,178 or -13,363 / -1 | +0.08% (default goal), +0.41% (`size`) work; +24,742 calls/s under `size` | same on 71 | A10 passed in game: a subroutine sees the caller's event values; sequences with waits or jumps refused; limit 128 subroutines |
| C6 | shorter forms of 0 and 1 in `Number` parameters (`const-forms`, `slot`): `Vector(10, 0, 5)` as `Vector(10, False, 5)`, `Wait(1)` as `Wait(True)` | -11,883 (2.04%) | -519 / -36 | none | same on 71 | needs a `Bool` in a `Number` parameter to read as 0/1 (not measured; A11 measured `+`, `*`, `+=` and `==`). Type-independent, because the parameter's own type decides. Never inside a `[literal]` value (Workshop settings) |
| C7 | the same, in more places (`const-forms` contexts, one at a time) | arith -1,071; modify -463; set -2,505; cmp-eq -1,066; cmp-ord -1,831; cmp-one -1,637 | (23 only) -277 / -1,059 / -95 / -102 / -314 / -188 | none | arith, modify, cmp-eq, cmp-ord: same on 71. **set: differs on 28 of 71 programs**, **cmp-one: differs on 29** | arith and modify need the other operand to be a number (`Vector + True` unmeasured) and `-`/`/` with a Bool; set stores a Bool or Null that arrays and strings can tell from 0; `cmp-eq`/`cmp-ord` need Null against non-zero values and the tolerance; `x == 1` as `x == True` is wrong (`7 == True`, A11) and only counted |
| C8 | constant arrays of plain strings as one split text (`pack-strings`) | -263 (0.05%; was -1,086 before the setting fix) | -34 / -34 (c04: 141 to 107) | none modelled; the load of `String Split` on every evaluation is not | same | uses the `compressed` encoding (K1 to K16 passed); needs the pieces of `String Split` to equal the literals, letter case and spaces included (measured for digits and marks). The load of splitting an array that is re-evaluated every tick (a HUD, a loop) is **not priced** here or in the simulator. Never inside a `[literal]` value: the game refused a combo's options as anything but an array literal (U3, 2026-12-10) |
| C9 | `If` of one action as `Skip If(!c, True)` (`skip-if`) | -699 (0.12%); with `<`/`>` flipped -968 | 0 / 0 (flipped: -249 on the 23) | work -1,400 | same on 71 (flipped: same on 71) | same actions in the same order; negation without a `Not` only for `!x` and `==`/`!=` (`Is Alive` as `Is Dead` was dropped: A9 did not check a Null player, a player who left, or hero select); the count `True` is C6's fact; the flipped `<` needs total order (mixed types are not) |
| C10 | `f32-fold` (existing) | -2,220 (0.38%) | 0 / 0 | work -533 | same | A16 pending |
| C11 | `const-tables` (existing) | -456 | 0 / 0 | work -148 | same | the Phase II B6 decision: load A/B did not show it neutral |
| C12 | techniques in OverPy's size output on our workloads | see below | | | | |

**What OverPy's size mode does on our 23 workloads** (compiled with
`#!optimizeForSize`, `#!optimizeForSizeAggressive`; the output of ours and of
OverPy's was read; our counter counted both): total 34,312 against our default
37,249, and 34,426 with `#!optimizeStrict`. The differences, all seen in
those outputs:

1. `0` as `Null` or `False` and `1` as `True` (parameters, vector components,
   `Modify ... Add, True`, `Compare(x, >, Null)`, `Set ..., Null`): one
   element each. This is C6 and C7. It is nearly all of the gap on the
   generated rules (`rules1` 57 to 47).
2. An `If` of one action as `Skip If(Compare(.., <=, ..), True)` (`c05`):
   C9.
3. `Array(Custom String(..), ..)` as `String Split(Custom String("A0B0.."),
   First Of(Null))` (`c04`, 141 to 104 with 1): C8.
4. `Vector(0, 0, 0)` as `Add(Left, Right)`: one element, exact (1 + -1);
   one occurrence in the workloads, not prototyped.
5. `a - a` as `Null` (`c01`): wrong for a vector `a`; only for a number
   known to be one.
6. No hoisting: OverPy's size output repeats a subexpression where ours
   shares it (`p03`: 53, ours 39), which is where ours is smaller.

With C6 (all contexts, which is not sound), C8 and C9 (flipped), `--goal size`
gives 34,412 elements on the 23 workloads against OverPy's 34,312 (22,959
with outline, which OverPy does not have); ours is smaller on `koth` (716
against 725), `c07` (91 against 97) and `p03` (36 against 48), equal on
`c05` (35), and OverPy is ahead on `c01` (35 against 38: item 5, and the
`!!` and `&&` folds on types ours does not know), and `c03` (9 against 10: item 4); ours is smaller on `c06` (12 against 13).

**Against OverPy on the corpus: limits.** A one-off run, before the setting
fix, counted OverPy's output for the corpus programs it compiled in a scratch
copy (42 of the 48 that OverRust compiles; the other six failed there, the
reason not looked at) and compared the sums with OverRust's on the same 42.
Relative to our default on those 42 (527,202 elements): OverPy `size`
-3.8%, `size` + `strict` -3.7%; ours then: `size` + outline -4.0%, with the
three prototypes -6.2%, and with the unsound contexts -7.5%. That is not the
baseline's 5.1%, and I cannot reconcile them: the baseline used its own
selection of programs (and its own OverPy invocation), and the run cannot be
repeated from the branch (the script was removed, see section 1). Treat it
as: OverPy's size mode reduces our default by roughly 4 to 5%, and
`--goal size` with outline alone is about 4% on the corpus. Limits of the
comparison: OverRust refuses 17 programs that OverPy compiles; OverPy's size
output changes behaviour on 23 of 48 programs in Session 2's follow-ups (E6),
so its element counts are for programs that may do something else; and the
workload comparison above uses `const-forms` contexts and flipped
comparisons that this study calls unsound. The earlier "29 of 38" (programs
where the best configuration was smaller than OverPy `size+strict`) used 38 of
the 42 (four ties are not counted) and is dropped from the targets.

### Prototypes

Three, behind `--experimental` (`const-forms`, `pack-strings`, `skip-if`),
none changing the default output (checked: the build before these changes and this one give identical text,
by default and under `--goal size`, on all 71 programs that compile). Their source is `constforms.rs`, `packstrings.rs`,
`skipif.rs`. Each is documented in its module docs and in `--experimental help`.

How `const-forms` was kept identical in the simulator. A first version
differed on 32 of 48 corpus programs. Bisecting by callee found four causes:

- `For` loops: the control variable is assigned the start as written, so
  `For(i, False, ..)` made `i` a `Bool` (now left alone);
- `Workshop Setting Integer/Real/Combo`: a default, minimum or maximum is
  what the lobby shows (left alone);
- `String Slice`: the simulator reads the slice's bounds only from numbers
  (a simulator gap, left alone);
- `Ammo`, `Max Ammo`, `Objective Position`, `Direction From Angles`: the
  simulator draws its stand-in from the representation of the arguments, so
  `Ammo(p, 1)` and `Ammo(p, True)` are two draws (left alone: no
  differential check can vouch for them).

The exclusions fall in three classes:

- **principled**: the catalog's `[literal]` values (Workshop settings) and
  the control variable's start in a `For` (assigned as written). They are
  skipped by the catalog's `[literal]` tag, not by name (the review found
  that the first version, which listed three setting values by name, still
  rewrote `Workshop Setting Toggle` and `Hero` and packed a combo's options);
- **simulator gap**: `String Slice` (bounds read only from numbers), and the
  oracle-drawn `Ammo`, `Max Ammo`, `Objective Position`,
  `Direction From Angles` (stand-in drawn from the arguments'
  representation); these hide a difference the simulator cannot judge, and
  go when the simulator reads Number parameters through `to_num`;
- **precaution**: `Min`, `Max`, `Chase ... Variable ...` and the effect
  family (they pass an argument through, store it, or keep it), not seen to
  matter in any run. After that the three prototypes are **same on all 71 programs**,
alone and together with `--goal size` and outline. The generator suites
(`differential`, `payload_differential`, the mode suites) run each flag
automatically, since they enumerate `FLAGS`.

The simulator could hold the coercion in one place instead of excluding
callees: read every `Number` parameter through `to_num` before a value or
action sees it. That is also the in-game question C6 asks, so it waits for it
(section 8).

## 5. What is not measured

- The load of `Call Subroutine` (the outline price 0.25 is an estimate),
  of `String Split` on every evaluation, and of reading `True` for a number.
- Any in-game behaviour of the prototypes (section 8).
- `_hoist` temporaries per program: `stats` does not report them (P7); the
  corpus's four programs at 128 globals are P2's.
- The `x == 1` form and `set`, whose divergences are the simulator's reading
  of a stored `Bool`; their size is counted only as a ceiling.
- C4's cross-wait CSE and a cross-rule form: unsound without an analysis of
  other rules' writes, not prototyped.
- OverPy's corpus output was counted, never read; whether its output agrees
  with ours in game is E6's question and item 3 of the next sitting.

## 6. Targets for P1b, and order

_Restated after review. The targets were first written, with the study's
numbers in view, 44 seconds before the development examples were measured;
that was not a pre-registration in any useful sense. They are targets for
P1b, **to be judged on Session 2's held-out corpus (HO-1)**, release build,
reported by Session 2, and not on anything in this repository: nothing here
was run on HO-1._

Measured the same way (default goal as the reference, `overrust stats`
elements, `overrust cost` work, `overrust compare` for behaviour). For
orientation, the corpus figures below are the 48 compilable programs.

- **T1: `--goal size` = the default passes + outline** (no new in-game
  fact: A10 passed). At least 3.5% fewer elements than the default on HO-1
  (corpus here: 3.9%); simulated work at most +0.6% (here +0.45%) and no
  program over +5% (here the largest is +4.6%).
- **T2: T1 + `const-forms` (slot) + `skip-if` + `pack-strings`** (needs
  in-game fact F1 of section 8 for `True`/`False` as a number, F2 for the
  split text). At least 5.5% fewer on HO-1 (corpus here: 5.8%), work at most
  +0.6%.
- **Always**: behaviour identical in `compare` on every program in every
  world; the generator suites in every mode and a `--goal size` sweep; an
  independent review of each rewrite's soundness argument; an in-game sheet
  for each new action shape; no program larger than under the default;
  nothing rewritten that the catalog marks `[literal]`.
- **If HO-1 comes out well below the corpus** (T2 under 4%), the corpus
  numbers are specific to the programs it holds and T2 is restated before
  P1b relies on it.
- **Stretch (not a target)**: the contexts that need types (arith, modify,
  cmp-eq, cmp-ord, set: -7.2% on the corpus with everything, section 4) are
  reachable only for OverRust source, once the type checker passes numbers
  to the optimiser as it passes Bools (`Program::bools`). OverPy's size mode
  does them regardless of type, and its behaviour on 23 of 48 programs is
  not a safe reference (E6).

**Order of implementation (P1b)**, cheapest and best-founded first:

1. **`--goal size` runs outline.** Wire the existing pass under `size` (and
   a balanced rate under the default goal for P5); -3.8% to -3.9%; 128
   subroutines; A10 passed. Needs the in-game load of `Call Subroutine`
   (F3), which prices the balanced rate. **Done for `size` (rate 0, which
   needs no F3), results in section 9**; the balanced rate still waits on F3.
2. **Coercion in the simulator, then `const-forms` slot.** Read every
   `Number` parameter through `to_num` in the simulator, drop the
   per-callee exclusions, qualify with the sheet F1. -2.0%, no work cost.
   Write `Skip If`'s count the same way.
3. **`skip-if`, sound negations** (-0.12%; and flipped orders where the type
   checker proves both operands numbers).
4. **`pack-strings`** (-0.05% on the corpus, -24% on a string-table
   program, `c04`): after F2, with a size check on the packed text (128-character
   pieces) and a work price on arrays evaluated in loops.
5. **`f32-fold` and `const-tables` under `size`** (-0.4% and -0.1%): after
   A16 and a load A/B on tables.
6. **Typed contexts** (arith, modify, cmp-eq, cmp-ord: -4,400 on the corpus,
   0.8%): once `numbers` proofs reach the IR; OverRust source only.
7. Not worth it: more `_hoist` temporaries (-0.014%), `x == 1` as
   `x == True` (wrong), cross-rule CSE.

## 7. Development examples (not a held-out test)

**These 16 programs are not a held-out test.** The study's author wrote
them, after reading the candidates, to cover the patterns the candidates
target (counters and single-action ifs, string tables, repeated rules,
constant arithmetic), and measured them 44 seconds after committing the
targets, so they cannot count as an independent test. They are
kept in `bench/size-examples/` as examples of the shapes, with the numbers
the release build gives, and none of it counts toward T1 or T2. No pass was
changed after they were measured, except the setting fix, which came from
the review (their numbers did not move). They are 80 to 235 elements each
(2,246 unoptimised, 2,158 by default), far smaller than the corpus's
programs.

| program | unoptimised | default | S1 (`size` + outline) | S2 (+ forms, pack, skip) | S2 vs default |
|---|---:|---:|---:|---:|---:|
| h01 deathmatch | 95 | 94 | 94 | 90 | -4.3% |
| h02 checkpoints | 194 | 185 | 185 | 155 | -16.2% |
| h03 infection | 116 | 111 | 111 | 110 | -0.9% |
| h04 zones | 235 | 205 | 205 | 198 | -3.4% |
| h05 gun game | 159 | 149 | 149 | 115 | -22.8% |
| h06 cooldowns | 115 | 115 | 115 | 114 | -0.9% |
| h07 waves | 127 | 120 | 120 | 114 | -5.0% |
| h08 tips | 126 | 125 | 125 | 100 | -20.0% |
| h09 teams | 99 | 99 | 99 | 97 | -2.0% |
| h10 race | 152 | 134 | 134 | 126 | -6.0% |
| h11 arena | 97 | 97 | 94 | 93 | -4.1% |
| h12 effects | 106 | 106 | 106 | 100 | -5.7% |
| h13 announcer | 169 | 169 | 169 | 94 | -44.4% |
| h14 physics | 84 | 83 | 83 | 81 | -2.4% |
| h15 flags | 164 | 164 | 163 | 153 | -6.7% |
| h16 rewards | 208 | 202 | 200 | 177 | -12.4% |
| **total** | 2,246 | 2,158 | 2,152 (-0.28%) | 1,917 (**-11.2%**) | |

By prototype: outline -6, `const-forms` -58, `pack-strings` -174, `skip-if`
-3 (sum -241). `--goal size` alone: 0 on all 16. Passes taken off: fold +51,
hoist +36, nothing else. Simulated work: S2 -0.02%, S1 +0.00%; behaviour
identical in `compare` for `size`, S1, S2 and S3 on all 16.

What they show, as examples only: outline gains almost nothing on short
programs without repeated action sequences (-0.28%); the number forms gain
2.7%; string packing gains 8.1% because five of the sixteen hold string
tables (it is 0.05% on the corpus); without packing the three prototypes are
-3.1%. Behaviour identical in `compare`; no program grew.

## 8. Questions for the in-game sheets

F1 to F3 are for P1b; Q1 to Q4 are the existing ones.

- **F1**. Does a `Bool` or `Null` in a `Number` parameter read as 0 or 1?
  `Wait(True)`, `Vector(10, False, 5)`, `Random Integer(False, True)`,
  `Value In Array(a, True)`, `Skip If(c, True)`, `Set Move Speed(p, True)`,
  `Create HUD Text(..., sort order True, ...)`. And `x + True`, `x - True`,
  `x * True`, `x += True`, `x -= True` for a number `x`, and for a vector `x`.
  With `Null` for 0 in a comparison against zero and a non-zero number, a
  string and an array; `False < 0` against `Null < 0`.
- **F2**. `String Split` on `0` of texts with upper- and lower-case letters,
  double spaces and a space at either end: does each piece equal the literal
  (compared with `==` and shown)? One array of 20 pieces in 128 characters.
- **F3**. The server load of `Call Subroutine`: N calls a tick of an
  8-action sequence against the sequence in place, as the load sitting does
  for O6 and O9. Prices the rate `balanced` uses (0.25 is a guess).
- Q3 of the next sitting (whether OverPy's size mode changes behaviour)
  would say whether F1 holds in the game, since OverPy's size output relies
  on it.
- **F4**. Bool or Null indexes and amounts: `Set Global Variable At Index`,
  `Modify ... At Index`, `Array Slice`, `Players In Slot` with a `True` or
  `False`; `Absolute Value(True)` and `Round To Integer(True)` shown in a
  string; `Set Player Score(p, False)`, `Set Match Time(True)`; `String
  Slice` with `Bool` bounds. (Each is a slot `const-forms` rewrites and the
  simulator does not judge.)
- **F5**. `Is Alive(p)` against `Is Dead(p)` for a Null player, a player who
  left, and a player at hero select (A9 did not cover them): needed before
  `skip-if` may write one as the other.

## 9. P1b step 1: `--goal size` runs outline (results)

_2026-12-12. Branch `phase3/size-outline` from `phase3/main` (`b77c598`).
Release builds of the two commits, `bench/size-study/outline_step1.py`
(elements, work, compile time, a SHA-256 of the compiled text; only counts
leave the script), `outline_step1_report.py` (aggregates),
`outline_step1_behaviour.py` (behaviour, compared in memory). The
licensed corpus was passed by path; no program or output of it was opened,
printed, copied or diffed. Session 2's held-out corpus was not run or opened._

**What changed.** Under `--goal size`, `outline` runs at rate 0 with no
profile (calls are free, so the profile that only prices them is not
taken). The other goals are as before, and `--experimental outline`
still works under every goal. Soundness changes, for every goal that
outlines (together they give up 5,048 of the unguarded pass's 22,534
corpus elements, 0.87% of the default; the depth cap is 3,908 of them):

- a `Call Subroutine` of a subroutine that can wait (directly or through
  what it calls) is not moved into an outlined subroutine;
- the rules of subroutines on a call cycle are left as they are;
- a generated name skips one the program already has (`_outline0` could be
  the name of a user subroutine);
- G1: a `Create ...` that sets a `Last ...` value and the reads of what it
  made are never separated by a call: a sequence that creates or reads one
  moves only if its first touch of that kind is a creation of its own and
  the rule reads that kind nowhere else (checked per rule, also where it is
  replaced); not in subroutine rules, nor where a subroutine of the program
  reads the kind (`outline/touch.rs`). A blanket refusal of every such
  sequence cost 2,016 corpus elements and T1 (3.4%); this rule costs 443;
- G3: a sequence that reads an event value other than `Event Player` is
  shared only between rules of the same event (a subroutine's rule counts
  as its own); this cost 55. Every rule that can read `Event Player` has
  one, so it is shared freely; restricting it as well cost 5,000 elements
  and T1 (2.84%).
- M1: `Call S` counts as everything `S` does, transitively: the `Last ...`
  kinds it creates or reads and the event values it reads, for the two
  checks above. A sequence that calls a subroutine that creates a kind the
  rule reads outside, or reads one the sequence does not create, stays;
- M2: a call to a subroutine that, transitively, holds `Abort If Condition
  Is ...` or `Loop If Condition Is ...` (they refer to the calling rule's
  conditions) stays in place, and those actions are never moved
  themselves. M1 and M2 together cost 61 corpus elements;
- depth: no chain of calls is made deeper than two, counting the program's
  own subroutines (A10 verified two levels). A sequence moves into a
  subroutine only where the rule's own depth plus the new level plus the
  calls inside it is at most two, computed from the program as it stands
  after each outline (generated subroutines included). Cost: 3,908 corpus
  elements (0.67 points), which is why T1 is not met below.

**Soundness conditions, for each case the pass handles.**

| case | condition | how it is met |
|---|---|---|
| waits | a wait inside the sequence changes where the rule resumes | `Wait`, `Wait Until` pinned (not moved); a sequence is cut at one. Test `waits_and_jumps_split_a_sequence` |
| waits in a callee | the outlined subroutine could be entered by a second rule while the first waits in the callee, and its later actions would read event values after the wait | a call of a subroutine that can wait is pinned, transitively. C1 and C5 (passed) show a waiting callee holds up its caller and that a second call during a wait runs, which is why re-entry is real. Test `a_call_to_a_subroutine_that_waits_stays_in_its_rule`; mutation-checked (the test fails without the rule) |
| `Call Subroutine` against `Start Rule` | `Call Subroutine` runs the callee to its end in the caller's context; `Start Rule` starts another thread | outline emits only `Call Subroutine`. A `Start Rule` in a sequence moves unchanged: it names a rule, not a position, and does not nest |
| jumps | `Abort*`, `Loop*`, `Skip*`, `Continue` refer to the rule; `Break` outside a loop of the sequence | pinned; a rule that jumps by counted `Skip` keeps its layout (`counted_jumps`). `Abort` inside a callee returns one level (C2, passed), so a callee's own aborts are unaffected |
| event values | `Event Player`, `Victim`, `Event Damage` ... inside the subroutine | A10 passed: a subroutine sees its caller's event values, also one level down. Test `event_values_are_the_callers` (three event kinds, one outlined subroutine) |
| recursion | every level of a recursive subroutine would gain a call level; the game ran 1,001 levels (C6), and the patch notes of 2020-02-25 give a limit of 1,024 | rules of cyclic subroutines are neither searched nor edited, so no cycle passes through a generated subroutine and the depth grows by at most the nesting of outlines (bounded by the 128). Test `a_recursive_subroutine_keeps_its_body` |
| subroutine limit | 128 subroutines in all | the loop stops when `subroutine_names` (the program's own included) reaches 128. Test `it_stops_at_the_workshop_s_128_subroutines` (3 own + 125 generated) |
| variable limit | outlining must not use a variable | it adds none; the call has no parameters. Test `it_adds_no_variable`. (Sequences that read `_hoist` temporaries are written as they were: hoisting has run before) |
| names | duplicate subroutine or rule names | the name skips taken ones. Test `a_name_the_program_uses_is_not_taken` |
| element limit | a program over 32,768 under another goal is redone with `Goal::Size` (W0502) | that redo still does not outline, so a program that fell back is made as before. Outlining it could let more programs fit: a follow-up |

**Elements** (`overrust stats`, `--goal size`, against the same
program under the default goal):

| set | default | `--goal size` before | now | vs default |
|---|---:|---:|---:|---:|
| corpus, 48 programs | 583,452 | 583,276 | 565,966 | -17,310 from before; **-3.00%** (none larger; 562,058, -3.67%, without the depth cap) |
| 23 workloads | 37,249 | 37,249 | 24,042 | -35.5% (`rules1000` 24,710 to 14,817 is most of it; `koth` 776 to 775); 8 programs smaller |
| `bench/size-examples/` (16) | 2,158 | 2,158 | 2,152 | -0.28%, as in section 7 |
| `examples/` (3) | 233 | 233 | 233 | 0 |

**Work** (`overrust cost --json`, on-change-strict, units = action + 0.25 x
(value + condition value), summed over skirmish, full, brawl, per second):
corpus 6,738,183 to 6,759,762 (+0.32% against `--goal size` before this
step; **+0.395% against the default goal**, the reference T1 names), the
largest program +4.64%,
none over +5%; `Call Subroutine` 52,744 to 74,326 a second (sum over the
three scenarios). The 23 workloads +10.4%, the largest program +11.7%
(the generated `rulesN` programs repeat their shapes): they are not part
of T1.

**Against T1** (registered target: corpus at least 3.5% fewer elements
than the default, work at most +0.6%, no program over +5%): **not met on
the licensed corpus for elements**: 3.00%, a shortfall of 0.50 points
(2,900 elements); work (+0.395% against the default) and the largest
program (+4.64%) are inside. Session 2's qualification (d6e1813) measured
the same +0.395% independently, and `Call Subroutine` a second +41% on the
corpus and about 38 times on HO-1 under size: the work units count a call
as one plain action, so that load is unpriced in the work units. In game, the v0.9.0 calibration's P:call_subroutine read +0.5 [-0.3, +1.2] (inconclusive, below the noise). The dose, in `verify/load/calibration/P-call_subroutine.ow` (rule `P:call_subroutine B`), is 80 x 8 calls a pass, a pass a tick: about 40,000 calls a second, so the upper limit bounds a call at about 0.03 load per 1,000 calls a second (Session 2's reading; that the committed paste is the one the sitting ran is not yet checked against its record). The F3 dose pastes were withdrawn: they could not have resolved below that.

**Correction (2026-12-13, clipping).** Two of the 48 corpus programs in these work figures stop at their first tick on a simulator cap (the capped-run report, merged at 40ee608, now says so), so their per-second figures come from one tick, not the run. Session 2's scan (bench/results/2026-12-12-m1-qualification.md on phase3/bench): without them, work is **+0.430%** against the default goal (not +0.395%), still inside T1's +0.6%; the largest program is still +4.64%. The two carried 47,161 of the 52,745 default calls a second, so the "+41% calls" above rests mostly on them: on the other 46 programs `Call Subroutine` goes from 5,584 to 26,380 a second (sum over the three scenarios), about 4.7 times. At the calibration's upper bound (0.03 load per 1,000 calls a second) that is at most about 0.6 load summed over the three scenarios; the bound, not a measurement. HO-1 has no clipped program, so its figures stand. The conclusions above hold; the call figure is replaced by this one.

**Against the competitors** (Session 2, as written, corpus programs compiled by both, n = 40): OverPy's size mode is still 0.7% smaller in total than M1 `--goal size` (geomean 1.8%), smaller on 24 of 40, even in its strict mode without coercion rewrites; rc.4's gap was about 3.9%, so step 1 narrows it without closing it. WrightKit's size mode: 10 programs only, mixed. Without the depth cap the corpus gives 3.67% (margin 0.17), so the
cap is what breaks it: it was kept on purpose, soundness over the target.
The soundness changes took 0.86 points off the study's 3.86%: waiting
callees 0.08, G1 0.08, G3 0.01, the depth cap 0.67, M1 and M2 0.01. T1 is
judged finally on HO-1, which was not run.

**Compile time** (`overrust compile`, release, best of 5 per program,
one process at a time): corpus, summed over the 48 programs, `--goal size`
1.55 s before and 3.30 s now (the default goal 2.41 s and unchanged);
workloads 0.374 s to 0.430 s; the program with the largest increase
(28,695 elements) 0.070 s under the default goal, 0.235 s under size. The pass does no
simulation here; the time is its candidate search, which hashes every
sequence again after each subroutine it makes (up to 128 times). An
incremental search is a follow-up if compile time under size matters.

**Default goal identical.** The compiled text of every program that
compiles was hashed (SHA-256, in the script, never printed) with the
build before and the build after: 23/23 workloads, 48/48 corpus programs,
3/3 `examples/`, 16/16 size examples are identical, and the same programs
compile. Behaviour (`simulate --json`, default against `--goal size`, in
duel, skirmish, full and brawl for 10 s, effects, final variables and stop
reason compared): the same in every world on all 90 programs that compile.

**Qualification.** Generator and differential suites: `--goal size` was
already one of the modes of `tests/common/mod.rs` (so of `differential`,
`payload_differential`, `structs_differential`, `conditions`,
`accounting_neutral`, `debug_neutral`) and of `eval_order` and
`nesting_all`; it is now also in `workshop_roundtrip`,
`loop_builtins_typed` and `serverload_patterns`, and `--goal size
--experimental all` joined the common modes, `eval_order` and
`serverload_patterns`. New: `tests/size_outline.rs` (sixteen cases, each
run in the simulator against the unoptimised build). `perf_baseline`: only
the `size` rows moved (elements `checks` 2,662 to 2,506, `verify` 2,702 to
2,636, `koth` 776 to 775, and more `Call Subroutine`s and actions), and the
baseline was re-recorded for them; default and speed rows are unchanged.

**In-game questions (answered 2026-12-12, game 2.26.0.0: see 9.1).** G5 to G10 come from the
review of step 1: G5 to G9 from its probe programs, G10 from its list of
questions (its other five are G5 to G9). The probe programs are kept in
[`bench/size-study/probes/`](../../../bench/size-study/probes/README.md),
whose README maps each one to these questions. They are shapes, not yet
pastes with a readout.

- **G1**. `Last Created Entity`, `Last Text ID` and `Last Created Effect`
  across a subroutine call: a creation in a subroutine and a read of the
  handle after the call (or the other way round). The simulator treats
  them as global. Outline no longer depends on the answer (it keeps a
  creation and its reads together); a yes would let it move them apart.
- **G2**. Event values after a wait one level down: rule A calls
  subroutine O, which calls S, which waits; rule B calls O meanwhile; does
  A's `Event Player` read right in O after S returns? A positive answer
  lifts the waiting-callee refusal (+0.08% on the corpus).
- **G3**. Event values of a subroutine called from rules of other events
  than damage, and `Event Player` of one called from a subroutine's rule:
  A10 covered a damage rule only. Outline shares `Victim`-like values only
  between rules of one event, and `Event Player` between any rules.
- **G4**. How deep calls nest. C6 stopped at 1,001, and the patch notes of
  2020-02-25 give 1,024; whether that still holds is unchecked. If the limit is large,
  recursion may be outlined as well.
- **G5** (probe `cond.ow`). `Abort If Condition Is False` and `Loop If
  Condition Is True` in a called subroutine: do they test the calling
  rule's conditions, the subroutine's (it has none), or nothing? Outline
  keeps every call whose subroutine holds one where it is.
- **G6** (probe `cal.ow`). A subroutine that creates a text or entity, and
  the caller that reads `Last Text ID` or `Last Created Entity` after the
  call; and the reverse (the caller creates, the callee reads). Part of G1;
  the probe is the shape that matters.
- **G7** (probe `g3.ow`). A subroutine that reads `Victim`, called from a
  death rule and from a took-damage rule: does each call see its own
  caller's `Victim`? Part of G3.
- **G8** (probe `ep.ow`). `Event Player` in a subroutine called from a
  global rule (the game refuses it in the rule itself), and after a
  `Wait` in a rule of another kind. Outline never shares `Event Player`
  sequences with a global rule.
- **G9**. Event values and `Last ...` values three levels down: A10 and
  the other checks cover two. Outline stays within two levels, which costs
  3,908 corpus elements; a yes would give them back. Measured on the
  corpus from one build (12e7f87, cap set for the run only), `--goal size`
  against the default goal (583,452 elements):

  | cap | elements | vs default | work | largest program | larger |
  |---|---:|---:|---:|---:|---:|
  | 2 (shipped) | 565,966 | -3.00% | +0.395% | +4.64% | 0 |
  | 3 | 562,306 | -3.62% | +0.415% | +4.64% | 0 |
  | none | 562,058 | -3.67% | +0.423% | +4.64% | 0 |

  A pass at three levels licenses cap 3 only, which recovers 0.62 of the
  0.67 points. On HO-1, M1 (cap 2) gave -2.91% (Session 2, d6e1813), so
  even cap 3 is unlikely to reach 3.5% there; T1 stays judged as
  registered, on the build as shipped.
- **G10**. A HUD text, in-world text or effect that keeps re-evaluating,
  created inside an outlined subroutine: does it keep following the
  calling rule's `Event Player` after the call returns, as it does when
  the same action is written in the rule? The simulator assumes yes.
- **F3** (unchanged): the load of `Call Subroutine`, which `--goal size`
  ignores and `balanced` would need.

**Risks.** (1) Server load: size adds about 24,000 calls a second in the
model's three scenarios on the corpus, and the cost of a call is
unmeasured, so a mode that runs a sequence every tick gets heavier in game
for a few elements. (2) G2 to G10 are not tested in game. (3) T1 is missed
on elements by 0.50 points, and compile time under size doubled. (4) The result is
the corpus's; HO-1 may differ.

### 9.1 In-game evidence of 2026-12-12 (G1 to G10), and what it lifted

_Session 2's sitting of 2026-12-12 (game 2.26.0.0, build 155905.1; the
`outline.ow` paste of `phase3/bench`, 36 rules). Evidence notes:
`C:/OverRust-durable/evidence/sitting-2026-12-12/NOTES.md`. Result: 21
passed, 0 failed, report code 0, stage 99; every row equal to the
simulator's prediction (the simulator needed no change). Branch
`phase3/outline-evidence` from `phase3/main` (`7a34d64`). An independent
review of the first relaxation found two shapes it allowed that no row ran;
the table is the corrected one._

| question | result in game | what outline does now |
|---|---|---|
| G9a, G9b | PASS: `Event Player`, `Victim`, `Event Damage` and `Last Text ID` hold three call levels down, read in one rule for damage taken | depth cap 2 to **3**, not beyond. The third level only for a sequence that reads nothing, or reads no more than those values and `Last Text ID`, in a rule for damage taken. Otherwise 2 |
| G1a-d, G6a-c | PASS: `Last Created Entity` and `Last Text ID` flow both ways across a call, from global, player and event rules. The rows created with `Create Effect` and `Create HUD Text` only | **lifted** for those two kinds, transitively through calls, in a program whose creators of the kind are those two actions only. A program that also creates the kind with another action (`Create In-World Text`, `Create Icon`, a projectile, a dummy bot, a progress bar) keeps the kind guarded as a whole. The other kinds (`Last Damage Modification ID`, healing modification, heal over time) stay guarded: not tested |
| G2 | PASS: a waiting callee keeps `Event Player` for both callers. The callee used `Wait(1, Ignore Condition)`, called from an each-player rule | **lifted for** a call to a subroutine that waits itself with `Ignore Condition`, from an `Ongoing - Each Player` rule that reads no event value and no `Last ...` value anywhere (no read of the rule after the outer call returned was logged). **Kept** for: `Wait` with `Abort When False` or `Restart When True` (they test the calling rule's conditions, G5 one level deeper); `Wait Until`; a wait two or more levels below the call; global rules, damage rules and subroutine rules |
| G3a/b, G7a/b | PASS: a subroutine sees its caller's `Victim`, `Attacker` and `Event Damage` in damage dealt (G3a), damage taken, death and elimination rules | **lifted** for those three values between rules of damage taken, death and elimination, where each event gives every value read. Damage dealt was run and passed, but its `Victim` and `Attacker` mean the other way round, so it is shared only with its own kind. **Kept**: any other event value (`Healer`, `Event Healing`, `Event Was Critical Hit`, ...), events not run, and subroutine rules: same event only |
| G5a-d | PASS: in a subroutine `Abort If Condition Is False` and `Loop If Condition Is True` test the CALLING rule's conditions, return one level, and loop | **kept** (M2). The rows call the subroutine straight from the rule. Moving a call to such a subroutine into an outlined one puts the condition action a level further down, and the evidence does not say whose conditions it tests then: the rule's (the thread's) or the outlined subroutine's (it has none, so an `Abort If Condition Is False` would never abort). The same holds for a conditional `Wait` |
| G8a-c | PASS: a call from a global rule reads `Event Player` as Null; it survives a wait | **kept**: `Event Player` sequences are never shared with a global rule |
| G10 | visual, consistent with a pass (moderate confidence: occluded view) | no guard involved; HUDs and texts made in outlined subroutines are taken to behave as inline ones |
| G4 | not asked | recursion stays untouched |

**G11, for the next sheet** (what the review found untested; each is a
guard kept above):
- the third call level for values other than `Event Player`, `Victim`,
  `Event Damage` and `Last Text ID`; in rules of events other than damage
  taken (an each-player rule above all: `Event Player` at three levels);
  `Last Created Entity` at three levels (G9 read `Last Text ID`);
- `Last Created Entity` and `Last Text ID` across a call when the creating
  action is not `Create Effect` or `Create HUD Text` (`Create In-World
  Text`, `Create Icon`, projectiles, dummy bots, progress bars);
- a waiting callee: `Wait` with `Abort When False` and `Restart When True`
  (whose conditions are tested), `Wait Until`, a wait two levels below, a
  global or damage rule as caller, and any event value or `Last ...` value
  read by the caller after the outer call returns (`Event Player`
  included);
- a condition action (`Abort If Condition Is False`) two call levels down.

**Results** (release builds of `phase3/main` and of this branch, both with
the clipping report of `phase3/clip-report` laid over them for the
measurement only, `bench/size-study/outline_step1*.py` from that branch;
corpus by path, counts only; two corpus programs whose work a simulator cap
clipped are left out of the work and the 46-program figures):

| set | default | size before | first relaxation | **now** |
|---|---:|---:|---:|---:|
| corpus, 48 programs | 583,452 | 565,966 (-3.00%) | 561,751 (-3.72%) | **565,920 (-3.00%)**; none larger |
| corpus, the 46 unclipped | 556,833 | 539,902 (-3.04%) | 535,733 (-3.79%) | **539,856 (-3.05%)** |
| 23 workloads | 37,249 | 24,042 | 23,886 | 24,042 |
| `examples/` (3), `bench/size-examples/` (16) | 233; 2,158 | 233; 2,152 | 233; 2,152 | 233; 2,152 |

Work (`overrust cost --json`, on-change-strict, the 46 unclipped programs,
sum over the scenarios): default 5,776,886; size before and now **+0.430%**
against the default goal; the largest program **+4.64%**, none over +5%.
`Call Subroutine` a second 26,380 to 26,381.

**Against T1** (3.5% fewer elements than the default, work at most +0.6%,
no program over +5%): **not met**: -3.00% on the 48 programs (-3.05% on the
46), a shortfall of 0.5 points; work and the largest program are inside. The
review's two corrections give back nearly all of the first relaxation's
0.72 points (3.00% to 3.72%): the new guards leave 0.00 of it. Where it
went, measured on the 48 programs (elements): depth 3 gated to the values G9
read, in rules for damage taken, is what costs it. A build that kept every
other guard of this section and let a sequence that reads nothing but
`Event Player` (and no `Last ...` value) take the third level from any
player or subroutine rule gives 562,306 (-3.62%), the figure of depth 3
alone (section 9, G9). That is G11's first item, so it needs a sheet row
before it can be allowed. Narrowing G1 to its two tested creating actions
costs 548 elements (565,372 without it, -3.10%; 565,920 with it, -3.00%): a
tenth of a point, taken only in a program that also creates the kind with
another action. T1 is judged on HO-1 (not run).

**Compile time** (`overrust compile`, best of 5, one process at a time):
corpus summed, `--goal size` 3.38 s to 3.51 s (+4.0%); the default goal,
unchanged, 2.28 s to 2.29 s.

**Default goal identical**: SHA-256 of the compiled text, before and after:
23/23 workloads, 48/48 corpus programs, 3/3 `examples/`, 16/16 size
examples and 172/172 files of `verify/` (the same ones compile) are
identical. Behaviour (`simulate`, default against `--goal size`, five
worlds, 10 s): the same on all 90 programs that compile; `overrust compare`
of the compiled default and size texts in all scenarios, for the 23
workloads, `examples/`, the size examples and `verify/*.ovr`: the same on 67
of 68; `verify.ovr` differs only in its I5 line, which prints its own
element count.

**Tests.** `tests/size_outline.rs`: 26 cases. Shapes of the lifted guards
are cases of what moves (a waiting callee from an each-player rule, `Last
Text ID` apart from its creation, `Victim`, `Attacker` and `Event Damage`
across the three events, depth three for a sequence that reads nothing). The
kept guards keep theirs, among them the reviewer's probes `p1` to `p4`
(`tests/data/size_outline_p*.ow`): a read after a waiting call, the third
level for `Attacker` and `Last Created Entity`, `Restart When True` in the
callee, `Wait Until` in damage rules; and a wait with `Abort When False`,
a waiting call from a global or damage rule, and a program that creates
`Last Text ID` with `Create In-World Text`.

## 10. P1b steps 2 to 4 (results)

_2026-12-17. Branch `phase3/size-forms` from `main` (`f18f98b3`, 1.0.0-rc.5),
four commits: the simulator reads Number slots as numbers; `--goal size` runs
`const-forms` (slot), `skip-if` and `pack-strings`. Release builds of `main`
and of each commit, `bench/size-study/outline_step1.py` (elements, work, a
SHA-256 of the compiled text, compile time; only counts leave the script),
`outline_step1_report.py` and a small aggregate of its output over all 48 compilable programs,
`outline_step1_behaviour.py` (in memory), `measure.py` for the default-goal
figures of the F7 question. The licensed corpus was passed by path; no
program or output of it was opened, printed, copied or diffed; Session 2's
held-out corpus was not run or opened. `outline_step1.py` and `measure.py`
needed one fix: a scenario in which no tick ran has no `per_second`, and now
counts as clipped._

**What the game was read to do (in-game facts used).** Measured on 2026-12-12
and 2026-12-13 (game 2.26.0.0), recorded in `docs/fidelity.md`:
`num.bool-argument` (a True, False or Null in a Number slot is 1, 0, 0: F1a to
F1e, F1g, F4a, F4b, F4d, F4e, F4j, r9-f1f, r9-slots, arrays F4c),
`num.bool-operand` (F1h, F1i), `num.order-false` (a False does not order as
0: F1q, F1r), `world.alive-null` (F5a, Q15), `text.split-literal` (F2: the
pieces of `String Split` on 0 equal the literals, case and spaces included;
`==` on texts tells case), `num.vector-plus-number` (Q1; not used here).
The brief listed F1f, F4c, F4g/F4h and a vector plus a number as open; the
ledger and `C:/OverRust-durable/evidence/sitting-2026-12-13/NOTES.md` record
them as read on 2026-12-13 (runs 11, 15, 17, 18), so the slots of `Set Move
Speed`, `Array Slice` and `Players In Slot` are rewritten. F4i is still open
(its control failed: `Set Player Score` did not take), so `Set Player
Score` is left as written. If the owner wants those three slots off as well,
they are one name each in `constforms::EXCLUDED`.

### 10.1 Step 1: the simulator (no change to any output)

Every Number slot of every action and value now reads a True, False or Null
as the number before the action records it or a value draws from it
(`Sim::number_slots`). A sweep over every catalog callee with a Number slot
(477 slots, a number against True, and 0 against False and Null, in the
default and the scripted world, `number_slot_tests.rs`) failed on 304 of 516
before the change (effects recorded `True` for `1`, oracle draws were keyed
by the form written) and fails on none after. It left out the `[literal]`
callees (Workshop settings) and `Number(x)`, which is its argument. New
ledger entries: `num.bool-argument` (measured), `num.bool-argument-other`
(derived, for the slots not read), `num.bool-operand` (measured),
`text.split-literal` (measured). `const-forms` drops its `String Slice`
exclusion (F4d); it keeps `Ammo`, `Max Ammo`, `Objective Position` and
`Direction From Angles` (their slots were not read: the simulator now draws
alike for both forms, but only the derived entry covers them), `Min`, `Max`,
`Chase`, the effect actions, and gains `Number` and `Set Player Score`.
Side effect: an oracle draw keyed by a `Null` in a Number slot is now keyed
by 0, so the simulated work of some programs moved by a hair (default goal,
corpus 5,751,958 to 5,752,550 units/s, +0.01%), with the default goal's
compiled text unchanged on every program.

### 10.2 Elements (`overrust stats`, `--goal size`)

| set | default | `--goal size` on main | + step 2 (const-forms slot) | + step 3 (skip-if) | + step 4 (pack-strings) |
|---|---:|---:|---:|---:|---:|
| corpus, 48 programs | 583,451 | 565,920 (-3.00%) | 555,372 (-4.81%) | 554,681 (-4.93%) | **554,591 (-4.95%)** |
| 23 workloads | 37,250 | 24,043 (-35.5%) | 23,766 | 23,765 | 23,731 (-36.3%) |
| `bench/size-examples/` (16) | 2,166 | 2,160 | 2,102 | 2,099 | 1,925 (-11.1%) |
| `examples/` (6) | 2,182 | 2,178 | 2,133 | 2,124 | 2,124 |

Saved by each step on the corpus: 10,548, 691, 90 (11,329 in all). No
program is larger than under the default goal, or than under `--goal size`
on main, in any set. Steps 3 and 4 save less than as prototypes on the
default goal (-728, -263, F7 below): outlining has already taken some of the
shapes, and the string guard leaves arrays in loops.

### 10.3 Work, compile time

Work (`overrust cost --json`, on-change-strict, units = action + 0.25 x
(value + condition value), per second, summed over skirmish, full and brawl;
the 46 corpus programs whose work no simulator cap clipped): `--goal size`
5,776,838 on main, 5,777,433 after step 2 (+0.010%), 5,776,110 after step 3,
5,776,095 after step 4 (-0.013% against main's size; the largest single
program +0.35%, none over +5%). Against the default goal of the same build
(5,752,550): **+0.41%** (main: +0.43%), inside T1/T2's +0.6%. The 23
workloads: 221,290 to 221,289 (+10.1% over the default goal, as before, the
generated `rulesN` programs); the largest single workload moved +1.09% at
step 3 (not investigated). The
model has no cost for reading a Bool as a number, for `Skip If` against
`If`/`End`, or for `String Split`, so none of this is a measurement of server
load.

Compile time (`overrust compile`, best of 3 per program, one at a time, the
machine busy with other work): corpus, 46 programs, `--goal size` 6.556 s on
main and 6.652 s now (+1.5%); the default goal 4.957 s and 4.848 s (-2.2%,
noise). The three passes are linear walks; the cost is outlining's, as in
section 9.

### 10.4 Behaviour

`outline_step1_behaviour.py` (`simulate --json`, default against `--goal
size`, in the default world, duel, skirmish, full and brawl, 10 s; effects,
final variables, stop reason compared in memory): the same in every world
on all 93 programs that compile (23 workloads, 48 corpus, 6 examples, 16 size
examples), none differs. `overrust compare` of the two compiled texts (all
worlds and `bots`, 10 s) for our own 45 programs (the licensed corpus is not
compiled to disk): the same on all 45. **Limit**: both builds run the same
simulator, which takes a True in a Number slot as 1 (`num.bool-argument`), so
this checks that the rewrites are what the ledger says, not that the ledger
is the game.

### 10.5 What each enabled rewrite rests on

| rewrite | in-game fact | what it needs besides |
|---|---|---|
| `const-forms` slot: a 0 or 1 argument of a Number parameter as `False`/`True` | `num.bool-argument`: Wait, Vector, Random Integer, array index, Skip, Skip If, Set/Modify At Index, String Slice, Absolute Value, Round To Integer, Set Match Time, Set Move Speed, Players In Slot, Array Slice, HUD sort order (the other slots by the game converting to the parameter's type: derived) | never an ordered comparison or a `For` bound (`num.order-false`), an equality, a stored number, an operand or a `[literal]` value (catalog tag); `Min`, `Max`, `Chase`, the effects, `Players Within Radius`, `Is In View Angle`, `Wait Until`, `Set Player Score`, `Ammo`, `Max Ammo`, `Objective Position`, `Direction From Angles`, `Number` as written |
| `skip-if`: `If(c) A End` as `Skip If(!c, True) A` | `Skip If(True, True)` skipped one action (F1e); the `If` and `Skip If` run the same actions in the same order | the body is one plain action, the rule has no counted jump |
| negation `!x`, `==`/`!=` | none: valid for every type | |
| negation `Is Alive` <-> `Is Dead` | `Is Alive == !Is Dead` for Null, 5, a vector, the host at hero select, two bots (F5a, Q15; `world.alive-null`) | not read: a Bool, a text, an array there (`world.alive-other`, assumed); a player who left dead (`world.alive-left`) |
| negation `<` <-> `>=` | `1 < 1.00001` False and `1 >= 1.00001` True (N8), so the pair is complementary inside the tolerance band | both operands numbers **by what they are**: a number literal or a value the catalog types Number. The IR holds no proof for a variable (a declared type is none: `Program::bools` is empty by design), so none is claimed |
| `pack-strings`: a constant string array as one split text | `String Split` on 0 returns the literals, case and spaces included; `==` tells case (F2, `text.split-literal`); the 26 marks and 1 to 9 (K1 to K16) | pieces of at most 128 characters (A15); kept only if smaller; not in a loop, closure, looping rule or subroutine called from one; never a `[literal]` value |

**Left off, and why.** `>` and `<=` flips (that pair was not read:
`num.order-tolerance` derived); flips between operands the IR cannot prove
numeric (so, on the corpus, nearly all of the study's 269-element "ordered"
gain stays unreached: no number proof reaches the IR; item 6 of section 6);
every `const-forms` context but `slot` (arith, modify, set, cmp-eq, cmp-ord,
cmp-one: section 4 gives why); the slots listed above; string tables in loops
(the load of `String Split` on every evaluation is unmeasured and not
modelled, so there is no price to weigh against the elements: never packed
there, not packed "unless the price says so"); anything that rests on F4i.

### 10.6 Against the targets

T2 (corpus 5.8% in the study, 5.5% target on HO-1): **not met on the
corpus**: 4.95%. The shortfall is mostly step 1's, which stays at 3.00%
instead of 3.9% (the depth cap and G1/G3 guards, section 9), then 0.1 point
less from const-forms than the prototype (-1.94% against -2.04% on the
default goal, because outlining took some of the shapes). Work +0.41% inside
+0.6%; no program larger. Session 2's reading of rc.5 had OverPy's size
mode 0.7% smaller than M1 `--goal size` (3.00%); that would put it near 3.7%,
and `--goal size` now 1.2 points below it. That is inferred from their figure,
not measured here (OverPy was not run), on 40 programs both compile. HO-1 was
not run.

### 10.7 F7: do any of these belong in the default goal?

The three prototypes behind `--experimental`, default goal, same build (48
corpus programs; 23 workloads; 16 size examples; work as in 10.3):

| flag | corpus elements | corpus work | 23 workloads | size examples | programs smaller / larger |
|---|---:|---:|---:|---:|---|
| `const-forms` (slot) | -11,298 (-1.94%) | 0 (no modelled cost) | -277 | -58 | 38 / 0 |
| `skip-if` (new negations) | -728 (-0.12%) | -0.02% | -1 | -3 | 35 / 0 |
| `pack-strings` (flag: loops too) | -263 (-0.05%) | -0.00% | -34 | -174 | 11 / 0 |

Numbers only; **the default goal is not changed here**. What the numbers
say: `const-forms` slot is the one that pays (1.94%, no program larger, no
work in the model) and rests on measured facts, with one thing the model
does not price: the server cost of reading a Bool as a number, which is
presumably nil but is not measured. `skip-if` saves work in the model (a
`Skip If` is one action against two) and elements (0.12%), but its
negations are the ones with residual unread rows (`world.alive-other`).
`pack-strings` saves 0.05% on the corpus and adds a `String Split` at
each evaluation that is not priced anywhere; it belongs to `--goal size`
only until `String Split`'s load is measured. The owner and reviewers decide.

### 10.8 Gate

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -j 4 -- -D
warnings` and `cargo nextest run --workspace --cargo-profile ci --locked`
(1,925 tests, the generator and differential suites in every mode including
`--goal size`) pass, as do the doc tests and `std_costs --check`. The first
full run had two failures, both expected consequences, fixed in the same
change: `accounting::outlined_code_is_a_row_with_its_callers` (a `Wait(True)`
is one element less under `--goal size`) and `perf_baseline` (the `size` rows
only: elements 2,511 to 2,478 and 2,636 to 2,614 for `checks` and `verify`,
`koth` 776 to 762, `tour` 91 to 88; actions a second fall, since `Skip If`
is one action for an `If` and an `End`; values a second rise by 0.8% to
2.0%, the `True` count of each `Skip If`). The baseline was re-recorded; the
default and speed rows did not move. Default goal byte-identical to `main` on
23/23 workloads, 48/48 corpus programs, 6/6 `examples/` and 16/16 size
examples, for the builds of steps 2, 3 and 4 (SHA-256 of the compiled text,
in the script).
