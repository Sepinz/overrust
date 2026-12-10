# const-tables server-load A/B (Phase II B6)

Does `--experimental const-tables` change the server load of real
programs? The cost model cannot say: the load2 refit failed its own chi2
criterion and no prices file is adopted. So this is a direct game
measurement: each program is run with and without the flag in the same
sitting.

## Method

- **Units.** `build.py pastes` compiles each listed program for the
  goals size, balanced and speed, with the flag off (A) and on (B).
  Goals where the flag changes nothing are dropped. Goals that give the
  same pair of outputs form one unit, so a program whose flag output
  differs between goals gives one unit per distinct output, and each is
  measured.
- **Sampler.** Each A and B is wrapped by `../wrap.py` with:
  - the unit's tag (`U3 load v2 build A | ...`);
  - 4 dummy bots, made before the warm-up and the same in A and B
    (Zenyatta; 2 in Team 1 and 2 in Team 2, or all 4 in All Teams when
    the lobby enables only Deathmatch);
  - a 30 s warm-up, then 4 blocks of 20 s.

  Within a block, Server Load Average is sampled every 2 s and the first
  4 s are dropped. The line ends with the player count, so the
  screenshot shows that the bots are in.
- **Lobby.** A program keeps its own lobby settings. A program without
  them gets the harness's (Skirmish, Workshop Expanse), and the manifest
  says so.
- **Order.** Per unit: A B B A A B B A (4 pairs), one unit after
  another. Adjacent pastes form the pairs, so drift within a unit
  cancels. Each pair difference includes server-to-server variation
  (every paste is a new server).
- **Analysis.** `build.py decode results.txt` splits the transcribed
  lines by tag. For each unit, decode.py's wrap analysis gives B - A
  (load units) with a t-interval over the unit's own pairs (df 3 with 4
  pairs). That is the standard error on the difference asked for. A unit
  whose interval is too wide to decide can be given a second round of
  4 pairs (`--pairs 8`).

## What is committed

Only the tools (`build.py`, its tests) and this plan. Corpus programs,
their compiled pastes, the list of programs and the manifest stay
outside the repository (licences): the pastes are built into a local
folder. The manifest identifies units by SHA-256 and size only. A
committed record of a sitting names units (`U1`), never programs.

## Programs and units

There are five corpus programs, chosen from the offline sweep at d2dd90d
and built with `overrust-p2main-d2dd90d-s1.exe`. They span the largest
saving, the most tables, the most variables taken, the largest program
and a goal-dependent output. The proposed policy promotes const-tables
for size only, so the size units decide. The question is whether the
load rises, not whether it falls: the simulator predicts no steady
change, a one-time start-up cost of about 60 work units, and a busiest
(first) tick up to 1.5% higher.

| Unit | Goals | Priority |
|---|---|---|
| U1 | size, balanced | 1 |
| U2 | speed | - |
| U3 | size, balanced | 1 |
| U4 | speed | - |
| U5 | size | 1 |
| U6 | balanced | - |
| U7 | speed | - |
| U8 | size, balanced | 1 |
| U9 | speed | 2 |
| U10 | size, balanced | 1 |
| U11 | speed | - |

Units of one program are adjacent: U1-U2, U3-U4, U5-U7, U8-U9 and
U10-U11. The map from unit to program, the manifest (hashes and sizes)
and the pastes stay in the local build folder. With the flag on, one
program leaves a single global slot free. That is why the sampler keeps
all its state in one array variable.

## Reading

`build.py decode results.txt` writes one row per unit with the raw
numbers (A level, B - A, the 95% t-interval, every paste's warm-up and
block peaks) and its class. The classes are the user's criteria
(2026-12-10), with delta = 1% of the unit's A load:

| Class | Interval of B - A |
|---|---|
| neutral | the whole interval within [-delta, +delta] |
| no rise | upper bound <= +delta, lower bound < -delta |
| rise | lower bound > 0 (and not within [-delta, +delta]) |
| inconclusive | upper bound > +delta, lower bound <= 0: one rerun of 4 more pairs, pooled (df 7); still inconclusive is "not demonstrated" |

The class is computed in that order, so an interval that is both above
0 and inside [-delta, +delta] counts as neutral, labelled
`neutral (rise < delta)` so that the small rise stays visible. A rerun's 8 lines go
after the unit's first 8 in the transcription, and decode pools them.

Start-up: the status ends with `peak P start S`. `S` is the highest
Server Load Peak in the first 30 s (read every quarter second), and `P`
is the highest after it. B passes when the mean of its `S` exceeds the
mean of A's by no more than the spread (max - min) of A's own `S`. The
game closes servers on single-tick bursts, and the tables' one-time
cost falls there. A server closed or overloaded with B fails the unit.
Transcribe a closed paste as `U3 load v2 build B | closed`.

const-tables stays experimental if the size units' uncertainty stays too
large.
## Run length

One paste: import and start about 45 s, warm-up 30 s, 4 blocks of 20 s,
leaving the match about 30 s, so about 3 min. One unit is 8 pastes,
about 25 min.

| Part | Pastes | About |
|---|---|---|
| A4 (struct-arrays) | 1 | 3 min |
| Priority 1: U1, U3, U5, U8, U10 | 40 | 2 h 05 min |
| Priority 2: U9 | 8 | 25 min |

Priority 2 runs only if there is time, or on a second day. A unit's 8
pastes are never split across days.
## The sitting

Run it only when the user is at the game and says to, in Invite Only
lobbies.

1. **A4 first.** Import `a4-struct-arrays-settings.ow`, which is
   `../../struct-arrays.ow` (current at d2dd90d; tests/behaviour_pastes.rs
   guards it) with a Skirmish settings block for import. Start it and
   read the Small Messages. `DONE ok` means all checks pass, including
   the five sum rows (sum_by of a field, of a selection, sum and sum_by
   on numbers, the empty sum, sum_by with an array function inside).
   A `FAIL` line names the row.
2. **The A/B units.** Follow the local `sitting.txt` (A4, then priority 1, then priority 2): import `pastes/U<n>-A.ow` or
   `U<n>-B.ow`, start, and wait until the line shows
   `block 4 of 4, players N, peak P start S`. Screenshot the line, then leave with
   Back to Lobby.
3. **Transcribe** the lines in the order they ran into `results.txt`.
   Run `python verify/load/const-tables/build.py decode results.txt`.

Stop a unit, and record why, if the game closes the server (excessive
load) or the player count is not the program's own players plus 4.
