# The order of rules in a tick: a reference model

A second, independent implementation of one thing the simulator does: which
rule runs in which tick, and in what order. It was written from readings in
the game, before the simulator was corrected and without reading its code.

| File | What it is |
|---|---|
| `readings.txt` | what the game showed (e35, e36 and e38.ow, 288 trials) |
| `model.py` | the model, a generator of random programs, and the checks below; Python only, no packages |
| `cases.txt` | written by `model.py`: the 11 readings, then 120 random programs, each with the order expected |

`cargo test -p overrust-compiler --test rule_order` plays `cases.txt` in the
simulator. By hand, from the repository's root:

```sh
python verify/rule-order/model.py readings            # the model against the game
python verify/rule-order/model.py check               # cases.txt is what the model writes
python verify/rule-order/model.py play target/release/overrust 3000 7  # 3000 new programs, seeds from 7
```

## When they disagree

Find the cause first, on the smallest program that shows it. Change neither
side before that, and never `cases.txt` by hand. A reading in the game
decides; if there is none, it has to be read.

## What the cases are worth

- `game`: read in the game. Three players.
- `read`: random programs that use only what was read: waits that end
  together, conditions that became true, chains of them, started
  subroutines, and a player rule woken by a global rule.
- `inferred`: also a player rule's write that makes a global rule's condition
  true. Taken to run in the same tick; not read.

Calls of subroutines run inside their caller, calls that overlap included.
That is assumed, not read here. Left out, since nobody has read them: the
order of players and of player rules among themselves (their entries are
compared as a set), a player rule woken by a player rule, a subroutine
started by a player rule or started twice, events, and more than three
players (the random programs have four).

## The letters of `readings.txt`

`go` is the write the other rules wait for. X: after a wait, writes `go`, notes
1, starts S if there is one, notes 2. D: after a wait, writes what begins C
or Y. C: begun by `go`, notes 1, starts S, notes 2. Y: begun by D, does what X
does after its wait. S: the started subroutine, 7. P: each player's rule, begun
by `go`. 3, 0: begun by `go`. 6, 8: in e36, waits that end in the tick of X or
D; in e38, 6 is begun by `go` and 8 by N. N: begun by `go`, notes 3 and begins
8. g, p: a global and a player rule whose waits end in one tick.
