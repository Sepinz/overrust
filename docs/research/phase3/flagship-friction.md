# The flagship mode on std: friction log (E1)

_2026-12-17, branch `phase3/flagship` from `main` `f18f98b3` (1.0.0-rc.5).
The mode is [examples/flagship](../../../examples/flagship/main.ovr),
"Lightline", an original team objective mode written for this log. Figures
are from a release build of this branch. The cost of each friction point
is measured by reverting that one piece in a scratch copy of the mode
(recipe at the end) and running the same commands on both; nothing below
is estimated. Where no compiling alternative exists, the entry says so
and gives no number._

## The mode

Three beacons stand in a line: A at Team 1's end, C at Team 2's, and B
between them, circling a point (a moving zone). A team lights its line
from its own end: it can capture its own end beacon at any time, and each
further beacon only while it holds every beacon between that one and its
end. Every second a team scores a point per beacon of its line, and a line
over all three fills its surge; a full surge wins the round. A round has a
warmup, a clock and overtime (the trailing team still on a beacon it does
not hold, or level scores, when the clock runs out); best of three rounds,
each with a new layout. Capturers get momentum (speed and an aura); a
final blow on an enemy on a beacon is a denial worth points. The HUD has
team lines, a clock, two surge bars, a board of time on beacons, a bar and
a label over each beacon, and a panel per player.

It uses `std::round::Round`, `std::timer::Countdown`, `std::zone::Circle`,
`std::entity` (`Fx`, `Marker`, `Pool`, `Throttle`, budgets) and `std::ui`
(`top`, `bar_top`, `bar_at`, `label_at`, `score_row`, `panel_left_for`),
with all six documented glue rules (E1 to E4, U1, U2). Structs `Side`,
`Beacon`, `Layout`; enum `Owner`; five subroutines.

| file | lines | |
|---|---:|---|
| `main.ovr` | 454 | state, types, flow, players |
| `beacons.ovr` | 204 | capture, lines, scoring, beacon visuals |
| `hud.ovr` | 86 | shared HUD and panels |
| `glue.ovr` | 85 | E1 to E4, U1, U2 |
| `tests.ovr` | 289 | 18 `#[test]`s |
| mode without tests | **829** | |

## Numbers

`overrust stats examples/flagship/main.ovr`:

| | default goal | `--goal size` | limit | used |
|---|---:|---:|---:|---:|
| elements | 3,081 | 3,060 | 32,768 | 9.4% |
| rules (incl. subroutines) | 30 | 32 | | |
| conditions | 26 | 26 | | |
| actions | 536 | 527 | | |
| global variables | 72 | 72 | 128 | 56% |
| player variables | 10 | 10 | 128 | 8% |
| subroutines | 5 | 5 | 128 | 4% |

Heaviest rules (default): `lay_out_round` 674, `HUD` 427, `Beacons` 311,
`captured` 308, `Panels` 133, `draw_links` 119.

`--variables` (both goals the same): globals 10 declared, **40 struct
fields**, 14 pooled locals, 2 rule locals, 4 subroutine slots, 2 hoist
temporaries; players 5 declared, 1 struct field (`boost_end`), 4 pooled.
Of the 40 struct-field globals, 16 are the eight `Pool`s (two arrays each),
6 `beacons`, 5 `sides`, 3 `Round`, 3 `Countdown`s, 1 `Throttle`.

`--by-function` (top rows, own elements): `std::entity::checked_text` 764
(11 calls), `captured` 214, `lay_out_round` 178, `advance` 155,
`check_beacon` 138, `Pool::keep` 121 (7), `Pool::release` 104 (3),
`show_beacons` 93. The glue rules: 8 rule bodies, **285 elements** (E1 44,
E2 2 + 49, E3 56, E4 53, U1 2 + 49, U2 30) and 4 flag globals.

### Server load (`overrust cost --json`, full lobby)

The default `cost` run (10 s) ends inside the 15 s warmup, so it never
sees play (tooling T1). Figures are for the `full` world (12 players,
6v6, an event per player every 0.75 s, a death every 15 s) over 120 s,
and for the same world with a probe that plays the mode (A and C taken at
21 s, B at 33 s, then contested and pressed; round 1 won at 81.6 s,
round 2 laid out) over 200 s. Per second, conditions `on-change-strict`:

| | actions | values | cond. checks | cond. values | reevaluation | array elements | custom strings |
|---|---:|---:|---:|---:|---:|---:|---:|
| full, 120 s | 149.2 | 1,407.9 | 819.9 | 30,331.3 | 81,963.9 | 8,028.4 | 3,481.1 |
| full, played, 200 s | 192.9 | 1,533.1 | 825.1 | 26,469.3 | 80,954.8 | 7,594.2 | 3,451.5 |
| full, default 10 s | 113.2 | 614.9 | | 3,366.9 | 79,035.6 | | |

Busiest tick: 287 actions. No run clipped. The work is in three places:
the `On a beacon` condition (29,976 condition values/s of the 30,331:
every player, every tick, as it reads positions), and reevaluation by the
`HUD` (26,692/s), the panels (26,026/s) and the beacon texts and effects
made by the `Warmup` rule (29,246/s). Server load is not estimated: no prices file was given, and
the fitted table is experimental.

### How close to each Workshop limit

| limit | used | headroom |
|---|---:|---|
| elements (E0501) | 3,081 / 32,768 | 9.4% |
| global variables | 72 / 128 | 56 left |
| player variables | 10 / 128 | 118 left |
| subroutines | 5 / 128 | |
| texts (one pool of 128) | **26** in a full lobby: 8 shared, 6 beacon texts, 12 panels | read in the simulator at 40 s of the played run (18 HUD texts, 2 HUD bars, 3 in-world bars, 3 in-world texts); 18 with 4 players, asserted by a test |
| effects, beams and icons (one pool of 128) | at most **20**: 3 rings, 3 icons, 2 beams, 12 auras (`AURA_MAX`); 16 kept free (`ENTITY_RESERVE`) | by construction; 7 at 40 s of the played run |
| rule size (W0503, ~98 KB) | no warning | no command reports a rule's estimated size (tooling T6); the largest rule is `lay_out_round`, 674 elements |

## Friction points, ranked by measured cost

Costs are "the mode as written minus the reverted copy": a positive
figure is what the friction costs. Work is per second in the full world
(120 s), with the played run where it differs.

| # | point | elements | globals | other | work per second |
|---|---|---:|---:|---|---|
| C1 | `match` in a re-evaluated argument is frozen | −10 | +4 | +5 actions; **wrong HUD and rings** | −3,374 reevaluation (it never updates) |
| L1 | a panel per player (U1) instead of one `local_player()` text | +140 | +5 | +3 rules, +11 texts | +24,651 reevaluation, +30 actions, +208 values |
| L2 | `score_row` sorts the lobby inside each row | +36 | −1 | −1 rule | +19,122 reevaluation, +4,487 array elements |
| L3 | `Circle` in an array of structs (`any`, `holders`) | +32 | +1 | | **+9,064 condition values (+30%)**, +126 values, +1,707 array elements |
| L4 | `Round` has no overtime or end of match | −47 | **+3** | +1 condition | −6,018 condition values (Round is cheaper in work) |
| L5 | `Pool` for entities that belong to nobody | +106 | **+5** | +46 actions | ~0 |
| L6 | checked text creation for the shared HUD | +160 | 0 | +56 actions | 0 (made once) |
| L7 | E2 and U1 are two sweeps | +9 | +1 | +2 rules, +1 condition | 0 without leaves |
| L8 | `Fx::beam`'s colour is a plain value | −8 | +1 | | 0 |
| L9 | shape helpers take a fixed colour | 0 | 0 | +6 source lines | 0 |

### C1. A `match` inlined into a re-evaluated argument is evaluated once (compiler defect)

Wanted: `owner_color(o)` and `owner_name(o)` as `match o { Owner::Team1
=> .., .. }`, used in a ring's colour, an icon's colour and a label's
text, which the game re-evaluates so they follow the beacon's owner.

What happened: the mode compiled with no diagnostic, but each scrutinee
was copied into a variable (`_match`, `_match_2`, `_match_3`,
`_match_4`) by an action **before** the creating action, and the
re-evaluated argument reads that variable:

```
Global._match_4 = Global.beacons_owner[Evaluate Once(Global.i)];
Create In-World Text(.., (Global._match_4 == 1) ? Custom String("Team 1") : .., Visible To Position and String, ..);
```

So the rings, icons and labels kept the owner they had when made, and
because one variable serves all three beacons of the loop, they all read
the last beacon's. language.md says both that a non-variable scrutinee
is stored in a temporary and that the compiler "never moves such an
argument into a temporary variable" for re-evaluated arguments; the two
rules collide here. Written instead: the three helpers as `if` chains,
which inline into the argument as nested `If-Then-Else`.

- Cost of the defect (the `match` version against the fix): +4 globals,
  −10 elements, +5 actions, and 3,374 reevaluations per second the game
  should have done and did not.
- **Nothing caught it.** `check` and `analyze` say nothing; `compare`
  finds the two versions "same behaviour in skirmish, duel, full, brawl
  (200 s each)" (it compares creation, not later re-evaluation: koth
  tooling 4); 18 passing tests could not see it, because a test cannot
  read what a living text shows or what colour an effect has (T3). It was
  found by reading the variable list while measuring L9.
- Fix (highest impact of this log): lower a `match` in a re-evaluated
  argument the way an `if` chain is lowered (the scrutinee read in place),
  or refuse it with an error naming the argument. Add a regression test
  over every re-evaluating action. Until then, document it next to E0335.

### L1. Texts per player are the only measured way to show a player's own numbers

Wanted: one panel for everyone that reads `local_player().captures` and
so on (one text slot), as Workshop modes do.

Written: std::ui's U1 pattern, a global "Panels" rule that makes a
`panel_left_for` per player with `evaluate_once(p)`, kept in a
`Pool<Hud>` and swept on leave. docs/std/ui.md recommends it because
per-viewer evaluation of `Local Player` is not measured in game.

- Cost (U1 panels against one `panel_left` reading `local_player()`):
  +140 elements, +3 rules (Panels, U1's two), +1 condition, +5 globals,
  **+11 text slots in a full lobby** (12 against 1), +30.2 actions, +207.5
  values, +2,044 custom strings and **+24,651 reevaluations per second**
  (played: +24,741). The simulator evaluates `Local Player` once, so its
  reevaluation of the shared text is a model too.
- Fix: measure per-viewer `Local Player` with two human clients (ui.md's
  open question); if it holds, make the shared text the documented default
  and U1 the exception.

### L2. `score_row` sorts the lobby twice in each row

Wanted: a three-row board of time on beacons. `score_row` puts
`Sorted Array(All Players, ..)` twice inside each row's text, so each row
sorts the lobby whenever any key changes.

- Cost (three `score_row`s against a global `board` array sorted once a
  second by a rule, which three `right` lines read): +36 elements, −1
  global, −1 rule, **+19,122 reevaluations** and +4,487 array elements
  per second; the board's rule costs 4.0 actions and 54 values per second.
  The board updates once a second instead of at once.
- **Since then (2026-12-26):** `std::ui::board_row` and `ranked` do this.
- Fix: a `std::ui` board over an array the mode refreshes (RFC 0002
  design question 2), or document the trade.

### L3. `Circle` in an array of structs: a stored radius and an index-mapped `any`

Wanted: beacons as `struct Beacon { zone: Circle, .. }` in
`global beacons: Array<Beacon>`, with `beacons.any(|b|
b.zone.contains(event_player()))` as the condition of the per-player
"On a beacon" rule, and `zone.holders(team)` in the capture loop.

What it compiles to: `Is True For Any(Mapped Array(Global.beacons_zone_center,
Current Array Index), Distance Between(.., Global.beacons_zone_center[Current
Array Element]) <= Global.beacons_zone_radius[Current Array Element])`.
Two costs stack: the radius is a variable (the constant 5 every beacon
has; koth F3 again), and `any` over an array of structs maps the indices
and indexes each field array, even when the closure reads one field.

- Cost, measured in two steps (both copies "same behaviour" under
  `compare`, 200 s, all worlds):
  - `Circle` against a `center: Vector` field and the constant radius:
    +23 elements, +1 global, +3.9 actions, +119 values and **+3,378
    condition values** per second (the `Orbit` rule rewrites the radius
    with the centre, as `Circle` has no way to move);
  - the field against a plain `centers: Array<Vector>`: +9 elements,
    **+5,686 condition values** and +1,707 array elements per second.
  - Together: +32 elements, +1 global, **+9,064 condition values per
    second (+30% of the mode's)**, played +7,709.
- Fix: in the compiler, an array-of-struct closure that reads one field
  iterates that field's array directly (no `Mapped Array` of indices);
  in std, a circle of constant radius and a `move_to` (koth F3 asked for
  the first).
- **Built 2026-12-26**: both, for `any`, `all` and `map`, and
  `std::zone::Spot`. The mode with `Spot` for `Circle` against the mode
  itself, both by the new compiler: 3,013 to 2,981 elements, 72 to 71
  globals, 521 for 526 actions, 26,395 to 18,702 condition values a second
  (full), 8,758 to 6,318 (skirmish), "same behaviour" in four worlds. The
  compiler change alone does nothing here: `Circle` reads two fields. It
  is for a closure that reads the struct's first field only, so the zone
  comes first in `Beacon`. A closure that reads several fields still walks
  the indices; walking the first and reading the others at `Current Array
  Index` would save that too, once the index is read in game inside `Is
  True For Any` and `All`.

### L4. `Round` has three fixed phases; the mode has five

Warmup, live, overtime, intermission and match over. `Round` gives setup,
playing and over, so `overtime` and `match_over` are flags beside it, and
`Round`'s `since` is a field nothing reads (koth F1 again).

- Cost (the mode's own `enum Stage` with five variants, and `round_no`,
  against `Round` and the two flags): `Round` costs **+3 globals** and +1
  condition, but **−47 elements and −6,018 condition values per second**:
  with the mode's enum, "playing" is live or overtime, two comparisons in
  the per-player condition checked every tick, where `Round` has one phase
  value for both. So the fixed phase set is cheaper in work here and
  dearer in variables.
- **Since then (2026-12-26):** `std::round::Stage` does this in one variable.
  In a copy of the mode it saves 3 global variables and 1 condition for 3
  elements, and the mode's tests pass. The example itself is unchanged.
- Fix: as koth F1 (a phase set the mode chooses), but keep a cheap
  "in play" test: a phase enum with a range check, or overtime as a flag
  of the playing phase, which is what `Round` plus a flag amounts to.

### L5. A `Pool` for entities that belong to nobody

The beacons' rings, icons, bars and labels and the link beams have no
owner, but the only std container that destroys a set of handles at reset
is `Pool`, which keeps an owners array (here all `null`) and checks each
`keep`.

- Cost (five pools against five `Array<Any>` of raw ids, cleared with a
  `for` of destroys): +106 elements, **+5 globals**, +46 actions; no
  measurable work (made once a round).
- Fix: a `Group<H>` (ids only: `add`, `clear`) for unowned handles.
- **Built 2026-12-26** (`std::entity::Group`). A copy of the mode with five
  groups against the mode itself: 3,013 to 2,947 elements, 72 to 67
  globals, 526 to 495 actions, "same behaviour" in four worlds, work
  unchanged (simulator). `examples/flagship` still uses pools.

### L6. Checked text creation costs 20 elements a text

Every `std::ui` call creates through `checked_text` (count before, create,
count after, adopt). The mode makes its 8 shared HUD texts once.

- Cost (the 8 `std::ui` calls against the same `create_hud_text` and
  `create_progress_bar_hud_text` calls with `last_text_id()`): +160
  elements, +56 actions, no work. This is the price of being correct at
  the text cap (L1 of the in-game checks), and std-costs.md states it; it
  is logged because it is the single largest element cost std adds here.
- `--by-function` charges `checked_text` **764** elements, because the
  creating actions inside its closure count as its own (T5).
- Fix: none needed for correctness; a `make_all(n, ..)` that checks the
  budget once for a known-small batch would save most of it for a HUD
  made in one tick under `texts_fit`.
- **Reduced 2026-12-26**: `checked_text` asked for room before the creation
  too, which the count's rise answers (a refused creation did nothing else
  in game, L1). Without it a text costs 11 elements and 1 action over the
  unchecked form (`top`; 16 before). The mode, unchanged: 3,013 to 2,930 elements, 526 to 468 actions,
  "same behaviour" in four worlds.

### L7. Two leave sweeps for two libraries

E2 (std::entity) and U1 (std::ui) are each a `left` rule and a global
sweep with the same one-second wait. ui.md allows folding U1 into E2.

- Cost (as written, verbatim, against U1 folded into E2): +9 elements,
  +2 rules, +1 condition, +1 global. No work unless players leave.
- The mode writes **6 numbered glue rules, 8 rule bodies, 285 elements and
  4 flag globals**, and its round start raises two reset flags. Nothing
  checks that they are present (the library-architecture.md lint is not
  built); the tests `a_leaver_loses_aura_and_panel` and
  `a_round_reset_clears_and_remakes_the_round` are what check them here.
- Fix: one shared leave sweep in the docs (one flag, one wait), so a mode
  with both libraries writes it once.

### L8. `Fx::beam` takes its colour as a plain value

A link beam is red or blue by owner, read once (the beams are remade on
every capture). A plain parameter given an expression is kept in a
variable for ever (`color`).

- Cost (`Fx::beam(.., owner_color(..))` against a hand-written
  `create_beam_effect` with the colour expression and `Fx::adopt()`):
  +1 global, −8 elements. Splitting into two `Fx::beam` calls with
  constant colours removes the global but costs +43 elements and +11
  actions.
- Fix: colour as a closure, like the positions.

### L9. Shape helpers take a fixed colour

Wanted: `Fx::effect(.., color, ..)` and `Marker::over(.., color)` with a
colour that follows the owner. They take a plain `Color`, so the rings
and icons are `create_effect` / `create_icon` followed by `adopt()`.

- Cost: none. The hand-written creations with a fixed colour compile to
  exactly what the helpers give (3,025 elements both, identical work);
  the 56 elements and 6,749 reevaluations per second between that and the
  mode are the live colour itself. Six more source lines per creation.
- Fix: a closure for `color` in `Fx::effect` and `Marker::over`.
- **Built 2026-12-26**, for L8 and L9 as functions beside the old ones:
  `Fx::follow_live`, `Fx::beam_live`, `Marker::over_live`. The mode's rings
  and icons through them compile to the same text; its beams through
  `beam_live` cost 8 elements more and 1 global less (2,938 and 71, from
  2,930 and 72).

### Not measurable (no compiling alternative, or no cost)

- **G1, `match` cannot give a struct value** (E0462, E0335):
  `layout(n)` is an `if` chain. A `match` would lower to the same nested
  `If-Then-Else`, so no cost is expected; it cannot be measured until G1
  lands. Note C1 before G1 makes `match` more attractive.
- **docs/std/entity.md says another player's handle cannot take a `&mut`
  method** (E0337; `p.aura = discard(p.aura)`). It can: `p.boost.start(6)`
  and `p.aura.destroy()` on a loop's player compile with no diagnostic,
  to the same text as `p.boost = Countdown::of(6)`. The mode first used
  the longer form because of the doc. Cost 0.
- **`#[allow(W0608)]` copied from examples/entity was not needed** on the
  mode's player rule that releases a global pool. Cost 0.
- **W0605 is per kind, not per handle.** The match-long HUD rule (guarded
  by `!hud_made`) warns that progress-bar HUD texts pile up "and nothing
  in the program removes one"; its HUD texts, equally never destroyed, do
  not warn, because the panels' pool destroys some HUD text somewhere.
  The rule carries `#[allow(W0605)]` with a comment; the analysis cannot
  see that `hud_made` stops a second run. Cost 0.
- **Expression `if` in parentheses.** koth-std writes function tails as
  `(if .. { } else { })`. `fmt` breaks those at the comparison operators
  (`} else if sides[1].score\n        > sides[0].score {`); a bare `if`
  tail compiles the same and formats as blocks. The mode uses bare tails.
- **`step` is a keyword** (`for .. step`): `let step = ..` gives "expected
  identifier, found `step`" and five follow-on errors, without saying it
  is reserved.
- **An unimported std constant**: `BUSY` not imported gives "cannot find
  `BUSY` .. help: did you mean `BUSY`?", not "import
  `std::entity::BUSY`".

## Tooling

- **T1. The default `cost` run is shorter than a warmup.** 10 s ends in
  the 15 s warmup: condition values 3,367/s in `full` against 30,331/s
  over 120 s (9 times low), with no note that the mode never left setup.
  Played numbers needed a probe rule (below), as koth's did.
- **T2. `--fidelity strict` fails all 18 tests.** Every test relies on
  `Disable Built-In Game Mode Completion` being ignored (contradicted), so
  any mode that disables completion cannot pass strict; with that line
  removed, still 0 of 18 pass: 6 fail on `Server Load Average` (unknown),
  read by std::entity's own glue rule E4, 11 on `Set Move Speed`
  (ignored) and 1 on `Declare Team Victory` (ignored). A library's documented glue makes strict unusable.
- **T3. Tests cannot read what a living text or effect shows**, nor its
  colour. C1 shipped in a commit with 18 passing tests. (`compare` has the
  same gap: koth tooling 4.)
- **T4. Test start and join timing.** A test starts in the tick the
  last player joins, before the global "Panels" rule's next pass has made
  their panels; a test that snapshots `text_count()` first must `wait(1.1)`.
  Documented, but easy to trip on.
- **T5. `stats --by-function` hides and misplaces std costs.** Expression
  functions are charged to their callers, so `Circle::contains`,
  `holders`, `Round::is_playing` and `Countdown::remaining` all show 0
  elements (L3 and L4 cost 23 to 47 elements and thousands of values per
  second); and the creating actions inside `std::ui` closures are charged
  to `checked_text` (764, where its own overhead is 160, L6).
- **T6. No per-rule size.** W0503 warns only past the limit; neither
  `stats` (text or `--json`) nor `cost` reports a rule's estimated size,
  so "how close to 98 KB" has no answer from the tools.
- **T7. `cost` makes no suggestion** although one condition is 99% of the
  mode's condition values and its array-of-struct form costs +5,686/s
  (L3): "suggestions: none".
- Not exercised: `debug`, the language server and `watch`.

## Tests

`overrust test examples/flagship/main.ovr`: 18 passed, 0 failed (2.1 s
wall). They cover warmup and going live; capture by three players,
momentum and scoring; the line rule (a beacon beyond the line cannot be
captured); contesting; scoring per beacon; a full surge; the clock ending
a round for the leader; a level round with nobody pressing (draw);
overtime held while the trailer presses, then settled after the grace;
overtime ending at its limit; death ending momentum and destroying the
aura (E1); momentum running out; a leaver's aura and panel swept (E2,
U1); the HUD made once with a panel each (text count); a round reset
clearing and remaking the round (E3, U2, layout 2, scores reset, rounds
kept); a second round win ending the match; a denial; B circling its
point.

Qualification scenarios for `verify/modequal` (phase3/e1-qual) are in
`examples/flagship/scenarios/`: 18 `scen_*` tests with event-log
expectations, covering the phases, overtime, scoring, cleanup and the HUD.
Checked without the harness, by its own method: the folder copied without
`scenarios/`, `scenarios.ovr` appended to `main.ovr`, then `overrust test`
on the copy (36 passed with default flags, `--goal size`, `--no-opt` and
`--experimental all`) and every log expectation matched against `trace
--test NAME --values --message-format json` with and without `--no-opt`
(0 mismatches) using the harness's `tracelog.py` read from 08c23125.
Removing the died cleanup (E1) from the copy fails `scen_death_cleanup`
and its log expectations. Writing them added two observations: the
helpers need names of their own (`sc_*`) because the copy carries
`tests.ovr` and its helpers along; and round 1's banner goes out at 0 s,
before anybody has joined, so it reaches nobody (round 2's reaches
everybody). T3 again limits the HUD scenarios to the strings each text is
created with.

## Recipe

Each copy is `examples/flagship` with `tests.ovr` emptied (tests never
reach a build) and one piece changed by textual replacement, checked to
compile with no diagnostic. For each copy, and for the same copy with the
probe below appended to `main.ovr`:

```bash
overrust stats COPY/main.ovr --json
overrust cost COPY/main.ovr --scenario full --seconds 120 --json
overrust cost PROBE/main.ovr --scenario full --seconds 200 --json
overrust compare BASE_PROBE/main.ovr PROBE/main.ovr --scenario all --seconds 200   # L3, L4, C1
```

```rust
rule "Probe: play" {
    wait(17);
    for s in 0..3 {
        teleport(players_in_slot(s, Team::Team1), vector(-32, 0, 0));
        teleport(players_in_slot(s, Team::Team2), vector(32, 0, 0));
    }
    wait(12);
    loop {
        for s in 0..3 {
            teleport(players_in_slot(s, Team::Team1), orbit_point());
        }
        if total_time_elapsed() > 60 {
            teleport(players_in_slot(3, Team::Team2), orbit_point());
        }
        if total_time_elapsed() > 100 {
            teleport(players_in_slot(4, Team::Team2), vector(-32, 0, 0));
        }
        wait(0.5);
    }
}
```

The copies: C1, the three owner helpers as `match`; L1, the panels as one
`panel_left` reading `local_player()` in the HUD rule, with U1 and the
`panels` pool removed; L2, a `board` array sorted each second and three
`right` lines; L3, `center: Vector` with the constant radius, then a
separate `centers` array; L4, `enum Stage { Warmup, Live, Overtime, Over,
Finished }` and `round_no`; L5, `Array<Any>` of `raw()` ids; L6, raw
`create_hud_text` and `create_progress_bar_hud_text` with
`last_text_id()`; L7, U1's sweep folded into E2; L8, `create_beam_effect`
with `Fx::adopt()`, and two constant-colour `Fx::beam`s; L9, `Fx::effect`
and `Marker::over` with `Color::White`, against the hand-written
creations with `Color::White`.
