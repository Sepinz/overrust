# In-game verification mode

This folder holds a small Overwatch custom game that checks, inside the real
game, the Workshop behaviours OverRust relies on or would like to rely on.
It runs by itself and shows a PASS / FAIL list on screen. You do not need to
know anything about the Workshop.

| File | What it is |
|---|---|
| `verify.ow` | The mode to paste into Overwatch (game settings and rules). |
| `verify-rules-only.ow` | The same rules without game settings. A fallback, see step 3. |
| `verify.ovr` | The OverRust source the two files are compiled from. |
| `audit.ow` | Audit checks X1 to X9, from `audit.ovr`: what the fixes of the pre-1.0 audit rely on (arrays pushed as one row, literal `{0}`, one draw per `format!` argument, loops over a copy), and how halfway values round (X8, which only the simulator's predictions depend on), and how near two numbers must be for `==` to call them equal (X9, an information row: record its detail line). Start it and read the nine rows after about 5 seconds. `audit-observed.txt` holds what the game showed (a run of 2026-12-01). |
| `numerics.ow` | Numeric checks N1 to N13, from `numerics.ovr` (Phase II, S2): the numeric behaviours the simulator models but the game has not shown, one row per entry of the fidelity ledger still Unknown (modulo by a negative number, `0 ^ 0`, arcsine outside [-1, 1], overflow, numbers below 1.2e-38, `!=`, vectors and array searches against the `==` tolerance, `<` near equality, a vector used as a number, rounding up and down, `-7 / 0`, odd array indices). Start it and read the 13 rows after about 5 seconds; see [Numeric checks](#numeric-checks-numericsow). `numerics-observed.txt` holds what the game showed (2026-12-09, run again 2026-12-10). |
| `geometry.ow` | Geometry checks G1 to G7, from `geometry.ovr` (Phase II, S2): what the Workshop documentation leaves open about the geometry values the simulator computes (the angle with a zero vector, a half turn's `Angle Difference`, whether `Closest Player To` and `Players Within Radius` count a dead player and a player at the radius, what the closest player of an empty team is), and as INFO rows G8 to G10 the angle conventions the documentation leaves open. Start it alone and read the 10 rows after about 5 seconds; see [Geometry checks](#geometry-checks-geometryow). `geometry-observed.txt` holds what the game showed (2026-12-09, run again 2026-12-10). |
| `arrays.ow` | Array checks R1 to R7, from `arrays.ovr` (Phase II, S2, A3 and A5): a spill stack of 990 numbers pushed and popped as re-entrant calls do it, 400 rows of 3 numbers against the limit of 1,000, a row popped whole, `Index Of` and `Contains` finding a row, `Array Slice` at its bounds, and indexing and writing at an index of a number. Start it and read the seven rows after about 10 seconds; see [Array checks](#array-checks-arraysow). `arrays-observed.txt` holds what the game showed (2026-12-09, run again 2026-12-10). |
| `schedule.ow` | Scheduling checks Q1 to Q3, from `schedule.ovr` (Phase II, S3): in which order global and Each Player rules run in the first tick and in a later one (check A23), and whether `Restart When True` restarts a waiting player-event rule. Start it and read the three rows after about 5 seconds; see [Scheduling checks](#scheduling-checks-scheduleow). `schedule-observed.txt` holds what the game showed (2026-12-09, run again 2026-12-10). |
| `packed.ow` | Packed struct checks P1 to P7, from `packed.ovr` (Phase II, A5): the code `#[packed]` structs compile to, with each struct variable one array variable: a global's initialiser, an unwritten global as zeros, whole copies, `==` field by field, a local across a wait, nested and vector fields, and the host's player variables. Start it and read the seven rows after about 5 seconds; see [Packed struct checks](#packed-struct-checks-packedow). `packed-observed.txt` holds what the game showed (2026-12-09: 7 passed, 0 failed). |
| `const-tables.ow` | Constant table checks T1 to T7, from `const-tables.ovr` (Phase II, B6), compiled with `--experimental const-tables`: a constant array set once in a global by the initialisation rule and read from it in a global's initialiser, a global rule's first pass, the host's `joined` rule, an Each Player rule's condition, actions, a lambda and a table of strings. Start it and read the seven rows after about 3 seconds; see [Constant table checks](#constant-table-checks-const-tablesow). `const-tables-observed.txt` holds what the game showed (2026-12-09, run again 2026-12-10). |
| `heroes.ow` | Hero health readings, from `heroes.ovr` (Phase II, S4): `Max Health` and the health, armour and shield pools of every hero, for the simulator's hero data. Nothing passes or fails; see [Hero health readings](#hero-health-readings-heroesow). `heroes-observed.txt` holds the lines (build 2.26.0.0, 2026-12-09, 55 heroes). |
| `render.ow` | Text rendering readings V1 to V22, from `render.ovr` (Phase II, D2): how the game writes arrays, vectors, Null and input bindings into a Custom String, and what `Count Of`, `First Of`, `Value In Array`, `And`, `Or`, `If-Then-Else`, `String Split`, `String Replace`, `String Slice` and `Mapped Array` do with values they were not made for. Nothing passes or fails; see [Text rendering readings](#text-rendering-readings-renderow). |
| `widths.ow`, `widths/` | Font width readings, from `widths.ovr` written by `widths/gen.py` (Phase II D4): 368 characters drawn in magenta over 13 pages, for OverPy's width functions. Read on 2026-12-11: `widths/observed/widths.tsv`. See [Font width readings](#font-width-readings-widthsow). |
| `compressed.ow` | Compressed-array checks K1 to K16, from `compressed.opy` (Phase II D4): OverRust's own encoding of `compressed([...])` decoded in game and compared, value by value, with the same array written plainly. Each row shows PASS or FAIL. See [Compressed-array checks](#compressed-array-checks-compressedow). Read 2026-12-11 (rerun, rows in three rules): K1 to K16 all PASS (`compressed-observed.txt`). |
| `rulesize/` | Rule-size probes (Phase III), written by `rulesize/gen.py`: `r1` to `r14` (number-heavy shapes), `k-*` (one kind each, two sizes; read 2026-12-12), `k2-*` (narrower: global reads, player reads, bare subroutine names; not read) and `points/`, the large pastes the model was fitted to. Each holds one big rule that does nothing. See [Rule-size readings](#rule-size-readings-rulesize) and `rulesize/README.md`. |
| `nulls.ow` | Null readings U1 to U14, from `nulls.ovr` (Phase II, B2): for players, the handle types, heroes, teams, buttons, colours, vectors, the map, the mode and texts, whether the game's `==` calls a value equal to Null (and to 0), and whether a bot that left and a destroyed effect read as Null. Decides which types `Option<T>` may hold. Nothing passes or fails; see [Null readings](#null-readings-nullsow). |
| `nesting.ow`, `nesting/` | Nesting checks N1 to N8, from `nesting.ovr` (2026-12-09): an array operation inside the closure of another, as the compiler now writes it (the inner value computed first into a temporary), and 38 probes of the game's exact rule in `nesting/`, one paste each, written by `nesting/gen.py`. Start `nesting.ow` and read the eight rows after about 5 seconds; see [Nesting checks](#nesting-checks-nestingow-and-probes-nesting). `nesting/observed.txt` holds what the game showed (2026-12-10: the fix passes, every probe with a nest is refused). |
| `translations.ow`, `translations/` | Per-player translation rows L1 to L7, from `translations.ovr` compiled with `--per-player-language` and the 12 tables in `translations/` (Phase II C4): each `tr!` is chosen from the viewer's game strings. Read 2026-12-11 in one client, in English then French (`translations-observed.txt`); L3 passed on one English client (2026-12-11); two clients at once are still to read. Read it in each client, ideally two clients in different text languages in one lobby; see [Per-player translation readings](#per-player-translation-readings-translationsow). |
| `locale/` | Locale probes (Phase II C1): every catalog element, one per rule, in seven pastes for one mode, to copy back out in each text language. Steps in [`locale/README.md`](locale/README.md). |
| `recursion-spill.ow`, `struct-arrays.ow` | Self-checking programs compiled from `crates/overrust-compiler/tests/behaviour/recursion_spill.ovr` (A3: recursion that saves values on a stack, per player and waiting too) and `struct_arrays.ovr` (A4: methods on arrays of structs, through `Current Array Element` in `Mapped Array`, and `find`, `min_by`, `max_by`, `sum` and `sum_by` on them and on plain arrays). Paste each, start it, and after about 3 seconds a message reads `DONE ok`; anything else (`FAIL ...`, `DONE bad`) is a failure: note the message. |
| `omit-end.ow` | Separate check A7, from `omit-end.ovr`. Passed in game; kept to re-check after game updates. |
| `alpha.ow` | Alpha checks Q1 to Q5, written by hand because the compiler never emits these forms: a stray `End`, a call to a subroutine with no rule, `Abort` inside a subroutine, what a never-set variable equals and shows, and names in lower case. Start it and read the seven rows after 3 seconds. |
| `events.ow` | Event checks T1 to T18, from `events.ovr`: what `overrust test`'s world assumes about damage, healing, death credit, bots joining and leaving, buttons, heroes and scores. Run on 2026-12-01 with an Interact start: 12 rows passed, and the simulator or the row changed for the other four (T3, T5, T9, T14); see [Event checks](#event-checks-eventsow). |
| `events-observed.txt` | What the game showed for `events.ow`. |
| `calls.ow` | Call checks C1 to C6, from `calls.ovr` (v0.3): what subroutine parameters, results and recursion assume. All passed on 2026-12-01, and C6 reached 1,001 levels; see [Call checks](#call-checks-callsow). |
| `calls-observed.txt` | What the game showed for `calls.ow`. |
| `limits.ow` | Limit checks L1 to L6, from `limits.ovr` (v0.4): the text and array limits and the counts the static analysis and `overrust test` rely on. Passed on 2026-12-01: the game keeps 128 texts and 1,000 array elements; see [Limit checks](#limit-checks-limitsow). |
| `limits-observed.txt` | What the game showed for `limits.ow`. |
| `entities.ow` | Entity checks N1 to N6, from `entities.ovr` (Phase II, S6): what the simulator assumes about texts the game keeps re-evaluating, and how many effects, icons and beam effects the game keeps. Run 2026-12-09 (`entities-observed.txt`); see [Entity checks](#entity-checks-entitiesow). |
| `strings-numbers.ow` | Checks A15 to A17 (v0.6), written by hand; see [Checks A15 and A16](#checks-a15-and-a16-strings-of-128-characters-32-bit-numbers). |
| `hero-count.ow` | Check E1 (v0.6): an element count to read in the editor; see [Check E1](#check-e1-how-many-elements-hero-constants-count). |
| `overpy-settings.ow` | Lobby settings translated from OverPy (`tests/overpy/settings.opy`), with the soft hyphen OverPy writes in "Blizzard" (v0.6). |
| `hud-std.ow` | Checks G1 and G2 (v0.7: the `std::timer` and `std::hud` HUDs change on their own) and F1 (v0.4: how many times a `For` with a step of 0 runs), from `hud-std.ovr`. |
| `GUIDE.md` | Every check still open, v0.1.1 to v0.7, in one sitting, with a results sheet. |
| `load/` | Load harness v2 (v0.9): one paste per experiment in `load/calibration/` and `load/optimisations/`, written by `load/gen.py`; `load/probe.py` writes the diagnostic pastes. See [Server-load sitting](#server-load-sitting). |
| `v09.ow` | v0.9 behaviour checks A22, A24, A26 and A27, from `v09.ovr`. See [v0.9 checks](#v09-checks-v09ow). |
| `promo-o6.ow`, `promo-o7.ow`, `promo-o9.ow`, `promo-o9-escort.ow`, `promo-o9-deathmatch.ow` | v0.9 promotion audit of O6, O7 and O9, from `promo-*.ovr` via `gen-promo.py`. See [Promotion audit](#promotion-audit-promo-ow). |

A test keeps the `.ow` files in sync with their sources, so they are
always current.

## Everything in one sitting

**[GUIDE.md](GUIDE.md)** lists every check still open, in one sitting of
about 20 minutes, with which release each one blocks and a results sheet.
Every paste in it has a settings block, so each one imports through
**Settings** and replaces the one before.

Done on 2026-11-29 (results in `observed.txt` and `docs/STATUS.md`):
`verify.ow` (its earlier version), `lone-else.ow`, the calibration
`calibration/cal0.ow` … `cal5.ow` (it matched the cost model exactly) and
`runtime/runtime.ow` (too noisy to read most constructs; the v0.9 plan
replaces it). To paste `lone-else.ow` or a calibration file through
Settings, put the `settings { ... }` block of `verify.ow` in front of it:
the import button appears only for text with settings.

## Server-load sitting

The load harness v2 (`load/`) measures what constructs and v0.9's passes
cost on the game's own `Server Load Average`. It replaces the first,
too noisy run (`runtime/runtime.ow`, Server-load calibration below). You
paste, start, stand still and take screenshots; the mode does the rest,
including its bots.

Every experiment is a paste of its own, about four minutes: a baseline
block, the experiment's eight blocks, a second baseline block.

| # | Pastes | Time | What to record |
|---|---|---|---|
| 1 | `load/calibration/*.ow` (19) | about 4 minutes each | two screenshots at the end of each |
| 2 | `load/optimisations/*.ow` (9) | about 4 minutes each | two screenshots at the end of each |
| 3 | `v09.ow` | about 1 minute | one screenshot |
| 4 | Load sitting 2: `load/load2/*.ow` (16), then `calibration/P-reevaluation.ow`, `calibration/S12.ow`, `calibration/S13.ow` and `optimisations/O7.ow` again (20 pastes) | about 4 minutes each, about 80 minutes in all | two screenshots at the end of each |

Run them in any order, in as many sittings as suits you, on the same
game build if you can. A paste the game closes costs four minutes, not a
session: note it and go on with the next one. `python verify/load/gen.py
--list` prints each paste with its rule count and length.

Why one paste each: on 2026-12-01 the game closed both big pastes
("excessive Workshop script load"). A server's start-up load grows with
the number of rules, even rules that never fire: 300 rules ran (start-up
peak 255), 600 and 900 were closed in hero select. `gen.py` refuses a
paste of more than 200 rules, and the two experiments with two rules per
repetition are capped at 90 repetitions.

### Steps

1. Paste the file like `verify.ow` (Settings, clipboard icon) and start.
   The paste pins the map to **Workshop Expanse** (flat and empty) in
   Skirmish. The `enabled maps` setting is not yet verified in game: if
   the paste is refused, or the game starts on another map, note it; a
   wrong setting makes the paste fail visibly, it does not change a
   result silently.
2. Pick **Soldier: 76**. The mode forces the host to Soldier: 76 after the
   countdown anyway, so every session runs the same hero. The bots are
   Ana and Zenyatta.
3. Walk out of the spawn room onto open ground and stand still. A 10
   second count starts when you have spawned outside the spawn room (in
   Skirmish the game may count you as outside already, so walk out during
   the count; the count is not measured). Do not move, shoot or use
   abilities until the first line says **done**. Looking around is fine.
   Note the map, the hero and the server region with the results.
4. Up to four bots appear about 5 m away, change team, hero or number
   between blocks, and leave. They cannot die and do nothing.
5. Everything is in the left column, in small text, below the game's
   own banners. The first line shows the experiment (`P:raycast (1 of
   1)`) and the block (`block 3 of 8: B`); the second the seconds left
   in the block and the minutes left, and the current load; the fourth
   the highest load seen (peak and average, and the start-up peak before
   the count). The baseline and experiment lines follow.
6. When the first line says **done**, take a screenshot. Press
   **Interact** once (the lines switch to the spread view: max - min of
   each block's samples) and take a second screenshot.

The experiment has one line:

```
P:raycast n=160 | 23.4 30.2 31 25.1 | 24 29.9 30.5 24.7 | d 6
```

`n=` is how many times the construct runs per tick. The eight numbers are
the block means in the order A B B A A B B A (A without the construct or
before the pass, B with it or after it); `-` is a block not run yet; `d`
is B - A so far. The `baseline` line is the harness alone, at the start
and at the end. `A20` shows four counts per block instead of means (see
below).

A block is **disturbed** when, during it, you moved, jumped, shot or used
an ability; you opened a menu, the scoreboard or the chat; a message,
notification or another window took focus; or the game froze or
stuttered visibly. Note the experiment and the block number from the first
line (`block 3 of 8`) when it happens, before you see the numbers, and
write that block as `x` in the results: its pair is left out. Nothing
else is a reason to leave a block out: a block that only looks unusual
afterwards stays in. A line in red that says
**STOPPED** means the load passed 180 and the harness stopped that
experiment before the server could; the rest of the session goes on.
The guard only catches a load that rises gradually: the game closes a
server on work inside single ticks (a burst of `Nearest Walkable
Position`, O7's re-issues every tick), which starves every rule, the
guard included. Such constructs are kept small in `experiments.py`
instead (see `docs/qualification/v0.9.0.md`, "Load harness fixed, and
measured").

If the game closes the server anyway, keep the last screenshot (the
highest-load line says how far the load went), note the paste and go on
with the next one. Run a closed paste again later; a paste closed twice
is reported as not measured. Transcribe each paste's screenshots into a
file of its own and give `decode.py` all of them (see below).
`--session calibration --only ID,ID -o part.ow` still writes one paste
of a few experiments, within the rule budget.

### What is measured

Calibration (`calibration/`): each `P:` line prices one construct, B
with it and A without it, in the same loop. Workloads are sized so that
each difference is about ten times the noise of the first run.

| Id | Measures |
|---|---|
| `P:action`, `P:value`, `P:custom_string`, `P:call_subroutine`, `P:start_rule`, `P:raycast`, `P:array_element` | the construct, repeated `n` times a tick |
| `P:entity_pair` | creating and destroying a HUD text (the pair) |
| `P:condition_check` | a rule instance checking one condition that reads `Total Time Elapsed`, for bots moved into team 1 |
| `X:team` | the same bots moved between teams with nothing else: subtracted from `P:condition_check` |
| `P:condition_value` | values inside a condition read every tick |
| `A18` | 100 rules on a global that never changes: does their condition cost anything? |
| `A19s`, `A19n` | the same with the global written every tick, with the same value and with a new one |
| `A20` | a bot jumps 3 m left and right; true rises, then the rises seen by a condition on `Position Of`, on `Update Every Frame(Position Of)` and on a raycast |
| `S12`, `S13`, `S14` | the first run's stages again as pairs: a condition gate, four bots, 200 Ana rule instances |

Optimisations (`optimisations/`): each `O` line is the exact before (A)
and after (B) form of a v0.9 pass, so a negative `d` is a saving: O2
`And` order, O3 hero condition into the event filter (corrected by
`X:team`), O4 `Each Player` rule into one global rule, O6 a `For` loop
into `Count Of(Filtered Array)`, O7 re-issued `Start Scaling Player` and
`Start Accelerating`, O8 constant arguments re-evaluated by in-world
texts, O9 `All Living Players`, O10 `Disable Inspector Recording`.

`python verify/load/gen.py --list` prints every experiment with its size
and expected difference.

### From screenshots to prices

Write the lines into a text file exactly as they appear, one per line:
the id and `n=`, two groups of four numbers between `|`, and `d` with
its number (`-` for a block not run, `x` for a block you marked
disturbed). Then the second screenshot's lines (the spread view) after
its baseline line. Add `date:`, `source:`, `map:`, `hero:` and
`region:` lines. Then:

```
python verify/load/decode.py results.txt --markdown report.md --prices prices.toml \
    --date 2026-12-01 --source "game build, Workshop Expanse, Soldier: 76, region"
```

Reading is strict: a letter O in a number, a comma decimal, a group
without four entries, an unknown or repeated id, or an id without
numbers stops it with the line number. The screen's `d` is a checksum:
a line whose numbers disagree with it is reported as a likely typo. It
prints back what it read, to compare with the screenshot. `--date` and
`--source` are required with `--prices`.

A session cut short and resumed is several files: `decode.py first.txt
rest.txt`. The experiment it stopped in shows on both screenshots:
delete the incomplete line (decode.py refuses two different lines for
one experiment). The report says which file each experiment came from.
Decode the calibration and optimisations sessions separately.

For each experiment it reports B - A with a 95% t-interval over the
four A/B pairs: the s.d. of the pair differences is pooled within a
noise group (the experiments that create bots: `X:team`,
`P:condition_check`, S13, S14, O3, O4, O7, O9; and the rest, O8's
in-world texts included, since they have no bots), never from fewer
than 6 residuals. Each experiment's own s.d. gives a second interval
(df 3); an experiment whose own s.d. is over twice the pool's is flagged
noisy and gets the wider interval. A18, A19s, A19n, S12 to S14 and O2
to O10 are one family of hypotheses: their p-values are adjusted by
Holm-Bonferroni, the verdicts use the adjusted result, and a null result
gives the smallest effect the session could have detected. The `P:`
prices are estimates with plain 95% intervals.

**When a pass may go on by default.** A pass is considered for the
default only when its saving is significant after the Holm adjustment
*and* the saving is seen again in a second session (another day, the
same paste). One session is never enough. It also needs every
transformation checked in game (the promotion audit below). O6 and O9
passed both and are defaults since v0.9; their savings are those of
the synthetic experiments, not of a real mode.

Prices are given as the cost model counts them: a surcharge class
(custom_string, raycast, ...) over the generic actions and values it
also counts. Each `P:` experiment's B adds such generic work over A (a
raycast adds five values: the call and four arguments over A's one
value), as the simulator counts it (`extra` in `experiments.py`), and
decode.py takes the `P:action` and `P:value` prices of that work off,
with the combined interval. Without that, the cost model would count
those values twice.

The prices file gives each construct's load per 1000 a second; `overrust
cost --prices` is to read it. It also records the noise (the spread of
one block mean of the experiments without bots) and the baseline drift,
and `gen.py --prices prices.toml` sizes the next session from it: a
price whose interval includes 0 gets more repetitions next time. A
prices file is only ever written from a real session.
`decode.py --compare old.toml new.toml` compares two prices files key
by key, with the combined interval of each difference, and flags the
ones that disagree.

The spread view (the second screenshot) is used by one rule fixed in
advance: a block whose spread is over 3 times the session's median
spread is flagged next to your `x` blocks in the report, and kept.

The Inspector holds the raw arrays at the end (`bm` means, `bs`
spreads, `bf` the settle diagnostic: per block, the first kept sample
minus the mean of the others; `lg` and `lt` the schedule as it ran):
the harness keeps recording off during the session, because recording
costs load. Every block runs its kind's setup (bots replaced, texts
re-created), also when the kind does not change, so A and B blocks pay
the same switching cost.

### Real programs (`wrap.py`)

`python verify/load/wrap.py PROGRAM.ow -o OUT.ow --label A` adds the
sampler alone to any mode, in variables the mode does not use. Wrap the
build without a pass as A and with it as B, paste them in the order A B
B A A B B A (at least 8 pastes) with the same bots and map, and give the
top lines in that order to `decode.py --wrap`. Each paste is a new
server, so the noise between pastes includes server-to-server variation:
expect the result to be inconclusive unless the saving is large. Corpus
programs are never committed. `--tag` and `--bots` name a series and add dummy
bots; `load/const-tables/` uses them for the const-tables A/B (plan in
its README).

## v0.9 checks (`v09.ow`)

Paste and start it, step out of the spawn room onto ground with open sky
above, press **Interact** and stand still about 40 seconds. Bots appear,
change hero, grow and die, and you are lifted twice (A24c).
The top line shows `N passed  N failed`, a report code and the stage;
stage 99 means it finished. Send a screenshot with every row, both
sides.

| Row | The pass needs |
|---|---|
| A22a | a rule filtered by hero starts when a bot changes to that hero, as the same rule with a `Hero Of` condition does |
| A22b | with `Wait` and `Loop If Condition Is True`, both forms stop when the bot changes hero and start again when it changes back |
| A22c | a rule in an endless loop goes on, or stops, alike in both forms when the hero changes |
| A24a | (INFO) whether `Set Status` re-issued with a duration restarts it. True: O7 keeps such re-issues |
| A24b | `Start Scaling Player` re-issued every tick gives the same size as issued once (eye height; also look at the two bots) |
| A24c | `Start Accelerating` re-issued every tick gives the same speed and distance as issued once. Measured on the host, lifted upwards twice for half a second (once, then every tick): dummy bots barely move under it |
| A26a | `All Living Players(t)` is `Filtered Array(All Players(t), Is Alive)`: same players, same order, while bots die |
| A26b | the same for `All Dead Players` and `Is Dead` |
| A26c | the same for `All Players On Objective`; Skirmish has no objective, so it is exercised only if its detail counts a sample |
| A26d | the same for `All Players Not On Objective` and `Not(Is On Objective)`, dead players included |
| A26e | `Players On Hero(Zenyatta, t)` is the filter on `Hero Of`: same members and order, with an Ana among the Zenyattas and a dead Zenyatta |
| A27 | appending Null to an array adds an element, as `Mapped Array` keeps a Null element (O6) |

A FAIL means the pass must not apply in that case. The simulator does
not model hero changes of filtered rules, speed or size, so these rows
come from the game alone.

## Promotion audit (`promo-*.ow`)

Built by `python verify/gen-promo.py --exe PATH` (`--check` fails if a
paste is out of date). Regenerated 2026-12-11 for Phase II's final qualification: `promo-o7.ow`
and the three `promo-o9` pastes changed only in the letter case of names
(`Number Of Living Players`, `Replace existing throttle`), which the
compiler now writes as the game's own text does; nothing else changed, so
the in-game results stand. Since `living-players` and `loop-builtins` are
defaults, `gen-promo.py` compiles with
`--no-opt=living-players,loop-builtins`, so each paste still compares
the loop or filter with its built-in, as it did in game. Each shows `N passed  N failed`, a code and the
stage; stage 99 means it finished. Send a screenshot of every row.

| Paste | Mode | What to do | Checks |
|---|---|---|---|
| `promo-o6.ow` | Skirmish | step out of the spawn room, press **Interact**, stand still about 20 s | O6: each loop shape equals its built-in (duplicates, order, empty arrays, vectors, Booleans, players dead or gone); E9, the first tick; RAW rows for Workshop input: `If` and `Filtered Array` agree on truth, and a `For` variable ends at its stop value |
| `promo-o7.ow` | Skirmish | step out, press **Interact**, stand still about 90 s; take a screenshot at each `SCREENSHOT NOW` row | O7: each state action issued twice and stopped once against once and stopped once, on two bots or the host. The barrier and outline rows are judged from the screenshots |
| `promo-o9.ow`, `-escort`, `-deathmatch` | Control, Escort, Deathmatch | pick a hero and stand still about 2 minutes | O9: the five lists and four counts against their filters ten times a second, with bots on the objective, and in the tick of create, kill, resurrect, forced hero and destroy. Escort adds O7's `Start Forcing Spawn Room`. In Deathmatch, row 3 fails by design (no objective) |

## Limit checks (`limits.ow`)

Paste and start it as `verify.ow` (steps below) and wait about 20
seconds; you need not move. An Ana bot joins the other team for a moment
and leaves. The top line shows `N passed  N failed`, a report code and
the stage; stage 99 means it finished. Send a screenshot with every row,
both sides of the screen. Each row measures a difference, so the report's
own texts do not count.

| Row | The simulator predicts |
|---|---|
| L1 | (INFO) how many HUD texts exist after creating 200, and how many of the 200 creations got a new id. The game kept 128, with 128 new ids, on 2026-12-01; the analysis (W0606, W0651) and the simulator use 128 |
| L2 | `Text Count` goes up by one for each of a HUD text, an in-world text, a progress bar HUD text and a progress bar in-world text: 1, 2, 3, 4 |
| L3 | `Entity Count` goes up for an effect, a beam effect and an icon, not for a HUD text: 1, 2, 3, 3 |
| L4 | (INFO) how many elements an array keeps of 1,100 appended. The game kept 1,000 on 2026-12-01; the analysis (W0607, W0652) and the simulator use 1,000 |
| L5 | a looping rule of a dummy bot stops when the bot leaves: its counter stays the same afterwards |
| L6 | a HUD text only a bot sees stays after the bot leaves: 1 before, 1 after |

L1 and L4 decide the limits the warnings use: a different number goes
into `analysis` (TEXT_LIMIT, ARRAY_LIMIT) and the simulator. A FAIL in L2
or L3 means `text_count()` or `entity_count()` in tests counts the wrong
kinds. A FAIL in L5 would mean a leaving player's rules go on, and W0610
should report the event player too. A FAIL in L6 means the game removes
such texts, which W0605 would then over-report for bots.

## Entity checks (`entities.ow`)

Paste and start it as `verify.ow` (steps below) and wait about 30
seconds; walk a few steps out of the spawn room as soon as you are in
(on 2026-12-11 two runs standing in it never showed N2: the damage did
not register). An Ana bot joins the other team, takes 30
damage from you and leaves. Rows N1 to N3 are watched, not read by a
rule: what a text the game keeps re-evaluating shows is not visible to
the rules. Note what each shows while it runs, then send a screenshot
with the INFO rows on the right; stage 99 means it finished.

| Row | The simulator assumes (`entity.reevaluation`, `entity.cap`) |
|---|---|
| N1 | a text whose string is re-evaluated shows the current time on every tick; the same text with `None` keeps the time it was made with |
| N2 | a text made by a player-event rule (the bot took damage) re-evaluates in that rule's context: it shows the bot's name and keeps the event's values, so the damage still reads 30 on later ticks (the game, 2026-12-11; the simulator said 0 before) |
| N3 | a text made by the bot's own rule goes with the bot (the game, 2026-12-09; L6: a text made by another rule stays) |
| N4 | (INFO) how many effects exist after creating 200, and how many of the 200 creations got a new `Last Created Entity`. The game (2026-12-09) and the simulator: 128 and 129 (the refused creations leave it Null, one change) |
| N5 | (INFO) the same for icons |
| N6 | (INFO) the same for beam effects |

N1 fixes whether the `reevaluation` work class exists at all: a FAIL
(both stay) would mean the game re-evaluates less often than every
tick. N2's damage settled which context re-evaluation uses: it showed
30 after a second (2026-12-11), so the simulator keeps the event's values. N3 FAIL
means a leaving player's entities stop (the game did: the simulator now
removes them). N4 to N6 gave `entities.rs` its effect, icon and beam
limit (`limit_check`): 128 each (that the three share it is taken, not
checked: `entity.cap`), and the simulator
refuses creations past it, as it does for texts. How much re-evaluation costs is the load harness's
question (S7), not these rows'.

## Numeric checks (`numerics.ow`)

Paste and start it as `audit.ow` and wait about 5 seconds; you need not
move. Each row states what the simulator predicts, and the detail line
shows the game's numbers next to the prediction in brackets. A row that
passes moves its fidelity-ledger entry (`docs/fidelity.md`) from Unknown
to Measured; a row that fails means the simulator changes to what the
detail line shows. Send a screenshot with every row.

| Row | Ledger entry | The simulator predicts |
|---|---|---|
| N1 | `num.modulo-negative-divisor` | `7 % -3` is 1 and `-7 % -3` is -1: the sign of the dividend, as check I1 measured for `-7 % 3` |
| N2 | `num.zero-to-zero` | `0 ^ 0` is 0 (the game, 2026-12-09; the simulator said 1 before) |
| N3 | `num.trig-domain` | `Arcsine In Degrees(2)` is 90 and `Arccosine In Degrees(-2)` is 180: the argument is clamped to [-1, 1] |
| N4 | `num.overflow` | `3e38 * 10`, past the largest 32-bit number, is 0 |
| N5 | `num.subnormal` | `1e-20 * 1e-20` (1e-40, below the smallest normal 32-bit number) is flushed to 0: times 1e40 it stays 0 (the game, 2026-12-09) |
| N6 | `num.eq-tolerance` | `1 != 1.00001` is False, and `Vector(1, 0, 0) == Vector(1.00001, 0, 0)` is True: the band check A16 found applies to `!=` and to each component |
| N7 | `num.eq-tolerance` | `Array Contains`, `Index Of Array Value` and `Remove From Array` find 1 in `[1.00001, 2]` |
| N8 | `num.order-tolerance` | `1 < 1.00001` is False and `1 >= 1.00001` True: ordered comparisons take two numbers within the `==` band as equal (the game, 2026-12-09; `<=` and `>` are taken the same way, not checked) |
| N9 | `num.coercion` | `Absolute Value` of `Vector(-3, 4, 0)`, through a variable, is 5: the length (the game, 2026-12-09; the vector literal in place of a number was refused on import) |
| N10 | (none) | `Round To Integer(-2.5, Up)` is -2, `Down` -3, and `To Nearest` of 2.4999 is 2 |
| N11 | (none) | `-7 / 0` is 0, as check A5 measured for a positive dividend |
| N12 | `array.negative-index`, `array.fractional-index` | element -1 of an array is 0 (null), and element 1.5 is element 2: a fractional index rounds to the nearest (the game, 2026-12-09) |
| N13 | `array.set-past-end` | setting element 3 of a 1-element array pads elements 1 and 2 with 0 |

The inputs are multiplied by a global set at run time, so the compiler
folds none of them: these are the game's run-time answers, which the
compiler's constant folding must also give (`tests/fold_exact.rs`).

## Geometry checks (`geometry.ow`)

Paste and start it as `audit.ow`, alone (row G7 needs the other team
empty), and wait about 5 seconds after you have spawned; you need not move, but row G6 kills you once and brings you back. Each row states
what the simulator predicts; the detail line shows the game's answer
with the prediction in brackets. Send a screenshot with every row.

| Row | Ledger entry | The simulator predicts |
|---|---|---|
| G1 | `geom.zero-vector` | `Angle Between Vectors(Vector(0, 0, 0), Forward)` is 90: both vectors normalized, the zero vector staying zero, so the cosine is 0 |
| G2 | `geom.half-turn` | `Angle Difference(0, 180)` and `Angle Difference(0, -180)` are both 180: a half turn is +180 |
| G3 | (documented) | `Angle Between Vectors(Left, 2 * Forward)` is 90, `Angle Difference(350, 10)` is 20 and `Angle Difference(10, 350)` is -20: what the documentation says, expected to pass |
| G4 | `world.nearest-player` | `Closest Player To` where the host stands is the host: a baseline for G6 |
| G5 | `world.within-radius` | `Players Within Radius` around a point 3 m from the host, of radius the `Distance Between` the two, does not contain the host: a player exactly at the radius does not count (the game, 2026-12-09). The controls, 0.01 more (True) and 0.01 less (False), show that the game measures to the point `Position Of` gives. Within float noise of the radius the simulator records the choice |
| G6 | `world.nearest-player`, `world.within-radius` | killed, and still dead when it reads (part of the row), the host is still the closest player to where they fell and within 1 of it: dead players count |
| G7 | `world.nearest-player` | the closest player of the other team, empty while the host plays alone, is null |
| G8 | (INFO) | `Horizontal Angle From Direction` of forward, left and backward: which direction is 0 and which way the angle grows |
| G9 | (INFO) | `Vertical Angle From Direction` of up, down and forward-and-up: which sign looking up takes |
| G10 | (INFO) | `Direction From Angles` of (0, 0), (90, 0) and (0, 45): the same conventions read the other way |

The simulator computes these values from the Workshop documentation
(workshop.codes wiki): `Angle Between Vectors` in degrees, of vectors
that need not be normalized; `Angle Difference` wrapped to within 180
either way, positive if the second angle is greater; the closest or
farthest player, and the players within a radius, optionally of a team.
These rows ask what the documentation does not say. One open point has
no row, because one player cannot stage it: which player a tie goes to
(the simulator takes the first in player order). A run that relies on
any of them records it. Rows G8 to G10 predict nothing: the simulator
does not compute the three angle values (they stay oracle values,
`oracle:horizontal_angle_from_direction` and the others), because the
documentation gives no zero direction for the horizontal angle and its
articles disagree on the vertical sign. Their readings decide the
conventions, so the values can be computed. The simulator's test of this paste
(`tests/geometry_mode.rs`) plays it with the host alone, as here.

## Array checks (`arrays.ow`)

Paste and start it as `audit.ow` and wait about 10 seconds; you need not
move. Each row states what the simulator predicts; the detail line shows
the game's numbers with the prediction in brackets. Send a screenshot
with every row.

| Row | Ledger entry or feature | The simulator predicts |
|---|---|---|
| R1 | A3 (re-entrant calls) | 330 frames of 3 numbers appended (990 elements), then each read back by index from the top and sliced off: all 330 intact, the stack empty |
| R2 | `array.nested-cap` | 400 rows of 3 numbers (1,200 numbers) are all kept: the limit of 1,000 elements counts rows |
| R3 | `array.nested-cap` | the last row, read by index and sliced off, comes back whole |
| R4 | `array.compare-arrays` | `Index Of Array Value` and `Array Contains` find `[5, 6]` in `[[1, 2], [5, 6], [7]]` at index 1 |
| R5 | `array.slice-bounds` | `Array Slice(a, -1, 2)` has 1 element (the part of [-1, 1) inside the array), `Array Slice(a, 2, 10)` 2, and `Array Slice(a, 1.5, 1)` starts at element 2, the start rounded as an index is (the game, 2026-12-09) |
| R6 | `array.index-non-array` | `Value In Array` of the number 0 gives 0 at indices 0 and 1 (0 is the empty array); of 7 gives 7 at index 0 and 0 at index 1 (7 is the array `{7}`) |
| R7 | `array.index-non-array`, `array.set-past-end` | a write of 5 at index 2 of a variable holding 0 leaves the array `{0, 0, 5}` |

A FAIL in R1 means A3's spill stack is wrong in game: re-entrant calls
must be refused (E0464) until it is fixed. R2 and R3 decide whether A3
may save array values (it refuses them until both pass). R4 and R5 move
their ledger entries to Measured, or change the simulator. R6 and R7
decide whether packed structs (A5) may leave a variable unwritten until
its first field write: until both pass, A5 writes every packed variable
whole first.

## Scheduling checks (`schedule.ow`)

Paste and start it as `audit.ow` and wait about 5 seconds; you need not
move. Each row states what the simulator predicts; the detail line shows
the game's order or counts with the prediction in brackets. Send a
screenshot with every row. The rows count the players, so a solo game
does.

| Row | Ledger entry | The simulator predicts |
|---|---|---|
| Q1 | `sched.join-tick` (was `sched.first-tick-order`; Session 1's `s1-init-order` measured that the global rules' first pass runs with no player present) | in the very first tick, three rules with no condition listed global, Each Player, global: both global rules run before the player rule, `1`, `2`, then `100` once per player (the players join after the global rules' first pass, in that tick or the next) |
| Q2 | none (was `sched.order-mixed`) | the same three rules, started later by one write their conditions read. In game the write came before the player joined (read 2027-01-01), so the row does not show their order in one tick |
| Q3 | none (was `sched.restart-event-rule`) | a `Player Joined Match` rule waiting with `Restart When True`: one start and one finish per player. In game its condition moved before the player joined (read 2027-01-01), so the row does not show whether the rule is restarted |

Run 2026-12-09, 2026-12-10 and 2027-01-01, with the same rows each time
(`schedule-observed.txt`). Q1 holds. Q2 and Q3 need a start that waits for a
player before they can tell anything; the order in one tick was read by
e35, e36 and e38.ow instead (`sched.order-mixed`).
[rule-order](rule-order/README.md) holds those readings and a reference model
of the order, which `tests/rule_order.rs` plays against the simulator.

## Packed struct checks (`packed.ow`)

Paste and start it as `audit.ow` and wait about 5 seconds; you need not
move. Each row states what the simulator predicts. Send a screenshot
with every row. P7 reads the host's player variables, so the host must
be in the game.

| Row | What it checks |
|---|---|
| P1 | a packed global reads its initialiser field by field |
| P2 | a packed global with no initialiser reads as zeros; then one field is written |
| P3 | a whole copy copies the value, not a reference |
| P4 | a literal assigned whole; `==` and `!=` compare field by field |
| P5 | a packed local keeps its fields across `wait(0.1)`, then is assigned whole |
| P6 | a struct field and a Vector field of a packed struct (elements 0 to 4); P6's detail shows the vector as the game prints it, `(1.00, 2.00, 3.00)` |
| P7 | the host's packed player variables, written whole by a player rule, a field changed, one copied to the other and the copy changed |

A FAIL in any row means packing (A5) must change before it is used.
Read P1 to P7 with R6 and R7 of `arrays.ow`, which decide whether a
packed variable may go unwritten until its first field write.

## Nesting checks (`nesting.ow`) and probes (`nesting/`)

On 2026-12-09 the game refused `struct-arrays.ow`: "Error: Cannot nest
more than 1 level for some of the values in this script." An array
function with a per-element argument (`Filtered Array`, `Mapped Array`,
`Sorted Array`, `Is True For Any`, `Is True For All`) stood inside that
argument of another. The compiler now moves such an inner value into a
temporary global before the statement; see
[phase2-nesting](../docs/qualification/phase2-nesting.md). Two things
remain to be shown in game.

Shown on 2026-12-10 (`nesting/observed.txt`): `nesting.ow` imports and
N1 to N8 pass, and `struct-arrays.ow` imports and reads `DONE ok`.
Every probe with an array function inside a per-element argument is
refused, at any depth and in any place, so the compiler's rule is the
game's; `c1` to `c3` import, so the array argument is free.

`nesting.ow` changed by one line on 2026-12-26, when `any`, `all` and `map`
that read only the first field of an array of structs began to run over that
field's array. It still passes every check in the simulator; the new text has
not been read in game.

**1. `nesting.ow`: the fix.** Compiled from `nesting.ovr`, which writes
eight array operations inside the closure of another. Paste and start it
as `packed.ow` and wait about 5 seconds. It must import, and rows N1 to
N8 must all read PASS. If the game refuses it, note the message and go
on to the probes.

| Row | What it checks |
|---|---|
| N1 | `any` inside `any` |
| N2 | `filter` inside `filter` |
| N3 | `max_by` inside `filter` |
| N4 | an array of structs searched inside a closure (what the game refused) |
| N5 | three deep |
| N6 | one inner value read twice in one closure |
| N7 | in an `if` and an `else if` condition |
| N8 | inside a mapping |

**2. `nesting/*.ow`: the game's exact rule.** The compiler cannot write
these, so `nesting/gen.py` does (`python verify/nesting/gen.py`; `--check`
tests that they are current). The game refuses a whole paste on its first
bad value, so each case is a paste of its own, each with a `settings`
block, so each replaces the one before. Paste one, and if the game
imports it, start it and read the line of text after about 2 seconds:
`probe <id>   reads <value>   expected <value>`. Record, for each id,
one of: refused (with the message), imported and the two values agree, or
imported and they differ. 38 pastes, about 30 seconds each.

| Ids | Nesting | Decides |
|---|---|---|
| `c0` to `c3` | none in a per-element argument: `c0` a plain value, `c1` and `c2` a function in the array argument of another, `c3` two side by side | `c0` the paste works; `c1` and `c2` whether the array argument is fine (believed, not proven) |
| `s1` to `s6` | one function inside the per-element argument of another, one pair per kind (filter, any, all, map, sort) | whether any one level in a per-element argument is refused, or only some kinds of pair |
| `s7` | the shape of the refused lines: `Sorted Array(Mapped Array(..))` inside `Is True For Any`, in an index | the refused shape itself, alone |
| `s8` to `s10` | the inner function in a branch, an index or arithmetic of the per-element argument | whether where it sits in the argument matters |
| `d1` to `d3` | two levels inside per-element arguments | whether depth 2 is refused when depth 1 is not |
| `a1`, `a2` | a nest (one inside a per-element argument) inside the array argument of a function | whether the array argument counts levels |
| `r1`, `r2` | the inner function's array argument reads the outer element or index | whether a nest that depends on the outer element is allowed (the compiler refuses it, E0535) |
| `t1` to `t11` | a value of another type where a type is expected, with no nesting: `t1` a Vector where a Number goes (refused on 2026-12-09, so it must be refused again), `t2` a Bool, `t3` an array, `t4` a String where a Number goes; `t5`, `t6` a Vector through `Multiply` or `Value In Array`, which the compiler types as `Any`; `t7` to `t9` a Number, a Bool, a Player where an array goes, `t10`, `t11` a Number as an `If` and a `While` condition (extrapolated from `render.ow`) | which pairs the game refuses: the compiler moves a pair nobody has pasted into a variable first (E0536) |
| `p1` to `p6` | in a rule condition, `If`, `Else If`, `While`, `Wait Until` condition, and in a HUD text | where a nest can stand, for the places the compiler cannot put a temporary before |

Read the results in this order. Paste `c0` first: if it does not
import, the probes are wrong (send the message). Then `c1` and `c2`:
no paste the game has imported has a function in the array argument of
another (only `struct-arrays.ow` does, and it was refused), so the belief
that it is fine is not proven. If `c1` is refused, the compiler's change
is not enough, because every `max_by`, `find` and `sort_by` is
`Sorted Array(Mapped Array(..), ..)`; say so first. N4 of `nesting.ow`
is the only row with one, so a refusal of `nesting.ow` is ambiguous until
`c1` is read. If `s1` imports, a nest of one level
is allowed and the rule is narrower than the compiler assumes (see which
of `s2` to `s10`, `d1` to `d3` are refused). If `s1` is refused and `a1`
imports, only the per-element argument counts. If `r1` and `r2` import,
a nest that reads the outer element can be written, and E0535 for it may
be lifted. Put the results in `nesting/observed.txt`, one line per id.

## Constant table checks (`const-tables.ow`)

Paste and start it as `audit.ow` and wait about 3 seconds; you need not
move. Each row states what the simulator predicts. Send a screenshot
with every row. T3 and T7 read the host's rules, so the host must be in
the game.

| Row | What it checks |
|---|---|
| T1 | a global's initialiser reads the whole table (`copy = PRICES`) |
| T2 | a global rule's first pass, before any player, reads a table in a lambda |
| T3 | the host's `joined` rule reads a table |
| T4 | actions read a table by index |
| T5 | a lambda and `Array Contains` read a table |
| T6 | a table of strings, by index and by `Index Of Array Value` |
| T7 | an Each Player rule's condition reads a table, from the first tick the host is present; a second rule with the reversed condition shows the table was never read unset (`early 0`) |

A FAIL in any row means `--experimental const-tables` must not be
promoted.

## Per-player translation readings (`translations.ow`)

**Read 2026-12-11, one client** (`translations-observed.txt`): in English
and then in French, L1, L2, L4 and L5 each named the client's language.
Two clients of different languages at once remain unread. L3 was not
seen on the first reading (it was drawn at the host's own eye; it now
stays 4 m in front of where the host looks); the follow-up check of
2026-12-11, in English, saw it (PASS). So `--per-player-language` stays
opt-in.
A French client does not offer the English paste for import: compile the
same program with `--workshop-language fr-FR` for it.

Before 2026-12-11: `--per-player-language` writes each `tr!` text as a choice
made from the viewer's text language, read from the lengths of the
game's own strings (`String Length(String("Defeat")) == 6` is en-US).
Row 2j measured those lengths in all 15 languages, one player at a time;
this paste checks the choice itself, and with several players.

Paste it, start it and read rows L1 to L7 on the left (L3 floats 4 m in
front of the host). Best: two clients in different text languages (for example
English and French) in one Invite Only lobby, each noting what they see;
otherwise run it once in English and once in one other language. Rows
L1 to L4 name the languages that see each table (`fr-FR`,
`es-ES/es-MX`); `as written` means no table was chosen.

| Row | What it shows | Expected |
|---|---|---|
| L1 | a HUD header, `tr!` in the HUD | the viewer's language (ko-KR: `en-US`) |
| L2 | the same with `Local Player` as an argument | the viewer's language, then their name |
| L3 | an in-world text above the host | the viewer's language |
| L4 | a Small Message to everyone, every 3 s | information: which language each viewer gets (not measured) |
| L5 | a text chosen once on the server, stored, then shown | information: which language the server chose in (not measured) |
| L6 | row 2j's D2, the four lengths, for reference | as in row 2j for the language |
| L7 | `Local Player` | the viewer's name |

If L1 to L3 show another language than the viewer's, or `as written` in
one of the 13 languages with a table, the choice is wrong for that
language: note it with L6. L4 and L5 decide whether `tr!` may be used
outside a HUD or in-world text.

## Hero health readings (`heroes.ow`)

Not a pass/fail mode. The paste forces the host to each hero in turn
(`All Heroes`, about 1.5 s each) and shows one line per hero: the hero,
`Max Health`, then `Max Health Of Type` for health, armour and shields,
read at full health once the hero is in play. Copy the lines into
`heroes-observed.txt` as `hero | max health | health | armour |
shields`, with the game version on the first comment line.

Until then the simulator gives every hero one 200-point pool and
records `world.hero-health` (unknown) wherever a program reads health;
the readings become its hero data (S4 in
`docs/design/simulator-fidelity.md`). `tests/heroes_paste.rs` checks
that the paste is the compiled source and that recorded lines are well
formed.

## Text rendering readings (`render.ow`)

Not a pass/fail mode. OverPy's `debug()`, `arrayToString` and
`buttonToString` compile to Workshop code that relies on how the game
writes values into a Custom String, and on elements given values they
were not made for. It was read on 2026-12-05 (`render-observed.txt`), and
OverRust's own versions of the three are built on it (D2 in
`docs/design/phase2.md`; see `debug.ow` below). Start the paste and, after about
2 seconds, 22 rows appear: V1 to V9 on the left, V10 to V16 on the right
and V17 to V22, evaluated for the viewer, below them (V17 to V19 on the left,
V20 to V22 on the right). Each has a title
saying what is computed and the game's result between `<` and `>`. Take
screenshots that show every row; nothing passes or fails.

| Rows | Show | Why |
|---|---|---|
| V1 to V5 | arrays (of 3 and 1 numbers, empty, nested), True, False, 3, 0.5 and Null as text | whether the game writes a whole array or only its first element (OverPy's output assumes the first and builds the list itself), and how other values read |
| V6 | `Up` and `First Of(Up)` as text | OverPy splits text on `First Of(Up)`, expecting `(0.00, 1.00, 0.00)` |
| V7, V10, V11 | `Count Of` and `First Of` of 7, of an empty array and of Null; `Value In Array` of `{1, 2, 3}` at 7 and at True, and of 7 at 0 | OverPy tests `Count Of` of a value to tell an array from a number, and reads past the end of an array inside a Custom String |
| V8 | a number or Null against `Empty Array` | how OverPy tells an empty array from 0 |
| V9 | `Or(3, 0)`, `Or(0, 5)`, `And(True, 5)`, `And(False, 5)` | OverPy uses their result as a value and as an index, not as True or False |
| V12 | `If-Then-Else` on `Count Of` and on `First Of` of an empty array | OverPy's conditions are numbers |
| V13, V14 | `String Split` on `First Of(Up)` (the count and the first two pieces), on `First Of(Null)` and on `Empty Array` | OverPy splits on all three |
| V15 | `String Replace` by `Empty Array`; `String Slice` from a negative start, for a length of 0 or less, and past the end | OverPy's list joining replaces by `Empty Array` and slices by computed bounds |
| V16 | six Custom Strings of three values nested | OverPy's lists nest six deep |
| V17 to V21 | `Input Binding String` of four buttons, in the viewer's HUD; its `String Length`, and that of seven copies after a backslash; `Mapped Array` over it; splitting a text that starts with the private-use character U+EC47 on `First Of(Null)`, and where the binding is in the pieces; the binding written into `{0}(0.00, 1.00, 0.00)[{0}]` and split on `First Of(Up)` | what `buttonToString` builds on, in the shape it builds |
| V22 | the viewer and the host as text | what `debug()` shows for a player |

Since D2 the simulator writes values into a Custom String as the game
did here (an array as its first element, a vector with two decimals),
splits and replaces by a vector or an array as by its text, holds an
empty array unequal to a number or Null, and gives an operand from `And`
and `Or` (ledger `text.array`, `text.vector`, `text.pattern`,
`compare.empty-array`, `logic.operand`); `tests/render_paste.rs` checks
V1 to V16 against the game's answers. It does not model `Input Binding
String` (a player's own bindings) or player names (V17 to V22). Not read here: the length
limit of a Custom String (check A15 passed at 128 characters) and the
layout `debug()` gives its text, which only looks different. `tests/render_paste.rs` checks that the paste is the
compiled source.

## Font width readings (`widths.ow`)

**Read on 2026-12-11** (game 2.26.0.0, 2560x1440, English; 13 shots in
`C:/OverRust-durable/evidence/sitting-2026-12-10/shots/2r-p*.png`, hashes in
`widths/observed/shots.sha256`). All 368 characters read: the table is
`widths/observed/widths.tsv`. What the readings showed:

* The HUD font draws every letter as a capital: `a` is as wide as `A`, `é` as
  `É`, and `ß` is drawn as `SS`, twice as wide as `S`.
* The Unicode spaces are exact fractions of the em: U+2002 a half, U+2009 a
  fifth, U+200A a sixteenth; U+3000 is one em; U+200B and the soft hyphen
  U+00AD draw nothing. The digits are all one width.
* The subheader font is the text font at 0.745 of its size (every width
  within 1.7 %), so one table serves both.
* The header font is another typeface (each row also sits on a plate):
  its spaces are 1.25 times the text font's, its glyphs anywhere from
  1.1 to 2.6 times. The table does not apply to it.
* The HUD columns are centred, not aligned left or right.

The first reading of the screenshots read 170 characters: rows of accented
capitals touch the row above. `analyse.py` now finds rows by their bars, and
takes a shot's page from its file name (`...p05.png`), checked against the
marker.

OverPy's `strVisualLength`,
`spacesForLength`, `spacesForString` and `createCasedProgressBarIwt` are
worked out when compiling, from the width of each character in the game's
font. OverRust works them out from the table read here, which the compiler
embeds (`docs/qualification/phase2-D4-widths.md`). This paste
draws each character in a row `| ` + the character repeated + ` |`, so
its width can be measured on a screenshot. Nothing passes or fails.

`widths.ovr` and `widths/layout.json` are written by `widths/gen.py`;
regenerate both with `python verify/widths/gen.py`, then
`overrust compile --no-opt=short-numbers verify/widths.ovr -o verify/widths.ow`.

**What to do.** Play in English, at the screen's native resolution and in
full screen, with the HUD scale at its default. Start the paste and wait
until you have spawned. The camera rises high above the map and looks
straight up, and the game's own HUD is hidden. The rows are magenta, in
two columns. The top line names the page (`page 1 of 13`). Take a
screenshot (`Print Screen`) of the whole screen, press **Interact** for
the next page, and repeat until all 13 pages are taken. Order doesn't
matter: the first row of each column has as many bars as the page number.
If clouds or the sun sit behind a column, move the mouse a little (the
camera doesn't move) or wait for the page to redraw, and take that page
again.

**Reading them.** `python verify/widths/analyse.py SHOTS... --out
verify/widths/observed` writes `widths.tsv` (each character's width in
1/512 of the font's em space, U+2003, the unit OverPy's width functions
use) and `report.json` (every page, anything that did not read, and how
the subheader and header fonts scale against the text font). A column
whose rows can't all be told apart is reported and left out, never
guessed. `python verify/widths/selftest.py` checks the analyser on
synthetic pages drawn with a known font.

| Pages | Font | Characters |
|---|---|---|
| 1 to 11 | HUD text | ASCII; Latin-1 and Latin Extended-A; the Unicode spaces U+2000 to U+200F, U+202F, U+205F, U+3000; the blank fillers U+3164, U+0E00, U+2800, U+115F, U+1160, U+FFA0; and samples of CJK, kana, Hangul, full-width Latin, Greek, Cyrillic, Hebrew, Arabic, Thai, arrows, shapes and punctuation |
| 12 | HUD subheader | 36 of them again, of every kind |
| 13 | HUD header | the same 36 |

Not measured: in-world text, other text languages' clients (a CJK client
may draw with another font), and pairs of different characters (kerning).
`tests/widths_paste.rs` checks that the paste is the compiled source and
that its rows match the layout.

## OverPy debugging helper checks (`debug.ow`)

**Read 2026-12-11** (`debug-observed.txt`): every row as predicted except
D9 and D10. D9 shows more than 128 characters before the screen edge cuts
it. D10 read `0` because the paste took Host Player a second after the
start, when it can still be Null; the paste now waits for the host, and
the follow-up check read the host's name (PASS). The game draws Primary
Fire's `[LMB]` as the mouse glyph (D11).

`debug.ow` is `debug.opy` (OverPy
source) as `overrust compile --no-opt=short-numbers` writes it: OverRust's `arrayToString`,
`buttonToString` and `debug`, built from the readings of `render.ow`.
Nothing passes or fails. Start the paste and wait about 2 seconds: rows
D1 to D11 appear in the middle of the screen (the game centres them), each with the simulator's prediction
between `<` and `>` in its title and the game's result after `game`
below it; on the left, three texts of `debug`: `three = [1, 2, 3]`,
`seven = 7` and `empty = []`. Take screenshots that show every row and
copy the results into `debug-observed.txt`, one line per row.

| Rows | Show | Why |
|---|---|---|
| D1 to D6 | `arrayToString` of `[1, 2, 3]`, an empty array, `[5]`, 7 and Null, `[[1, 2], [3]]`, and 1 to 14 | the list as the readings predict it; the empty array told from 0 by `== Empty Array` (V8 read only numbers and Null against it) |
| D7, D10 | of a vector, a text, True and the host, each in a variable | `Count Of` of these and their comparison with `Empty Array` are not measured: each should show as itself |
| D8 | of `sorted(...)`, computed once through `Mapped Array` | the result is an array of one text, shown as its element |
| D9 | twelve vectors, 240 characters | whether a Custom String longer than 128 characters is shown whole (check A15 measured the text of one, not what it shows) |
| D11 | `buttonToString` of Primary Fire, Jump, Crouch and Interact, for the viewer | `[[LMB]]`, `[SPACE]`, `[LCONTROL]`, `[F]` with the default PC bindings |
| left | `debug` of three variables | the one-line layout |

`tests/debug_paste.rs` checks that the paste is the compiled source and
that the simulator shows each prediction.

## Compressed-array checks (`compressed.ow`)

**Read 2026-12-11: K1 to K16 all PASS** (`compressed-observed.txt`; the
rerun of the three-rule paste imported and started cleanly, largest rule
43 KB). `compressed.ow` is `compressed.opy`
(OverPy source) as `overrust compile --no-opt=short-numbers` writes it. `compressed([...])` is
written as a Custom String of ASCII characters and decoded when the
program runs (`docs/qualification/phase2-D4-compressed.md`); the simulator
assumes the game keeps every character of that text and reads it one
character at a time (`text.punctuation`, measured by this paste).

The first run (2026-12-11) did not start: the import said the custom game
settings were too large, and Script Diagnostics gave the largest rule as
101 KB against the game's limit of under 98 KB (6,423 elements in all).
That was the one rule that held every row, 30,175 bytes of text. The rows
are now three rules run one after another (K1 to K8, K9 to K13, K14 to
K16), the largest 11,697 bytes, and a test keeps each under 15,000. The
game measures a rule's size in its own way, about 3.3 times its text here;
the compiler does not check it, so a very large `compressed` array (or any
very large rule) can still be refused by the game.

Start it and wait about 6 seconds, without moving: rows K1 to K7 appear on
the right, K8 to K16 on the left. Each shows `PASS` (green) or `FAIL`
(red), then the decoded array's `count` and its `second` value (K15: the
text's `length`). Take screenshots that show every row and copy the
results into `compressed-observed.txt`, one line per row. All sixteen
`PASS` settles the encoding; a `FAIL` in K1 to K5 names the class of
characters the game altered, and `compressed` is then refused for it.

| Rows | Decode | Why |
|---|---|---|
| K1 to K5 | numbers written with one class of the alphabet each: digits 1 to 9; `! ? . , : ;`; `' ( ) [ ]`; `* + - / = ^ _`; `# $ % & @ \| ~` and the backtick | which characters the game keeps in a Custom String and reads back one at a time |
| K6 to K8 | every character, then every pair of characters one after the other | that no pair is merged or read as one character |
| K9 to K12 | negatives and decimals, seven decimals, a range of over 16 million, vectors | the arithmetic of the decoder |
| K13, K14 | 300 numbers in several texts joined by `Append To Array`; 990 numbers near the array limit | long arrays |
| K15 | a text of 360 characters kept in a variable and split on 0 | not used by the encoding: whether several texts could be joined in one |
| K16 | 60 vectors of one character per coordinate | the case the review of 2026-12-11 found decoded wrongly, now fixed |

Each decoding runs where the array is written, and its whole cost falls in
one tick. Bastion's
`externalMain.opy`, the largest user of `compressed` in the corpus,
evaluates about 103,000 values more in its first tick (simulator, the
same at 20 and 60 seconds). Note whether the game shows a server-load
spike or stops a rule.

`tests/compressed_paste.rs` checks that the paste is the compiled source
and that the simulator shows sixteen `PASS`.

## Rule-size readings (`rulesize/`)

The game refuses a rule of 98 KB or more by its own measure (Script
Diagnostics: "size of largest rule"), with "CUSTOM GAME SETTINGS TOO
LARGE" on import. That figure is not the rule's text: `outline.ow`'s
largest rule is 29 KB of text and measured 72 KB in game (2026-12-12), and
the 30 KB "Rows" rule of `compressed.ow` measured 101 KB (2026-12-11).
`crates/overrust-workshop/src/rule_size.rs` estimates it per kind of
thing in the rule, fitted to 22 readings (the large pastes below and the
`k-*` probes read 2026-12-12), and the compiler warns (W0503) when 1.05
times the estimate reaches 98 KB. Two earlier models were refuted by the
readings. How to read the probes, the refusal and the reset trap (import
`k-empty.ow` after a refusal) are in [`rulesize/README.md`](rulesize/README.md);
the questions still open are question 9 in
[docs/design/phase3-work-packages.md](../docs/design/phase3-work-packages.md).

The large pastes (`rulesize/points/`; counts by `overrust stats`, the
game's own element count for the whole paste equal in every case):

| Point | Paste | Largest rule | Elements | Game |
|---|---|---|---|---|
| A | `a-verify-fdafb58.ow` (2713 elements) | OverRust verification | 2,611 | 78 KB |
| B | `b-outline-4506f20.ow` (3339) | OverRust outline verification | 2,654 | 72 KB |
| C | `c-compressed-a368301.ow` (6423) | Rows | 5,546 | 101 KB, refused |
| D | `d-compressed-split-739dd15.ow` (6443) | Rows 3 (Rows 1 to 3 are not told apart) | 2,631 | 43 KB |
| F | `f-debug-a368301.ow` (5029) | Lists | 4,843 | loaded, not read |
| G | `g-promo-o9-5bd6247-en-US.ow` (3,923; the sitting's paste read 3,924) | OverRust v0.9 promotion audit O9 | 3,553 | 95 KB, loaded |

`widths.ow` (point E) also loaded, without a reading. Run `python
verify/rulesize/gen.py --check` to see that the pastes are current; a test
(`crates/overrust-compiler/tests/rule_size.rs`) checks the points' counts
and the estimate against every reading.

## Null readings (`nulls.ow`)

Not a pass/fail mode. `Option<T>` (B2 in `docs/design/phase2.md`) is
the value or Null, so it is sound only for types none of whose values
the game's `==` calls equal to Null; numbers and booleans are out
already (check Q4: a never-set variable equals 0 and False). Start the
paste and wait about 4 seconds: U1 to U7 appear on the left and U8 to
U13 on the right; after 2 more seconds U14 appears on the left. Each row
says what it compares and shows the results between `<` and `>`. Take
screenshots that show every row.

| Rows | Show | Decides |
|---|---|---|
| U1, U2 | the host and a dummy bot, `== Null` and `== 0` | whether `Option<Player>` can hold a player |
| U3 to U7 | the ids of an effect, a HUD text, a damage and a healing modification, a damage and a heal over time, and a health pool, `== Null` and `== 0`, and two ids as text | whether `Option` can hold each handle type |
| U8 | how many heroes of `All Heroes` equal Null, and 0, of how many | `Option<Hero>` |
| U9 to U13 | the three teams, three buttons, three colours, `vector(0,0,0)` and `vector(1,0,0)`, the map and the mode, an empty and a non-empty text, `== Null` | `Option` of each |
| U14 | the bot after it left and the effect after it was destroyed: `== Null`, `== 0`, `Entity Exists` | what `Some(p)` reads as once `p` has left |

The simulator predicts `<False>` for everything but U14's bot (Null
after it leaves) and its non-existent effect; none of that is relied
on. `tests/nulls_paste.rs` checks that the paste is the compiled source.

## Call checks (`calls.ow`)

Paste and start it as `verify.ow` (steps below) and wait about 15
seconds; you need not move. The top line shows `N passed  N failed`, a
report code and the stage. Stage 98 means the five checks are done; the
mode then calls a subroutine 1,000 levels deep, and stage 99 means the
game let it finish. Send a screenshot with every row, both sides of the
screen.

| Row | The simulator predicts |
|---|---|
| C1 | a subroutine that waits 0.5 s holds up its caller for that long, and its result is there afterwards |
| C2 | `Abort` in a subroutine called by another subroutine returns to that one, which goes on |
| C3 | a subroutine can call itself 10 levels deep |
| C4 | and 50 levels deep |
| C5 | a second rule calling a waiting subroutine overwrites the first call's parameter: both calls read 2 |
| C6 | (INFO) how deep 1,000 nested calls got: the number on the right. The game reached 1,001 (2026-12-01); the simulator stops a program at 10,000 |

A FAIL in C1 to C4 means the calling convention is wrong in game for
that case, and the matching feature must be turned off until it is
fixed. A FAIL in C5 would mean the game keeps parameters per call, which
would make W0109 unnecessary.

## Event checks (`events.ow`)

Paste and start it as `verify.ow` (steps below), step out of the spawn
room, press Interact and stand still for about 30 seconds. It runs in
Team Deathmatch: Skirmish ignores the score actions (T14), and its spawn
room does not count as one for Is In Spawn Room. An Ana bot of the other team
appears next to you; the mode damages, heals, kills and resurrects it,
presses its buttons, forces it to Mercy, sets its score and finally
removes it. The top line shows `N passed  N failed`, a report code and
the stage; stage 99 means it finished. Send a screenshot of every row.

Each row states what the simulator's test world predicts. A FAIL row
means the simulator is wrong there and `overrust test` must change before
it relies on it; its grey detail line shows what the game did.

| Row | The simulator predicts |
|---|---|
| T1 | `Damage(bot, you, 30)` fires Took Damage for the bot: Event Damage 30, Attacker you, Victim the bot |
| T2 | the same Damage fires Dealt Damage for you, with the bot as Victim |
| T3 | `Heal(bot, you, 20)` fires both healing events with you as Healer; Event Healing is what was healed (at most what the bot was missing) |
| T4 | `Kill(bot, you)` fires Died with you as Attacker, and Final Blow and Elimination for you |
| T5 | `Kill(bot, null)` fires Died with the bot as Attacker and credits nobody (the game showed an Attacker that is not null) |
| T6 | lethal `Damage` fires Died with the damager as Attacker, and credits the damager |
| T7 | creating a bot fires Player Joined Match for it |
| T8 | destroying it fires Player Left Match, and Number Of Players drops by one |
| T9 | `Press Button(bot, Interact)` does not start a rule whose condition is Is Button Held |
| T10 | Is Button Held is true while holding a button and false after Stop Holding |
| T11 | after Start Forcing Player To Be Hero, Hero Of is that hero |
| T12 | (INFO) how long a damage event takes to reach the rules: the simulator says one tick |
| T13 | two damages in one tick start a rule that is busy with a `Wait` only once |
| T14 | the score actions set Score Of and Team Score |
| T15 | damage beyond the health left reports the health left as Event Damage |
| T16 | healing a player at full health fires no healing event |
| T17 | the same two damages run a rule with no `Wait` twice |
| T18 | right after `Create Dummy Bot`, Last Created Entity is the new bot (`world.bot-entity`; a FAIL keeps bots out of the profiling set and turns the bot world's handle back into a stand-in) |

## Alpha checks (`alpha.ow`)

What the simulator predicted, what the game showed on 2026-11-29, and
what each answer decided. `conformance.rs` now requires the simulator to
show exactly the game's rows.

| Row | Predicted | Game | Decides |
|---|---|---|---|
| Q1 | q1 = 2 | 2 | Importing drops stray `End` lines from the game's own exports (W0706). |
| Q2 | q2 = 1 | 1 | An empty `#[subroutine] fn` is declared with no rule; calling it does nothing. |
| Q3 | q3 = 1 | **11** | `return` in a subroutine is `Abort`, and `Abort` in a called subroutine returns to the caller. The simulator was wrong and now does the same. |
| Q4 | `== Null` True, `== False` True, `== empty` False, shown as `[0]`; Null in text shown as `null` | the same, but Null in text shows **`[0]`** | `false` and `""` initialisers stay: a never-set variable is not `""`, and `False` would need its own check. A never-set variable and Null agreed on every row, so dropping a `null` initialiser is a candidate for `--experimental`, not a default. |
| Q5 | q5 = 3 | 3 | The game reads action and value names in any case (OSTW writes `Visible To And String`). A refused paste means it does not. |

## Running it (about 5 minutes)

1. **Copy the mode.** Open `verify.ow` in any text editor (Notepad is fine),
   press `Ctrl+A` to select everything, then `Ctrl+C` to copy it.

2. **Create a custom game.** In Overwatch: **Play → Custom Games → Create**.

3. **Paste it.** Open **Settings** (in the lobby). At the top of the settings
   screen there is a small **clipboard icon (Paste / Import)**. Click it and
   confirm. This loads the game settings and the rules in one go.

   If the game refuses the paste, use the fallback: copy
   `verify-rules-only.ow` instead, open the **Workshop** tile in Settings,
   click the **clipboard icon** at the top of the Workshop editor and confirm.
   Then go back to Settings → **Modes**, turn every mode off except
   **Skirmish**, and pick any map.

4. **Start.** Leave the settings screens and press **Start** in the lobby.
   Pick any hero when asked.

5. **Step out of the spawn room and press Interact.** A yellow line at the
   top asks you to. The checks start when you press Interact outside the
   spawn room (the spawn room protects players from damage, which would
   spoil two checks).

6. **Wait about 15 seconds.** Two Ana bots appear next to you, get damaged,
   healed and killed. That is the test running. Do not move far away.

7. **Read the result.** At the top of the screen you will see:

   ```
   OverRust verification   N passed   M failed
   report code: X / 1   stage S
   ```

   The `/ 1` means the run finished (it shows `/ 0` while it is still
   running). `stage` counts up as the checks run (1 to 13); if the game
   stops early, the last stage you saw says which check was running. On the left there is one row per check, green **PASS**, red
   **FAIL**, blue **INFO**, or yellow **??** (a check that could not run,
   for example because the bot could not be damaged).

8. **Record the results.** A screenshot of the whole screen is ideal
   (press `Print Screen`, or the Game Bar's screenshot button). If that is
   awkward, the **report code** number plus the blue **INFO** lines are
   enough. To report a result that differs from `observed.txt`, open an
   issue with the screenshot and the game's version.

If the game closes with "The server closed due to excessive Workshop
load", note the last `stage` number you saw. The loops in the checks
have a safety limit so this should not happen, but the number pins down
the cause if it does.

A FAIL does not mean anything is broken on your side. It means one of the
compiler's assumptions about the game is wrong, which is exactly what this
mode is for. OverRust's default output never relies on an unverified
assumption. The checks only decide which optional optimisations may become
defaults.

## What each check means

The report code is the sum of the numbers of the failed checks, so a single
number says which checks failed. `0` means everything passed.

| Id | Code | Checks that |
|---|---:|---|
| A1 | 1 | Damage, Heal, Kill, a condition becoming true, and Start Rule do not run another rule's actions in the middle of the current rule. Shown as five rows. |
| A2 | 2 | A variable that is never set reads as 0. |
| A3 | 4 | Up / Down / Left / Right / Forward / Backward equal their documented vectors. |
| A4 | 8 | `First Of(x)` equals `x[0]`, also for an empty array. |
| A5 | 16 | Dividing or taking the modulo by 0 gives 0. |
| A6 | 32 | Reading past the end of an array gives 0. |
| A8 | 131072 | Whole numbers display without decimals (`100`, `-7`). |
| A9 | 262144 | `Is Dead(p)` equals `Not(Is Alive(p))` for a dead bot, a live player and null. |
| A10 | 524288 | A subroutine called from a damage rule sees that rule's `Event Damage` and `Victim`, and so does a subroutine it calls. |
| A11 | 1048576 | `True`, `False` and `Null` act as 1, 0 and 0 in arithmetic, and a number compared with a boolean compares as a boolean (`7 == True`). The first form assumed `7 != True` and failed on 2026-11-29; the second run showed the rule now checked. |
| A12 | 2097152 | `Count Of` a player list equals the matching `Number Of` value (`All Players` / `Number Of Players`, living, dead, `Players On Hero` / `Number Of Heroes`), for each team. Passed on 2026-11-29; the rewrite is on by default. |
| E1 | 64 | Setting and reading a variable of a player stored in a variable works. |
| P1 | 128 | A new bot in a reused slot starts with its variables at 0. |
| E2 | 256 | `For Player Variable` loops work. |
| E5 | 512 | `return` inside an `if` stops the rule. |
| E3 | 1024 | Compound assignments (`**= %= += *= -= /=`) work. |
| E4a | 2048 | `continue` works in a loop. |
| E4b | 4096 | `continue` works after an `If` inside a loop. |
| E6 | 8192 | `Call Subroutine` runs the subroutine to completion before the next action. |
| E7 | 16384 | `match`, else-if chains and the ternary pick the right branch. |
| E8 | 32768 | Array push / remove / remove-at / index assignment work. |
| E9 | 65536 | Filter / sort / map closures work. |
| A13 | 4194304 | String functions at their edges, as the game showed on 2026-11-29: `Char In String` out of range is empty; `String Slice` rounds its start and ends at start + length before clamping (`(-1, 2)` is one character); `Index Of String Char` of a missing character is -1; splitting on `""` or replacing `""` leaves the text whole; a `Null` separator splits on `"0"` (OverPy's optimiser writes that). The detail line shows every result. |

The Workshop's own `Continue` action hangs when it is inside an `If`
(found by E4b on 2026-11-28), so OverRust never emits it. E4a and E4b now
check OverRust's replacement. Their loops still stop after 20 passes.

The `A` ids match OverRust's optimisations that rest on game behaviour.
Every one a default optimisation relies on has passed (A1 to A14; A11 and
A13 first showed the simulator's guesses wrong, and both the simulator and
the checks now follow the game). Re-run the mode after a major game update
to check they still hold.

The INFO rows are measurements without a right answer:

| Id | Measures |
|---|---|
| I1 | The sign of `-7 % 3` (truncated or floored modulo). |
| I2 | Number precision (`16777216 + 1`). |
| I3 | What `sqrt(-4)` returns. |
| I4 | Rounding of `0.1 * 3`. |
| I5 | The element count OverRust predicts for this mode, to compare with the count the Workshop editor shows. |
| I6 | What `False * 1` shows as text (`0` or `False`). OverPy's optimiser deletes `x *= 1`, which matters only if it is `0`. |
| I7 | Two rows, I7a with an empty text under its title and I7b with a literal `Null` there. **Do they look the same?** (OverPy writes `Null` for an empty HUD text. On 2026-11-29 I7b used a variable holding `Null`, which shows `0`.) |
| I8 | Two white lines, one `Color(White)` and one `Custom Color(255, 255, 255, 255)`. **Are they the same white?** (Yes on 2026-11-29.) |
| I9 | How `String Slice` rounds its length and `Char In String` its index: three results, `bc ab c` if both round (they do, 2026-11-29). |

The INFO rows are on the right side of the screen.

## Checks A15 and A16: strings of 128 characters, 32-bit numbers

`strings-numbers.ow` is a separate, tiny mode, because the game may refuse
to paste it.

* **A15** uses two custom strings of exactly 128 characters, one plain and
  one ending in a `{0}` field, the most the Workshop is documented to take.
  OverRust stopped at 125 unless `--experimental long-strings` was given
  (a default pass since Phase II, after A15 passed);
  OverPy writes 128.
* **A16** checks three things from variables, so that the game computes
  them itself:
  * `0.5 / 0.7` equals the literal `0.71428573`, which is the 32-bit
    result written as text;
  * `16777216 + 1` equals `16777216`, as in 32-bit precision;
  * `1 + 0.00001` does not equal `1`, so comparisons are exact.

  The game showed True True **True** on 2026-12-01: `1 + 0.00001 == 1`,
  although the two differ in 32-bit precision, so the game's `==` has a
  tolerance and `f32-fold`'s premise is false. It stays experimental;
  check X9 in `audit.ow` measures the tolerance.

* **A17** (INFO) shows `Raise To Power` of a negative number, from
  variables: `(-2)^2`, `(-2)^3`, `(-2)^0.5`, `(-2)^1`, `(-2)^0` and
  `0^(-1)`. OverPy folds every power of a negative number to 0 (and
  `0^(-1)` to 0), so it assumes the game gives 0; OverRust's simulator
  shows `4, -8, 0` and `-2, 1, 0` (the last of each is not a number or
  infinity, shown as 0). The game showed 0 for all six on 2026-12-01:
  every power of a negative base is 0, as OverPy assumes. The simulator
  now does the same; OverRust still folds only powers of a base that is
  not negative.
* **P1** (INFO) shows whether `Skip(1)` counts a disabled action. The
  game showed 1 (it does, 2026-12-01), as OverRust's jumps assume; the
  simulator now counts it too.
* **W0914** (INFO) puts a HUD whose texts are all Null between two lines.
  W0914 drops such a HUD, as OverPy does, on the assumption that it shows
  nothing: no empty line between the two means the assumption holds.

Paste it into a fresh custom game and start. After a second, two lines
at the top say **PASS** or **FAIL** for A15 and A16 (both strings kept
128 characters on 2026-12-01: A15 passed). A FAIL line gives
the values it saw. The two strings are shown below them. If the paste
itself shows an error, note the error text: that is an answer too (a
FAIL of A15).

## Check E1: how many elements hero constants count

`hero-count.ow` is one action that sets a variable to an array of twenty
`Hero(Ana)`. OverRust counts it as 43 elements. OverPy counts one more
element for every second hero constant in an action, so 53. The two
counters agree everywhere else they were compared, and this is the
largest known cause of their difference on the OverPy corpus (446 of
2,225 elements). Paste it, open Script Diagnostics (the gauge icon) and
note the element count. No default depends on it: it decides which
counter OverRust trusts when it compares itself with OverPy.

## Check A14: a lone `Else`

`lone-else.ow` is a separate, tiny mode, like A7 below, because the game
may refuse to paste it. It holds an `Else If` and an `Else` with no `If`
before them, as OverPy writes for an `elif` with nothing before it.
OverRust assumes the game jumps from each to its `End` (warning W0705).

Paste it like `omit-end.ow` into a fresh custom game and start. After 3
seconds a line at the top says **PASS A14** or **FAIL A14** with three
numbers. If the paste itself shows an error, note the error text: that
is an answer too.

## Check A7 (passed 2026-11-28)

`omit-end.ow` is a separate, tiny mode. It tests whether the game accepts
rules whose last `If` has no closing `End`, which saves one element per
such rule. It is separate because if the game rejects it, the paste fails,
and that must not stop the main checks.

Paste it the same way as `verify.ow` (step 3, using the Workshop editor's
clipboard icon) into a fresh custom game and start. After 3 seconds a line
at the top says **PASS A7** or **FAIL A7**. If the paste itself shows an
error, that also counts as a FAIL: note the error text.

## Element-count calibration

OverRust's element counts come from a cost model, not from the game. The
files in `calibration/` measure the real cost of twelve common constructs.
Nothing runs: you only paste each file and read one number.

1. Open a custom game's Workshop editor and paste `calibration/cal0.ow`
   (same clipboard icon as step 3).
2. Write down the element count the editor shows (something like
   `2 / 32768`; note the first number).
3. Repeat with `cal1.ow` to `cal5.ow`. Each paste replaces the previous
   one. `cal1`, `cal3` and `cal4` hold over a thousand items each, so the
   editor may take a few seconds.
4. Note the six numbers, in order.

`python verify/calibration/gen.py decode C0 C1 C2 C3 C4 C5` turns them into the
cost of each construct. `cal3` repeats `cal1`'s constructs in reverse
order, so a wrong decoding shows up as a disagreement.

## Server-load calibration

`runtime/runtime.ow` measures what the server actually spends, through the
game's own `Server Load` values, so that OverRust's simulated work can be
turned into an estimate of real load. It also answers two questions that
decide which optimisations pay off: whether the game checks every rule's
conditions every tick, and whether it stops at the first false condition.

1. Paste `runtime/runtime.ow` exactly like `verify.ow` (Settings →
   clipboard icon). Start the game and pick any hero **except Ana and
   Zenyatta** (the mode creates bots of those two).
2. Stand still. The top line counts the stages from 0 to 14; each takes
   about 8 seconds, the whole run about 2 minutes. Four bots appear near
   you towards the end; that is part of the test.
3. When the top says **done**, take a screenshot showing the left-hand
   list (one row per stage: `S3 x = a + b   mean 12.34   avg 12.50`).

`python verify/runtime/gen.py decode M0 M1 ... M14` (the fifteen `mean`
numbers) turns them into the cost of each construct. Server load is noisy,
so this first run is exploratory: if the differences are too small to read,
the workloads will be made heavier.

## Rebuilding

A paste that reads what the game does is compiled with its numbers kept
(`--no-opt=short-numbers`), so that it stays the text that was read there.
`verify.ow` and the modes that check the compiler follow the default goal.

```
overrust compile verify/verify.ovr -o verify/verify.ow
overrust compile --no-opt=short-numbers verify/numerics.ovr -o verify/numerics.ow  # tests/numerics_mode.rs checks it
overrust compile --no-opt=short-numbers verify/arrays.ovr -o verify/arrays.ow      # tests/arrays_mode.rs checks it
overrust compile --no-opt=short-numbers verify/geometry.ovr -o verify/geometry.ow  # tests/geometry_mode.rs checks it
overrust compile --no-opt=short-numbers verify/schedule.ovr -o verify/schedule.ow  # tests/schedule_mode.rs checks it
overrust compile verify/packed.ovr -o verify/packed.ow      # tests/packed_mode.rs checks it
overrust compile --no-opt=short-numbers verify/heroes.ovr -o verify/heroes.ow      # tests/heroes_paste.rs checks it
overrust compile verify/const-tables.ovr --experimental const-tables -o verify/const-tables.ow  # tests/const_tables_mode.rs checks it
overrust compile --no-opt=short-numbers verify/render.ovr -o verify/render.ow      # tests/render_paste.rs checks it
overrust compile crates/overrust-compiler/tests/behaviour/recursion_spill.ovr -o verify/recursion-spill.ow
overrust compile crates/overrust-compiler/tests/behaviour/struct_arrays.ovr -o verify/struct-arrays.ow
                                                            # tests/behaviour_pastes.rs checks both
BLESS=1 cargo test -p overrust-compiler --test golden   # refreshes both .ow files
python verify/load/gen.py                               # refreshes load/*.ow
python -m unittest discover -s verify/load -p "test_*.py"
python -m unittest discover -s verify/load/const-tables
```
