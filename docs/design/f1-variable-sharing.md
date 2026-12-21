# F1: explicit variable sharing — study and design

Status: study and design; F1a implemented behind `--experimental
var-pool` (section 9), F1b not. Branch `phase3/f1-study`,
from `phase3/dev` `fad61e8b`. Roadmap item F1 in
[phase3.md](phase3.md) ("an author declaration, for example state scoped
to a phase or enum value, that the compiler checks and the simulator
verifies, reported in `stats`").

The question was whether OverRust needs a language feature to share
global and player variables, and where the 5.9% more globals than
OverPy's size mode (Session 2, verdict on `a2462789`) come from. The
answer from the measurements:

* **All the extra globals are `_hoist` temporaries.** OverRust adds no
  player variable and no other kind of global to an OverPy program. The
  author's own state fills the variables of the programs near the limit.
* **Player variables are the tighter limit** (15 corpus programs above
  100, against 9 for globals), and none of that is OverRust's.
* **A conservative static check finds that about 11% of the used
  globals and 8.5% of the used player variables are only ever
  temporaries** (written before every read within one atomic stretch).
  Pooling them with the hoist temporaries needs no language change and
  would save at least 98 globals and 151 player variables on the 48
  corpus programs OverRust compiles, which is more than the hoist
  temporaries add.

Recommendation: **F1a, an automatic scratch-variable pool, first**; the
declared sharing (F1b) only when a program shows a need that F1a and the
existing enum payloads do not meet. See [Recommendation](#recommendation).

## 1. What was measured, and how

All numbers come from one build of `fad61e8b` plus the research counters
below (release profile, `-j 4`), on 2026-12-21.

* **Corpus.** The 65-program corpus list (`m3b/corpus.txt`), through the
  black-box runner only (`corpus_run.py each`, numbers only). OverRust
  compiles 48 of the 65; the other 17 are the documented refusals
  (E0942, E0944, E0954, E0970, ... as in every corpus pass since P2).
  Steps per program: `compile --goal size`, `compile` (default goal),
  each with `--no-opt=hoist` too, `stats --json` of every output, and
  the `var_origins` research example on the source and each output.
* **OverPy comparator.** Session 2's metered outputs (pass `rc6` for
  OverPy, `size2a246` for OverRust `a2462789`), read through
  `corpus_run.py run` by a script that pairs the programs both tools
  compiled (65) and prints distributions only. I could not join these
  per program with my own runs: the meter's program keys are not
  derivable from the list paths, so the comparison is per program on
  Session 2's side and in aggregate between the two. Where the two
  overlap they agree exactly (the 9 programs above 100 globals, below).
* **In-repo OverRust programs** (32: `examples/`, `bench/modes/koth`,
  `bench/v0.3`, `bench/size-examples`, and `bench/gen_workloads.py`'s
  `trivial`, `rules10`, `rules100`, `rules1000`): `stats --json` on the
  source, which has the full category split, and `var_origins` on the
  outputs. The 23 workloads of Session 2's baseline live in Session 2's
  bench worktree, which this study does not touch; `rulesN` and `koth`
  stand in for part of them.

Research counters added (no compile path runs them):

* `overrust_workshop::written::used_slots`: the global and player slots
  enabled code names, the sets behind `stats`' `used` counts (unit
  test: same sets as `analyse`).
* `crates/overrust-compiler/examples/var_origins/` (feature `research`):
  for an OverPy source and its compiled output, the slots the OverPy
  front end declares (the author's: the front end adds none of its own
  unless `#!setupTags` asks), the slots the output uses beyond them,
  split by the name the adding pass gives (`_hoist`, `_table`, `_nest`,
  other), and the scratch estimate of section 4. Passes keep slot
  numbers, so a slot is the author's exactly when the front end declared
  it; on every program, author + new = used.

## 2. Where the extra globals come from

**Corpus, 48 programs, `--goal size`** (used slots, as `stats` counts
them):

| global variables | count | share |
|---|---|---|
| author-declared (OverPy `globalvar`), used | 2,079 | 94.1% |
| `_hoist` temporaries | 130 | 5.9% |
| `_table`, `_nest`, any other compiler-made | 0 | 0% |
| **used** | **2,209** | |
| author-declared and unused in the output | 73 | (declared, not used) |

The default goal is the same with 125 hoist temporaries (2,204 used):
`--goal size` has 5 more in total, and differs on 5 programs. 38 of the 48 programs have hoist
temporaries (1 to 8 each: 7 programs with 1, 8 with 2, 9 with 3, 5 with
4, 2 with 5, 1 with 6, 4 with 7, 2 with 8).

**Player variables:** 2,614 used, every one declared by the author; the
compiler adds none (0 in every program, both goals).

**Against OverPy's size mode** (Session 2's pairs, 65 programs both
compile):

| | OverRust `a2462789` | OverPy | difference |
|---|---|---|---|
| globals, `--goal size` vs size mode | 2,181 | 2,060 | +121 (+5.87%); 40 programs more, 0 fewer |
| globals, default vs default | 2,176 | 2,060 | +116; 40 more, 0 fewer |
| per-program excess (size) | | | 1: 9 programs, 2: 10, 3–4: 14, 5–8: 7; max 8 |
| player variables | 2,457 | 2,457 | 0; no program differs |

The excess is never negative and never above 8, the hoist pass's cap
(`MAX_TEMPS`), and the size goal's 5 extra globals over the default
reappear in my runs as 5 extra hoist temporaries. On the programs near the
limit the two measurements meet exactly (section 3). The explanation is
complete: **the globals OverRust adds over OverPy are its hoist
temporaries, and nothing else.**

**In-repo OverRust programs** (32, `stats --json` on the source, size
goal; the default differs by one pooled player slot):

| global variables | count |
|---|---|
| declared by the author (`global`) | 152 |
| struct fields | 69 |
| pooled locals (`_tmp`, shared) | 35 |
| rule locals (own slots) | 6 |
| subroutine slots | 4 |
| hoist temporaries | 12 |
| other | 0 |
| **total** | **278** |

Player variables: 62 declared, 1 struct field, 12 pooled, 1 rule local
(76). The largest, `examples/flagship`, has 72 globals: 40 struct
fields, 14 pooled, 10 declared, 4 subroutine, 2 hoist, 2 rule locals.

**F5 status** (hoist temporaries stop taking globals where they are
scarce). Done in P2 (`2576a9a`), in part: temporaries share slots by
liveness, the pass leaves one slot free (`RESERVE = 1`; the four programs
that ended at 128 end at 127) and `stats` reports `H hoisted`. Not done:
hoist temporaries never share the `_tmp` pool or any author variable,
and there is no "no hoisting near the limit" policy beyond the reserve.
Section 5 measures why that policy is a poor trade.

## 3. Programs near the limit

Corpus, 48 programs, used slots (`--goal size`; the default is the same
at every threshold):

| | globals | of which author | player variables |
|---|---|---|---|
| more than 64 | 16 | 15 | 20 |
| more than 100 | 9 | 9 | 15 |
| more than 120 | 8 | 4 | 5 |
| more than 126 | 4 | 0 | 1 |
| 128 | 0 | 0 | 0 |

The 9 programs above 100 globals: 1,114 used, of which 1,084 the
author's and 30 hoist temporaries (2.7%). Session 2's pairs give the
same 9 programs on its side: OverRust 1,114, OverPy 1,084, maximum 127,
every one with excess. Four are versions of one mode at 127 (author 124
+ 3 hoist; OverPy 124), four are at 123–124 (author 119–120 + 4 hoist),
one at 111 (109 + 2).

The 15 programs above 100 player variables: 1,699 used, all the
author's (one at 127, four at 123). Six programs are above 100 in both.

So near the limit, **globals are 97% and player variables 100% the
author's**. Removing every hoist temporary would take 4 of the 8
programs above 120 globals below it and leave the player variables, the
tighter limit, where they are. Only sharing the author's variables
relieves player pressure.

## 4. How much sharing is provable without the author

The roadmap says global and player state "cannot be proved disjoint
automatically". That holds for state, but not for variables an author
uses as temporaries, which is common in OverPy programs (a loop counter
`globalvar i`, `eventPlayer.temp`). The estimate
(`var_origins/scratch.rs`) calls a variable *scratch* when every read of
it is preceded, in the same atomic stretch of the same rule run, by a
write of it. Actions between two waits run with no other rule in between,
the premise the local allocator already rests on (`alloc.rs`). Such a
variable never needs its value past the stretch, so all scratch
variables can share one pool, sized by the most any one rule writes.

The check is conservative:

* A stretch ends at `Wait`, `Wait Until`, `Call Subroutine`,
  `Start Rule`, `Loop` and `Loop If`. After `Skip`/`Skip If` nothing in
  the rule is trusted.
* A read in a rule condition, a reevaluating action (`Create ...`,
  `Chase ...`, `Start ...`, a `reevaluation` parameter) or `Wait Until`
  disqualifies the variable, and so does any bare use other than set,
  modify and at-index.
* A player variable counts only when it is read and written on
  `Event Player`.
* Branches meet at what all of them wrote, and loop bodies are scanned
  twice.

The pool bound (most scratch variables written by one rule) is an upper
bound on what an allocator needs.

**Check of the check:** on the default goal's outputs it finds all 125
hoist temporaries, which are scratch by construction (the hoist pass
moves only over ranges with no wait or call). On the size goal's outputs
it finds only 46 of 130, because outlining puts the reads in
subroutines, and the check ends a stretch at every call. The size-goal
figures below are therefore low. An implementation must treat a call of
a subroutine that never waits as part of the caller's stretch, as
`alloc.rs` already does for locals.

**Corpus, 48 programs:**

| | default goal | `--goal size` |
|---|---|---|
| globals used | 2,204 | 2,209 |
| scratch globals (of which hoist / author) | 249 (125 / 124) | 157 (46 / 111) |
| pool bound | 151 | 85 |
| **globals saved, at least** | **98 (4.4%)**, 29 programs | **72 (3.3%)**, 25 programs |
| player variables used | 2,614 | 2,614 |
| scratch player variables | 222 | 179 |
| pool bound | 71 | 67 |
| **player variables saved, at least** | **151 (5.8%)**, 23 programs | **112 (4.3%)**, 22 programs |

Near the limit (default goal):

* **9 programs above 100 globals:** at least 59 saved (3 to 11 each),
  from 1,114 to at most 1,055. That is below OverPy's 1,084 on the same
  programs, so the hoist excess is more than recovered. The four at 127
  go to 121.
* **15 programs above 100 player variables:** at least 121 saved (0 to
  12 each), from 1,699 to at most 1,578. One program stays at 127 (one
  scratch variable, nothing to share), and one more has none.

**In-repo OverRust programs** (32, default goal): 73 scratch globals,
pool bound 44, at least 29 saved (275 used). `examples/flagship`: 23
scratch, at least 15 saved of 72. Player variables: at least 1 saved
(77 used). In OverRust source the author's temporaries are already
`let` locals in the `_tmp` pool. The saving here comes from merging that
pool with the hoist temporaries and with globals used as temporaries.

These are estimates from a static check on the outputs, not an
implementation:

* nothing was run in the simulator or in game with merged slots;
* the premise (no other rule between two waits) is the allocator's,
  verified for the `_tmp` pool, and is not re-verified here.

## 5. The cost of not hoisting

The other way to free the hoist globals is not to hoist. Measured with
`--no-opt=hoist` (whole program, all passes otherwise as built):

| | elements with hoisting | without | change | per global freed |
|---|---|---|---|---|
| `--goal size`, 48 programs | 557,199 | 565,600 | +8,401 | 64.6 |
| default, 48 programs | 583,437 | 593,976 | +10,539 | 84.3 |
| `--goal size`, the 9 above 100 globals | 230,450 | 232,700 | +2,250 (+0.98%) | 75 |
| default, the same 9 | 237,093 | 239,942 | +2,849 (+1.20%) | 95 |

Hoisting pays for its globals: freeing 30 globals on the 9 programs near
the limit costs about 1% of their elements, and work (not measured
here). A "no hoisting near the limit" policy (F5's second option) only
makes sense for a program that would otherwise not fit, and F1a makes it
unnecessary.

**A defect found on the way:** under `--goal size`, hoisting makes 4
programs larger (indices 0, 18, 37, 40 of the list: +45, +9, +45, +57
elements, 9 globals). The size goal keeps moves that cost elements there.
The cause was not investigated (a profile-priced loop move, or its
interaction with outlining). It is queued for the defect backlog, not
for F1.

## 6. Recommendation

**F1a: an automatic scratch pool, no language change. Do this first.**
Compiler-introduced globals are the cheaper first target, but "remove
them" is the wrong framing. They are 5.9% of the globals, and hoisting
pays for them (section 5). The cheap target is one pool for every
temporary, provable without the author:

1. Hoist temporaries, the `_tmp` pool and author variables that the
   scratch check proves are temporaries share one ephemeral pool. Do it
   as a last pass on the final IR (after hoisting, outlining and unnest,
   before emit) that recolours scratch slots, with calls of non-waiting
   subroutines inside the caller's stretch.
2. Hoisting may then take a slot from that pool even near the limit
   (today the reserve stops it: the four 127-global programs gave up a
   fourth temporary worth 12 elements each, P2).
3. Exclusions: pinned variables (`#[index]`, OverPy `globalvar x N`),
   anything a `left` rule touches (the leaver's variables are gone,
   2026-12-13 sitting), and test builds' written-by-test variables.
4. First as `--experimental scratch-pool`. Default after the generator
   suites in every mode, a corpus sweep with `compare`, and an in-game
   sheet. The sheet needs one paste where two rules' stretches share a
   slot under `Wait(0)` interleaving and a reevaluating HUD next to a
   merged slot.

Expected, from section 4: at least 98 globals and 151 player variables
on the corpus at the default goal, at least 72 and 112 at the size goal
(more once calls are handled). That more than cancels the +121 globals
against OverPy (on the 9 near-limit programs, 1,055 against OverPy's
1,084) and frees player variables, which no amount of work on
compiler temporaries could.

**F1b: declared sharing. Design now, build only on demand.** The
programs near the player-variable limit are full of the author's
long-lived state. Only an author can say that two pieces of such state
are never alive together. Before any new syntax, the language already
has one form of it: an enum with payloads stores the variants' fields
in shared slots ([language.md](../language.md), "Enums with payloads"),
so state scoped to a phase can be the phase's payload. F1b is worth
building when a real mode (E1 partner, migrated corpus project) runs out
of variables after F1a and payload enums do not fit how it is written.

## 7. F1b design

### Declaration syntax

Options, smallest first. All are consistent with the rule that items
take a closed list of attributes (E0114 otherwise).

0. **Enum payloads (exists).**

   ```rust
   enum Phase { Lobby { countdown: Number }, Playing { round_kills: Number }, Ended }
   global phase: Phase = Phase::Lobby { countdown: 30 };
   ```

   `countdown` and `round_kills` share one variable. Access goes through
   `match`/`if let`, which already guards it. Cost: each access tests the
   tag (elements), and a phase change writes the whole value.

1. **`#[during(key = Enum::Variant)]` on a `global` or `player`
   variable (recommended if F1b is built).**

   ```rust
   enum Phase { Lobby, Playing, Ended }
   global phase: Phase = Phase::Lobby;
   #[during(phase = Phase::Lobby)]   global countdown: Number = 30;
   #[during(phase = Phase::Playing)] global round_kills: Number = 0;
   #[during(state = Life::Dead)]     player respawn_at: Number;
   ```

   * `key` must be a `global` (for globals) or `player` (for player
     variables) of a fieldless enum, or the tag of an enum with payloads.
   * Variables scoped to different variants of the same key may share
     slots; those of the same variant may not.
   * It extends the attribute list by one entry (variables:
     `#[index(n)]`, `#[during(...)]`). It cannot be combined with
     `#[index]` (a pinned slot is not shared), and `#[each]` copies it.

2. **`#[share(a, b)]` without a key.** Rejected: nothing to check
   against, so only the simulator could ever catch a mistake.

3. **A scoped block** (`during Phase::Lobby { global countdown ... }`).
   Rejected: new syntax for what one attribute says.

### Checking rules

Compile time, for every read and write of a `#[during(k = V)]`
variable:

1. It must be *guarded*: inside a `match k { V => .. }` arm, an
   `if k == V` / `if let V = k` branch, or a rule whose condition is
   `k == V`. No write of `k` and no wait may come between the guard and
   the access, since another rule may change `k` while this one waits. A
   rule condition guards only up to the rule's first wait.
2. The variable must be definitely written after entering `V` before it
   is read, or it must have an initialiser. With an initialiser, the
   compiler writes it at every assignment of `k` that can produce `V`
   (an assignment of the literal `V`; for a computed value, after the
   assignment under `if k == V`). This costs elements, and `stats` shows
   how many.
3. Two variables may share a slot only when their keys are the same
   variable and their variants differ, and their types take the same
   number of slots (struct fields are matched field by field, packed
   structs as one).
4. Not in `left` rules (W0112/W0113's reason), not written by tests, not
   shown by a reevaluating HUD outside its guard (a HUD keeps reading
   after the phase changes).

What cannot be proved (a guard through a function's parameter, a key
written in another rule during a stretch the check cannot bound) is a
warning, not an error. The simulator then verifies it:

* **Simulator verification.** Under `overrust test` and
  `simulate --json`, every shared slot carries a shadow tag: the
  variable that last wrote it and the key's value at the time. A read of
  a variable whose slot was last written by another variable, or under
  another key value, is a *sharing violation*. It is reported with the
  rule and the action, and it fails the test. The run's tags are
  per-player for player variables.

### Diagnostics

New codes are assigned when it is built; the kinds are:

* *error*: `#[during]` on a local, a constant, an `#[index]` variable, a
  key that is not a global/player enum variable, or a key of the wrong
  scope;
* *error*: an access that is provably unguarded (outside every guard on
  every path), and a read before any write with no initialiser;
* *warning* (`#[allow]`-able, as the `W06xx` analysis findings): an
  access the check cannot prove guarded. The note says the simulator
  checks it;
* *note* on E0306/E0500 (over 128 variables): how many variables
  `#[during]` or the scratch pool would free, when the program is over
  the limit.

### `stats` reporting

```
global vars     97 / 128 (12 shared temporaries, 3 hoisted, 9 in the scratch pool, 4 shared by #[during])
```

* `stats --variables` gets two rows: "scratch pool (merged)" and
  "shared by #[during]", for each scope.
* `stats --json` adds `scratch_pool` and `during_shared` under
  `variables.global` and `variables.player`, plus `scratch_merged`
  (variables that went into the pool). New keys do not change `schema`.
* For OverPy and Workshop input, `stats` counts from the output as
  today. The F1a pass records its own counts, so these rows exist for
  every input.

### Interaction with other passes

* **Local pooling (`alloc.rs`).** The `_tmp` pool and its call offsets
  stay as they are. The F1a pass runs after them and treats `_tmp` slots
  as scratch variables like any other. `#[during]` variables are
  allocated by the allocator (they are declared state), with one slot
  per colour class of `(key, variant)`.
* **Hoisting (`hoist.rs`).** Hoist ranges have no wait and no call, so
  every hoist temporary is scratch. F1a lets the pass draw from the
  pool, and `RESERVE` then counts only slots outside it.
* **Outlining and inlining.** An outlined subroutine runs in its
  caller's stretch. The scratch check must follow calls of
  never-waiting subroutines, or the size goal loses most of the saving
  (46 of 130 hoists found without it). `#[during]` guards do not cross
  into an outlined subroutine. Outlining a guarded access must keep the
  guard inside, or the access becomes an unprovable warning: outline
  must not move an access away from its guard.
* **`#[each]`, structs, packed structs.** `#[each]` copies `#[during]`
  onto every copy. A scoped struct variable shares field by field. A
  packed one shares its single slot.
* **Debugging and source maps.** A merged slot has one Workshop name.
  The debug information must list every variable that maps to it (with
  its key and variant for `#[during]`), so the debugger and the
  inspector show the live one.

## 8. Reproducing

* Corpus: `python C:/OverRust-durable/tools/corpus_run.py each --list
  <corpus list> --reps 1 --jobs 1 --keep-going --per-program -- <steps>`
  with the steps `overrust compile {in} [--goal size] [--no-opt=hoist] -o
  {tmp}/o.ow`, `overrust stats --json {tmp}/o.ow` and
  `var_origins {in} {tmp}/o.ow`.
* Build the example with `cargo build --release -p overrust-compiler
  --features research --example var_origins`.
* In-repo OverRust programs: `overrust stats --json <program>
  [--goal size]` and `var_origins - <output>`.
* OverPy pairs: a script over Session 2's meter files (`measure-rc6`,
  `measure-size2a246`) run by `corpus_run.py run`.

## 9. F1a: the variable pool (`--experimental var-pool`)

Status: implemented on `phase3/f1-study` (`varpool/`), experimental and
off by default. Output without the flag is byte for byte what it was at
every goal (measured below). Not run in test builds (`overrust test`),
debugger builds, stitched modes or `autosub` trials.

### Soundness rules

The pool runs on the final IR of each goal, after every other pass but
`Skip If`. A variable is a **candidate** unless one of these refuses it:

1. It is read by a rule condition, by `Wait Until`, by an action that
   keeps re-evaluating its arguments (HUD and in-world texts, progress
   bars, effects, beams, icons, `Chase`, `Start ...` actions), or named
   bare (anywhere but as the target of a `Set`/`Modify`).
2. It is a `For` counter.
3. It is named in a `left` rule, anything such a rule calls, a disabled
   rule, action or condition, or any rule the reader lost.
4. Its index is fixed by the source (`#[index(n)]`, `globalvar x N`).
5. It is named in a body with `Skip`, `Skip If`, raw control actions, or
   `Break`/`Continue` outside a loop: the whole body is refused.
6. It is named in a loop that does not wait in every pass (no enabled
   `Wait` or `Wait Until` directly in its body), while
   `TRUST_WAIT_FREE_LOOPS` is false.
7. A player variable counts only on `Event Player`; one read or written on
   any other player, or in a rule that may run with no event player
   (global rules and the subroutines they call), is refused.

Liveness is computed backwards per rule and per subroutine, loops to a
fixpoint (`Break` to the loop exit, `Continue` to the head, `Abort` and
`Loop` end the path). Of the candidates, a variable is then refused if:

8. it is live at the entry of a rule or subroutine (read before written:
   another rule's value, a default 0, the state a rule starts in);
9. it is live across a **yield**: `Wait`, `Wait Until`, `Call
   Subroutine`, `Start Rule`, `Loop`, `Loop If`, or any action not on the
   allow-lists (`CONTROL`: writes and control; `NO_YIELD`: actions read
   in game, and five no value can read). A new catalog action is a yield;
10. it is read in a loop while live at the loop's head (carried by the
    back-edge).

Two candidates **interfere** when one is written while the other is live.
Candidates of one scope (globals; player variables) are coloured
greedily, lowest slot first; each group of two or more becomes one slot
named `_poolN` (a name not already used), and the other members' names
go.

### The evidence for `NO_YIELD`

* E04 (Session 2's hand-written `e04-interleave.ow`, read 2026-12-21 on
  build 2.26.0.1 - 156318.1; three rounds, one host, one bot, one build):
  `Damage`, `Heal` (both with the host as source), `Kill`, `Teleport`,
  `Respawn`, `Create Effect` read "0 0 1" for a rule on the action's own
  event and for a rule already waiting to run. `Move Player To Team` was
  inconclusive and stays a yield. I1 (a write), I2 (a call), I4 (100
  actions in a row), I5 and I14 (player variables) read "0 0 1": the
  premise holds. I3 read one wait-free loop of 300 turns, so rule 6 stays.
* p7-entity-facts E (2026-12-13; one trial, the next action only):
  `Set Status`, `Create HUD Text`, creating and destroying a dummy bot.
* No value reads them: `Big Message`, `Small Message`, `Play Effect`,
  `Set Objective Description`, `Log To Inspector`.

Every reading covers only a short stretch after the action; relying on it
further along a stretch is an inference. A1 (verify/verify.ovr) is cited
for nothing: it watched only each action's own event, which arrives a
tick late anyway.

### What an author loses

The pool merges author variables only when the program never reads their
value before writing it in the same stretch: in practice, mostly
variables the program writes and never reads (a last winner kept for
tests, a text id never destroyed). For those variables, in a pasted
program built with the flag:

* the Inspector shows the slot as `_poolN`, not by the author's name;
* the value left after the rule ends is not kept (another member may
  overwrite it), so the Inspector and in-game watches by name lose it;
* `overrust test` and the debugger build without the pool, so tests,
  watches and source maps there are unchanged.

`stats --variables` and `stats --json` (`var_pool`) list each shared
slot and every name it holds; `merged_temps_only` counts what pooling the
compiler's own variables alone would save.

### Measured (2026-12-22, `016a45fc` + `60893566`, simulated, not timing)

Corpus: 65 programs, 48 compile (the other 17 fail at every goal, with
and without the flag). In-repo: 145 OverRust and OverPy files that
compile (examples, tests/behaviour, bench, verify, the sketches).

| | default | speed | size |
|---|---|---|---|
| corpus globals used, off / on | 2,277 / 2,270 | 2,262 / 2,253 | 2,282 / 2,271 |
| corpus player variables, off / on | 2,743 / 2,714 | 2,743 / 2,714 | 2,743 / 2,714 |
| corpus programs changed | 9 | 10 | 9 |
| corpus programs over 100 / 120 / 126 globals (off = on) | 9 / 8 / 4 | 9 / 8 / 4 | 9 / 8 / 4 |
| corpus programs over 100 / 120 / 126 player vars (off = on) | 17 / 5 / 1 | 17 / 5 / 1 | 17 / 5 / 1 |
| in-repo globals, off / on | 2,376 / 2,187 | 2,302 / 2,133 | 2,357 / 2,218 |
| in-repo player variables, off / on | 177 / 174 | 177 / 174 | 176 / 172 |
| in-repo files changed | 59 | 54 | 54 |

Elements, subroutines and simulated work (60 s per scenario, summed) are
unchanged at every goal, in the corpus and in-repo. `overrust compare
--seconds 60 --scenario all,bots` finds no difference between the output
with and without the flag for any of the 48 corpus programs or 145
in-repo files at any goal. No output with the flag uses more of anything.

Savings by kind (slots merged away):

| | default | speed | size |
|---|---|---|---|
| corpus, compiler temporaries only (globals / player) | 0 / 0 | 0 / 0 | 0 / 0 |
| corpus, with author variables | 7 / 29 | 9 / 29 | 11 / 29 |
| in-repo, compiler temporaries only | 38 / 2 | 25 / 2 | 32 / 3 |
| in-repo, with author variables | 189 / 3 | 169 / 3 | 139 / 4 |

The corpus is OverPy: every variable it names is the author's, and no
two of OverRust's own temporaries (the hoists) in it were found to share.

What the refusals cost (merged if the yield or rule were lifted):

| | default | speed | size |
|---|---|---|---|
| corpus, every unread action trusted (globals / player) | 8 / 29 | 10 / 29 | 12 / 29 |
| corpus, wait-free loops trusted | 8 / 45 | 10 / 45 | 12 / 45 |
| corpus, `Move Player To Team`, other effects, texts trusted | +0 each | +0 each | +0 each |
| in-repo, every unread action trusted | 192 / 3 | 172 / 3 | 141 / 4 |
| in-repo, wait-free loops trusted | 216 / 4 | 193 / 3 | 162 / 4 |
| in-repo, texts trusted | 190 / 3 | 170 / 3 | 140 / 4 |

The rule on wait-free loops costs most: 16 player variables in the corpus
and 27 globals in-repo at the default goal. The pool brings no corpus
program under 100, 120 or 126 of either kind; the largest single saving
is 8 player variables (45 to 37). The study's estimate (section 4) of
at least 98 globals and 151 player variables was an upper bound with
looser rules: this pool, with the yields above, takes 7 to 11 and 29.

Compile time and memory: not measured yet (owed, on a quiet machine).
