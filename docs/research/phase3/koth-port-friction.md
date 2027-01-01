# koth on the existing std: friction log (D0.1)

_2026-12-12, branch `phase3/koth-port` from `phase3/main` (`d5097a5`).
The port is [examples/koth-std/main.ovr](../../../examples/koth-std/main.ovr);
the original is the benchmark's hand-written
[bench/modes/koth/koth.ovr](../../../bench/modes/koth/koth.ovr), left
untouched. Figures are from a release build of this branch. Costs of a
friction point are measured by reverting that one piece in a scratch copy
of the port (recipe at the end), not estimated._

> **Since then (2026-12-26).** F1 and F2 are answered by `std::round::Stage`
> and `std::timer::Clock`, and the example now uses them: 21 global
> variables, 27 conditions and 20 rules, against the 25, 33 and 21 below,
> for 13 elements more. The hill's clock goes on after overtime from the exact
> time left, no longer from that time rounded up to a whole second. The
> figures and text below describe the first port.

## Summary

- The port uses `std::round::Round`, `std::timer::Countdown` and
  `std::zone::Circle` (`contains`, `holders`). Nothing else in std fitted.
- It costs **+55 elements (776 → 831, +7%)**, **+5 global variables
  (20 → 25)**, +1 rule (the compiler's global initialiser), +6 conditions,
  and, in a played game, **+25% condition values per second** (full lobby).
  Player variables (6) and subroutines (2) are unchanged.
- **None of the friction was about where state or rules live.** Every
  piece fitted the "mode declares the variable, std gives the logic" model;
  no library rule was missing. The friction was in what the types can
  express (a fixed set of phases, a countdown that cannot pause), in their
  fixed presentation (`show`), and in variables a struct costs whether the
  mode reads them or not. This bears on the design note
  ([library-architecture.md](../../design/library-architecture.md)).
- `compare` finds the two the same in every world, for 10 s and 300 s, but
  the default worlds barely exercise koth (the match clock is a stand-in
  and the game ends in its first tick). With a probe that plays the game,
  they agree up to two intended differences (below).

## Numbers

`overrust stats` (`mode compiled`) and the compiled variable lists:

| | original | port | change |
|---|---:|---:|---:|
| elements | 776 | 831 | +55 |
| rules (incl. subroutines) | 20 | 21 | +1 (`OverRust: initialize globals`) |
| conditions | 27 | 33 | +6 |
| actions | 137 | 145 | +8 |
| global variables | 20 | 25 | +5 |
| player variables | 6 | 6 | 0 |
| subroutines | 2 | 2 | 0 |
| source lines (formatted) | 377 | 403 | +26 (mostly comments) |

The five extra globals: `round_number` and `round_since` (fields of
`Round` the mode never reads), `overtime` (F1), `hill_radius` (F3) and
`hill_left` (F2). `hill_timer_end`, `hill_center` and `round_phase` replace
`hill_timer`, `hill_pos` and `phase`.

`overrust cost --json`, simulated work per second (`on-change-strict`):

| world | | action | value | cond. checks | cond. values | reevaluation |
|---|---|---:|---:|---:|---:|---:|
| full, default | original | 26 | 115 | 1,657 | 7,418 | 15,226 |
| | port | 27 | 118 | 1,657 | 7,422 | 15,850 |
| full, played (probe, 130 s) | original | 53 | 441 | 1,648 | 14,477 | 15,248 |
| | port | 53 | 526 | 1,648 | 18,032 | 15,697 |
| skirmish, played | original | 78 | 365 | 635 | 5,895 | 7,749 |
| | port | 76 | 370 | 635 | 7,149 | 8,290 |
| brawl, played | original | 79 | 458 | 1,686 | 14,095 | 15,248 |
| | port | 76 | 418 | 1,686 | 16,821 | 15,869 |

The default worlds end the game in tick 1 (see Compare), so only the
played rows say what the port costs while the hill is fought over.

## Friction points, ranked by cost

### F1. `Round` has three fixed phases; koth has four

koth's phases are Setup, Playing, Overtime and Ended. `std::round::Phase`
is Setup, Playing, Over, and cannot be extended (no generic enums, and a
struct cannot take the mode's own enum). Workaround: `overtime: Bool`
beside the `Round`, and `in_play()` (`round.is_playing() && !overtime`)
where the original tested `phase == Phase::Playing`.

- Cost, measured against the port with koth's own enum: +3 globals
  (`overtime`, and `Round`'s `number` and `since`, which koth never reads),
  +1 rule (the initialiser for `Round::new()`), +6 conditions (one more per
  `in_play()` gate), −6 elements (`round_phase == 1` is smaller than
  `phase == Playing || phase == Overtime`).
- Work: **+3,453 condition values per second** in a played full lobby
  (+24%), almost all in `Enter hill`, an each-player rule checked every tick
  because it reads positions: the extra `overtime == False` is evaluated for
  every player every tick.
- What was needed: a phase set the mode chooses (an enum it declares), or
  at least overtime, which phase3.md D2 already lists ("phases with time
  limits, win conditions, overtime"). Unused fields of a std struct cost a
  variable each: either `Round` loses `number`/`since` into separate types,
  or the compiler drops struct fields nothing reads (an F-workstream
  measurement, not a std change).

### F2. `Countdown` cannot pause, and waiting on it is not shown

The original's hill timer stops during overtime (its 1 s loop aborts when
the phase leaves Playing) and its HUD shows the frozen seconds. A
`Countdown` keeps running. Workaround: overtime keeps the whole seconds
left in `hill_left`, the HUD shows `hill_left` during overtime, and the
countdown is started again from it afterwards.

The natural port (`rule "Hill moves" when in_play() && hill_timer.is_done()`
and a warning rule on `seconds_left() == 10`) puts the clock in two
conditions, checked every tick: +1,627 condition values per second in a
played full lobby against the version kept, which waits on the countdown
in the action list (`wait(hill_timer.remaining() - 10, AbortWhenFalse)`,
then `wait(hill_timer.remaining(), ...)`); `compare` finds both versions
the same over 300 s in every world. `std/timer.ovr` warns that clock
conditions are checked every tick but does not show the waiting pattern.

- Cost (Countdown against the original's counter, with F1 and F3
  reverted): +1 global (`hill_left`), about +66 elements (each
  `remaining()` and `seconds_left()` is inlined: `max(0, end - Total Time
  Elapsed)` and a rounding, at four call sites and in the HUD), +636
  reevaluations per second (the HUD reads the clock, so it is re-evaluated
  every tick instead of once a second), +85 values per second.
- Gain: the countdown is exact. The original's `wait(1)` loop drifts half
  a tick per second, so its "60 s" hill lasts 60.4–60.5 s (the 10-second
  warning comes at tick 3150 instead of 3125). This is one of the
  port's two intended behaviour changes (the other is F3; see Compare).
- What was needed: `pause`/`resume` (one more field, or the sign of
  `end`), and a documented "wait on it" pattern or helper.

### F3. `Circle` counts by position; koth counted by a flag; the radius is a variable

`Circle::holders(team)` counts living players within the radius. The
original counts players whose `on_hill` flag is set, and `Enter hill` sets
the flag only while the phase is Playing; so a player who reaches the hill
during overtime is counted by the port and not by the original. That is
the second behaviour difference `compare` finds (tick 6048 of the probe);
the port keeps `holders`, which matches what players see. Switching the
port to flag counting makes it the same as the original over 300 s in every
world, which pins the difference to this choice alone.

`Circle` stores `radius` in a variable even when the mode's radius is a
constant: +1 global. A ring effect created with `hill.radius` re-evaluates
the radius too (the reevaluated part of the creation differs, and
`compare` reports it). Workaround: pass `HILL_RADIUS`, not `hill.radius`.

- Cost, measured against the port with `hill_pos` and the constant: +1
  global, −5 elements, no change in work.
- What was needed: a circle of constant radius (a `const` radius is not
  expressible: no associated or generic constants, G3), or a note that
  `Circle` fits zones whose size changes.

### F4. `Circle::show` takes no reevaluation option and gives no handle

koth destroys and re-creates its ring and flag icon when the hill moves,
so it needs the entity handle and chooses `VisibleToPositionRadiusAndColor`.
`show` creates the ring with fixed options and returns nothing (the handle
is reachable only by `last_created_entity()` straight after). Workaround:
the original's `create_effect`, unchanged. Cost: none against the
original; std saved nothing here. This is `entity`'s job (D1).
Since 2026-12-26 `Fx::follow_live` makes that ring and gives its handle.

### F5. HUD helpers have fixed layouts or show the game's state, not the mode's

- `Countdown::show(label)` writes `label N` in a header at the top, visible
  to all, with no colour, sort order or suffix. koth's timer is a
  subheader at sort order 2 in yellow reading "Hill moves in N s".
- `std::hud::team_scores()` shows `team_score(Team)`, the game's team
  score. koth keeps its scores in globals (it needs `/ WIN_SCORE` and its
  own win rule), so it cannot use it; using the game's team score would
  save two globals but change the HUD and the comparison.
- The only progress bar in std is `Cooldown::show_bar`; koth's capture bar
  is a hand-written `create_progress_bar_hud_text`.

Workaround: all six HUD texts stay hand-written, each an 11- or 12-argument
call. Cost: none against the original; std saved nothing. This is `ui`'s
job (D1).

### F6. Not covered by std at all

Hand-written in both versions, with no std piece to use: capture progress
and ownership; the rotating objective; overtime; the win and time-up rules;
time on the hill (a `Stopwatch` neither pauses nor accumulates across
visits); kill streaks and their reward; the leaderboard; respawn time by
hill owner; a team's number (`team_number`). These are the D2 candidates
(`round`/`zone` extensions, `stats`); none needs a library rule, only types
and functions over state the mode declares.

### F7. API surface is not settled

- `hill.center` reads a field of a std struct that is not marked `pub`. It
  works and nothing documents whether fields are public API; `Circle` has
  no `center()` accessor.
- `global round: Round = Round::new();` adds an initialiser rule and reads
  the clock at start. Left uninitialised, the global would also start in
  Setup (the first variant, 0), with round number 0 instead of 1 and no
  initialiser rule; nothing tells an author which to prefer.

## Tooling found while porting

1. **`fmt` rewrites `#[subroutine(global)]` to `#[subroutine(r#global)]`**
   (and `player` to `r#player`), the documented spelling into a raw
   identifier. **Fixed** on this branch: a bare word in an attribute is
   written as it is (`keywords_in_attributes_stay_bare_words`).
2. **`fmt` glued the first item of every `impl` and `trait` block onto
   the brace** (`impl R {/// Doc.`, `impl R {pub fn`), so `std/round.ovr`
   was not stable under `fmt`, and `tests/examples.rs` (which checks every
   file of a program, std's included) failed once an example loaded it.
   **Fixed** (`an_impl_block_opens_on_its_own_line`). The output was
   deterministic before and after the fix: 60 runs in separate processes
   of the old and new formatter on `std/round.ovr` each gave one hash, and
   `formatting_is_deterministic_across_runs_and_threads` checks 64 runs on
   8 threads. A doc comment that an earlier formatter left on the brace
   line is moved to its own line again
   (`a_doc_comment_glued_to_a_brace_is_moved_to_its_own_line`).
   `std/hud`, `math`, `players`, `timer` and `zone` had never been
   formatted (long lines); all of std is formatted now (line breaks and
   trailing commas only): the compiled output of every std test program,
   the port and `verify/hud-std.ovr` is byte-identical, and
   `docs/std-costs.md` (phase3/main) still passes its `--check` with them,
   since its table reads signatures, not bodies. Run twice over std,
   `std/tests`, `examples/` and `verify/*.ovr`, `fmt` is idempotent; the
   first run still changes 25 `verify/*.ovr` files, never formatted
   either (line breaks and trailing commas only), left as they are.
3. When the re-evaluated parts of two creations differ, `compare` prints
   the option argument of both sides, which is equal: `argument 5:
   Enum(EnumId(32), 1) and Enum(EnumId(32), 1)`. It should say which part
   is re-evaluated on one side and not the other.
4. `compare` checks what a text or effect shows at creation, not what it
   shows later as it re-evaluates: the overtime HUD (F2) would differ
   without anyone being told.
5. In the default worlds `Match Time` is a stand-in and `Time up` fires in
   tick 1, so koth ends at once and "same behaviour" says little about it
   (capture, overtime and the hill move never run). The probe below plays
   the game; the gap is recorded in the simulator ledger,
   [simulator-fidelity.md](../../design/simulator-fidelity.md) ("Known limitations to revisit"; `docs/fidelity.md` is generated from the simulator).

## Compare

Without changes to either file:

```
overrust compare bench/modes/koth/koth.ovr examples/koth-std/main.ovr --scenario all --seconds 10
same behaviour in skirmish, duel, full, brawl (10 s each)
```

and the same for `--seconds 300` and for `--scenario bots` (10 s and 300 s).

**Probe.** Both files with `match_time()` replaced by a clock the
simulator runs (`100 - total_time_elapsed()`), and a rule that teleports
players onto and off the hill (team 1 captures, both contest, team 2
captures, overtime, time up):

| run (130 s unless noted, all five worlds) | result |
|---|---|
| original vs port | different at tick 3125/3150: the 10-second warning (F2 drift) |
| both with `HILL_TIME` 1000 (the hill does not move) | different at tick 6048: a player counted by `holders` during overtime (F3) |
| as above, port counting `on_hill` flags like the original, 300 s | **same** |
| both with `WIN_SCORE` 20 (a team wins) | **same** (flags or `holders`) |
| port as kept vs the port with clock conditions (F2), 300 s | **same** |

So the port does what the original does except where it is meant not to:
the hill moves every 60 s exactly, and the hill counts who stands on it.
Both differences are behaviour changes a player could notice only in the
timing of the 10-second warning (0.4 s) and in a contested hill during
overtime.

### Reproducing the probe

`crates/overrust-cli/tests/koth_port.rs` runs it in the suite: it
asserts both intended differences exactly, and that with flag counting
the two are the same over 300 s in all five worlds. By hand:

```bash
P=probe; mkdir -p $P
cat > $P/snippet.ovr <<'EOF'

fn probe_clock() -> Number {
    100 - total_time_elapsed()
}

rule "Probe: hill traffic" {
    wait(2);
    teleport(players_in_slot(0, Team::Team1), hill_positions[hill_index]);
    wait(16);
    teleport(players_in_slot(0, Team::Team2), hill_positions[hill_index]);
    teleport(players_in_slot(1, Team::Team2), hill_positions[hill_index]);
    wait(6);
    teleport(players_in_slot(0, Team::Team1), vector(200, 0, 200));
    wait(40);
    teleport(players_in_slot(1, Team::Team1), hill_positions[hill_index]);
    teleport(players_in_slot(2, Team::Team1), hill_positions[hill_index]);
    wait(10);
    teleport(players_in_slot(0, Team::Team2), hill_positions[hill_index]);
}
EOF
for x in "bench/modes/koth/koth.ovr orig" "examples/koth-std/main.ovr port"; do
  set -- $x
  sed 's/match_time()/probe_clock()/g' $1 > $P/$2.ovr
  cat $P/snippet.ovr >> $P/$2.ovr
  sed 's/HILL_TIME: Number = 60;/HILL_TIME: Number = 1000;/' $P/$2.ovr > $P/$2_still.ovr
done
overrust compare $P/orig.ovr $P/port.ovr --seconds 130
overrust compare $P/orig_still.ovr $P/port_still.ovr --seconds 130
overrust cost $P/orig.ovr --seconds 130 --json
```

The single-piece reversions (koth's own phase enum instead of `Round`;
`hill_pos` and the constant instead of `Circle`) are made the same way, by
textual replacement in a scratch copy, and compared with the port first
(same behaviour) before they are measured.
