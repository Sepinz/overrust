# Simulator fidelity, server load and runtime: the Phase II roadmap

> **Erratum (2026-12-13):** S7a's "entity pair: 138" was fitted at the wrong dose (n=96, not the measured n=9); it is 2414. See [errata-entity-pair-dose.md](../qualification/errata-entity-pair-dose.md).

Status: planned 2026-12-02 on `p2s/uncertainty` from main `a1e7b8b`
(1.0.0-rc.1). As of 2026-12-04, every part that needs no sitting is done
or deliberately deferred: see "Where each package stands" at the end. Owner: the simulation and runtime line of Phase II. The
compiler and language line is in [phase2.md](phase2.md) on `phase2/main`.

The simulator is the judge of every optimisation, the engine of
`overrust test`, `compare`, `cost`, `analyze --simulate` and the debugger,
and the only server-load model OverRust has. This plan makes it
substantially more faithful to the game, and makes it say so whenever it
is not.

The evidence is in [research/simulator/](../research/simulator/):
`inventory-docs.md` (114 documented limitations, each with source and
evidence status, and the in-game facts established so far) and
`inventory-code.md` (how the simulator works, every fallback in its
source, and value and action coverage: `values_cov.tsv`,
`actions_class.tsv`).

## Where it stands

This section is the starting point of 2026-12-02, kept as the baseline
the packages were planned against. Notes marked *Since then* say where
the code has moved (checked 2026-12-12); "Where each package stands" at
the end is the current audit.

* **Values:** 152 of the 266 catalog values are computed. The other 114
  come from an *oracle*: a hash of the value, its arguments, the event
  player, the tick and the seed. An oracle value changes every tick, so
  `Current Map` or a player's facing is a fresh random number each tick.
  Some of them are pure functions the simulator could compute exactly
  (angles, `Closest Player To`, `Players Within Radius`). Lists from the
  oracle collapse to one opaque element. (Since then S2 computes five of
  them, and the stand-ins hold and keep a list's shape: see its "Done so
  far".)
* **Actions:** 92 of 226 change simulated state. 132 are recorded as
  observable effects and change nothing. These include every movement,
  status, modifier and match-state action.
* **World:** players have one 200-HP pool, whatever the hero, and no
  armour, shields or statuses. They move only by `Teleport` to a vector.
  Events in the default world fire on a pseudo-random schedule unrelated
  to the program. Respawn is a fixed 2 s, and a pending respawn is not
  cleared by `Resurrect` (a defect). *Since then:* fixed in S4;
  `Resurrect` cancels the pending respawn (`sim/world.rs`, test
  `resurrecting_clears_the_pending_respawn`).
* **Scheduling:**
  * Rules run in list order, then player by player. That is measured for
    global rules only.
  * Conditions are checked every tick. The game re-checks a condition
    when what it reads changes (A18/A19). The on-change model exists but
    is off by default.
  * A tick stops at 50,000 actions, a constant of the simulator's own.
    The game closes a server on work inside one tick, a different
    criterion.
* **Numbers:** f64 arithmetic rounded to f32 after each operation, and
  `==` was exact. The game's `==` has a tolerance (A16) of unknown size
  (X9 pending). *Since then:* `==` uses an absolute band of 1/65536
  (`sim/value.rs` `EQ_BAND`, ledger `num.eq`); X9 (2026-12-09) bounds the
  game's band to [1.0014e-5, 1e-4), its exact size and its form at large
  magnitudes unmeasured.
* **Load:** work is counted by class, but no prices file exists. The
  2026-12-01 calibration gave negative prices, because the model is a
  linear sum of generic work plus surcharges, and that does not fit.
* **Uncertainty is not represented at all.** `Value` has no unknown or
  approximate form. A run does not record that it read an oracle value,
  executed an effect-only action, or relied on an unmeasured rule.
  Uncertainty lives only in comments and in `docs/testing.md`. *Since
  then:* S1 added the registry (`sim/fidelity.rs`) and the run ledger;
  `docs/fidelity.md` is generated from it.

The last point decides the order. Fidelity work replaces guesses one at
a time, and each replacement must be visible: which results depended on
the old guess, and which still depend on guesses.

## Principles

1. **Every behaviour has an evidence status.** *Measured* (an in-game
   check names it), *derived* (follows from measured behaviour or game
   data), *assumed* (a choice, consistent across the simulator),
   *unknown* (no basis; the oracle), or *contradicted* (the game is known
   to differ; kept only until replaced). The status lives in one
   registry in code, with the check ID or source.
2. **A run records what it relied on.** Every result carries its
   *assumption set*: which non-measured behaviours it exercised, how
   often, and first where. A test that passes only through unknown values
   says so.
3. **Never silently invent.** Where the game is unknown, the simulator
   keeps one deterministic rule (the differential tests need that), and
   records the reliance. Where a range is known but not the value (`==`
   tolerance, a sampled position), the simulator says that the outcome
   depends on it.
4. **Measured beats modelled.** Each package ends in an in-game paste
   whose rows decide the open questions. They are batched into sittings,
   so the user sits rarely.
5. **No silent behaviour change for the optimiser.** A fidelity change
   that alters simulated outcomes is run against the corpus and the
   differential generators. Differences are explained in the package's
   qualification report.

## Packages

Each package is a branch `p2s/<topic>` from `phase2/main`. It is
qualified on its branch (workspace tests, clippy, fmt, MSRV, the
generators at 2000, FUZZ 200k, corpus and snapshot comparison, and its
own new checks), then merged into `phase2/main` with a merge commit.

### S1. Explicit uncertainty (the fidelity ledger)

The foundation for everything below.

* `sim::fidelity`: a registry of behaviours, each with an ID (`num.eq`,
  `sched.rule-order`, `world.respawn-time`, `array.set-past-end`, ...),
  area, evidence status, the in-game check or source, and one line of
  description. Oracle values and effect-only actions are covered by
  class: every oracle value and every effect-only action is an unknown,
  named by its catalog name.
* `Ledger`: what a run relied on (ID, count, first tick, first source
  location). `Outcome` carries it, and the debugger can show it.
* Hooks at each decision point: the oracle, effect-only actions, `==`
  and ordering comparisons on non-identical numbers, the action cap,
  rule order within a tick, synthetic events, respawn, array index edge
  cases, string edge cases outside the measured ones, and the coercions
  in `value.rs` the game has not confirmed.
* Surfaces:
  * `overrust test`: per test, a "rests on" line. It lists unknowns
    first, then assumptions, then contradicted behaviours, and is quiet
    when everything was measured or derived.
  * `--fidelity strict` fails a test that rests on an unknown or
    contradicted behaviour.
  * `compare` and `cost` report the assumption set of each side.
  * JSON gains an optional `assumptions` field.
  * New diagnostics W0800-W0899.
* `overrust explain --fidelity` (or `overrust sim-status`) prints the
  registry: what the simulator knows, and how.
* The differential tests are unchanged in behaviour (both sides run the
  same rules). They gain a report of which assumptions the generators
  exercise, a coverage measure for the in-game pastes.
* Fix the stale documents the inventory found (STATUS limits, S12-S14,
  dummy bots, filtered rules, call depth).

Qualification: no simulated outcome changes. Snapshots of every
corpus, test case and generator run are compared with the
pre-package outcome, byte for byte.

### S2. Numerics and pure values

* **`==` tolerance.** Model the game's tolerance once X9 measures it.
  Until then (done 2026-12-03), `==` holds numbers within 1/65536 equal.
  The band was relative to the larger number (at least 1) until X9
  (2026-12-09) showed `1000 + 0.01` unequal; it is now absolute, which
  fits A16, N6, N8 and X9. It applies everywhere the game compares by `==` (Compare, vectors,
  `Array Contains`, `Index Of Array Value`, `Remove From Array`).
  Comparisons of numbers less than 0.1% apart are recorded as
  `num.eq-tolerance` (unknown), and `<`, `<=`, `>`, `>=` in that band as
  `num.order-tolerance`. `--fidelity strict` fails them.
* **f32 per operation.** Audit every operation for f64 intermediates.
  The game computes in f32; double-rounding cases are flagged. (Audited
  2026-12-04: see "Done so far (p2s/f32-audit)" below.)
* **Exact pure values.** Compute the oracle values that are pure functions
  of known state: angle values, `Direction From Angles`, horizontal and
  vertical angles, `Angle Between Vectors`, `Closest/Farthest Player To`,
  `Players Within Radius`, `Number Of Slots`, the hero lists. Coverage
  goes from 152 to about 170 values. Each is checked against a measured
  row or derived from documentation, and marked as such. (Started: see
  "Done so far" below.)
* **Stable oracle values.** An unknown value no longer changes every tick
  unless it is time-varying by nature. Each oracle value gets a
  volatility class: *static* (map, game mode, slot counts), *per-life*
  (hero stats), *slow*, or *per-tick* (facing, velocity, ray casts). The
  class is unknown-status data in the registry, so a test can no longer
  pass by a lucky draw on `Current Map`. Nor should a stand-in change with
  the last bits of its arguments (the f32 audit below). (Done 2026-12-04:
  see "Done so far (p2s/stable-oracle)" below.)
* **Oracle lists keep their length.** A list-valued oracle returns a list
  of opaque elements, so `Count Of` and loops behave like lists. (Done
  with stable oracle values.)
* Rows for behaviour sitting 1 (below): `verify/numerics.ow` (N1 to
  N13, one row per numeric ledger entry still Unknown: modulo by a
  negative number, `0 ^ 0`, trig domain, overflow, subnormals, `!=`,
  vectors and array searches against the band, `<` near equality,
  coercion, rounding modes, `-7 / 0`, negative, fractional and
  past-the-end indices), with X9 for the band's size; and
  `verify/arrays.ow` (R1 to R5: A3's spill stack, the nested cap,
  searches comparing arrays, slice bounds), with the self-checking
  pastes `recursion-spill.ow` (A3) and `struct-arrays.ow` (A4). Still to
  write: nested writes, string edge cases.

Done so far (p2s/pure-values, 2026-12-04, exact pure values, first part):

* Computed from the Workshop documentation (workshop.codes wiki), no
  longer oracle values: `Angle Between Vectors` (degrees; the vectors
  need not be normalized), `Angle Difference` (wrapped to within 180
  either way, positive if the second angle is greater), `Closest Player
  To` and `Farthest Player From` (by distance, optionally of a team), and
  `Players Within Radius` without a line-of-sight check (with one it
  stays an oracle value: there is no map geometry, S5). The player values
  read the simulated positions, as `Position Of` does, and stay volatile
  for on-change conditions.
* What the documentation leaves open is a ledger entry, Unknown,
  recorded only when it decides a result: `geom.zero-vector` (a zero
  vector gives 90, as of normalized vectors with `Normalize`'s zero),
  `geom.half-turn` (a half turn is +180), `world.nearest-player` (dead
  players count, a tie goes to the first in player order, no player
  gives null) and `world.within-radius` (a player at the radius, to
  within 0.1% of the larger and at least 0.001, and a dead player count;
  a negative radius holds nobody, recorded whenever it occurs). A
  distance or radius that is not a number is recorded as well (none can
  arise from a program: values are 32-bit numbers, NaN made 0). The order
  of `Players Within Radius` (player order) is unmeasured; the entry says
  so, and it is not recorded. The analysis does not fold the angle values
  (they stay world reads in `analysis/facts.rs`), so no warning rests on
  an unrecorded convention. `verify/geometry.ow` (sitting row 2l, rows
  G1 to G7, played alone) asks the game; a tie needs two players and has
  no row.
* Not done: `Direction From Angles` and the horizontal and vertical angle
  values. The documentation gives no zero direction for the horizontal
  angle, and its vertical sign differs between articles (`Direction From
  Angles`: 90 is up; `Vertical Facing Angle Of`: increases looking
  down). They wait for a row that measures the convention, as do `Number
  Of Slots` (game settings) and the hero lists (their order).

Done so far (p2s/f32-audit, 2026-12-04, the f32 audit):

* **One operation is exact.** Every value is rounded to 32 bits after
  each catalog operation. For one operation (`+`, `-`, `*`, `/`, modulo,
  min, max, square root) that equals the 32-bit operation: f64 holds
  more than twice f32's precision plus two bits, so rounding twice gives
  the same number. `eval.rs`'s test
  `single_operations_round_as_32_bit_arithmetic` checks over a million
  pairs, normal, subnormal and large. Powers and trigonometry go through
  the f64 library, whose results the game's own library need not match
  to the last bit either way; nothing records them.
* **Values made of several operations keep f64 inside:** `Distance
  Between`, `Magnitude Of`, `Dot Product`, `Cross Product`, `Normalize`,
  `Direction Towards`, the degree forms of the trigonometric and arc
  values (the conversion is a second operation), `Arctangent`, `Angle
  Between Vectors`. The game probably rounds between the steps, a
  difference of a few units in the last place.
* **Where that can change a run.** A comparison of two numbers that
  close already lies in the `==` band or the 0.1% band and is recorded
  (`num.eq-tolerance`, `num.order-tolerance`); a fractional index is
  recorded whenever it occurs (`array.fractional-index`); halves round
  as check X8 measured. What remains is a rounding, modulo or random
  bound that lands within a few units of its edge; nothing records it,
  because a value does not say how it was computed and recording every
  such operation would mark nearly every run.
* **Measured on the corpus** (evidence/s2-f32-audit): the same simulator
  with those values computed in 32 bits throughout changes the
  fingerprint of 294 of 793 runs (44 programs), mostly in numbers only;
  in 38 runs of 5 programs (25, 31 to 34) it changes what runs (the
  action and value counts), and no run ends differently or at another
  tick. In each of the five, the first difference (`overrust trace`) is
  an oracle stand-in (`Direction From Angles`, `Horizontal Angle From
  Direction`, `Ray Cast Hit Position`) whose argument came from
  `Direction Towards` or `Distance Between`: the oracle hashes its
  arguments (numbers to 1e-6), so a last-place difference draws another
  stand-in. With numbers hashed coarser (32 bits less 8 mantissa bits)
  the 38 runs fall to 16, in the same programs. No traced difference
  was a rounding, modulo or comparison edge. The 16 that remain with the
  coarse hash were not traced (they are duel and brawl runs, and `overrust
  trace` runs the default world); a coarser hash still splits at its
  bucket edges. So the simulator keeps f64
  inside these values, and the finding goes to **stable oracle values**
  above: an oracle value should not change with its arguments' last
  bits.

Done so far (p2s/stable-oracle, 2026-12-04, stable oracle values and
oracle lists; qualification note
[phase2-S2-stable-oracle.md](../qualification/phase2-S2-stable-oracle.md)):

* **Each oracle value has a class** (`sim/oracle.rs`, listed in
  `docs/fidelity.md`). The class is the simulator's reading of what the
  value is, not a measurement:
  * *static* for the run (16: the map, the mode, slot counts, hero
    lists, icons, the angle values of a direction, `Nearest Walkable
    Position`, `Spawn Points`); no action changes any of them;
  * *per player* (3: `Max Health Of Type`, `Max Ammo`, `Allowed
    Heroes`), for each player and the hero it plays. The design said
    per life, but nothing in the simulator marks a life;
  * *not while the game is in progress* (5: setup, assembling heroes,
    waiting for players, between rounds, match complete): false, since
    the simulator's `Is Game In Progress` is always true and the
    documentation's phases exclude one another (not measured).
    Declaring a result does not change them, and the run records the
    action as ignored;
  * *the match* (12: the round, objectives, sides, flags, control
    mode, sudden death): held for the run until an action in the audit
    draws it again; in game play moves them, which the simulator does
    not model;
  * *slow* (11: statistics and counts, statuses, `Weapon`,
    duplication, `Is Portrait On Fire`, `Entity Exists`): drawn again
    every 312 ticks, about 5 seconds, each value at its own tick,
    unless the held state below sets, settles or derives it;
  * *per tick* (60), as before.

  `Is Hero Being Played` and `Assist Count` are computed from modelled
  state instead.
* **Held values follow the state they depend on** (`sim/held.rs`,
  `held_audit.rs`, `held_derive.rs`). Each of the 26 per-player, match
  and slow values has a spec: kept for each player,
  entity or the match, and for each variant (a status, a clip); its
  numbers; whether it is kept per hero; and whether it is drawn,
  derived from modelled state, or drawn together with the values it
  must agree with. An audit lists every action that changes a held
  value in game, with what the simulator does:
  * *sets* the value the action gives, for the players and variant it
    names, for as long as the action says (`Set Max Ammo` and `Set
    Weapon` until the hero changes, `Set Status` for its seconds and
    then false, `Clear Status` until set again);
  * *draws it again* where the result is not known (the match values
    after a declare or restart action, the flag after `Move Player To
    Team`);
  * *follows modelled state* (`Set Max Health`, forcing a hero, dummy
    bots where bots exist, `Damage`, `Heal` and `Kill`);
  * or *does not follow it*, and the run records the action as ignored
    rather than invent a transition (health pools, `Stop Forcing Player
    To Be Hero`, the phases).

  The world's damage, healing and deaths reach only the statistics of
  the players involved. Derived values: `Entity Exists` (tracked
  entities until destroyed; one held draw for an untracked one);
  `Max Health of Type` (the world's maximum, split); the counts
  (drawn at the start plus the world's deaths, never down); `Player
  Stat` (agrees with the counts, otherwise only grows). Drawn together:
  the sides (never both, Team 2 opposite Team 1), a flag and its
  carrier (of another team, stable when others join), Echo's
  duplication. A hero's counts are shares of the player's, the same
  share for each count; the other statistics are independent draws.

  Every other catalog action is in one of twelve reviewed groups with
  the reason it changes no held value, and a test fails on an action
  in neither. Tests run every catalog action through the simulator's
  own world-action path (`Sim::world_effects`) in three worlds and
  check that exactly the named values move, for the named players
  only.
* **The class is not a ledger entry.** The value stays `oracle:<value>`,
  unknown, and the ledger does not say that a draw held: a rule gated
  on a held stand-in fires, or not, for the whole run, by the seed. A
  value given a player (or players) where it expects a position is
  drawn per tick whatever its class. For on-change conditions:
  * a static value with no vector parameter is stable;
  * the phases change with events, as `Is Game In Progress` does;
  * the rest are volatile.

  Every counting mode applies the same actions and world events to the
  held state, so the modes draw alike (tested with a watched
  condition).
* **The hash** no longer takes the tick or the event player for held
  values. It takes whole numbers exactly, other numbers to 15 bits of
  mantissa, and -0 as 0, so a stand-in no longer changes with an
  argument's last bits; a coarser hash still splits at its bucket edges.
* **Lists** keep a list's shape, by assumption, not as game facts:
  * `All Heroes` holds every hero, and `Allowed Heroes` too until an
    action sets it;
  * the three role lists split every hero into three by the seed;
  * a list of players is a subset of the players, as before;
  * other list values hold 1 to 8 opaque elements (8 is arbitrary).
* **Limitations** (not established, listed in the qualification note):
  a cleared or lapsed status stays false though play can apply one;
  `Match Round` may go down after a declare action; kills and respawns
  clear nothing held; scores and match time move no match value;
  statistic modifiers, environment credit and assists move no
  statistic.
* **Measured on the corpus** (793 runs, 5 repetitions, evidence
  s2-stable-oracle-r4; each world runs under two counting modes, and
  both end alike in every world):
  * 588 runs in 74 of 100 programs end with another fingerprint, and
    486 runs in 61 programs change what runs;
  * work is 4.8% higher: actions -27%, values +5.4%, array elements
    +23%;
  * 30 runs (15 worlds) in 6 programs end differently; a scratch
    observer printed the held reads and the actions of the rules
    involved in each.

  The changed endings (traced in the qualification note):
  * Programs 0 and 1 (Doomfist "Decay best defense shields") overran
    in brawl at tick 281 in the base. Now players 10 and 11 have a
    `Max Health` of 0, `Max Health Of Type(Health)` is derived as 0,
    and the loop's condition is false at tick 64 (measured).
  * Programs 11 and 15 (the same program) ran into an action limit at
    tick 0 to 4 in a no-wait loop on the phases, a state the game
    cannot reach; with the phases false they run to the end.
  * Program 27's game-over rule draws `Random Real(0, 100)` at tick
    302 to 305 and takes a waiting loop or a no-wait one by it. Held
    reads take no random draws, so the draw differs because the run
    took a different path before it (read from the program; the first
    differing branch was not traced). Two runs now stop and two now
    end (measured values in the note).
  * Program 93 (full) reads only static values; at tick 611 player 8
    meets a `Loop If Condition Is True` whose subroutine aborts at
    once while the per-tick `Throttle Of` holds within the tick.

  These are outcomes of stand-ins, not findings about the programs.

### S3. Rule scheduling and condition evaluation

* **On-change conditions by default** (A18/A19 measured). A condition
  is re-checked when a value it reads changes, plus a sampled re-check
  for values the game samples (A20: `Position Of` caught 0.24 of rises,
  ray casts 0.20, `Update Every Frame` 0.99). A sampled value makes the
  outcome sampling-dependent. The simulator then records
  `cond.sampled`, and in `--fidelity strict` runs both a "seen at once"
  and a "seen late" schedule and reports whether they differ.
* First false condition stops evaluation (S12, measured): keep, mark
  measured.
* **Rule order.** Global rules in list order are measured (E9). Each
  Player rules relative to global rules, and the first player's arrival
  (A23), were unknown when this was written. Since 2027-01-01 (e35, e36,
  e38.ow): in each tick one pass over the player rules, then one over the
  global rules, each in list order; waits that end, conditions that became
  true and rules begun by Start Rule take their turn at their rule's place.
  That is the simulator's only order; the alternatives are gone. The
  simulator still records `sched.order-mixed` where an outcome depends on
  it, since not every case was read.
* Events reach rules one tick later (T12), a waiting rule drops events
  (T13, E18), a rule without a wait runs twice (T17): keep and mark
  measured; check every event path follows them.
* **Tick budget instead of an action count.** The stop criterion becomes
  the per-tick work estimate of S7. The 50,000-action cap stays as a
  safety net, recorded as `sched.action-cap`.
* Restart-When-True waits in player-event rules (currently ignored).

Done so far (2026-12-03, `p2s/uncertainty`):

* Restart When True in a waiting player-event rule restarts it, as in an
  ongoing rule (`sched.restart-event-rule`, unknown: the Workshop's
  description names no rule kind, and no rule was checked in game).
* Rule order is recorded only where it can matter: when a global rule
  and a player rule use one variable in one tick, one of them writing it
  (`sched.order-mixed`). Reads commute and are not recorded. Since
  2026-12-07 the first tick is measured (`s1-init-order`): the global
  rules' first pass runs with no player present, before any player rule,
  so a first-tick use is not recorded; `sched.first-tick-order` gave way
  to `sched.join-tick` (below).
* A rule that starts, ends or restarts on a change of what its conditions
  read, seen at once, is recorded when the game may see it late:
  `cond.sampled` (contradicted: `Position Of` and ray casts outside
  `Update Every Frame`, A20), `cond.random` (contradicted: a random value
  drawn again at a re-check, 2026-12-21) and `cond.volatile` (unknown:
  time, facing, health and the other values that change without an event).
  A rule true at its first check is not recorded.
* `verify/schedule.ow` (Q1 to Q3) asks the game for the order of global
  and Each Player rules in the first tick and later (A23), and for
  Restart When True in an event rule.

* `Config::schedule` holds the alternatives (the one for rule order was
  removed on 2027-01-01): conditions on sampled or unmeasured values re-checked every
  4 ticks at each instance's own phase (about the quarter of rises A20
  saw; the game's re-check on a variable written meanwhile is not
  modelled, so this errs late). `--fidelity strict` re-runs a test that
  relies on `cond.sampled` or `cond.volatile` under
  the matching alternative: a changed verdict fails it, an unchanged one
  settles that reliance. No alternative settles `cond.random`, so strict
  fails a test that relies on it. `sched.join-tick` is settled the same way, and
  strict runs it for every test with players whether or not the reliance
  was recorded (`p2s/join-tick`): the detector missed 374 of the 460 runs
  `tests/join_tick_impact.rs` found to differ. The alternative was then
  `Schedule::join_next_tick`; since `p2s/join-delay` it is two runs, the
  players joining at the earliest and the latest delay measured (49 and
  84 ticks after the first pass, `JOIN_DELAY_MEASURED`), below.
* Players join after the global rules' first pass (2026-12-07,
  `p2s/first-global-pass`): Session 1's `s1-init-order` saw a first pass
  with no player (`O2 GLOBAL SAW: 0 -1`), the host's join rule after it
  (`O1 10`, `O3 1`) and a later bot joining with two (`O4 10 2`). In
  which tick they join was not measured then: the simulator seated them in
  the same tick, right after the pass, and `Schedule::join_next_tick` at
  the start of the next (both replaced by `Schedule::join`, below).
  `sched.join-tick` (unknown) is recorded when
  a player rule in the join tick and a global rule in tick 1 use one
  variable, one writing it; `tests/join_tick_impact.rs` lists the
  corpus programs whose outcome depends on the choice.
* The join delay and the slot (`p2s/join-delay`, 2026-12-07): probes
  `jt-tick`, `jt-slot` and `jt-slot-fill` (`evidence/join-tick-2026-12-07`)
  showed neither timing above: the host joined 49 to 84 ticks after the
  first pass in eight runs, lobby AI over the ticks after. `Schedule::join`
  is now `Join::After(JOIN_DELAY_TICKS)` (60) by default, the host first
  and each further player one tick later; `Join::SameTick` and
  `Join::NextTick` stay as explicit options that match nothing the game
  does. `sched.join-tick` is assumed: the delay varies in game and the
  simulator picks one. The spread is not modelled: the simulator joins
  each further player one tick after the one before, where lobby AI
  joined over the 21 to 26 ticks after the host (J6: the host at 56, the
  last at 77 and 82). Strict runs a test with players again at both
  measured extremes, 49 and 84 ticks. A first-pass bot in a joining
  player's slot leaves when the player joins (`Entity Exists` false) and
  the player takes the slot: measured for the host in Team 1
  (`sched.join-slot`, S1 to S5) and for other players' slots, a Team 2
  slot included (`sched.join-slot-other`, O). The bot fires `Player Left
  Match`, whose `Event Player` already reads as a missing entity
  (`sched.join-slot-left`, measured, O, JF; recorded where a rule handles
  it); only a rule with no team, slot or hero filter sees it. The bot
  stays for the join's own tick and leaves at the start of the next
  (`sched.join-slot-tick`, measured, JF F4 to F6). For a player who left,
  `Hero Of` and `Slot Of` give 0 and `Team Of` gives `All Teams`, as
  measured; the other values (health, alive) are not measured and keep the
  player's last state. A bot a `Destroy Dummy Bot` removes fires `Player
  Left Match` in every world (`sched.destroy-left`); a filtered rule is
  matched against the player as they were (assumed). `simulate`, `test`
  and the debugger get the measured join.
  The decision aids, profile-guided compile (`profile_all`),
  `overrust cost`, `overrust compare` and `--analyze`, judge steady
  state and keep `Join::SameTick` (`Scenario::config_for_decisions`),
  which keeps their output unchanged; moving them is a separate,
  reviewed change.

* Work is counted under the strict on-change model by default
  (`ConditionModel::OnChangeStrict`): a condition check counts when a
  value it reads changed, may have moved (volatile), or an event changed
  an input. A18, A19s and A19n support it over the plain on-change model
  (a rewrite with the same value showed no load). Behaviour never depends
  on the model. Measured on 244 programs (the repository's and the
  migrated corpus), four worlds, 10 s each
  (`tests/onchange_impact.rs`; evidence in
  `C:\OverRust-durable\evidence\s3-onchange`):
  * condition checks fall to 53.3% of every-tick, condition values to
    67.3%, and all work (an action or check 1, a value 0.25) to 80.6%;
    conditions are 42% of the work instead of 53%;
  * no warning changes: no W06xx check reads a condition model (W0602
    and W0654 count actions and their values; W0650 to W0653 are what a
    run did, and the model never changes a run);
  * `condition-order` (experimental, the one profile-guided decision that
    reads condition statistics) decides differently for 127 of about
    3,650 rules it reorders, in 50 programs, when its profile weighs
    only the checks the model makes (`sim::profile_model`). The compiler
    line decides whether the pass takes that profile.
* A provisional tick budget stops a tick on work, as the game closes a
  server on work inside one tick: 100,000 units, an action 1 and a value
  0.25 (`Config::tick_budget`, `sim::TICK_UNITS`). Runs it stops record
  `sched.tick-budget` (assumed: neither the prices nor the budget are
  fitted). The 50,000-action cap stays as the safety net behind it
  (`sched.action-cap`). On the same 244 programs the budget stopped 18
  runs, each in the tick the cap would have stopped it, a few actions
  earlier; no run that ended before now stops. S7 replaces the prices
  and the budget with fitted ones; until then the budget stays
  provisional and is reported as such.

### S4. Players, bots, health and damage

* **Hero data.** Per-hero health, armour and shields as a data table with
  its source and game build, kept as data, not code. The values come
  from the game: an in-game paste reads `Max Health`, `Health Of Type`
  and `Max Health Of Type` per hero. Until measured, the table is
  `derived` from public hero data, or the pool is `unknown`.
* **Health model.** Health pools by type (health, armour, shields), with
  the documented armour reduction marked derived until measured. Also
  `Set Player Health`, `Set Max Health` on the hero's pool, damage and
  healing modifiers (`Set Damage Dealt/Received`, `Set Healing ...`),
  DoT and HoT over time with their stop actions, and statuses that change
  outcomes (invincible, phased out, frozen, stunned, knocked down)
  with their durations (A24a).
* **Respawn.** Fix the pending respawn that `Resurrect` and `Respawn` do
  not clear. Respawn time by game mode and `Set Respawn Max Time`,
  disabled respawn, `Has Spawned`, spawn rooms, hero select.
* **Dummy bots.** Created and destroyed bots are full players (event
  T7/T8, L5/L6 measured). Bot movement is barely affected by
  acceleration (0.16 m/s measured), so movement actions on bots are
  modelled as such.
* Teleport to a player's position.

Done so far:

* `Resurrect` and `Respawn` cancel the pending respawn, so a player
  resurrected and killed again is not respawned by the first death's
  timer.
* `Teleport` to a player moves to where that player stands.
* `Set Player Health` sets a living player's health within 1 and the
  maximum and does nothing to a dead one (`world.set-health`, read in
  e21.ow, 2026-12-31: 0 leaves the player alive at 1). Health reads record
  `world.hero-health` (measured, heroes.ow): each hero's own pools; how
  damage takes them is `world.health-pools` (assumed).
* In the test world a dead player respawns after 10.1 s, as read in
  Skirmish (e22.ow B0, 2026-12-31; other modes are assumed alike,
  `world.respawn-time`). The profiling worlds keep 2 s, which goes with
  their invented deaths: with 10.1 s the koth world never reaches overtime.
  `Set Respawn Max Time` shortens it to 2 s less than the maximum, at
  least 2 s, a rule chosen because it fits the three maximums read; `Disable Built-In Game Mode Respawning` keeps a dead
  player dead (a pending respawn is dropped) until respawning is enabled
  again, which starts a full delay (`world.respawn-settings`, assumed).
  `verify/heroes.ow` (sitting row 2g) reads every hero's pools for the
  hero data.
* `Set Damage Dealt` and `Set Damage Received` multiply the `Damage`
  action (`world.damage-modifiers`, e21.ow). `Set Healing Received`
  multiplies the `Heal` action and `Set Healing Dealt` does not
  (`world.healing-modifiers`, e29.ow). A `Heal` soon after damage from
  the other team gives 0.7 of its amount, 0.85 for Reinhardt
  (`world.heal-amount`, e30.ow); when that ends, between 2 and 3 s, and
  other heroes are assumed (`world.heal-amount-other`). Pools by type, armour,
  over-time effects and statuses wait for the hero data.
* The bot world, `--scenario bots`: the default skirmish in which
  `Create Dummy Bot` adds a player (slot, team, its player rules) and
  the destroy actions remove it (`world.bot-behaviour`, assumed: a bot
  stands still and takes part only in the synthetic events). Named
  only: not in `all` nor in the default profiling set, so no default
  output moves.
* **Open: bots in the default profiling set.** Decided no on 2026-12-03
  (compiler line). Measured with bots added to the set
  (evidence/s4-bots2): default goal +3 elements on 6 of 420 inputs,
  `--goal speed` +3 to +33 on 18, no W06xx change; run work differs in
  28 of 92 programs (79.4% in total). That gain rests on profiles only
  the bot world justifies, most of the work difference is an oracle
  stand-in loop spinning differently (57.m.ovr's ray casts), and the
  world rests on `world.bot-behaviour` (assumed) and
  `world.bot-entity` (unknown). Bots stay opt-in (`--scenario bots`).
  Revisit, with the same comparison, when S5 movement gives bots
  something real to do or events.ow row T18 confirms Last Created
  Entity after Create Dummy Bot.
* In the standard worlds `Is Dummy Bot` is false for every player: they
  ignore `Create Dummy Bot`, so no player in them is a bot. It was an
  oracle stand-in, which made programs that test for bots run as if
  some players were.
* Where bots exist (the bot world and `overrust test`'s), `Last Created
  Entity` after `Create Dummy Bot` is the new bot, as the corpus's
  programs assume (`world.bot-entity`, unknown; events.ow row T18
  checks it). In the standard worlds it stays a handle.

### S5. Movement and space

A deliberately bounded model: enough for programs that read positions,
not a physics engine.

* Velocity and acceleration (`Start Accelerating`, stacking measured in
  A24c; `Apply Impulse`, `Set Move Speed`, `Set Gravity`, throttle,
  forced position, attach). Positions integrate per tick, and
  `Velocity Of`, `Speed Of`, `Is On Ground`, `Is In Air` and
  `Is Moving` follow from the integration.
* No map geometry: line of sight, ray casts, `Nearest Walkable Position`
  and `Is On Wall` stay unknown. They are stable within a tick and use
  the volatility class of S2. An optional flat-world mode (ground plane
  at y=0, no walls) is labelled as such in every report.
* Player inputs come from the scenario (buttons, throttle): scripted
  scenarios state them, and the default world draws them, recorded.

### S6. Events, reevaluating actions and persistent entities

Done so far (p2s/action-events, 2026-12-03, for the compiler line's
review):

* `Damage`, `Heal` and `Kill` with a source fire their events (Took and
  Dealt Damage, Received and Dealt Healing, Player Died with its
  Attacker, Final Blow, Elimination) in every world, with the amounts
  dealt, beside the synthetic events; with no source they fire none
  but Player Died. Event Damage, Event Healing, Attacker, Victim and
  Healer are then the action's, not oracles. The perf baseline's
  verify program does about 5 more actions a second from it.

Done so far (p2s/entities, 2026-12-04, for the compiler line's review):

* **Persistent entities re-evaluate** (`sim/recurring.rs`). A text,
  effect or icon made with a re-evaluating option is kept while it
  lives. From the tick after its creation until a destroy action
  removes it, the parts its option names whose arguments can change are
  re-evaluated once per tick, after the rules, in its creator's context
  without the event's values. The simulator records
  `entity.reevaluation` (assumed). Lifecycle: a creation the game
  refuses (over the 128 texts) makes nothing and re-evaluates nothing;
  one created and destroyed in the same tick never re-evaluates; a
  destroy-all ends them all. A player leaving keeps its entities: L6
  measured that the text stays; that they go on re-evaluating is
  inferred (`entity.after-leave`, assumed). Damage and heal over time
  end by themselves; they are not tracked and re-evaluate nothing.
  Also assumed, in `entity.reevaluation`'s text: one evaluation for all
  viewers (the game may evaluate per viewer, a `Local Player` string
  most plausibly), and constant parts cost nothing (A25 measured that
  they show, not their cost). A resource-limit stop inside a
  re-evaluation ends the run, as in a rule.
* **Recurring work is its own class**, `reevaluation`. It is not a
  value and not a surcharge, so the tick budget does not see entity
  re-evaluation until S7 prices it (how surcharges, defined as extra
  over the generic value class, combine with a separately priced
  `reevaluation` is to settle in S7). It is counted to the rule that
  made the entity or started the chase.
  Re-evaluating chases moved their per-tick destination and rate values
  from `value` to this class; they were counted to whichever rule ran
  last. A chase without re-evaluation no longer evaluates its arguments
  twice when it starts (it counted them twice and drew random values
  twice). These two chase changes move `value` counts, so profiles,
  the tick budget's stops and the `--goal speed` inputs can move for
  programs with chases (the corpus comparison found no output change).
  Chases keep their own schedule, now ledgered (`chase.reevaluation`,
  assumed): they step before the rules, from the tick after the start
  (the game may reuse the start's evaluation for the first step), and
  never end on arrival, so a re-evaluating chase is charged every tick
  until stopped. `Wait Until` stays the waiting rule's own `value` work: the
  condition is checked in that rule's thread.
* **No work for what cannot change**: constant parts are skipped
  (`reeval::seen`). A re-evaluation with no `If-Then-Else` or array
  lambda evaluates the same number of values every tick, so it is
  evaluated once and the count reused. One whose every choice (an
  `If-Then-Else` condition, an array lambda's array and body, an array
  search) depends only on constants, variables, its event player,
  `Local Player` and the roster (who is in the match, their teams,
  slots, heroes and lives) is reused until a variable its last
  re-evaluation read changes value or the roster changes. Both are
  exact relative to the simulator's own model (they count what
  evaluating would), not a claim about the game; debug builds evaluate
  everything anyway and check every reuse, and each S-package
  qualification runs that build over the corpus (`assert_sweep.py`).
  `Local Player` keeps the oracle's answer from the entity's creation
  (part of `entity.reevaluation`): the game's is each viewer's own and
  does not change.
  Without accounting (`simulate_unaccounted`) nothing is re-evaluated.
* **Measured and assumed limits** are told apart (`Kind::limit_check`,
  the *Entity limits* table of `docs/fidelity.md`): the 128 texts are
  measured (L1). No limit is applied to effects, beams and icons, and
  past 128 alive the simulator records `entity.cap` (unknown, F19).
  `Start ...` actions, health pools, `Set Objective Description` and
  `Create Projectile Effect` with a re-evaluating option record
  `entity.ongoing-reevaluation` (assumed): their parts are not modelled
  and their recurring work is not counted.
* `verify/entities.ow` (rows N1 to N6) asks the game for the schedule
  (watched rows) and the effect, icon and beam limits (INFO rows).

* **Events caused by actions** (damage, healing, kills, joins and
  leaves) follow the measured rows in every world, not only the scripted
  one. Death from `Kill` stays unknown until A1 resolves (F6): the
  simulator records `event.kill-death`.
* **Reevaluation over time.** HUD texts, in-world texts, effects, icons,
  beams and progress bars with re-evaluating arguments are live
  entities. Their arguments are re-evaluated on the measured or assumed
  schedule (every tick, or on change; G2 pending). The work is counted
  in its own class, because the v0.9 passes target it and S7 must price
  it.
* **Entity limits.** Texts are capped at 128 (measured). Effects, beams
  and icons have an unknown cap (F19); a sitting row measures it. Until
  then, past 128 live entities the simulator records `entity.cap`.
* `Chase` and `Wait Until` on the same footing: they re-evaluate, and
  the work is counted.

### S7. Server-load model v3

The 2026-12-01 sittings showed:
* the game closes a server on work inside single ticks, not on the
  average readout;
* single heavy calls cost a whole tick (`Nearest Walkable Position`);
* state re-issues on bots are very expensive;
* conditions cost when re-checked, not when they exist;
* a linear generic-plus-surcharge fit gives negative prices.

The model therefore becomes two quantities and a pressure term, fitted
with honest intervals.

* **Per-tick work vector** (from the simulator, per class, per tick, per
  rule instance), including the classes S3 and S6 add (condition
  re-checks, reevaluation, entity churn, bot state re-issues, extreme
  calls).
* **Tick cost** `c_t = sum_k p_k * w_kt`, with non-negative prices
  `p_k`, and **extreme calls** priced in fractions of a tick (a
  `Nearest Walkable Position` is about one tick).
* **Sustained load:** the game's `Server Load Average` modelled as a
  moving average of `c_t` plus a base. The base depends on map, players
  and bots, and is measured per harness setup.
* **Burst risk:** the probability that a tick exceeds the server's tick
  budget, from the per-tick distribution of `c_t`. It is calibrated on
  the observed closures (8 to 16 `Nearest Walkable Position` calls in
  one tick, re-issues on 4 bots every tick) and on the observed
  survivors.
* **Resource pressure:** live entities, live reevaluating arguments,
  rule instances (S14: +30.4 for 200 instances) and conditions at
  start-up (E6: 600 rules closed in hero select), as separate terms
  whose prices are fitted, not assumed.
* **Fitting:** non-negative least squares with block bootstrap intervals
  over sessions, so the between-game spread (D5) is in the interval.
  Model comparison: generic-plus-surcharge, per-class, and per-class
  plus pressure, by held-out sessions.
* **Refit first** from the 2026-12-01 figures, then design load sitting 2
  for identifiability. The raw readings of that day were never committed
  (`bench/out/load-2026-12-01`) and were lost with the drive that held
  them on 2026-12-02: the refit can use only the figures recorded in
  `docs/qualification/v0.9.0.md` and the sitting notes, with their
  intervals as published, and says so. Sitting 2 is the first source of
  raw data again, kept as sealed evidence outside the repository. It is a
  factorial design that varies the classes independently, at fixed
  bursts, with the array operations Phase II's data layout needs (indexed
  reads and writes at depth 1 and 2, append and remove on long arrays).
* **S7a result (2026-12-04): provisional, refit from published
  figures.** `verify/load/refit.py` sets the published B - A figures
  against the simulator's per-tick work of the same pastes
  (`crates/overrust-cli/tests/load_series.rs`). It fits non-negative
  prices by weighted least squares.
  * **What the fit uses.** It uses 26 of the 29 figures (17 calibration,
    12 optimisation counting second sessions). O7's two figures and S13
    are left out; that choice was made after seeing the misfits. With
    them kept, per-class chi2 is about 25,600 under strict counting
    (31,100 every-tick); O7 alone is -124 and -91 standard errors.
  * **What is measured and what is assumed.**
    * Measured: only the figures and their intervals.
    * Simulated: the work.
    * Assumed: on-change-strict condition counting. It is the
      simulator's assumption, supported only qualitatively by A18 and
      A19 (no load in game where strict counting finds no checks).
  * **Both models are rejected.** Chi2 only ranks them:
    * per-class, strict: 1912 on 18 degrees of freedom;
    * per-class, every-tick: 7435;
    * generic plus surcharges: 6330 strict, 9556 every-tick.

    That is about 100 per degree of freedom at best. Either the
    within-session intervals understate the error (D5), or the classes
    miss a factor. Leave-one-experiment-out error: 16.7 standard errors
    strict, 25.2 every-tick, over 22 figures. The four figures that alone
    move a term (P:call_subroutine, P:entity_pair, P:raycast,
    P:start_rule) cannot be held out.
  * **Prices, per-class, load units per 1000 per tick.** The bootstrap
    intervals are centred on the published figures and are much too
    narrow, given the chi2. Prices that do not depend on the condition
    model:
    * value: 4.0
    * custom string: 22
    * raycast: 41
    * array element: 2.3
    * entity pair: 138

    The condition-check price depends on the condition model: 9.2
    strict, 30.5 every-tick. The condition-value price is 10.5 strict.
  * **Not identified.**
    * Action fits at 0, with a profile upper bound of 4.7. It is pinned
      at the bound, not measured: an action's column moves almost
      exactly with its value's (P:action 1000 against 1000.1).
    * Start rule fits at 0, with an upper bound of 16.
    * Call subroutine (0.8, bootstrap [0, 2.0]) is below the noise and
      is not given as a price.
    * Entity pair and custom string are partly confounded: P:entity_pair
      moves both, and only P:custom_string also moves custom string.
  * **Largest misfits, strict, in standard errors:**
    * P:condition_value: +32 (31.7 published, 18.5 fitted).
    * S14: -20 (30.4 published, 39.1 fitted).
    * S12: +17. It reads +6.9 in game but has no work under strict
      counting. Its gated conditions read globals that nothing writes,
      as A18's do, and A18 cost nothing. S12 contradicts strict counting
      as the simulator does it. Either the game re-checks a condition
      using `Distance Between` or `Vector` (S12's form, not A18's), or
      something else in S12 is re-checked. Not resolved.
    * P:condition_check: +11.
    * P:start_rule: -4.1.
    * P:action: -3.8.
  * **Untested hypotheses about the left-out figures.**
    * O7 (-92 and -109 in game; a few dozen units of work simulated)
      may need a class for re-issuing bot state.
    * S13 (+4.5 for 4 bots against none) may be base load. The bots
      term (1.1 per bot) fits that one figure exactly, so it tests
      nothing.
  * **Unpriced.**
    * `reevaluation`: O8's difference is below the floor, and
      P:reevaluation has not run.
    * `nearest_walkable`: dropped from the harness.
  * **Accounting.** Each class is counted once per tick:
    * the series is taken after the entities' re-evaluations;
    * actions, values and conditions come from the tick's own counters;
    * the every-tick and strict condition columns are separate.

    A run with a series has the same cost, globals and effects as one
    without; strict counts per tick are kept only when a series is
    asked for. An entity pair is the mean of creates and destroys, and
    the script reports any experiment where they differ (none do). The
    first tick of each block runs the harness's block hooks: several
    hundred units of work, and about 9,000 in P:reevaluation, where its
    texts are created. That tick falls in the block's dropped start.
  * **Evidence.** The series, report and inputs are kept in
    `C:\OverRust-durable\evidence\s7-refit`. No prices file is
    written, and `cost --prices` uses nothing from this refit.
  * **What load sitting 2 must separate:**
    * an action from its value;
    * condition checks from condition values (they move together in
      A19n, P:condition_check and S14);
    * S12's condition form from A18's.

    It must also test a class for bot state re-issues, run
    P:reevaluation, and repeat sessions to measure the spread between
    games.
* **S7b, load sitting 2 designed (2026-12-04).** `verify/load/load2/`
  holds one A/B paste per question the S7a refit left open, in
  `experiments.LOAD2`:
  * an action apart from its value (B: `x = a; y = b`, A: `x = a + b`);
  * rule checks apart from condition values: 4 bots under 100 Each
    Player rules of one condition against 20 rules of five, which is
    +320 checks a tick at the same condition values by the simulator's
    count (S7c: the -15 values first reported here were the next
    block's bot rebuild, read as part of this one);
  * conditions of 5 and 21 terms beside P:condition_value's 11
    (linearity);
  * S12's second condition in A18's form (a sum), as a `Vector`
    comparison, and as `Distance Between` of two globals. Counted on
    change they simulate to 0; counted every tick, to 1200, 500 and 300
    condition values a tick. The verdict is which of the two the game
    is near;
  * bot state re-issues at 2 and 4 every 4 ticks beside O7's 8. Their
    simulated work is exactly proportional (action -1, -2, -4 and value
    -6, -12, -24 a tick), so they identify nothing in the fit: they are
    read by their residuals and dose ratio, assuming the cost is linear;
  * 2 bots beside S13's 4, which both simulate to zero work: read the
    same way;
  * indexed reads and writes at depth 1 and 2, as OverRust writes them
    (`t = g[i]; t[j] = v; g[i] = t`). The simulator counts them as value
    (+2000, +4000, +1000 and +1200 a tick) and the depth-2 write as
    action too (+400), not as array element: they test whether its count
    of those operations is right;
  * append and remove on arrays of 500 and of 10.

  The new variables are declared per paste, so the committed
  calibration and optimisation pastes are unchanged. `refit.py --design`
  gives each class's variance inflation over the simulated contrasts:
  adding load2 lowers it from 4.6 to 2.3 for value, and from 4.1 to 2.2
  for array element. Array element is still identified by
  P:array_element alone: its lower inflation comes from value being
  better separated, not from a new array contrast. No class is
  structurally inseparable even without
  load2: S7a's prices at 0 come from the figures, not the design. That
  is why load2 adds direct contrasts rather than rank. Re-issues, array
  length and bots are not counted by the simulator's work vector; their
  experiments test them through the residuals, or as the proposed
  classes of S7c. The design check is in
  `C:\OverRust-durable\evidence\s7b-load2-design`.
* **S7c, proposed classes and block-split series (2026-12-04).**
  * **Block split (a fix to S7a's series).** The harness runs a hook at
    the start of every block, also for B then B (bots are destroyed and
    rebuilt). The series marked only the kind, so `refit.py` read the
    two blocks of ABBA's BB and AA as one and dropped only the first
    block's settling ticks; the second block's hook stayed in the kept
    window. The series now carries the block index (`block`) and
    `refit.py` splits on it, as the game's own readings do. Simulated
    differences move by up to 1.5% (P:condition_check 536 to 544
    checks; S14 197 to 200; L2:checks_values loses its -15 condition
    values). Refitting S7a's figures on the split series moves the
    on-change-strict condition check price from 9.2 to 8.7 and its
    chi2 from 1912 to 1951 (18 degrees of freedom); every other price
    moves by under 1% and no conclusion changes. The chi2 rises by 2%
    because the corrected contrasts move by up to 1.5%, but both values
    are about 100 times the degrees of freedom: the model was rejected
    before and still is, the models rank in the same order, and the four
    worst misfits are the same (P:condition_value, S14, S12,
    P:condition_check). A series without the
    column is read as before, so the stored S7a evidence reproduces.
  * **Proposed classes** (`sim::proposed`), counted per tick in a
    series only, never in `Work`, `Cost`, reports, prices files or the
    tick budget:
    * `state_issue`: players reached by an action that sets a state the
      game keeps (the no-churn actions, `Start Accelerating` and `Set
      Status`), first issues and repeats alike, whether or not the
      simulator models the action's effect (the game is asked to do it
      either way). A first argument with no player (a team, for `Start
      Forcing Spawn Room`) counts as one target, not as the team's
      players: an assumption, which no load paste exercises;
    * `array_length`: elements of an array before an `Append To Array`
      or a `Remove From Array By Index` (as if the array were copied);
      `Remove From Array By Value` is left out, because `array_element`
      already counts its comparisons;
    * `bots_present`: bots present at the tick's end.

    Each is a surcharge on work the generic classes already count, so
    nothing is counted twice. The simulated differences match the pastes'
    design exactly: O7 -16 issues a tick (8 re-issues of 2 actions to 4
    bots every 4 ticks), L2:reissue_2 and _4 -4 and -8, S13 and L2:bots_2
    +4 and +2 bots, L2:append_long +15680 elements a tick; no other
    experiment moves them. `refit.py --proposed` adds a fourth model
    with them as classes and fits O7, S13 and their L2 doses with it;
    the default output is unchanged. On the figures of 2026-12-01 alone
    each is moved by one experiment, so its price only restates that
    figure (`state_issue` 6024 per 1000 a tick, about 6.0 per issue, from
    O7; `bots_present` 1125 per 1000, about 1.1 per bot, from S13; in
    the refit's units): an assumption, not a measurement. Load
    sitting 2's doses are what test them: three doses for re-issues,
    two for bots, one for array length (a price, not a test of
    linearity). The evidence is in
    `C:\OverRust-durable\evidence\s7c-proposed`.
* **Output:** `overrust load` (planned since v0.4) reports per-tick cost
  with interval, the worst ticks and rules, sustained load, burst risk
  and pressure. `cost --prices` reads the fitted file. W0602 and W0654
  move from guessed budgets to the fitted model, and their status shows
  which.

### S8. Real-world benchmarks and runtime optimisation

* **Benchmarks of real modes.** A benchmark set from the licensed corpus
  (191 programs) and the OverPy test programs, with scripted scenarios
  that drive them like games: players joining, fighting, objectives.
  Measures: simulated work and its per-tick distribution, the S7 load
  estimate, element count, compile time, simulator time. Tracked in
  `bench/results/` and compared across commits.
* **Simulator speed.** The simulator costs about 8 ns a value. Profile
  and optimise the interpreter (value representation, `Rc` traffic,
  dispatch), so long scenarios and strict-fidelity multi-schedule runs
  stay fast. Every speedup must leave outcomes byte-identical.
* **Runtime optimisation research.** Evidence for the server-load passes:
  * O7 (no-churn) at every tick (F8);
  * O4 (global rules), measured as cheaper (-9.6/-6.8) but still a
    no-op;
  * real-mode A/B of the two defaults (F9);
  * new candidates from the fitted model (condition restructuring that
    reduces re-checks, reevaluation-off where arguments are constant,
    entity reuse instead of churn).
  The passes themselves are compiler code (`serverload/*`, shared): the
  evidence and promotion cases are this line's; changes to the pass code
  are announced to the compiler line first.

Done so far (p2s/sim-bench, 2026-12-04; the parts that need no sitting):

* **Benchmark.** `crates/overrust-cli/tests/sim_bench.rs`, an ignored
  test run by hand, simulates every program of a corpus in the four
  standard scenarios (skirmish, duel, full, brawl), under both condition
  counts, and writes one TSV row per run: the work by kind
  (re-evaluations and array elements included), the fastest wall time
  and a fingerprint of the whole outcome. With
  `OVERRUST_SIMBENCH_CHECK` it fails if any fingerprint or tick count
  differs from an earlier file, or a run is in one and not the other,
  which is how a speedup shows that it changes no outcome.
  `OVERRUST_SIMBENCH_MODES` adds runs through the other entry points
  (`simulate_unaccounted`, `profile`, a per-tick series, and the
  debugger's simulator through `debug::observe`, whose fingerprint must
  equal the plain run's). `bench/simbench_report.py` turns a TSV, and optionally a
  baseline, into `bench/results/sim-<date>.md`. The corpus used is the
  99 OverPy test programs in `bench/out/opy_diff` (one does not parse);
  the licensed corpus of 191 programs is not reachable from this
  machine and is not used. The scenarios are the simulator's standard
  worlds, not scripted games: players joining, fighting and objectives
  need the richer world of S4 and S5, so the "real modes" part waits.
* **Measured speed.** About 20 ns a value on the corpus (actions and
  values, condition values among them: 89% of the values), 12.5 ns an
  evaluation when re-evaluations are counted; the 8 ns above was an
  older, smaller measurement. Re-evaluations are 37% of all evaluations
  (every-tick counting, 75 of 99 programs); a program that keeps many
  entities alive shows a high time per value with an ordinary time per
  evaluation (program 42: 577 ns a value, 14.6 ns an evaluation).
* **Interpreter changes**, each kept only if it was faster with every
  fingerprint unchanged:
  * the corpus's hottest values (`Event Player`, `Current Array
    Element`, `Value In Array`) are dispatched in the first match rather
    than two levels down;
  * `Custom String` texts are shared (`Rc<str>` made once per run, in
    `Sim::new`) rather than copied on every evaluation; a bare
    simulator, used by the static analysis, still makes them where they
    are evaluated, so its set-up does not grow with the program.

  Tried and dropped: evaluating oracle arguments into a stack array
  instead of a vector (slower). Together the two changes measure -2.5%
  (five alternating rounds against the base, -2.0% to -3.6%, the last
  an outlier on a busier machine: -2.2% without it; every
  outcome fingerprint identical); single runs per change suggested more
  but were not paired. `bench/results/sim-2026-12-04.md` has the
  figures; the evidence is in `C:\OverRust-durable\evidence\s8-simbench`.
* **Not done here:** no profiler is installed, so the hot spots come
  from a census of evaluations by kind (a temporary patch, not
  committed) and A/B timing. No server-load pass is promoted: their
  evidence needs load sitting 2.

Speed round 2 (p2s/sim-speed2, 2026-12-04). A sampling profiler written
for the purpose (scratch, not committed: thread stacks every 0.5 ms by
`RtlVirtualUnwind`, symbols by `addr2line`, a counting allocator) found
rule conditions at half the time, entity re-evaluation at a quarter and
the allocator at a tenth. Conditions are 88% of the values the corpus
evaluates. Each change kept only if faster with every fingerprint
unchanged in all six modes:

* **Condition results kept between checks** (`sim/memo.rs`). A condition
  built only of values that are functions of their arguments, variables,
  the world and the event player is kept per rule instance with what
  evaluating it did besides its result: the values counted and, in
  order, the variables read (the order tracker may record them), the
  reliance recorded and the work by class. While no variable it reads
  has been written and the world has not changed (a generation counter
  bumped at every change of a player, who has left and who is a bot),
  the next check replays all of that through the same counters instead
  of evaluating. The oracle, random values, time, entities, event
  values, the objective and scripted queries other than `Is Dummy Bot`
  are always evaluated; so is every condition in the debugger's
  simulator and in `simulate_unaccounted`. Over 60% of the corpus's
  condition values are replayed. `check_memo` evaluates every kept
  condition as well and panics where the replay would differ: the
  whole corpus passes, and so do a bot world and the test world
  (bots joining and leaving, heroes forced, players moved). The memo
  rests on one invariant: every change to a player or to the roster
  bumps the world generation (`world_changed`, or the bit-wise check
  in `world.rs`). A new mutation of `world`, `script.gone` or
  `script.bot` must keep it.

  Hardening (p2s/sim-hardening, 2026-12-05). Debug builds no longer
  take that invariant on trust. Each kept result notes the state it was
  evaluated in, found afresh: the values of the variables it reads, and
  a fingerprint of every player to the bit, who has left and who is a
  bot. Every replay compares that note with the state now, and panics
  ("missed invalidation") where a write was not stamped or the world
  changed without a new generation. Every array of players kept per
  generation is compared with the players found afresh. Neither check
  goes through the write clock, the generation or the kept arrays, so
  neither shares those blind spots; `check_memo` did. The first does
  share one thing with the memo: the list of variables a condition
  reads (`memo.rs`, `Reads`), since it notes the values of those. A
  variable read but missing from that list would escape it; `check_memo`,
  which evaluates every kept condition again, is the backstop for that
  (the walk is conservative: what it cannot place, the global or player
  variable read through a non-literal name, evaluates to 0 and reads
  nothing).

  Tests leave an invalidation out on purpose (`memo::Fault`, unit tests
  only), at every place one happens: a change of the world by an action
  (`world.rs`), a death and a respawn no action caused, a hero forced, a
  move to another team or slot, a bot joining, a player leaving (every
  call of `world_changed` names its place), a global write and a player
  write. Each proves three things: unchecked, the run's outcome
  changes; checked, the run panics and names what was missed; and
  without the fault, the run is clean. Another test takes every way a
  kept condition's inputs change, one at a time (a chase, Modify Global
  Variable At Index, another player's and the event player's variable,
  Set Player Health, Set Max Health, Kill, Respawn, a death and a
  respawn no action caused, a bot joining and leaving outside the test
  world, a hero forced and a move to another team in it). Each must turn
  a kept false condition true, must not in the same program without
  that change, and must give the same outcome with the memo and without
  it and under `check_memo`. A third runs them all at once, in three
  worlds.

  Values are counted by one body (the `count_values!` macro, behind
  both `Sim::count_value` and `Sim::count_values`), so a replay cannot
  drift from an evaluation; a call instead of the macro measured 1.2%
  slower on the corpus. The
  shared empty array of `Value::items` was audited: nothing mutates an
  array through its `Rc` or tells arrays apart by address, and a test
  guards it. Release builds compile none of the checks.
* **Entity re-evaluation keyed on its choices only.** A reused count
  ended at a write of any variable the re-evaluation read; it now ends
  only at a write of one a choice can read (by index), since a variable
  that only feeds a text changes the result, not the work. Debug builds
  check every reuse against an evaluation: the corpus passes.
* **Fewer allocations.** `All Players` and its kin are kept per team and
  life while the world does not change (one shared array); argument
  lists of the oracle, scripted queries, strings and `Players Within
  Radius` come from a pool; the empty array is shared; numbers are
  written into texts without a temporary string.

  Tried and dropped: pooling action argument lists (no gain; a pooled
  list kept in an effect keeps its spare room). Not tried: keeping
  conditions on the oracle (they read held values, entity counts and the
  tick, changed in many places) and `Is Button Held` (an oracle per tick
  in most worlds).

  Together, against phase2/main 73b14f8: the corpus -32% (five
  alternating rounds, -31.8% to -32.2%; 18.7 -> 12.7 ns a value), the
  synthetic workloads of `bench/gen_workloads.py` -35%, a whole compile
  -16% (427 inputs, default and `--goal speed`, output identical in all
  four modes); allocations 167 M -> 56 M on the corpus, peak memory
  613 MB -> 552 MB. Every fingerprint identical in all six modes.
  `bench/results/sim-2026-12-04-speed2.md` has the figures; the evidence
  is in `C:\OverRust-durable\evidence\s8-speed2`. What is left is
  spread thin (evaluation dispatch, oracle hashing, re-evaluations whose
  choices changed): further gains would need a different evaluator, not
  another local change.

## In-game sittings

* **Behaviour sitting 1** (shared with the compiler line's locale probe
  and data-layout checks; one sitting for the user): `==` band (X9),
  numeric and array edge cases (`verify/numerics.ow`, `verify/arrays.ow`),
  A3 and A4 in game (`recursion-spill.ow`, `struct-arrays.ow`), string
  edge cases, hero health table, kill death
  event (A1/F6), T3/T5/T9/T14 re-run, effect/beam/icon cap, re-evaluated
  HUD values (G2), rule order of Each Player against global rules (A23),
  W0914, and a re-run of `verify/calls.ow` and `verify/audit.ow`, which
  A1 regenerated (calls to subroutines that never wait are no longer
  yields; their parameter slots are pooled). About 45 minutes.
* **Load sitting 2** (part of the same single sitting, after its
  short checks: 20 pastes, about 80 minutes): `verify/load/load2/` (16
  pastes) and four re-runs, row 8 of `verify/GUIDE.md`; designed in S7b
  below.
* Later sittings follow S4 to S6 (movement, statuses, reevaluation
  schedule) as those packages need them.

## Order and dependencies

S1 first: everything else reports through it. Then S2 and S3, which
together decide behaviour sitting 1's rows. S7's refit on existing data
runs in parallel with S2/S3 (it needs only the evidence files). S4 to S6
follow, then S7's second sitting and S8's benchmarks, which need the
richer world to drive real modes.

| Package | Depends on | Sitting |
|---|---|---|
| S1 uncertainty | none | none |
| S2 numerics | S1 | behaviour 1 |
| S3 scheduling, conditions | S1 | behaviour 1 |
| S7a load refit | S1 (classes) | none (published figures only; raw data lost) |
| S4 players, damage | S1, S2 | behaviour 1 (hero data), later |
| S5 movement | S4 | later |
| S6 events, reevaluation, entities | S3, S4 | behaviour 1 (G2, caps) |
| S7b load model v3 | S3, S6, S7a | load 2 |
| S8 benchmarks, runtime | S4-S7 | load 2 |

## Known limitations to revisit

Recorded so they are not lost; none blocks the current packages.

Packed structs (A5) and the data layout:

* A packed local live across a recursive call is refused (E0464): array
  values are not saved on the spill stack until `arrays.ow` R2 and R3
  pass in game.
* Every packed variable is written whole before any field (globals and
  player variables in the init rules, locals by their `let`) until
  `arrays.ow` R6 and R7 pass.
* `--experimental packed-structs` packs global and player variables
  only; locals are packed only by `#[packed]`.
* Indexed reads and writes are unpriced: load sitting 2 measures them
  (S7). Until then the trade-off of packing is unmeasured.

The debugger:

* A watchpoint is on a whole variable, so a packed field has none of its
  own; neither has a struct.
* A packed field set in the debugger follows the simulator's Set At
  Index (`array.index-non-array`, `array.set-past-end`: unknown in
  game).
* Evaluating an index of a value that is not an array gives null in the
  debugger's expressions, where the simulator gives the value itself at
  index 0 (`array.index-non-array`). Align when R6 settles it.
* A packed local in an outer recursive frame shows as not live unless
  its call saved it, and packed locals are never saved (above), so it is
  always not live there.

Match state (found porting koth, 2026-12-12; fixed 2026-12-13):

* **`Set Match Time` is followed.** `Match Time` counts down from the time a
  `Set Match Time` set (`world.match-time`, measured by F4j; the simulator's
  ticks make it 0.006 s off after 0.25 s, `world.match-time-tick`; a
  negative set is 0, `world.match-time-negative`; what happens at 0 is
  `world.match-time-end`, unknown). A mode that sets its clock first, as
  koth does, no longer ends at once: its time-up rule waits.
* **Before any `Set Match Time`, `Match Time` is still the stand-in.** It is
  an `oracle:match_time` value drawn per tick (`docs/fidelity.md`,
  unmodelled values), so a mode that reads it without setting it sees a
  time that soon reads 0 or less, and a time-up rule on `match_time() <= 0`
  fires in the first ticks of every world. `Pause Match Time` and `Unpause
  Match Time` are recorded as ignored. Give such a mode a clock of its own
  when simulating it (`crates/overrust-cli/tests/koth_port.rs` does, for
  the clock it probes). Before the fix this was also the repro below, which
  printed `time up at 0` where the game would wait 600 s; it now waits:

  ```rust
  global ended: Bool;

  rule "Start" {
      set_match_time(600);
  }

  rule "Time up" when !ended && match_time() <= 0 {
      ended = true;
      big_message(all_players(), format!("time up at {}", total_time_elapsed()));
  }
  ```

## Coordination with the compiler line

Agreed 2026-12-02. This line owns `sim/**`, the cost, compare and test
simulator plumbing, the debugger runtime and DAP behaviour, `verify/load`,
the in-game verification harness, runtime benchmarks and the evidence for
server-load passes. The compiler line owns the front end, lowering, IR
passes, emit, the language server, packages and the language docs.
Shared, with notice before edits: the catalog, the workshop crate outside
`sim/`, `serverload/*`, source maps, CHANGELOG and STATUS. Diagnostic
codes W0800-W0899 and E0800-E0899 are this line's.

The compiler line's data layout package (packed structs, spill stacks)
relies on array behaviours not yet measured. Behaviour sitting 1 measures
them, and until then S1 flags runs that rest on them.

## Where each package stands (2026-12-11)

The audit at the end of Phase II, against `phase2/main` 734ef73 plus
`p2s/finish`, after the sitting of 2026-12-09, the batch of
2026-12-10 and the follow-up checks of 2026-12-11. *Done* means merged and qualified. *Provisional* means
merged, but resting on an assumption the ledger names. *Open* means the
game contradicts the simulator and the row stays pinned. *Deferred*
means left out of Phase II on purpose, with the reason. The ledger
(`docs/fidelity.md`, generated) has 6 contradicted, 12 unknown, 14
assumed, 13 derived and 16 measured entries (16 as registered in
`sim/fidelity.rs`, recounted 2026-12-12; this line said 15).

This covers the simulation and runtime line (S1 to S8) only. The
compiler line's packages (A to F) keep their status in the dated
*Status* lines of [phase2.md](phase2.md); they are not restated here.

| Package | Done | Provisional | Open | Deferred |
|---|---|---|---|---|
| S1 ledger | registry, ledger, `test` "rests on" line, `--fidelity strict`, `cost`/`compare`/`simulate` lines, JSON `assumptions`, generated `fidelity.md`; every entry the 2026-12-09 and 2026-12-10 rows answered brought up to date | - | - | W0800-W0899 (the "rests on" lines say it per test); `explain --fidelity` (generated `fidelity.md` instead); the ledger in the debugger |
| S2 numerics, values | `==` band, f32 audit, five pure values, stable oracle, list shapes; rows N1-N13, R1-R7, G1-G10 run and recorded; a negative array index reads Null in the debugger too (R6) | unknown: the `==` band's exact size (X9, 2026-12-09, bounds it to an absolute band in [1.0014e-5, 1e-4); no row measures it more closely), `num.coercion`, `array.negative-write`, `array.fractional-write`, `array.slice-count`, `array.nested-cap`, `world.nearest-player`, `world.within-radius`; the order of `Players Within Radius` (slot order), which is neither measured nor recorded by the ledger when it decides `First Of` or an index (noted 2026-12-12) | `num.overflow` (N4), `num.trig-domain` (N3), `array.compare-arrays` (R4) | `Number Of Slots` (game settings, no row); a tie in `Closest Player To` (needs two players) |
| S3 scheduling | rule order: player rules, then global rules, each in list order, started rules at their place (e35, e36, e38, 2027-01-01); the join tick and slot; on-change work counting | `sched.order-mixed` read with up to three players; Restart When True in event rules (Q3 showed nothing); `cond.volatile`; the tick budget | `cond.sampled` (A20; modelled by the strict alternative, not by default) | - |
| S4 players | respawn fixes, teleport to a player, `Set Player Health`, respawn settings, damage and healing modifiers, the bot world (opt-in), `Is Dummy Bot`, `Last Created Entity` of a bot (T18); each hero's health, armour and shields (heroes.ow, 55 heroes) | how armour reduces damage, the order pools take it, the pools after a hero change (`world.health-pools`, assumed); unknown: `world.damage-modifiers`, `world.respawn-settings`, `world.set-health` | `world.heal-amount` (T3: `Heal` gave 0.7 of the amount), `world.score-actions` (T14) | statuses, damage and healing over time (A24a durations); respawn time by mode, `Has Spawned`, spawn rooms, hero select: no row |
| S5 movement | - | - | - | Phase II leaves movement actions ignored (ledgered): a model needs a movement paste and a sitting of its own, beyond A24c |
| S6 events, entities | action events in every world, persistent entities re-evaluate, `reevaluation` class, chases ledgered; effects, beams and icons capped at 128 (taken to be shared), a refused one leaving Last Created Entity Null (N4-N6); a bot's own entities go with it (N3); an entity re-evaluates with the event values of the run that made it (N2, 2026-12-11); a destroyed entity leaves the counts but `Entity Exists` of it still reads True (U14, `entity.exists-destroyed`); the `Kill` death event (A1) | `entity.reevaluation` (its schedule, every tick, and its cost; N1 and N2 measured what it shows), `chase.reevaluation` (assumed); what a non-text entity does when its player leaves | - | - |
| S7 load | S7b load sitting 2 design, S7c proposed classes and block split, the load2 refit | S7a refit: both models rejected (chi2/df 108 without nested reads, 586 with), so no prices file; `cost` stays in work units | - | `overrust load`, a prices file, `cost --prices`, fitted W0602/W0654, burst risk, pressure terms: they need a model the data accepts, which Phase II does not have |
| S8 runtime | benchmark (`sim_bench.rs`), two speedups (-2.5%); speed round 2 (2026-12-04): corpus -32%, compile -16%; hardening | - | - | real-mode scenarios (need S5); promoting a server-load pass (needs S7's prices; const-tables stays experimental); the licensed corpus; a different evaluator |

### What each in-game result unlocks

| Sitting row | Rows | Unlocks |
|---|---|---|
| 2 `audit.ow` | X9 | run 2026-12-09: the `==` band became absolute, bounded in [1.0014e-5, 1e-4) (`num.eq-tolerance`, `num.order-tolerance`); its exact size is not measured |
| 2b `numerics.ow` | N1-N13 | each `num.*` entry becomes measured, or the simulator changes to the row |
| 2c `arrays.ow` | R1-R7 | `array.*` entries; A3 array spills (E0464), A5's first write |
| 2e `schedule.ow` | Q1-Q3 | `sched.join-tick` (was `sched.first-tick-order`), Q2 and Q3 turned out to say nothing (no player had joined, 2027-01-01); O4, O6 |
| 2g `heroes.ow` | per hero | the hero table: `world.hero-health` (measured, applied: each hero's pools); armour's reduction and statuses still need rows; hero-list order |
| 2i `entities.ow` | N1-N6 | `entity.reevaluation` schedule (inventory G2), `entity.cap` (F19; applied: 128, taken to be shared by effects, beams and icons), `entity.after-leave` (N3; applied) |
| 2t `entities.ow` | N2 | run 2026-12-11: a text a bot's damage made showed the bot's name and damage 30 until the bot left (2.7 s), so re-evaluation keeps the creating run's event values; applied (`entity.reevaluation`'s context) |
| 2s `compressed.ow` | K1-K16 | run 2026-12-11 (the three-rule paste; the one-rule paste was over the game's 98 KB rule limit): all passed, so `text.punctuation` is measured for the 26 ASCII marks the alphabet uses and the simulator no longer records reliance on them; the six it leaves out (`{ } \ " < >`) stay assumed as `text.punctuation-other` |
| 2k `render.ow` | V1-V22 | the S2 string edge cases not measured by A13 and I9 (a number or Null as a separator or pattern, slices out of range: V13-V15), so no separate string row is written; the whole row also serves the compiler's D2 (`debug()`, `arrayToString`, `buttonToString`) and must stay whole |
| 2l `geometry.ow` | G1-G10 | `geom.*`, `world.nearest-player`, `world.within-radius`; G8-G10 let `Direction From Angles` and the horizontal and vertical angle values be computed |
| 3 `events.ow` | T3, T5, T9, T14, T18 | `world.bot-entity`, and with it the bots-in-profiling question; `event.kill-death` if A1 fires |
| 8 load sitting 2 | 16 pastes and 4 re-runs | S7's fit (`refit.py` reads `decode.py --figures`), prices, `overrust load`, the tick budget, S7c's classes, pass promotion (S8) |
