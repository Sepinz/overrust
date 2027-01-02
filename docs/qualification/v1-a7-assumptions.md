# A7: what the simulator and the optimiser take for granted

Part of the 1.0 audit ([plan](../design/v1-requirements.md)). First part: the
list. Made on 2027-01-02 from commit a3b5f6d3. It is still to be checked by the
second reader.

Two questions are asked of every behaviour of the game that nobody has read:

1. Does a program of this repository rest on it in the simulator?
2. Does a rewrite of the optimiser hold only if it is as assumed?

The second matters more. A wrong simulator misleads a test; a wrong rewrite
breaks a mode.

## Result

* **No rewrite that runs by default was found to be right only under an
  assumed or unknown behaviour**, by reading the notes of each pass and by the
  constants below. That is a reading, not a proof: [what it leaves out](#what-this-leaves-out).
* 23 assumed behaviours and 4 unknown ones with an entry of their own are used
  by programs here. Most are of the simulated world (when a stand-in player
  dies or comes back), not of what a program does.
* Four would be worth a reading in the game:
  [chases, re-evaluation, equal ranks, several rules on one event](#worth-reading-in-the-game).

## How the first question was answered

The simulator notes each behaviour a run relied on, with its evidence
(`reliance` of `simulate --json`). The 238 programs of the repository each ran
for 10 simulated seconds in four worlds (default, `full`, `bots`, `brawl`).
192 ran. Of the other 46, 39 are tests of error messages, and the rest are
files that are not a program by themselves.

| Behaviour | Programs | What is assumed |
|---|---|---|
| `event.synthetic-death` | 192 | when a stand-in player dies |
| `world.respawn-time` | 189 | 10.1 s in every mode; read in Skirmish only |
| `entity.reevaluation` | 58 | a text or effect looks at its values again once a tick, after the rules |
| `event.synthetic` | 22 | when a stand-in player's events fire |
| `world.bot-behaviour` | 15 | a bot stands still, and only actions hurt it |
| `world.health-pools` | 5 | damage to a hero with armour is not reduced |
| `world.bot-slot` | 5 | which slot a bot gets where the call leaves it open |
| `chase.step`, `chase.reevaluation` | 4 | when a chase moves, and when it looks at its target again |
| `array.sort-ties` | 3 | `Sorted Array` keeps equal ranks in the order they had |
| `world.respawn-settings` | 3 | 2 s less than the maximum time set |
| `world.match-time-tick` | 2 | the clock counts in steps of 0.016 s |
| `sched.for-step` | 2 | a `For` reads its step again each turn |
| `world.spawned-other` | 2 | `Has Spawned` of something that is no player is True |
| `compare.kinds` | 2 | values of two kinds are not equal |
| `sched.destroy-left` | 2 | a destroyed bot leaves for filtered rules too |
| `world.player-order` | 1 | the order of `All Players` is that of joining |
| `sched.for-band` | 1 | a `For` compares its stop exactly |
| `entity.ongoing-reevaluation` | 1 | what a `Start ..` action keeps looking at is not followed |
| `text.punctuation-other` | 1 | six marks in a text are single characters |
| `sched.join-tick` | 1 | the tick the host joins in |
| `world.heal-amount-other` | 1 | healing soon after damage, for heroes not read |
| `event.several-rules-order` | 1 | which rule is first where several take the same events |
| `cond.volatile` (unknown) | 11 | when a rule sees a change of time, facing or health |
| `num.eq-tolerance` (unknown) | 3 | how near two numbers are equal |
| `num.ceiling-value`, `num.vector-argument` (unknown) | 1 each | the largest number; a number where a vector goes |

Also used: 25 values the simulator makes up and says so (`oracle:..`, such as
which button is held), and 19 actions it does not carry out (`ignored:..`, such
as `Set Move Speed`). A test that reads one of them says so in its report.

## The optimiser

### Passes that run by default

| Pass | What it needs of the game | How that is known |
|---|---|---|
| fold | arithmetic in 32 bits; division and remainder by 0 give 0 | read (I1, I2, A16); see the next section |
| long-strings | a text may have 128 characters | read (A15) |
| inline-locals, copy-coalesce, tmp-forward | nothing: a value moves only within a tick, over actions that cannot change it | none needed |
| dead-temp | nothing. Whether a write that is undone in the same tick starts a rule was not read, so a variable a condition watches is left alone | none needed |
| living-players | the lists hold the same players in the same order | read (A12, A26) |
| loop-builtins | adding Null to a list adds an element | read (A27) |
| filter-split (speed) | nothing more than the filter it splits | none needed |
| de-morgan (size) | `Or` gives one of its operands, and 0 equals False | read (B5, A11) |
| hoist | as inline-locals; a value that changes by itself is not moved over a wait | none needed |
| short-numbers | a True is 1 and a False 0 in the slots listed | read for each slot (`num.bool-argument`) |
| `Skip If` (size) | `Skip If(c, True)` skips one action | read (F1e) |
| outlining (size) | a subroutine sees the event of the rule that calls it; calls three deep | read (A10, G9) |

### Constants the compiler leaves alone

A comparison worked out while compiling would be fixed to what we believe. 74
constant expressions were compiled with and without optimisation. Those on
behaviours not read, or read with odd results, are all left to the game:

* two numbers that are nearly equal (`1.000011 == 1`, `100.000015 == 100`,
  `0.1 + 0.2 == 0.3`), in `==`, `<`, `>`, `contains` and `index_of`;
* results over 100,000,000;
* every sine, cosine, tangent, arcsine and arccosine;
* rounding, square roots, `0 ^ 0`, powers of a negative number;
* a Bool ordered against a number, and values of two kinds compared;
* an index that is negative or not whole, and `Sorted Array`.

It does work out sums, products and remainders that are exact, `abs`, `max` of
two different numbers, the length of a list, an index past its end (0), and
sums of vectors.

### Experimental flags

`condition-order`, `operand-order`, `event-filter`, `reevaluation`,
`const-forms`, `pack-strings`, `inspector-off` and the rest of
`--experimental` rest on things not read, or on a saving not measured. They are
off, and their help says what they assume. 1.0 promises nothing of them.

## The standard library

* `std::ui` and `std::players` sort players. Where two have the same key, which
  one is first is `array.sort-ties`. If the game did not keep their order, two
  players with one score could change places on a board.
* No module uses a chase or `Start Rule`.

## Worth reading in the game

None is needed for a default rewrite. By how much rests on them:

1. **Equal ranks in `Sorted Array`**: every scoreboard with two equal scores.
2. **Chases**: no chase was ever read, and modes use them for timers.
3. **When a text looks at its values again**: 58 programs here.
4. **Which of several rules on the same event is first**: modes with more than
   one rule on a kill.

Until they are read, the release notes of 1.0 name them as not read, which is
what the audit asks for. Player order and `Restart When True` are named there
already as unverified, by the owner's decision.

## What this leaves out

* A program that uses a behaviour no program here uses. The corpus was not run
  for this list.
* A rewrite whose notes do not say what it needs. Audit parts A1 and A2 compare
  optimised and unoptimised programs in the simulator, which finds a wrong
  rewrite, but not one where the simulator itself is wrong in the same way.
