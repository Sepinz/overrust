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

## Programs

The units come from 4 to 6 programs where a table is made. The list
spans large and small savings and has table reads in hot rules. It is
chosen from the offline measurement of all 229 programs at d2dd90d (size,
balanced, speed, flag on and off). Until that list arrives, the tools
are built and checked on one program with a saving of 197 elements in
the B6 corpus table. It gives two units: size and balanced share one
pair, and speed has its own.

## Run length

One paste: import and start about 45 s, warm-up 30 s, 4 blocks of 20 s,
leaving the match about 30 s, so about 3 min. One unit is 8 pastes,
about 25 min.

| Units | Pastes | About |
|---|---|---|
| 1 (A4 only, below) | 1 | 3 min |
| 4 | 32 | 1 h 40 min |
| 6 | 48 | 2 h 30 min |
| 8 | 64 | 3 h 20 min |

4 to 6 programs give 4 to 12 units (more when goals differ). Above about
2 h 30 min, the sitting should be split across two days, unit by unit.
A unit's 8 pastes are never split across days.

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
2. **The A/B units.** Follow `order.txt`: import `pastes/U<n>-A.ow` or
   `U<n>-B.ow`, start, and wait until the line shows
   `block 4 of 4, players N`. Screenshot the line, then leave with
   Back to Lobby.
3. **Transcribe** the lines in the order they ran into `results.txt`.
   Run `python verify/load/const-tables/build.py decode results.txt`.

Stop a unit, and record why, if the game closes the server (excessive
load) or the player count is not the program's own players plus 4.
