# Code that first runs after the profile

Status: implemented on `phase3/late-profile` (2026-12-18). Evidence and
measurements: `C:/OverRust-durable/evidence/phase3-opt-research/REPORT.md`,
finding 2, and the tables below.

## The problem

Hoisting and the experimental outline pass price their moves from a
simulation of the first 5 seconds of the program in each scenario
(`PROFILE_TICKS = 313`, `crates/overrust-compiler/src/lib.rs`). A statement
that first runs later has a count of zero there, and a zero is read as
"cold":

| Decision | Reads the profile | A count of zero means |
|---|---|---|
| Hoisting, `--goal balanced` | only when a move out of a loop costs elements and the stake test (`hoist::at_stake`: more than 1% of the program, or a hot loop) asks for it | the work saved is nil, so a move that costs elements is declined; a move that saves elements is made either way |
| Hoisting, `--goal speed` and rates above balanced | always | the same; and a move that saves elements but costs work is made, because the work it costs is nil too |
| `--experimental outline` (rate above 0) | every candidate sequence | its calls cost nothing: it is outlined, at any speed it really runs |
| `--experimental condition-order` | the check counts and the patterns of each rule | a rule with a condition never checked is left as it is (`condorder::costs`): unknown, not cold. Not changed here |
| `--goal size` | none (rate 0) | not read; the size work budget is another branch |

A payload loop behind `wait(8)`, a mode with a setup phase, a long first
`wait`: all look cold. `repro/q2_outline_late_start.ovr` of the study (a loop
of 60 iterations starting at 8 s) gets `--experimental outline` 14 elements
fewer and 18.4% more work than the default build (the study's units), and a
loop-invariant condition in a loop that starts late is not hoisted at the
default goal (`tests/late_profile.rs` has both shapes).

## How many programs

Measured with the compiler of `phase3/dev` (ab8e7b03), `stats` and `cost`
over every scenario for 60 s, work as in the study (action + 0.25 x (value +
condition value), on-change-strict, summed over the four scenarios).

In-repo (examples, bench/modes, bench/size-examples, crates/*/tests, verify/;
`.ow` pastes with no source beside them are compiled with `--optimise`): 291
programs compile. 87 of them have an action that no run counts in the first
5 seconds and some run counts within 60 (the simulator's default scenarios):
44 of 44 load pastes, 26 of 146 other `verify/` programs, 5 of 7 examples,
8 of 16 size examples, 2 of 74 test programs, the koth mode, one of 3 doc
sketches. Of the 87, the decisions differ when the profile is 60 s:

| Goal | Programs that change | More work | Most work saved |
|---|---|---|---|
| default | 1 (`verify/runtime/runtime.ow`) | 0 | -14.5% |
| `--experimental outline` | 24 (18 load pastes, 6 others, runtime among them) | 2 (+0.95%, +1.8%) | -28% |
| `--goal speed` | 59 (44 load pastes: +4 elements, work unchanged to 0.01%) | 1 | -14.5% |

The corpus (licensed, aggregates only): 27 of 48 compiling programs have
such code. Decided from 60 s, the default goal changes 6 of 48 programs
(-96 elements, +306 work units in 5.88M: more work, because a hoist that was
hot for the first 5 seconds only is dropped); `--experimental outline`
changes 12 and `--goal speed` 13.

## Choosing a fix

Three candidates, measured:

1. **Always profile 60 s.** Simple, and the work of a default build is then
   what `cost` measures. It also changes decisions about code the 5-second
   profile did see (a hoist that paid for 5 s and not for 60 is dropped:
   work up in 4 corpus programs by 0.03% for 21 elements), which breaks the
   rule that a fix must not make any program do more work. Compile time: the
   corpus 2.2 s to 6.9 s, 3.1x (outline 6.4 s to 30.4 s). 63% of the corpus's
   compile time is already the profile (`phase3-work-packages.md`); this
   multiplies it by 12 wherever it runs.
2. **Treat unreached code as hot.** Sound only for outlining (declining is
   safe), and for hoisting only as extra moves; both cost elements in the
   code that stays unreached, which is most of it (rules for events the
   simulated players never cause). Not measured further.
3. **Extend the profile only when it matters.** A longer profile is taken
   only when a pass priced a move by work in code the first profile never
   ran, *and* that code can be shown to wait for its start.

(3) is what is built. "Shows to wait" is the part that protects compile
time, and it took three versions to get right:

| Trigger for the 60 s profile | Corpus programs that pay 0.3 s or more (default goal) |
|---|---|
| a move priced by unreached code | 17 of 48 (none decides differently) |
| ... and some rule has an unreached tail after a timed wait | 13 |
| ... in a rule that a variable written in such a tail starts | 4 |
| ... and a condition on that variable can be true at the numbers written | 0 |

All four keep the in-repo programs that matter (`runtime.ow`, `flagship`,
the load pastes under outline).

The rule: see `crates/overrust-compiler/src/late.rs`. A rule with a thread
parked in a timed `Wait` when the profile ends (`Profile::parked`) and
actions after the last one that ran is late; a rule that never ran is late
when what a late rule's tail writes can make its conditions true (`go ==
1` after `wait(8); go = 1;`, not `go == 2`); a tail that calls a subroutine
brings the subroutine in. Gates that are not variables (match time, events,
`Wait Until`) are not followed.

The longer profile is merged with the first: a statement the first profile
counted keeps its count, and only a statement it never counted takes the
count of the 60 s profile, scaled to the first profile's duration as if it
had run only from the second the late code starts. So a build decides what
it decided before about everything the first profile saw, and the only
changes are the moves in late code. (The first version used the 60 s counts
for everything; see 1.)

Hoisting records, for each move it weighed in code that never ran, the rule
it is in (`Hoisted::blind`): only moves out of a loop that is likely to run
often (`Pass::hot`), under a rule action that never ran. Outlining records
the rules of the unseen occurrences of the sequences it takes
(`outline::outline_seen`). Both are asked of the late analysis; if it finds
a late rule, the program is profiled again for 60 s (counts only) and the
pass runs again from the program it started with.

## Results

Elements and work are the sums over the programs that run unclipped, 60 s,
all scenarios; work in the units above per second.

| Set (programs) | Goal | Build | Elements | Work |
|---|---|---|---|---|
| in-repo (290) | default | before | 307,725 | 2,740,835.2 |
| | | 60 s always | 307,731 | 2,731,215.0 |
| | | this change | 307,732 | 2,731,201.8 |
| | outline | before | 261,256 | 3,171,098.1 |
| | | 60 s always | 261,530 | 2,733,439.3 |
| | | this change | 261,560 | 2,733,395.3 |
| | speed | before | 308,700 | 2,730,133.3 |
| | | 60 s always | 309,025 | 2,720,490.7 |
| | | this change | 308,708 | 2,720,495.5 |
| corpus (46) | default | before = this change | 556,819 | 5,881,360.5 |
| | | 60 s always | 556,734 | 5,881,666.5 |
| | outline | before | 540,371 | 5,884,959.9 |
| | | 60 s always | 540,281 | 5,885,283.3 |
| | | this change | 540,372 | 5,884,933.7 |
| | speed | before | 557,591 | 5,890,754.8 |
| | | 60 s always | 557,554 | 5,890,009.6 |
| | | this change | 557,594 | 5,890,753.4 |

Programs that change with this change: in-repo default 2 (`examples/flagship`:
+1 element, -0.08% work; `verify/runtime/runtime.ow`: +6, -14.5%); outline
20 (all work down or equal, the largest -28%); speed 2; corpus default 0,
outline 5 (+0 to +1 element, -0.4 to -24 work units), speed 1 (+3 elements,
-1.5 work units). No program does more work. `overrust compare A B --scenario
all,bots` reports the same behaviour for every one of them, at 10 s and at 60
s (26 in-repo and 6 corpus program-configurations).

Compile time, total over the set, best of 3 to 9 runs, release build, one
process at a time (seconds):

| Set | Goal | Before | This change | 60 s always |
|---|---|---|---|---|
| bench/modes (1) | default | 0.02 | 0.02 | 0.02 |
| examples (8) | default | 0.16 | 0.17 | 0.21 |
| in-repo sources (140) | default | 2.55 | 2.54 | 2.64 |
| corpus (48) | default | 2.20 | 2.20 | 6.94 |
| in-repo sources (140) | outline | 2.70 | 2.86 | 3.34 |
| corpus (48) | outline | 6.44 | 13.88 | 30.39 |
| in-repo sources (140) | speed | 2.94 | 2.97 | 3.51 |
| corpus (48) | speed | 2.67 | 3.38 | 11.69 |

At the default goal no corpus program takes the longer profile (the slowest
gains 0.02 s). With `--goal speed` one does (+0.56 s); with `--experimental
outline` 21 do, by 0.1 to 0.9 s each. The in-repo `.ow` pastes are not in
the timed sets (`compile` takes them without `--optimise`, which the harness
adds); the in-repo sources are the `.ovr` and `.opy` files.

## What is not solved

* The late code is found through variables only. A rule that waits for an
  event, a hero, `Match Time`, a `Wait Until`, or a player's state stays as
  unreached as the profile found it, as before.
* A start after 55 s is left alone: too few seconds of it would be profiled.
* `--experimental outline` pays for the longer profile in 20 of 48 corpus
  programs, though it changes 5: its trigger has no equivalent of the hot
  loop test (an outlined sequence's runs per second are not bounded by what
  the weights know). A bound on the calls the unseen occurrences could add,
  from the enclosing loops, would remove most of that.
* `--experimental condition-order` still decides from the first 5 seconds;
  its profile has per-condition statistics that the merge does not carry.
* The rate of late code is its count over the seconds after its first
  possible start. A payload that starts later than the earliest late rule
  is rated a little low.
