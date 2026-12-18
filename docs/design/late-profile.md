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
| Hoisting, `--goal balanced` | only when a move out of a loop costs elements and the stake test (`hoist::at_stake`: more than 1% of the program, or a hot loop) asks for it | the work saved is nil, so a move that costs elements is declined; a move that saves elements is made unless it also costs work, which is priced at nil: then the first profile makes it, and a profile that has seen the code may not (`examples/flagship` keeps one `_hoist` more under a 5 s profile than under the late one: 1 element less, 13 work units a second more) |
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
actions after the last one that ran is late, if those before it are sure to
end (no `while`, whose condition may never turn false, and no `Loop`: a rule
that polls in a `while n >= 0` loop is not late, which the trigger of the
first version paid 60 s for); a rule that never ran is late
when what a late rule's tail writes can make its conditions true (`go ==
1` after `wait(8); go = 1;`, not `go == 2`); a tail that calls a subroutine
brings the subroutine in. Gates that are not variables (match time, events,
`Wait Until`) are not followed.

The longer profile is merged with the first (`fill_unreached`). The merged
profile is in the time of the late code, from the second it starts to the end
of the 60 s run, in a whole number `f` of the first profile's durations
(`f = round((60 - start) / 5.008)`): every count of the first profile is
multiplied by `f`, so its rates and the ratio of a loop's body to its entries
are exactly what they were; an action that no scenario of the first profile
counted, in a rule found late, takes its count from the 60 s run as it is.
Nothing else changes. Scaling each late count by a fraction and rounding
(the first version) lost the ratios in loops that run a few times in the 60 s
(a body of 3 runs per entry came out as 2), and decided against a hoist the
5 s profile had made rightly: `late_worse.ovr` of the review did 0.65% more
work.

That is the merge. It does not make every decision about code the first
profile saw the same as before: the pass is a greedy search with 8
temporaries, and a move in late code that is now made (or no longer made)
changes what is left for the moves after it. So the pass runs again from the
program it started with, and the rest is a measurement: the extended
decision is kept only if it does no more work than the first profile's over
the same 60 s, in every scenario (`late::not_worse`, two more runs of the
program). A fuzz of 800 random programs, in five goals, finds none that does
more work than the build before this change; before the measurement a
program of 600 did, by 0.001%, from the model's rounding of the work a hoist
costs.

Hoisting records, for each move it weighed in code that never ran, the rule
it is in (`Hoisted::blind`): only moves out of a loop that is likely to run
often (`Pass::counted`: constant bounds), under a rule action that never ran,
that cost elements. Outlining records
the rules of the unseen occurrences of the sequences it takes
(`outline::outline_seen`; the subroutines it makes hold copies of
occurrences already listed under their own rules). Both are asked of the late
analysis; if it finds a late rule, the program is profiled again for 60 s
(counts only), the pass runs again from the program it started with, and the
result is kept if it passes the measurement above.

## Cost at scale

The first version simulated the whole program for 60 s, three times (the
profile, and the two decisions measured), for any program with one late rule
that had a move to price. Session 2's scale probe (`gen_scale.py` of the
qualification of 89b99c17; `tests/late_scale.rs` has the generator) is `n`
cheap early rules, `wait(8); go = 1`, and one late rule with a 12-trip loop:
the early rules have nothing to do with it, and compile time went from 0.15 s
at 2,000 rules to 3.5 s. Median of 5, seconds, before this change
(ab8e7b03), the version that caused it (89b99c17), and now:

| Rules | Default | Speed | Outline |
|---|---|---|---|
| 100 | 0.021, 0.049, 0.025 | 0.020, 0.051, 0.025 | 0.023, 0.052, 0.028 |
| 400 | 0.030, 0.145, 0.037 | 0.030, 0.144, 0.037 | 0.040, 0.145, 0.047 |
| 1,000 | 0.063, 0.475, 0.076 | 0.065, 0.679, 0.076 | 0.101, 0.499, 0.116 |
| 2,000 | 0.153, 3.486, 0.168 | 0.185, 4.720, 0.161 | 0.273, 3.104, 0.293 |

At 2,000 rules that is 1.10, 0.87 and 1.07 times the time before the change,
and the time doubles with the rules. Two things did it, each shown by a test.

* **Only what the late rules depend on is simulated** (`late/slice.rs`). The
  rules kept are those that, transitively, write a variable a kept rule reads
  (or name it as the target of an action that is not an assignment, a chase),
  call or are called by a kept subroutine; if a kept rule reads the world or
  is started by a world event, every rule with an action that is not
  harmless; if a kept rule draws random numbers, every rule that does. What
  the kept rules cannot see, they cannot depend on, so their counts are the
  same as in the whole program (`the_counts_of_a_late_rule_are_the_same_in_the_slice`).
  The rest of the rules are disabled in the program that is simulated. The
  guard does the same for the rules that differ between the two decisions: the
  work of every other rule is the same in both, so the sums compare as they
  would whole. A slice is exact for the scale probe (early rules touch an
  array the late rule does not read) and for what has no world in it; it is
  most of the program where the late rules read the world (`runtime.ow`).
* **A cap** (`MAX_RULE_TICKS`): a slice of more than about 270 rules (a
  million rule-ticks, the 60 s run of 266 rules) is not simulated, and the
  first decision stands. `runtime.ow` (150 rules) and every in-repo program
  that took the longer profile are under it; nothing in the in-repo sets or the
  corpus lost a decision to it at the default and speed goals. Four corpus
  programs lose their outline decision from the longer profile (their slices
  are too big), and are as before this feature; outline is experimental.

The cap is a cliff, not a slope. Over it the first profile's decision stands
whole and the moves in late code are not priced at all: on a probe of 270
rules that all write the variable the late rule reads, the extension made 10
hoists under the cap and 4 over it. A program with one widely shared state
variable (a phase, a round) that many rules write will be over it however few
rules are late. A run at the cap costs about 0.3 s for each of the three runs
(measured), not the 0.1 s first estimated. A rule for each player, filtered or
not, keeps the rules that add or move players (bots, forced heroes, teams), as
one started by a world event keeps those that change the world.

The simulator's whole-program limits (actions, ticks, effects, array length)
are reached by the work of all the rules, and a slice does less: a program the
whole run would stop is profiled and measured in its slice to the end. What is
priced is the work of the rules in the slice, which is what the counts and the
guard compare; the clipping of the whole, which `cost` reports, is not asked of
the slice (the first profile, over 5 s of the whole program, is).

The measurement no longer skips scenarios. The version that did read the
counts of the merged profile, in which a rule seen in one scenario and late in
another keeps zeros in the other: a scenario the rule runs late in could be
skipped, and a decision that does more work there accepted. Now every scenario
is run (`the_guard_measures_the_scenario_where_a_rule_runs_late`).

A gate variable written inside an `if` in the tail was reported as missed
(`adv/mask_l8_r12.ovr`): it is found (`a_gate_written_in_an_if_in_the_tail_is_found`).
What that program gets less of than `plain_l8.ovr` is the envelope's rule:
a move's savings are credited at the fewest runs in any scenario, and the late
loop never runs in the scenarios with six players or fewer, so fewer moves pay.

## Results

Elements and work are the sums over the programs that run unclipped, 60 s,
all scenarios; work in the units above per second.

| Set (programs) | Goal | Build | Elements | Work |
|---|---|---|---|---|
| in-repo (290) | default | before | 307,725 | 2,740,835.2 |
| | | 60 s always | 307,731 | 2,731,215.0 |
| | | this change | 307,731 | 2,731,215.0 |
| | outline | before | 261,256 | 3,171,098.1 |
| | | 60 s always | 261,530 | 2,733,439.3 |
| | | this change | 261,559 | 2,733,408.5 |
| | speed | before | 308,700 | 2,730,133.3 |
| | | 60 s always | 309,025 | 2,720,490.7 |
| | | this change | 308,706 | 2,720,513.1 |
| corpus (46) | default | before = this change | 556,819 | 5,881,360.5 |
| | | 60 s always | 556,734 | 5,881,666.5 |
| | outline | before | 540,371 | 5,884,959.9 |
| | | 60 s always | 540,281 | 5,885,283.3 |
| | | this change | 540,371 | 5,884,958.1 |
| | speed | before | 557,591 | 5,890,754.8 |
| | | 60 s always | 557,554 | 5,890,009.6 |
| | | this change | 557,591 | 5,890,754.8 |

Programs that change with this change: in-repo default 1
(`verify/runtime/runtime.ow`: +6 elements, -14.5% work), speed 1 (the
same); outline 19 (all work down, the largest -28%); corpus default 0, speed
0, outline 4 (+0 elements, -0.4 to -0.5 work units). No program does more
work: not at the default goal, under outline, nor under speed, and neither
in 2,000 fuzzed programs (below). `overrust compare A B --scenario all,bots`
reports the same behaviour for every one of them, at 10 s and at 60 s.

Fuzz (the reviewer's generator: late rules with random expressions, loops
and gates; five goals; the build before this change against this one): 2,000
programs, none does more work with the measurement in; without it, 1 of 600
did (+0.001%, a hoist whose cost the model rounded down).

Compile time, total over the set, median of 3 runs for each program,
release build, one process at a time (seconds):

| Set | Goal | Before | This change | 60 s always |
|---|---|---|---|---|
| bench/modes (1) | default | 0.02 | 0.02 | 0.02 |
| examples (8) | default | 0.16 | 0.16 | 0.20 |
| in-repo sources (140) | default | 2.40 | 2.40 | 2.51 |
| corpus (48) | default | 2.26 | 2.27 | 7.05 |
| in-repo sources (140) | speed | 3.08 | 3.07 | 3.59 |
| corpus (48) | speed | 2.73 | 2.72 | 11.91 |
| in-repo sources (140) | outline | 3.38 | 3.68 | 4.23 |
| corpus (48) | outline | 7.73 | 20.01 | 37.30 |

At the default and speed goals no program in the sets takes the longer
profile except `runtime.ow` (not timed: `.ow`).

Two things keep it that way. `examples/flagship` took the 60 s profile in
the first version, doubling its 31 ms compile (the 60 s profile 13 ms, the
measurement of the two decisions 20 ms) for one `_hoist` dropped: -13 work
units a second of 16,310 (0.08%) for one element. Its late rule (a 15 s
warmup, then a loop over the players inside a rule-level loop) passed the
static `hot` test, which counts a loop nested in another whatever its length.
The test for a longer profile is now the half of it that is about loops with
constant bounds (`Pass::counted`: trips x (values - 1) >= `TRIP_BREAK_EVEN`),
the loops whose length is known to repay the move. And only moves that cost
elements and are paid for by the work they save count (the first version also
took the moves that save elements and cost work, priced at nil in code never
run): a corpus program under `--goal speed` paid 1.5 s for 0.00005% less work
on them. The measurement runs only the scenarios in which a rule that differs
between the two decisions ran, and not at all if the decisions are the same
program. A tie in work goes to the decision with fewer elements, which is the
first when the longer one costs more (a later review found two programs that
gained 29 and 5 elements for identical work).

## What is not solved

* The late code is found through variables only. A rule that waits for an
  event, a hero, `Match Time`, a `Wait Until`, or a player's state stays as
  unreached as the profile found it, as before.
* A start after 55 s is left alone: too few seconds of it would be profiled.
* `--experimental condition-order` still decides from the first 5 seconds;
  its profile has per-condition statistics that the merge does not carry.
* The rate of a late rule is its count over the seconds from its own start,
  in whole multiples of the merged profile's window: off by up to a third
  (a window 1.5 times as long is counted once). A rule that is gated by
  more than one variable starts at the latest of them, which is a guess for
  an `or`.
* A merged profile is not given to outlining: when hoisting keeps one, the
  outline pass profiles the first seconds again and decides, and guards,
  for itself.
* A rule that polls in a `while` before its payload is not found late, even
  if the loop ends. Only `for` loops, and what has no loop, are sure to.
* The guard does not stop at the first scenario that comes out worse: its
  simulations run together, one thread each, so there is nothing to cancel
  (20 cores here, and the longest scenario is the wall time).
* `--experimental outline` is experimental and pays 1.6x on the corpus (6.9 s
  to 11.1 s, median of 3, 19.7 s before the slice and the cap; 3.66 s to 4.02
  s on the in-repo sources): about 20 programs take the longer profile and the
  measurement, though the longer profile decides 4 differently, and 4 more
  have slices over the cap. Its trigger has the static test of `hot` and none
  of `counted`; a bound on the calls an unseen occurrence could add from the
  loops around it is open.
* `condition-order` and moves that save elements but cost work in late code
  (the dropped class above) stay decided from the first 5 seconds.
