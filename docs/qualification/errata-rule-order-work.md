# Erratum: simulated work measured before 2027-01-01

**The fault.** Every simulator up to and including phase3/dev `2b49cdfc`, and
so every release up to 1.0.0-rc.9, ran the rules of a tick in an order the
game does not use. It resumed the waits that end, then ran the global rules,
then the player rules, and ran a rule begun by Start Rule right after the one
that began it. Read in the game (e22.ow 2026-12-31; e35, e36 and e38.ow
2027-01-01), a tick runs the player rules and then the global rules, each in
list order, and a started rule at its own place (`sched.order-mixed`,
`sched.start-rule` in [fidelity.md](../fidelity.md)).

**What it can change.** In which tick a rule runs and how often, and so every
count of simulated work, every comparison of two outputs by their simulated
work, and the choices the compiler makes from a simulated run (at the default
and speed goals, and where the size goal weighs one).

**How to read an old figure.** As what the simulator of its day counted. The
figures are kept as written and are not corrected in place; none of them is
evidence for the corrected simulator until it is measured again. Do not
compare an old figure with a new one.

## Superseded, or to be measured again

| Where | What |
|---|---|
| [optimisation.md](../optimisation.md) | every row and sentence on work, in the sections on outlining, hoisting, the size goal, filter-split, De Morgan, condition order and needless temporaries |
| [STATUS.md](../STATUS.md) | the work of `--goal size` and of `condition-order` |
| [overpy.md](../overpy.md) | "Simulated actions per second" and both "Values evaluated per second" rows. Both compilers' outputs ran in the same simulator, so neither was favoured knowingly; the ratios still need measuring again |
| CHANGELOG.md | the work figures of every entry up to 1.0.0-rc.9 |
| `v0.4.0.md`, `v0.5.0.md`, `v0.6.0.md`, `v0.9.0.md`, `v1.0.0-rc.*.md`, `phase2-*.md` in this folder | work per second, "less work" and "no more work" |
| [size-study.md](../research/phase3/size-study.md), [scaling-profile.md](../research/phase3/scaling-profile.md), the two friction reports and the migration study in `docs/research/phase3`, [late-profile.md](../design/late-profile.md) | work figures, and how long a profile must run |
| `overrust cost --prices` tables, [phase2-load2-refit.md](phase2-load2-refit.md) | the load readings are the game's and stand; the simulated work they were fitted against is to be reassessed. The tables stay opt-in and unvalidated |

"The same behaviour" between two outputs was judged with both in one
simulator of the old order. It stands as a regression result for that order.

## Measured again (Session 2, 2027-01-01)

Both outputs in the corrected simulator of `53e84846`, actions and values
summed over the 48 licensed programs (47 at 300 s: one is cut short with both
outputs). The candidate is `53e84846`. Work is summed plainly, which is not
how every older table did it.

| Work | default | speed | size |
|---|---|---|---|
| rc.8 to rc.9, 60 s | 0 | -1.89 % (9 programs up, worst +0.18 %) | +0.02 % (20 up, worst +0.34 %) |
| rc.9 to the candidate, 60 s | +0.009 % (5 up, worst +0.038 %) | -0.005 % (0 up) | -0.0002 % (1 up, +0.001 %) |
| the same, 130 s | +0.004 % (5 up, worst +0.018 %) | -0.002 % | -0.0001 % (1 up) |
| the same, 300 s | +0.002 % (5 up, worst +0.008 %) | -0.001 % | -0.00004 % (1 up) |

13 of the 48 start a subroutine from a player rule, whose tick is an
assumption (`sched.start-rule-player`). On one and the same text the old and
the corrected simulator differ by 1.19 % in total at 60 s, without one program
that the old one cut short.

`--goal size` against the default goal in 1.0.0-rc.10, 60 s: +0.048 % in all, 30
programs more, 4 less, worst +0.662 %, best -0.443 % (42 rated, 6 without work at
the default goal). `--goal speed` against it: -1.89 % in all, 12 more, worst
+0.181 %. In-repo at size: 79 more and 5 less of 152.

Every other figure named above is still to be
measured again, the comparisons with OverPy among them.

## Not affected

Compile time, peak memory, element, variable, subroutine and rule counts (they
are the sizes of the texts those compilers really wrote), import results, load
readings taken in the game, and all other in-game readings. One is void for a
reason of its own: schedule.ow Q2 and Q3
([note](../../verify/schedule-observed.txt)).
