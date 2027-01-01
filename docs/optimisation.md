# Server-load optimisations (v0.9)

v0.9's passes make the game do less work for the same behaviour. Each is
an `--experimental` flag until its game assumption is checked in game
(`verify/`) and the load harness shows a saving on the game's own load
reading: until then, what each pass saves is not known, only what it
does. `overrust --experimental help` lists the flags with what each still
waits on. The plan is [design/v0.9-optimisation.md](design/v0.9-optimisation.md).

> **Simulated work on this page was measured before 2027-01-01**, when the
> simulator ran the rules of a tick in another order than the game does. The
> figures are kept as written and marked below; what they are worth is in the
> [erratum](qualification/errata-rule-order-work.md). Elements, compile times and in-game load readings stand.

**Defaults since the promotion audit (2026-12-01):** `living-players`
(O9) and `loop-builtins` (O6), the latter in a conservative form (see its
section). Both are ordinary default passes: `--no-opt` turns them off
with the rest, `--no-opt=living-players` or `--no-opt=loop-builtins`
turns one off alone (to diagnose or bisect a regression), and
`overrust explain` lists them. The other six stay experimental.

`long-strings` (A15) is a default pass too, since Phase II: it fills custom
strings to 128 characters, as OverPy does. Check A15 passed in game on
2026-12-01, and `--no-opt=long-strings` turns the pass off.

What the defaults save was measured in game on synthetic workloads
built from each pass's own pattern: O6 -3.8 and -4.3 load units at 8
loops of 20 elements a tick, O9 -17.4 and -18.2 at 320 lists a tick
(two sessions each). What they save in a real mode is **not
measured**. On the corpus O6 changes no program and O9 three, where the
linear estimate is at most about 0.44 load units a tick, below what the
harness detects (about 1.5). See `docs/qualification/v0.9.0.md`.

Every pass runs on the final program, before profiling and hoisting, and
leaves the simulated behaviour unchanged: the differential tests and the
generated server-load programs (`tests/serverload_patterns.rs`) run each
flag, and `tests/serverload_passes.rs` (O2, O6, O9, O10) and
`tests/serverload_rewrites.rs` (O3, O4, O7, O8) have programs each pass
must rewrite and near misses it must leave alone. None changes when anything
happens.

## `--goal size` outlines repeated sequences (P1b)

> The work figures here are from the simulator's rule order before
> 2027-01-01 and are to be measured again ([erratum](qualification/errata-rule-order-work.md)).

`--goal size` runs `outline` (checks A10 and G1 to G10, passed in game;
the guards below are what that evidence did not cover). Action
sequences that repeat, in the same rule or in several, are written once
as a generated subroutine (`_outline0`, `_outline1`, ...) and replaced by
a `Call Subroutine` where they stood, when that saves elements: a
sequence of `C` elements found `k` times costs `k * C`, and as a
subroutine `C + 1 + k`. It repeats on the subroutines it makes. The
other goals leave the pass off; `--experimental outline` still turns it on
under any goal, where each call is priced (0.25 elements per call per
second under `balanced`, never under `speed`) and only a profit remains
a profit. Under `size` a call costs nothing, so no profile is taken and
compilation does not simulate the program for it; the search for repeats
more than doubles compile time under `size` (corpus, 48 programs: 1.6 s
to 3.3 s, against 2.4 s for the default goal; the candidate search is
not incremental yet). Under `size`, a large program takes about three
times as long as it did, and longer than under the default goal (the
corpus, summed: 1.6 times the default goal's time).

On the 48 corpus programs OverRust compiles, `--goal size` is 3.00%
(17,486 elements) smaller than the default goal, none is larger. The
relaxation after the in-game evidence of 2026-12-12 first gave 3.72%; an
independent review found it allowed two shapes no row had run, and with
those guarded the gain is back to 3.00% (depth 3 alone would give 3.62%, but
only the values G9 read are allowed there). It adds 0.43% simulated work
(`overrust cost`, the model's work units, 46 programs whose work no
simulator cap clipped; no program more than 4.64%) and about 26,400
`Call Subroutine`s a second (sum over three scenarios). King of the Hill
shrinks by one element (776 to 775); the generated 1,000-rule workload,
which repeats its shapes, by 40%. The default goal's output does not
change.

The third level that G11 read (below) takes 3,163 more elements from 25
of the 48 corpus programs (560,362 to 557,199, -0.56%; none larger), in
the outlined subroutines and the automatic ones alike. Allowing it only
where every chain of calls starts at the events the sittings read it
from (review of 3b51e34a) costs 512 of the 3,688 a lift from any player
or subroutine rule took (11 programs, the most 471 elements in one); the
`Last Created Entity` part of that limit costs none. Leaving out what a
`Start Rule` reaches (re-reviews of 9f7bde61 and 156345f0) costs 13 more
(4 programs, at most 7 in one). Work was measured for
the wider lift, against the size goal's output before, with the rc.6
meter (`overrust cost`, 42 programs rated at 60 and 130 s, 39 at 300 s):
-0.007% summed at each horizon, 9 programs doing more and 5 less, the
most +0.64% in the program that now keeps its 471 elements; it was not
measured again for the narrower one. No in-repo program changes with
it. Each changed corpus output behaves as the one before in `overrust
compare` (60 s, all scenarios and bots).

What does not move into a subroutine, and why:

* a `Wait`, `Wait Until`, `Abort*`, `Loop*`, `Skip*` or `Continue`
  (they refer to the rule's own position or conditions), and a `Break`
  outside a loop of the sequence;
* a call to a subroutine that waits, except one that waits itself with
  `Wait(..., Ignore Condition)`, called from an `Ongoing - Each Player`
  rule that reads no event value and no `Last ...` value anywhere (G2:
  each-player rule, outlined subroutine, callee that waits; the event
  player survives it). It stays for a `Wait` with `Abort When False` or
  `Restart When True` (they test the calling rule's conditions), a `Wait
  Until`, a wait two or more levels below the call, a global, damage or
  subroutine rule, and a rule that reads an event value or a `Last ...`
  value (what a rule reads after the outer call returned was not logged);
* a `Create ...` action that sets a `Last ...` value, or a read of one,
  unless the sequence holds the creation first and every read of that kind
  in the rule. `Last Created Entity` and `Last Text ID` cross a call in
  both directions (G1, G6; the rows created with `Create Effect` and
  `Create HUD Text`), so they are not tracked in a program that creates
  them with those two actions only; a program that also uses another
  creating action (`Create In-World Text`, `Create Icon`, a projectile, a
  dummy bot) keeps the kind guarded. The other kinds (`Last Damage
  Modification ID`, healing modification, heal over time) were not tested.
  A subroutine of the program that reads the kind, and the rules of
  subroutines, keep theirs in place;
* a sequence that reads `Victim`, `Attacker` or `Event Damage` is shared
  between rules of damage taken, death and elimination events, where each
  event gives the value (G3, G7); any other event value, and any other
  event (damage dealt was run, but its `Victim` and `Attacker` mean the
  other way round), only between rules of the same event. `Event Player` is shared
  freely between player rules, never with a global rule: a call from a
  global rule reads it as Null (G8a);
* a call to a subroutine counts as everything the subroutine does,
  through what it calls too: its creations and reads of `Last ...`
  values, its event values, and a call to one that holds `Abort If
  Condition Is ...` or `Loop If Condition Is ...` stays in place (they
  test the calling rule's conditions, G5, but only a call straight from
  the rule was tested: through an outlined subroutine it is not known
  whose conditions they test);
* a chain of calls deeper than three levels, the program's own
  subroutines counted. Three levels is what G9 ran, and only in one rule for
  damage taken reading `Event Player`, `Victim`, `Event Damage` and `Last
  Text ID`: a sequence moves to the third level only if it reads nothing, or
  reads no more than those, in such a rule. G11 (2026-12-17, game
  2.26.0.1, 4 PASS 0 FAIL) read two more there, and they are allowed as
  its registered decision says, and only from the events it read them
  from: a sequence whose only event value is `Event Player`, touching no
  `Last ...` value, when every chain of calls to it starts at an `Ongoing
  - Each Player` rule (G11a to G11c: read at levels 1 to 3, written
  through at level 3, by three such callers in one tick and after waits)
  or a `Player Took Damage` rule (G9's event); and one that reads no event
  value and touches `Last Created Entity` alone, in a program that makes
  that kind with `Create Effect` only, when every chain starts at an
  `Ongoing - Global` rule (G11d, both ways, from such a rule). A
  subroutine some global rule or other player event reaches keeps two
  levels, as does every other sequence. A chain is a chain of `Call
  Subroutine`s. A subroutine a `Start Rule` reaches, from any event, and
  everything it calls, is not lifted: the sitting read the third level
  through calls only, not how a start counts toward the depth nor what
  `Event Player` or `Last Created Entity` is after one. A call or start
  whose target is not a plain name, and a test's build (whose test rules
  may call any subroutine), turn the G11 lifts off for every subroutine. Automatic subroutines follow the same
  rule for `Event Player`: three calls deep only for a subroutine
  every chain to which starts at an each-player or damage-taken rule
  (evidence: `sitting-2026-12-17/NOTES.md` row 5, `pastes/g11-depth3.ow`;
  `tests/outline_third_level.rs`);
* anything in a subroutine that is on a call cycle (recursion): a call
  there would add a level to every level of the recursion, and how deep
  the game lets calls nest is 1,024 by the patch notes of 2020-02-25,
  and at least 1,001 as measured (C6);
* the rules whose actions jump by counting (`Skip`, `Skip If`), which
  keep their layout.

A subroutine called from a rule sees that rule's event values, also three
levels down (A10, G9), so `Event Player`, `Victim`, `Event Damage` and the
rest keep their meaning. The pass adds no variable, stops at the
Workshop's 128 subroutines (the program's own count), and avoids a name a
subroutine or rule already has. A program the chosen goal took over the
element limit is still redone for size without outlining (warning
W0502), as before.

Tests: `tests/size_outline.rs` (waits, waiting callees, the `Last ...`
kinds, recursion, event values, depth, names, the 128 limit, each run in
the simulator against the unoptimised program), the generator and differential suites in a `--goal
size` mode, and the property test in `src/outline/mod.rs`, which outlines
random programs, inlines the calls back and requires the original.

### Hoisting is weighed after outlining

> The work figures here are from the simulator's rule order before
> 2027-01-01 and are to be measured again ([erratum](qualification/errata-rule-order-work.md)).

Hoisting runs before outlining and prices a move by the elements of the
rule it is made in. Under `--goal size` that could make the output larger
than not hoisting: copies of a sequence in several rules that hoisting
rewrites in some of them only (a value hoisted where it is read again
after the sequence) no longer match, and outlining makes smaller
subroutines of them, or none. The F1 study found 4 corpus programs larger
hoisted than not (+45, +9, +45 and +57 elements); `examples/flagship`
was 29 elements larger (2,966 against 2,937).

Since Phase III, `--goal size` finishes the program three ways when
hoisting moved anything: hoisted before outlining (as before), not
hoisted, and hoisted after outlining (the hoisting pass run again on the
outlined program, so it also sees the outlined subroutines). Each is
finished as the output is (temporaries forwarded, array functions nested
out, `Skip If`, long numbers split: the same function as the output's
finish) and ranked by, in order: whether it fails (it cannot be finished,
with no global variable left for a temporary, say, or it is over one of
the Workshop's hard limits on elements, variables or subroutines), how
many of its rules come near the game's size limit for a rule (W0503;
`#[allow(W0503)]` is not read here), and its elements. A warning never
outweighs an error: no program is kept over the element limit to avoid a
W0503. The least is kept; a tie keeps the earlier, in the order above
(`fewest_hoisted` and `pick` in `src/lib.rs`).

Whichever is kept, the static analysis reads the program hoisted first,
before outlining, as it did before: it behaves as the output does, and
each rule keeps the source positions of its own code. The output's own
code before outlining would not: an outlined subroutine has one copy,
whose statements carry the first occurrence's positions, so written back
in each rule a finding in every rule would be said once, at the first,
and `#[allow]` would be read there only. The static analysis findings
are those from before this change: at every goal, the diagnostics are the
same, positions included, on the 28 programs of `examples/` and `bench/`
and 166 more (the compiler's test cases and behaviour tests, `verify/`,
the size probes), and each corpus program's diagnostic codes are the
same. W0503 and E0501, which are not the analysis's, describe the
program that is kept.

So for a given set of subroutines a size build is never larger hoisted
than not, unless the smaller one could not be finished or would bring
one more rule near the size limit. For an OverRust source the set is not
fixed: F2 chooses which functions become subroutines by compiling a trial
for each candidate set, and `--no-opt=hoist` compares its trials without
hoisting, so it may choose another set and come out smaller. The trials
compare their sets hoisted first, as before: only the build that is
given out weighs the three programs. That keeps F2's choice and its
findings what they were (a trial's findings do not depend on which of
the three it would have kept), and saves the weighing's cost in every
trial. It can cost elements: a set F2 rejected hoisted first may have
come out smaller once weighed. On the 28 programs of `examples/` and
`bench/` (and 5 generated ones) it costs none: their outputs, at every
goal, are byte for byte the same as when every trial weighed the three.
On 600 random programs with functions (the review's), 80 came out larger
than when every trial weighed, by at most 15 elements and 0.1% in all
(142,824 elements against 142,660), and none larger than before this
change.

The cost, once per build at size and only when hoisting moved anything:
an inlining of single calls, an outlining run and a hoisting run (without
a profile) of the unhoisted program, three finishes, and a size estimate
of every rule of each. F2's trials (up to 12 sets, and a base build) add
nothing. On the corpus programs (Workshop and OverPy sources, which F2
does not read) the compile CPU at size went from 5.4 s to 8.7 s summed
(not from an idle machine). The default and speed goals do not outline
and are unchanged.

Measured (2026-12-22, against the compiler before this change; work as
`overrust cost` meters it at 60 s, on-change-strict, an action 1 and a
value a quarter, summed over the default scenarios, rated where no
scenario of either build clipped):

Of the 48 corpus programs that compile, 42 have rules, 2 give only
settings and 4 give no text; the figures are over the 42. Two of the 42
are not rated for work: a simulator cap clips all three scenarios of one
and two of the other, in both builds.

| 42 corpus programs, `--goal size` | before | after | `--no-opt=hoist` |
|---|---|---|---|
| elements | 557,199 | 556,018 (-1,181, -0.21%) | 565,600 |
| global variables used | 2,209 | 2,193 | 2,079 |
| programs larger than `--no-opt=hoist` | 4 | 0 | |
| work, summed (40 rated) | | -0.165% | |

The four programs the study named are now 4,654 to 4,499, 9,398 to
9,375, 4,654 to 4,499 and 15,552 to 15,467 elements, each smaller than
without hoisting (4,609, 9,389, 4,609, 15,495). 29 programs change, none
is larger; hoisting after outlining is kept in all 29. Hoisting moved
something in 38 of the 42: hoisting first is kept in the other 9, and not
hoisting in none. Work falls in 17 of the changed
programs (by up to 2.02%) and rises in 7: by 0.49% and 0.51% in two
programs that outline 23 more sequences (more calls), and by at most
0.002% in five. Every changed output behaves as before in `overrust
compare` (10 s, all scenarios). In the repository, `examples/flagship`
goes from 2,966 to 2,902 elements and `examples/streaks.ovr` from 100 to
97, both with less work, and of the compiler's behaviour tests
`generics.ovr` from 1,224 to 1,217 and `match_values.ovr` from 2,971 to
2,947, each behaving the same; nothing else changes, and the default and speed
goals' outputs are byte for byte what they were, on the corpus and in the
repository.

Tests: `tests/hoist_size.rs` (a program where hoisting first broke a
repeated sequence, one where hoisting after outlining keeps both
savings, one with a value hoisted inside an outlined subroutine, what the
analysis reads, a finding in each of four rules that share an outlined
subroutine (each said at its own place, `#[allow]` on one rule silencing
that rule's only), one where hoisting alone pays, a function F2 makes a
subroutine, a test's build, and every example compiled with and without
hoisting; each program sets its inputs to distinct values that are not
zero and runs every rule, and a hoisted value computed wrongly is shown
to change what `compare` sees), and the ranking in `src/lib.rs`.

## The shorter forms (P1b steps 2 and 3)

Two rewrites each save elements and change nothing the program does. They
run last, after outlining. `short-numbers` runs at every goal since
2026-12-24 (`--goal size` alone before); `Skip If` runs under `--goal size`
only. `--experimental const-forms` and `skip-if` still turn on the wide
form of the first, and the second under any goal.

* **Numbers in Number slots** (`short-numbers`, read slots only). A literal 0
  or 1 in a slot that was read in game with `False` or `True` in it is written
  short, one element less each: `Wait(1)` as `Wait(True)`, `Skip If(c, 1)`,
  `Vector(x, 0, z)` as `Vector(x, False, z)` (the y component only: the
  others, and a True, were read as numbers since, one Bool to a vector, E15,
  and are not written yet; a vector whose x or z may be a Bool or a Null
  keeps its 0: by its form, a variable that any write may store one in,
  a player, or an element of an array, which past its end may be a Null,
  `boolheld.rs`; a variable of a player who is not there is not
  followed), an index of `Value In Array` or of `Set` and
  `Modify Global Variable At Index` and their player forms, the step 1 of a
  `For Global Variable` whose variable and stop are proven numbers (below),
  `Create HUD Text`'s sort order 1,
  `Absolute Value`, `Round To Integer(1, ..)`, `Set Match Time(1)`, `Set Move
  Speed`, `Players In Slot`, and the start and length of `String Slice` and
  `Array Slice` as the pairs read. The list is `read_slots::READ` with the
  run of each; any other slot (`Wait(0)`, `Random
  Integer`, whose draws were only counted by `==`, `Damage`, `Set Status`, `Random Real`,
  the throttle and acceleration actions, ...) is written as it was. Never in an
  ordered comparison or a `For`'s start or stop (a False does not order as 0:
  `False < 0` is True), an equality (`7 == True`), a stored number, an operand or a
  `[literal]` value (Workshop settings). `--experimental const-forms` is the
  wide form: every slot not excluded (the `For` step under the same proof).
  The step is added to the variable, and `True` was read there only with a
  variable that held a number. So every write to the variable in the whole
  program (its starts, sets and `Modify`s, in any rule) and the stop must be a
  literal, a count or server load, arithmetic of proven numbers (`Absolute
  Value`, `Modulo`, `Random Integer` and the like too), an `If-Then-Else`
  between two, or a global of which the same holds (`numvars.rs`); a player variable, an array element or a chased
  variable is not proven, and the loop keeps its `1`. The start stays a
  number: the reading does not tell whether the variable then holds a False,
  which would run a turn too many for a stop of 0. The player form was not
  read. After a step of True the variable orders as a number (E15,
  2026-12-23, game 2.26.0.1).
* **`If` of one action as `Skip If`.** `If(c) A End` is `Skip If(!c, True)
  A`, one element less, where the condition negates without a `Not`: `!x`,
  `==`/`!=`, `Is Alive`/`Is Dead` (`Is Alive == !Is Dead` held for Null, a
  number, a vector, hero select and bots), and `<`/`>=` between two numbers
  by what they are (a number literal or a value the catalog types Number: the
  IR has no proof for a variable). `>` and `<=` are not flipped (that pair
  was not read), nor an order whose operands may be anything. Not in a rule
  with a counted jump.
* **String tables are not packed under `--goal size`.** `--experimental
  pack-strings` writes a constant array of plain strings as one text split on
  0 (`String Split(Custom String("Alpha0Bravo"), First Of(Null))`), in pieces
  of at most 128 characters, where that is smaller; the pieces equalled the
  literals, letter case and spaces included. `--goal size` leaves it off
  (it was worth 24 corpus elements): the game's profanity filter reads 4 as a,
  and whether it sees a word formed across the 0 that joins the pieces, or
  whether masking changes the value of a split piece, is not measured (Q-P1).
  The flag packs everything that qualifies, loops and conditions included.

### `short-numbers` at every goal (2026-12-24)

Measured against 3bb0d69b. Work is what a run of the finished text does, 30 s
in two scenarios:

| | default | speed |
|---|---|---|
| 48 corpus programs, elements | 583,437 to 576,804 (-1.14%) | 584,207 to 577,534 (-1.14%) |
| 447 in-repo files, the 229 that change | 312,232 to 308,608 (-1.16%) | 313,200 to 309,515 (-1.18%) |
| actions and values run, in-repo | the same | the same |
| compile time, corpus, CPU (median of 5) | 4.06 to 4.19 s, within the noise | not measured |
| peak memory, corpus | 28.6 to 28.4 MiB | not measured |

No output is larger. Every changed program does what it did, in the corpus
and in-repo, but `verify/verify.ovr`, which prints its own element count.
`--goal size` writes what it wrote before, but for a `Vector` with what may
be a Bool or a `Null` in it, whose y stays 0, and for
the bounds of `Random Integer`: 9 and 156 elements more on the corpus.

What a program's author may notice:

* The text is harder to read: `Wait(True, Ignore Condition)` waits a second.
  `--no-opt=short-numbers` keeps the numbers, at one element more each (but
  for the count of a `Skip If` that `--goal size` itself writes).
* `overrust decompile` keeps what the text says, so the new output decompiles
  to `wait(true as Any)`. It compiles to the same text again.
* `overrust simulate` lists `num.bool-argument` among what a run relied on:
  the reading that a True or False in a Number slot is 1 or 0.
* The estimated size of a rule (W0503) falls a little with its elements.

### The shorter forms under `--goal size`, as first measured

> The work figures here are from the simulator's rule order before
> 2027-01-01 and are to be measured again ([erratum](qualification/errata-rule-order-work.md)).

On the 48 corpus programs `--goal size` was then 3.74% (21,825 elements)
smaller than the default goal, against 3.00% before; none is larger; the
default goal's output is byte for byte what it was. The figures and the
method are in [size-study.md](research/phase3/size-study.md), section 10.
That section put the change in work at under 0.03%; measured over longer
runs it is more, and the size goal keeps no bound on it (next section).

## What `--goal size` trades for elements

> The work figures here are from the simulator's rule order before
> 2027-01-01 and are to be measured again ([erratum](qualification/errata-rule-order-work.md)).

`--goal size` puts elements first. It takes every saving of elements that
keeps the program's behaviour, the Workshop's limits (elements, rules,
subroutines, variables) and the size of a rule (W0503), **and it may add
work**: a `Call Subroutine` where code ran in place, the arguments a call
writes, a value a call evaluates that the inlined code read on some paths
only. There is no bound on that work, for a program or summed: a program
can do markedly more work under `--goal size` than under the default goal,
and the corpus figures below say nothing of a program outside it. Where
work matters use the default goal (`balanced`, which prices each trade) or
`speed`, and measure a size build with `overrust cost --seconds 300`
against the default build before shipping it.

Besides outlining and the shorter forms above, `--goal size` runs two
passes (M3-a, Phase III):

* **inline-subs** (`--goal size` only): a subroutine with one `Call
  Subroutine` and no other reference is written
  in place of its call, before outlining, so the call, the rule and the
  subroutine slot are saved and outlining can use the slot. What stays a
  subroutine (`src/outline/inline.rs`):
  `Abort` is rewritten into the branches it ends, a `Loop`, condition
  actions, a `Wait` that is not `Ignore Condition`, recursion, event values
  the caller's event does not give, a `Last ...` value that would cross
  the call, a counted jump (`Skip`, `Skip If`, a bare `Else`) in the caller
  or the body, and a caller near the rule size limit keep it.
* **Functions made subroutines** (F2): an OverRust function inlined at two
  or more calls, none of them in a loop, is compiled as a subroutine with
  its parameters in variables when the whole program then has fewer
  elements; the conditions it must meet (no wait, no control action of its
  own, no `Last ...` value across the call, at most `Event Player` of the
  event values, no call under a counted jump, nothing new said) are in
  `src/autosub.rs`. Every subroutine made of the function is checked,
  the copies `left` rules and the initial values of globals call
  included, with their own callers. The pass costs one more lowering,
  then one compilation of the program as it is and one per candidate
  set, at most 12 sets: at most 13 more compilations (about 2 ms more
  for the flagship, which it leaves as it was).

Measured (2026-12-19, against dev 2c23db30; the work as `overrust cost`
meters it, on-change-strict, an action 1 and a value a quarter, summed
over the default scenarios; a program is rated where no scenario of
either build clipped):

| 48 corpus programs | default goal | `--goal size` before M3-a | `--goal size` |
|---|---|---|---|
| elements | 583,437 | 561,612 (-3.74%) | 560,597 (-3.92%) |
| compile CPU, summed (median of 3) | 3.39 s | 4.45 s | 4.70 s |
| work at 60 s, summed (46 rated) | | +0.385% | +0.414% |
| work at 130 s, summed (46 rated) | | +0.398% | +0.427% |
| work at 300 s, summed (43 rated) | | +0.237% | +0.276% |
| programs over +0.6% at 60 / 130 / 300 s | | 5 / 5 / 2 | 8 / 8 / 6 |
| largest increase at 60 / 130 / 300 s | | +3.80% / +3.70% / +1.34% | +3.80% / +3.70% / +1.34% |

On the corpus inline-subs saves the 1,015 elements and changes 29
programs; F2 changes none (its output alone is the earlier size goal's,
byte for byte). Against
the size goal before them, 15 programs do less work at 300 s (one 1.34%
less) and 7 more (at most 0.52%). The default goal's output and the speed
goal's are byte for byte what they were.

On the 32 in-repo programs that compile alone (`bench/`, `examples/`),
the size goal saves 377 elements (8,805 to 8,428; 350 before M3-a): F2 14
in one program (`h03_infection`, 114 to 100, 0.1% less work), inline-subs
13 in five. Run 300 s, with ten probes written to make the size goal add
work (not in the repository), 42 programs summed do 1.09% more work than
at the default goal (1.10% before M3-a); 10 do more than 0.6% more, as
much as before M3-a, the worst the size-study probes
`bench/size-study/probes/big.ovr` (+20.3%), `g1` (+7.4%) and `cal`
(+5.8%) and one of the ten (+10.8%); `examples/streaks.ovr` does 5.0% less
(a call written in place).
F2 adds work where a call evaluates an argument the inlined copy read on
some paths only, or runs often: in `tests/behaviour/checks.ovr` it saves
308 elements (2,491 to 2,183) and the size build does 31.2% more work than
the default goal's over 300 s (8.1% without F2), because every `check(ok,
name)` now writes its `name` text, which the copies evaluated only when a
check failed; three calls every tick of a 4-message function (147 to 66
elements) do 11.0% more work. No figure here bounds another program.

The work of two builds over a long run, at every 10 s, is printed by the
research example `size_work` (`cargo run --release -p overrust-compiler
--features research --example size_work -- default.ow size.ow 300 10`),
which is not part of the CLI or of any compile: its marks count actions and the values outside
rule conditions, and its end figure is the one `overrust cost` gives.

## `operand-order` (O2)

A chain of `&&` or `||` whose operands are all Bools and draw no random
value is reordered cheapest first, by a static estimate (values
evaluated, more for raycasts, nearest-walkable and player searches, the
player lists and distances, and a lambda's body counted for 8 elements).
Equal estimates keep their order. This applies inside actions, `If` and
`While` conditions and inside rule conditions.

```
before: If(Is True For Any(All Players(All Teams), Is Alive(Current Array Element)) && Global.k == 1)
after:  If(Global.k == 1 && Is True For Any(All Players(All Teams), Is Alive(Current Array Element)))
```

For Bools both operators give the same result in any order, whatever the
game returns for other types (check B5, which is why an operand not known
to be a Bool keeps its place); a random operand keeps its place because
the order decides which draw it gets. The saving assumes the game stops
at the first decisive operand inside values (check A21); without it the
order is harmless.

## Filters and conditions (Phase III, M3)

Two rewrites of Bool chains, each in the goal named, and a fix of
`condition-order`. Both rewrites leave the simulated behaviour unchanged,
add no element, and refuse (leave as written) an operand that draws a
random value or is not known to be a Bool.

**Which goal.** Each runs under its goal by name, as the other rewrites of
one goal do (`--goal size`'s `Skip If`, single-call inlining and
outlining): a number given to `--goal` is an exchange
rate, which only the decisions priced by it read (hoisting, and outlining
under `--experimental outline`). So `--goal 0` and `--goal 1e9` run
neither rewrite, though they are size's and speed's rates. The one
exception is a program over the element limit (below). `--no-opt=filter-split`
and `--no-opt=de-morgan` turn one off, and `overrust explain` reports each
in its goal.

**Which operands are Bools.** A comparison, `Not`, a value the catalog
says returns a Bool, an `And`, `Or` or `If-Then-Else` of Bools, a node
the type checker proved one, and a read of a variable whose every write
is a whole `Set` of such a value (`src/boolvars.rs`). A declared type is
no proof: an `Any` may be stored under any type. A variable that is
`Modify`'d, set at an index, chased, looped over by a `For` or copied
from another variable is not counted.

### `--goal speed`: filter by the first operand (filter-split)

> The work figures here are from the simulator's rule order before
> 2027-01-01 and are to be measured again ([erratum](qualification/errata-rule-order-work.md)).

```
before: Filtered Array(X, A && B)          Is True For Any(X, A && B)
after:  Filtered Array(Filtered Array(X, A), B)
                                           Is True For Any(Filtered Array(X, A), B)
```

`B` is then evaluated only for the elements `A` keeps, and the `And` is
gone (`src/serverload/predicates.rs`). A longer chain filters by its first
operand and keeps the rest. It runs after `operand-order`, so with that
flag the cheapest operand is the one filtered first. Refused besides the
above: `Is True For All` (an element failing `A` would be dropped, not
counted against the result), `Current Array Index` in an operand after the
first (it would count positions of the filtered array), and `Or`.

The saving rests on the game evaluating both operands of `&&` inside a
value (X:operand, measured 2026-12-17); if it stops at the first after
all, each element `A` keeps costs one more visit and nothing is saved.
What a visit costs in game against a value is not measured, which is why
the rewrite is in `--goal speed` only.

Measured (2026-12-20, against f27a0d2e; work as `overrust cost` of rc.6
meters it, on-change-strict, an action 1 and a value a quarter, summed
over the default scenarios):

| 48 corpus programs, `--goal speed` | before | filter-split |
|---|---|---|
| outputs changed | | 31 |
| elements | 584,234 | 584,207 (27 fewer in 7 programs, none more) |
| compile CPU, summed (median of 3) | 4.42 s | 4.36 s |
| work at 60 s, summed (46 rated) | | -0.75% (23 changed) |
| work at 130 s, summed (46 rated) | | -0.78% (27 changed) |
| work at 300 s, summed (43 rated) | | -0.75% (25 changed) |
| most saved, one program, 60 / 300 s | | -14.07% / -14.14% |
| programs doing more, 60 / 300 s | | 8 / 8, at most +0.16% / +0.07% |

The programs that do more are those where the first operand keeps most
elements: each kept element is visited twice. In-repo (159 programs and
pastes), six change, all doing less over 300 s: `struct_arrays` 7.3%,
`verify/struct-arrays.ow` 7.5%, `verify/nesting` 1.6%, `koth` (source and
OverPy) 0.8%, with the same elements and the same behaviour as before
(`overrust compare`, 60 s, every world and bots). No figure here bounds
another program. No other goal runs it: the default goal's output is
byte for byte what it was (48 corpus and 159 in-repo programs).

### `--goal size`: one condition per operand of `!(a || b)` (De Morgan)

> The work figures here are from the simulator's rule order before
> 2027-01-01 and are to be measured again ([erratum](qualification/errata-rule-order-work.md)).

A rule condition `!(a || b || ..)` (written `Or(..) == False`) becomes
one condition per operand, each negated as `Skip If` negates it
(`x == y` and `x != y`, `<` and `>=` between numbers, `!y` for a Bool
`y`), else `operand == False` (`src/demorgan.rs`). `Is Alive(p)` and
`Is Dead(p)` are not taken for each other's negation, as `Skip If` takes
them: that was read in game for Null, a number, a vector, a player in hero
select and bots, but not for an array, a Bool or a text, nor for a player
who left while dead, and nothing proves which an operand is. They become
`Is Alive(p) == False`, which costs no element more (a condition is a
comparison either way): of the corpus at the size goal, 2 programs' output
changed by it, with the same elements and the same simulated work over
60 s; no in-repo output changed. The rule's conditions must all hold, so it fires
exactly when it did, and `Loop If Condition Is True`, `Abort If Condition
Is False` and waits that abort or restart read the same conjunction. It
saves the `Or` and its `False`, more for a comparison, and runs before
`condition-order`, which may then order the pieces. Only `== False` is a
negation: `!= False` and `== True` are left alone.

It runs under `--goal size` only, by measurement: each piece the game
checks is a `Compare` and a `False` of its own, which the stop at the
first false condition repays only where an early operand decides often.
On the qcases written for it, split in the default goal, four programs did
50% to 56% less work over 60 s (`dm_pos_two` 7,240 to 3,495 units) and one
1.0% more (`cx_all_three`). On the corpus it did more work in 6 of the 7 programs it
changed that could be rated:

| 48 corpus programs | default goal, split (not shipped) | `--goal size`, split |
|---|---|---|
| outputs changed | 9 | 9 |
| elements | 583,437 to 583,202 (-235) | 560,597 to 560,362 (-235) |
| work at 60 s, summed (46 rated) | +0.025% | +0.025% |
| work at 130 s, summed (46 rated) | +0.026% | +0.026% |
| work at 300 s, summed (43 rated) | +0.028% | +0.028% |
| programs doing more at 60 s, the most | 6, +0.33% | 6, +0.33% |
| programs doing less at 60 s | 1, -0.01% | 1, -0.01% |

So it is a trade of elements for work, which only `--goal size` takes. The
compile CPU of the size goal on the corpus, summed (median of 3): 4.77 s
before, 4.80 s with it. In-repo no program has such a condition: the size
goal's output of the 159 in-repo programs is byte for byte what it was.

**Over the element limit.** A program that the default or speed goal makes
larger than the Workshop's 32,768 elements is optimised again for size
(W0502), and that fallback splits too: it is `--goal size`'s optimisation
without outlining, single-call inlining and `Skip If`, which follow the
goal asked for. So the default goal's output
changes only for a program over the limit that takes the fallback, where
the split can make it fit: 4,200 rules `when !(a || b)` gave E0501 at
33,603 elements before and now compile (`tests/size_fallback.rs`, which
also simulates such a program against its input). A program within the
limit is made at the default goal exactly as before.

### `condition-order` decides over 60 s

> The work figures here are from the simulator's rule order before
> 2027-01-01 and are to be measured again ([erratum](qualification/errata-rule-order-work.md)).

`--experimental condition-order` now profiles the program over the 60 s
`overrust cost` measures (the late profile's length, under its size cap;
a program over the cap keeps its order) instead of 5 s, and no longer
hands its profile to hoisting, which then took its profile-guided path
even where no condition moved. The flag changes no element count
(`streaks` was +1, each calibration paste +5), and `h11_arena`'s "Lobby"
rule, whose condition holds only before the first round, is no longer
ordered for its first seconds: the program did 14.9% more work with the
flag over 60 s, and now 18.4% less (68.17 to 55.63 units; Lobby 8.05 as
without the flag). `tests/condition_order.rs` pins both.

Two outcomes leave the order as written, without a message (no pass
reports what it declines; `overrust explain` then lists the flag as
changing nothing):

- a program too large to simulate for 60 s: the late profile's cap is
  1,000,000 rule-ticks, about 266 rules that are not disabled
  (`a_program_too_large_to_simulate_for_60_s_keeps_its_order` in
  `src/condorder.rs`);
- a scenario whose run the simulator stops (on its tick budget, say) is
  left out of the decision, as every profile-guided decision leaves it:
  the order must pay in the scenarios that ran to the end. Over 60 s a
  run is more likely to stop than over the 5 s before. With every run
  stopped, no condition moves.

Measured against the default goal without the flag (2026-12-20; work as
above):

| | flag before (f27a0d2e) | flag now |
|---|---|---|
| 48 corpus programs: elements | +37 | 0 |
| corpus work at 60 / 130 / 300 s, summed (46 / 46 / 43 rated) | -20.7% / -20.5% / -20.0% | -14.1% / -14.2% / -13.9% |
| corpus programs doing more at 60 s | 1, +5.5% | 1, +5.5% (the same) |
| corpus compile CPU, summed (median of 3) | 5.66 s | 18.34 s (3.6 s without the flag) |
| 159 in-repo programs: elements | +145 | 0 |
| in-repo work at 60 / 130 / 300 s | -3.36% / -2.59% / -3.08% | -3.10% / -2.74% / -3.00% |
| in-repo programs doing more at 60 s | 2 (`h11_arena` +14.9%, the demo sketch +0.13%) | none |

The flag saves less than before: the rest of what it saved came from the
profile-guided hoisting it switched on, not from any order (in-repo
`h12_effects` -31.0% before, unchanged now; `h14_physics` -23.9%, now
unchanged; `h15_flags` -26.8%, now -14.6%). That hoisting is the
`speed` goal's; whether the default goal should take it is a decision of
its own, with `h11_arena` as its adverse case. Deciding over 60 s costs
compile time: the most for one corpus program is 1.56 s (0.17 s before).
The one corpus program that does 5.5% more does so with the old flag too.

**Its compile cost** (2026-12-21). The 60 s profile is now taken without
what condition ordering does not read: no counts or values per action,
no work classes and no re-evaluated texts (accounting the run does not
depend on, `tests/accounting_neutral.rs`), and only for the rules that may
be reordered (two to 32 conditions, none random, not disabled). A check is
observed in full (every condition evaluated, those after a false one
quietly) only when the strict on-change model makes it, which is decided
before its conditions are evaluated; a program with no rule to reorder is
not simulated at all. The rules not read are still weighed by the
on-change model, though nothing reads the answer: the world's event state
a check notes decides the next check of every rule, so a player who dies
and is resurrected between two checks of a rule read makes its second one
due only if a check in between noted the death. Every decision is the
one before: the compiled output is byte for byte the same at the default,
speed and size goals, with the flag and without, on the 48 corpus
programs and the 79 in-repo programs that write output. The tests hold
it there: `accounting_neutral` compares the profile's statistics of every
rule it reads with the full profile's under both on-change models, with
the rules condition ordering reads and with others (and the event state
changed and restored between checks); `condorder` compiles the in-repo
programs with the flag from either profile and finds the same output.

Corpus compile CPU, summed over the 65 programs (17 of them refused),
median of 5 after a warm-up, the default goal with and without the flag
interleaved:

| | without the flag | with it | ratio |
|---|---|---|---|
| before (e2c7f231) | 3.48 s | 18.05 s | 5.2x |
| now | 3.48 s | 15.03 s | 4.3x |

On an idle machine (an independent run, same method) the default goal
took 2.87 s and the flag 17.48 s before and 14.30 s now (-18.2%; wall
time 8.79 s to 7.52 s), so the ratio is 6.1x before and 5.0x now: the
ratio depends on the machine's load, the saving does not.

The flag's own cost falls from 14.6 s to 11.6 s (wall time 9.7 s to
8.2 s; peak memory about 28 MiB either way). Single runs at the other
goals with the flag: speed 18.42 s to 15.27 s, size 19.70 s to 16.63 s. Most of what is left is the
simulation itself: the same 60 s runs with no profile taken at all cost
9.45 s (2.7x), so a profile of the whole program over 60 s cannot come
near the default goal's compile time by bookkeeping alone; a cheaper
simulator, or a shorter or narrower run that decides the same, would be
needed.

## Needless temporaries (Phase III, M3)

Three passes of every goal, each turned off by `--no-opt=<name>` and
reported by `overrust explain`. They were `--goal size`'s alone until
2026-12-23; each only takes actions away, so there is nothing for a goal
to trade. They run on the program before the fallback of one over the
element limit (W0502) is known; the fallback optimises the finished
program again and has nothing left for them. Each adds no element and no
variable.

**`dead-temp`** removes every assignment of a local that nothing reads.
`let _ = top(|| ..)` inlines `std::entity`'s text maker, whose id is set
to Null and, if the text was made, to `Last Text ID`, around an `If`: both
assignments go, and the `If` if that leaves it empty. A local is one
variable of one rule until allocation, so no read anywhere means none on
any path, whatever `If`, `Else`, loop, `Break` or wait lies between. Kept:
a subroutine's parameter or result, a local a re-evaluating action reads,
a `For` variable or any other mention that is not an assignment, every
assignment of a local one of whose assignments draws a random value, an
`If` any of whose conditions (an `else if`'s too) draws one, and the rules
that jump by counting (`Skip`, `Skip If`). Keeping the draws is a choice,
not a rule: base `inline-locals` already drops a dead `let x =
random_integer(..)`. It keeps the simulator's seeded draws in step, so
`overrust compare` still shows whether the rest is the same.

**`copy-coalesce`** writes a local's value straight to the variable it is
copied to: `t = ..; If(..); t = ..; End; line_id = t;` becomes the same
with `line_id` for `t`, and the copy goes. Only when `t` is read by that
copy alone and only ever written by whole `Set`s, the copy is a whole
`Set` of a declared variable of the same scope (of the event player, for a
player one), the first write of `t` is a statement of the copy's block
(so every path to the copy writes `line_id` as it wrote `t`), every write
of `t` lies between the two, and that region holds assignments, `If`s and
the creating and destroying of texts, effects and icons only (no wait,
loop, jump, call, `Start Rule`, or anything that could run another rule
at once) and neither reads nor names `line_id`. Not in a subroutine's
rule, nor in a rule that jumps by counting. If a rule's
condition or a `Wait Until` reads `line_id` (by its name, or as
`global_var(line_id)` or `player_var(p, line_id)`), the region must write
`t` once, and else only variables that none of them reads, and
create or destroy nothing. Written twice,
`line_id` would change and change back within the tick; written before
another watched variable, the two would hold values together that they
never did. This is a precaution: whether the game starts a rule on either
was not read. The simulator cannot show it, since it runs the rules a
write wakes in list order, whichever variable was written first.

**`tmp-forward`** writes a temporary's value where the next statement
reads it: `t = E; A(.. t ..)` becomes `A(.. E ..)` when `t` is dead after
`A`. Hoisting makes this shape (`Event Player._tmp0 = Attacker;
Global._hoist3 = Event Player._tmp0;`). It runs on the allocated program,
after the optimiser, so it knows temporaries by their variables: those
that only pooled locals use, never a user's variable, even one named
`_tmp0`. `E` must draw no random value and not read `t`; `A` must read
`t` exactly once in its own arguments or its `If` condition, not inside a
value evaluated per element (`Filtered Array` and kin), and must not be an
action that keeps re-evaluating its arguments, or a `Wait Until`. Dead
after means: on every
path forward a whole `Set` of `t` comes before any read, or the rule ends.
An `If` kills `t` only if every block does and it has an `Else` (a write
in the `Else` alone, or in the `If` without an `Else`, does not); a
`Break`, `Continue`, `Skip`, `Skip If`, `Abort`, `Loop`, condition action,
`Call Subroutine` or `Start Rule` stops the scan, and so does a later loop
that names `t`; a scan reaching the end of a loop's body goes on at its
top, as the next pass does, where `t` must be written before any read and
the loop's head must not name it. Not in subroutine rules nor rules that
jump by counting.

The three are Session 2's measured proposals, implemented from its
specification of the guards, with the defects it reported (a write in an
`Else`, a write before a `Break`, taken as kills) guarded and tested.

### Every goal (2026-12-23)

> The work figures here are from the simulator's rule order before
> 2027-01-01 and are to be measured again ([erratum](qualification/errata-rule-order-work.md)).

Measured against 0af83876 on 447 in-repo files, those whose output
changes (work: actions and a quarter of the values, 60 s in four worlds):

| goal | outputs changed | elements | work |
|---|---|---|---|
| default | 21 | 35,901 to 35,352 (-549) | 10,755,028 to 10,391,667 (-3.4%) |
| speed | 18 | 34,501 to 33,967 (-534) | 9,261,653 to 8,899,159 (-3.9%) |
| size | 3 | 1,014 to 1,025 (+11) | 1,947,814 to 1,948,853 (+0.05%) |

Under the default and speed goals no output grows or does more work. Each
changed output behaves as its source and as the one before in every world
of `overrust compare`, but `verify/verify.ovr`, which prints its own
element count. `compare` calls that one different from its source with
and without the passes. No program of the corpus
changes: the 48 that compile keep their elements (583,437 at the default
goal, 584,207 at speed) and variables, and behave the same. Compile CPU
and peak memory of five in-repo programs, 80 rounds with the builds
alternating: 115.8 and 115.4 ms (default), 124.4 and 118.0 (speed), 150.8
and 148.6 (size), summed; memory within 0.1 MiB.

What a program's author may notice:

* A removed assignment has no line in the source map, and no breakpoint:
  one set there moves to the next line with code. The debugger shows a
  local in the variable it was written to until that changes, then "not
  live"; a local whose value was written in place shows as inlined. A name
  read in another variable shows until that may have changed: after a
  wait, in a loop or an `if` that changes it, or on a line calling a
  function that may, "not live" is shown even if the value is still the
  same.
* W0608 and W0115 say nothing of a read that was removed.
* W0605 is new where an id nobody keeps is made in an endless loop
  (`let _ = top(..)`): the leftover id made the maker's own check of the
  text count look like a guard. W0616 is new likewise where the loop also
  destroys the texts (`destroy_all_hud_text()`). The findings are right,
  and they are new to `analyze --deny possible`.
* The three programs that grow under `--goal size` do so for the rule on
  watched variables above.

### As `--goal size`'s own (2026-12-20)

> The work figures here are from the simulator's rule order before
> 2027-01-01 and are to be measured again ([erratum](qualification/errata-rule-order-work.md)).

Measured against 30e4938f (2026-12-20), whose output is f8f703eb's:

| | `dead-temp` | `copy-coalesce` | `tmp-forward` |
|---|---|---|---|
| 414 in-repo files: elements saved (programs) | 152 in 6 | 137 in 8 | 30 in 6 |
| 48 corpus programs | none changes | none changes | none changes |

Together, in-repo at `--goal size`: 16 outputs change, 25,080 elements to
24,761 (-319), and their summed work at 60 s falls from 58,457 to 57,982
units (-0.8%); none does more work. Every changed output was run against
the one before with `overrust compare --seconds 60 --scenario all,bots`:
the same behaviour, except the demo sketch
(`docs/rfcs/sketches/demo/main.ovr`), where the parameter `at` of
`place_hill`, whose variable the old output also used as a temporary for
text ids, ends with another value in `duel`. Against the source, as
`compare` reads it, both outputs behave the same in every world. The
largest single saving is `verify/lib/diff/ui_text.ovr`, 266 to 163.
No corpus program has a shape any of the three takes.
Compile CPU of the corpus, summed (median of 3, 30e4938f against this
change): `--goal size` 4.78 s and 4.87 s (4.94 s in a second run); the
default goal 3.48 s and 3.42 s (median of 5; the runs overlap), speed
4.28 s and 4.19 s. The default and speed goals' outputs of the corpus and
of the 414 in-repo files are byte for byte what they were.

## `event-filter` (O3)

Moves a hero, team or slot condition of an `Ongoing - Each Player` rule
into the rule's event filter, so the game does not check the rule for
players who do not match.

```text
event { Ongoing - Each Player; All; All; }        event { Ongoing - Each Player; Team 2; Ana; }
conditions {                                  =>  conditions {
    Hero Of(Event Player) == Hero(Ana);               Global.x > 1;
    Team Of(Event Player) == Team 2;              }
    Global.x > 1;
}
```

Rewritten: `Hero Of(Event Player) == Hero(X)` (either order) becomes the
player filter `X`; `Team Of(Event Player) == Team 1` or `Team 2` the team
filter; `Slot Of(Event Player) == n` (n an integer 0 to 11) the player
filter `Slot n` when there is no hero condition. At most one condition of
each kind; a rule with two hero (or two team, or two slot) conditions
keeps them all.

Left alone: any rule whose filters are not both `All`; any event but
`Ongoing - Each Player`; a rule whose conditions draw a random value
(the conditions before the moved one would no longer be evaluated for the
players the filter turns away); a rule whose actions can wait (`Wait`,
`Wait Until`, a `Loop` action, here or in a subroutine it calls); a rule
that reads its own conditions (`Abort If Condition Is False`, `Loop If
Condition Is True` and the like); a rule whose actions can change a
player's hero, team or slot (`Start Forcing Player To Be Hero`, `Set
Player Allowed Heroes`, `Move Player To Team`, creating or destroying a
bot and the like, here or in a subroutine it calls, whoever they target:
with a filter, the game may end the instance before the rest of its
actions run); `Hero Of` another player, `!=`, `All
Teams`, a slot that is not a literal.

Assumes (check A22): a condition and a filter agree whenever the
player's hero, team and slot stay the same. When they change, a
condition is checked again and starts the rule when it turns true; the
rewrite assumes a filter does the same for a player who comes to match it
(hero filters do work for players who pick their hero after joining,
which is every player; A22a passed in game). A filter does **not**
agree with a condition for a rule that is running when its player stops
matching: in game the filter ends the instance and the condition lets it
go on (A22c failed on 2026-12-01, twice: 0 loop passes against 13). That
is why the rules rewritten must finish in the tick they start and never
change their own player's hero, team or slot; the test
`a22c_a_filter_ends_a_running_instance_a_condition_does_not` keeps the
difference and that restriction pinned. The simulator models a filter of
an `Ongoing - Each Player` rule as a condition checked first that also
ends a running instance when it stops matching (`sim/filter.rs`), and
models `Move Player To Team` in the test world so team and slot changes
can be tested.

## `global-rules` (O4), retired

The flag was removed: it did nothing, and no case was found that the
compiler can prove. `--experimental global-rules` is still accepted, with
a deprecation warning, so existing scripts keep working; it is not listed
in `--experimental help`. The reasoning stays here.

No case was found that the compiler can prove. An `Each
Player` rule that uses no player value still differs from one global
rule in three ways:

* its instances each run the actions, N times in the tick the conditions
  turn true: only actions whose second run changes nothing could merge;
* a player who joins while the conditions hold reruns the actions then;
  a rerun of `x = 5` undoes whatever another rule changed in between;
* with no players it never runs, and its first run waits for the first
  player, where a global rule runs at the start: in game the global
  rules' first pass runs before any player is present (`s1-init-order`,
  2026-12-07), so a global rule's first run always comes first.

The one case surviving all three (a constant written to state that no
other rule writes, nor reads before a player exists) is too rare to
justify a proof that could be wrong. The common uses of the pattern (a
HUD made for all players in each player's rule, a counter) are the
non-idempotent ones, which must stay as they are.

## `loop-builtins` (O6)

A default since v0.9 in the conservative form described below; turn it
off with `--no-opt=loop-builtins`.

A `For` loop from 0 to `Count Of(A)` by 1, whose body reads the array only
as `A[i]`, becomes an array value. The variable it builds must be set just
before the loop (with only assignments to other variables in between):

| before | after |
|---|---|
| `t = []`, then `if c(A[i]) { t.push(A[i]) }` | `t = Filtered Array(A, c(CAE))` |
| `t = []`, then `t.push(f(A[i]))` | `t = Mapped Array(A, f(CAE))` |
| `t = 0`, then `if c(A[i]) { t += 1 }` | `t = Count Of(Filtered Array(A, c(CAE)))` |
| `t = false`, then `if c(A[i]) { t = true; break? }` | `t = Is True For Any(A, c(CAE))` |
| `t = true`, then `if c(A[i]) { t = false; break? }` | `t = Is True For All(A, Not(c(CAE)))` |

```
before: Global.n = 0;
        For Global Variable(_tmp0, 0, Count Of(Global.nums), 1);
            If(Global.nums[Global._tmp0] > 2);
                Global.n += 1;
            End;
        End;
after:  Global.n = Count Of(Filtered Array(Global.nums, Current Array Element > 2));
```

What the rewrite relies on, all checked by the compiler:

* no wait or call in the loop, so it runs within one tick as the value
  does;
* `A`, `c` and `f` draw no random value, use no lambda and read neither
  the loop variable (but through `A[i]`) nor `t`, and the body writes
  only `t`: each element is tested once, in order, with the same values;
* `A` is an array of non-array values (an array element would be
  appended as its elements, but kept whole by `Filtered Array`), and
  `f(A[i])` is not an array: known from the catalog's types, from the
  statement that set `A` just before the loop. The default pass stops
  there. With `--experimental loop-builtins` it also counts a global
  that every write in the program keeps such an array and that the
  first rule sets; that assumes the first rule runs before any other rule
  in the first tick. Global rules run in list order (E9), and no player
  rule runs in the global rules' first pass, since no player is present
  yet (`s1-init-order`, 2026-12-07). Both halves are now measured; the
  form stays experimental until it is promoted;
* nothing appended can be Null: no player or id value (`Closest Player
  To`, `Last Created Entity`, ...) is appended or held in an `Array(..)`
  that `A` is set to. The loop's `Append To Array` with Null and `Mapped
  Array`'s Null element agree only if appending Null adds an element,
  which is check A27 (`verify/v09.ow`). A27 passed in game on 2026-12-01:
  appending Null added an element, 2 and 2 elements
  (`docs/qualification/v0.9.0.md`, "In game"). The simulator does the
  same;
* the loop variable ends as the loop left it: set to the count after the
  value, unless it is a compiler temporary nothing reads after a loop
  (only then is a loop with a `break` rewritten);
* no `Skip` in the rule (its jumps count actions).

Left as loops: searches that keep an index (`Index Of Array Value` is
not known to compare as `==` does), any other statement in the body,
other bounds or steps, and arrays of unknown type (most variables of
Workshop and OverPy input). The saving was measured on a synthetic
loop (load experiment O6), not on a real mode.

On the corpus this changed no program: real loops mostly run over
variables whose type the compiler cannot prove (Workshop and OverPy
input has no declared types). Widening it needs type facts for array
variables, not a looser rule.

## `no-churn` (O7)

Experimental. `Start Accelerating` (the game stacks a repeat) and `Set
Status` (a repeat did not reproduce in game) are permanently excluded.

It stays experimental by the user's decision of 2026-12-07, and turns on
with `--experimental no-churn`. The game treats each rewrite the same
(promotion audit), but no measurement shows that the rewrite saves load.
The load experiment O7 re-issued `Start Scaling Player` and `Start
Accelerating` eight times every 4 ticks: a different pattern, with an
action the pass no longer touches. The pass removes only an immediate
same-tick repeat, and no real program in the corpus contains one.

Promotion is reconsidered only on statistically significant load
measurements of exactly those same-tick repeats. Until then it does not
hold up a release. A branch that made it a default (`p2/no-churn-default`,
`1076d0c`) is kept unmerged for reference.

Drops an action that sets a state the game keeps when it repeats the
action just before it with the same arguments.

```text
Start Scaling Player(Event Player, 1.5, True);       Start Scaling Player(Event Player, 1.5, True);
Event Player.n = 1;                              =>  Event Player.n = 1;
Start Scaling Player(Event Player, 1.5, True);
```

Rewritten: `Start Scaling Player`, `Start Scaling Barriers`, `Start
Facing`, `Start Forcing Throttle`, `Start Forcing Player Outlines`,
`Start Forcing Player Position`, `Start Forcing Dummy Bot Name` and
`Start Forcing Spawn Room`,
repeated in the same action list with the same argument expressions and
nothing in between but assignments to variables the arguments do not
read. The arguments may read only literals, `Event Player`, variables and
pure values of them, never a random value or the world (`Position Of`,
player lists). Not in a rule that jumps by counting actions (`Skip`).

Left alone: a repeat after a `Wait`, after any other action on the game
(a message, another `Start Scaling`), after an assignment to a variable
the arguments read; `Start Forcing Player To Be Hero` (changing hero is
not a state that a repeat leaves alone); `Start Accelerating`, which the
game stacks when issued twice in one tick (the promotion audit of
2026-12-01: 3.85 m instead of 1.33 m in 0.5 s, and one `Stop
Accelerating` left it running); `Set Status`, whose repeat with a long
duration followed by one `Clear Status` did not behave the same as one in
one sitting of two.

Not done: destroy-then-create of a HUD, effect or text as one creation
with re-evaluated arguments. A re-evaluated entity changes every tick
where the original changed only when recreated, and the entity ids
(`Last Text ID`, `Last Created Entity`) and counts differ; the simulator
does not show entities over time, so it could not judge such a rewrite.

Assumes (check A24): the repeat sets what the first just set, in the same
tick, so nothing visible changes; for a status with a duration, both
start the same duration in the same tick. The simulator records such an
immediate repeat once (`sim/churn.rs`); a repeat later or after anything
else is recorded as usual.

Caveat on the evidence (2026-12-12): the simulator's recording rule
(`sim/churn.rs`) encodes the same assumption the pass makes. So a
`compare`, differential or corpus verdict of "same" for `no-churn` is
circular: it shows the pass does what A24 allows, not that the game
agrees. The evidence that the game agrees is the in-game promotion audit
(2026-12-01, each rewritten action issued twice in one tick). It is not
the simulator's verdicts.

## `reevaluation` (O8)

Narrows the re-evaluation option of a creation to the parts whose
arguments can change.

```text
Create HUD Text(All Players(All Teams), Custom String("Score"), Null, Null, Left, 0,
    Color(White), Color(White), Color(White), Visible To and String, Default Visibility);
=>  ... Color(White), Visible To, Default Visibility);
```

Rewritten: `Create HUD Text`, `Create In-World Text`, `Create Progress
Bar HUD Text`, `Create Progress Bar In-World Text`, `Create Icon`, `Create
Effect` and `Create Beam Effect` whose option is written as a literal. A
part (Visible To, String, Values, Position, Radius, Sort Order, Color) is
dropped when every argument it covers is a constant: a literal, or
`Custom String` without values, `String`, `Vector`, `Color`, `Custom
Color`, `Hero`, `Team`, `Button`, `Null`, `True`, `False`, the named
vectors and arithmetic, of constants. The new option is the narrowest of
the action's enum that covers every part that can change, and adds a part
the original did not have only if that part is constant too (an in-world
text has no option with Position but not Visible To).

Left alone: anything that reads a variable, a player or the world;
`Visible To` of `All Players(All Teams)`, which changes as players join and
leave; an option already as narrow as it can be; an option that is not a
literal.

Assumes (check A25): a constant argument shows the same whether or not it
is re-evaluated, and each part covers the parameters OverRust takes it to
cover (`overrust_workshop::sim::reeval`; where the game's documentation is
vague a part is taken to cover more, such as an in-world text's scale
under Position). The simulator records a creation with the parts of its
option that can change, and compares two creations on those rather than
on the option's literal value.

Caveat on the evidence (2026-12-12): the simulator's comparison rule
(`sim/reeval.rs`) shares the pass's A25 assumption and its part table.
So a `compare`, differential or corpus verdict of "same" for
`reevaluation` is circular, and it proves nothing about the game. A25 has
no in-game row yet. Until it is checked (for example, a per-viewer HUD
with a constant against a team-dependent colour, with and without
re-evaluation), O8 rests on A25 alone.

## `living-players` (O9)

A default since v0.9 (checked in game in Skirmish, Control, Escort and
Deathmatch, objectives and same-tick changes included); turn it off
with `--no-opt=living-players`.

A filter of `All Players` on one of these exact predicates becomes the
built-in list; a `Count Of` around it becomes the `Number Of` value:

| `Filtered Array(All Players(t), ...)` | becomes |
|---|---|
| `Is Alive(Current Array Element)` | `All Living Players(t)` |
| `Is Dead(Current Array Element)` | `All Dead Players(t)` |
| `Is On Objective(Current Array Element)` | `All Players On Objective(t)` |
| `Not(Is On Objective(Current Array Element))` | `All Players Not On Objective(t)` |
| `Hero Of(Current Array Element) == Hero(h)` | `Players On Hero(Hero(h), t)` |

```
before: Count Of(Filtered Array(All Players(Team 1), Is Alive(Current Array Element)))
after:  Number Of Living Players(Team 1)
```

`!is_dead(p)` reaches the pass as `Is Alive` (the fold, check A9). Any
other predicate, or one combined with another test, keeps its filter.
Assumes the built-in list holds the same players in the same order (A26;
the `Number Of` values count their lists, A12). The simulator models both
sides from the same player state, `Is On Objective` included (a
pseudo-random choice per player and tick that all four on-objective
values share).

## `packed-structs` (A5)

Keeps every struct-typed `global` and `player` variable in one array
variable, as `#[packed]` does for one struct ([language.md](language.md#structs)).
Locals keep one variable per field (they share variables anyway).

```
before: Global.z_x = 1; Global.z_r = 3;        Global.w_x = Global.z_x; ...
after:  Global.z = Array(1, 0, 3);             Global.w = Global.z;
```

It is a trade, not a saving: fewer variables, more elements, and an
indexed read or write per field access whose server cost is not
measured (load sitting 2). It rests on reading `Value In Array` of a
variable not yet written (arrays R6) and on the simulator's model of
in-range indexed writes; every packed variable is written whole first,
so no write goes past an array's end.

## `const-tables` (Phase II B6)

A constant array written more than once (a `const` array read in several
places, or equal array literals) is set once in a global variable, as
the first action of `OverRust: initialize globals`, and read from that
variable wherever it was written:

```
before: Global.total += Array(10, 25, 40, 60, 85, 120)[Global.pick];   (and in two more rules)
after:  rule("OverRust: initialize globals") { ... Global._table5 = Array(10, 25, 40, 60, 85, 120); ... }
        Global.total += Global._table5[Global.pick];
```

A table is made only when the whole program then counts fewer elements,
one table at a time, the largest first; the rule is created, first, when
the program has no initialiser. Eight global variables stay free for
hoisting's temporaries.

It rests on the initialisation rule running before every other rule in
the first tick, which every `global x = ...` initialiser already assumes
and which was measured (E9, `s1-init-order`). Tables read in each place
a read could come too early are checked by `verify/const-tables.ow`
(T1 to T7). Those rows passed in game on 2026-12-10, but the load A/B of
the same day did not show the table variant neutral, so the flag stays off
under every goal ([decision](qualification/phase2-B6.md)).
The server cost of reading a variable instead of building the array is
not measured.

## `inspector-off` (O10)

`Disable Inspector Recording` runs first: as the first action of the
first rule when that is an `Ongoing - Global` rule with no condition, no
`Loop` and no `Skip`, otherwise in a new first rule.

```
before: rule("OverRust: initialize globals") { ... actions { Global.a = 0; ... } }
after:  rule("OverRust: initialize globals") { ... actions { Disable Inspector Recording; Global.a = 0; ... } }
```

Not applied to a program that mentions `Enable Inspector Recording`,
`Disable Inspector Recording` or `Log To Inspector` (with recording off
its logs may be lost), to test builds, or where the added rule
would pass the element limit. The Inspector is an editor tool, so players
see no difference; the simulator does not count the two recording
actions as effects. The in-game help says recording costs load; that is
load experiment O10.

The action is added to debug builds too (debug information never changes
the output), so with this flag the Inspector records nothing while you
debug in game. Leave the flag off for a debugging session.
