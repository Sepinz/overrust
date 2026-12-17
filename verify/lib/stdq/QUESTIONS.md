# Questions for Session 1 (std qualification, lib-qual-3)

Each comes from a contract row (contracts/) where the docs are silent, the
docs and the code differ, or a reading rests on an unknown. Nothing here was
assumed in a regression check: open behaviour is a `probe_*` test whose result
is reported, not failed. "Sim" is r8-dec9ee20 (rc5-docs dec9ee20).

## Defect (reported to main on 2026-12-17)

* **Q-P1** `std::players::nearest_enemy` is documented as "the living enemy
  nearest to `p`, or `null`", but `Closest Player To` counts the dead
  (geometry G6, measured). Sim and game agree: it returns a dead enemy, and a
  dead one rather than null when all are dead. Fix the body (e.g. filter
  `all_living_players` and take the nearest) or the docs? Repro:
  `repros/nearest_enemy_dead.ovr`; regression rows `limit_p1_*` fail until then.

## std::timer

* **Q-T1** `Countdown::show`, `Cooldown::show_bar`, `std::hud::*` and
  `Circle::show` return no handle, so their texts and effects can never be
  destroyed except by `Destroy All`. Intended now that `std::entity` exists
  (friction F4)? Should they return a `Hud`/`HudBar`/`Fx`, or go through
  `checked_text`?
* **Q-T2** `Countdown::extend` is documented for a running countdown. On one
  that ended by itself it revives it (sim: 2.74 s left after `extend(3)` half
  a second past the end); after `stop()` (end 0) it revives only while
  `Total Time Elapsed < s`. Should `extend` of a done countdown be a no-op, or
  "start from now", or is "undefined" the contract? Same for `stop()`: "ends it
  now" is implemented as end = 0, not end = now.
* **Q-T3** What `Total Time Elapsed` does across hero select, the game's own
  round transitions, a `Restart Match` and `Pause Match Time` is not in the
  ledger. Is it in scope for `std::timer`'s docs? (S1 K0, K8 read the basics.)
* **Q-T4** The 0.001 s drop holds only up to about 32,768 s of clock
  (phase2-timer-round.md). Should docs/std.md state it?
* **Q-T5** The "wait on the countdown" pattern (koth friction F2: a clock
  condition costs a check every tick) is not in the docs. Document it, or add a
  helper?
* **Q-C1** `Cooldown::fraction(seconds)` exceeds 1 when `seconds` is shorter
  than the duration used (sim: 2.0). Clamp to 0..1 as `show_bar` does, or
  document "pass the duration you used"?
* **Q-C2** `fraction(0)` divides by zero (sim: 0; the game's `x / 0` is not in
  the ledger; S1 K6 reads it). Same for `show_bar(label, 0)`.

## std::round

* **Q-R1** Any order of `begin`/`end`/`next` is accepted (end then begin plays
  again; next from playing skips over). Is that the contract, or should the
  docs name the intended cycle (setup → playing → over → next)?
* **Q-R2** A `Round` global left uninitialised reads round **0** in setup, not
  round 1 (friction F7). Which should authors write, and should the docs say?
* **Q-R3** D2's extensions (phases with time limits, overtime, best-of-N):
  will they change `Round`'s three fields or phase numbering? The
  qualification's shadow model assumes Setup/Playing/Over only.

## std::zone

* **Q-Z1** `Circle` is documented as "a circle on the ground" but measures 3D
  distance (a sphere): a player 6 m above the center of a 5 m circle is
  outside; on steps or slopes height decides. Intended (then the docs should
  say sphere), or should it use `std::vec::flat_distance`? The same 3D reading
  is in `std::players::enemies_near`/`allies_near`.
* **Q-Z2** `contains(p)` counts a dead player whose body is inside, while
  `holders`/`players` count the living only. Intended?
* **Q-Z3** The radius is included (`<=`); the game's `Players Within Radius`
  leaves out a player exactly at the radius (G5). Is std's inclusion deliberate?
* **Q-Z4** `held_by_one()` reads Team 1 and Team 2 only. What should it mean in
  a free-for-all mode (it is always false there)?
* **Q-Z5** A rule condition on `contains`/`holders` reads `Position Of`, which
  the game samples (`cond.sampled` contradicted, A20): such rules can start
  ticks late in game. Should the docs say so and suggest a polling loop (as
  koth's "Count players on hill" does)?
* **Q-Z6** Are `Circle`'s fields (`center`, `radius`) public API? koth reads
  `hill.center` though the field is not `pub` (friction F7).

## std::players

* **Q-P2** In free-for-all, "enemy" (`Opposite Team Of(Team Of(p))`) is not
  defined by the docs. What should `living_enemies` and `nearest_enemy` return?
* **Q-P3** `health_percent` rounds to nearest; halves and over-heal (above
  100 %) are not documented.

## std::hud

* **Q-H1** `match_time()` is documented as "the match clock" but shows
  `Total Time Elapsed` rounded down (counting up from the game's start), not
  `Match Time` (the game's clock, counting down). Rename, re-document or
  change?

## std::math, std::vec, std::array

* **Q-M1** `clamp` with `lo > hi` returns `hi`: document or leave undefined?
* **Q-M2** `approach` with a negative `amount` moves away from the target.
* **Q-M3** Division by zero in `inverse_lerp`/`remap` (`a == b`), `wrap`
  (`n = 0`), `snap` (`amount = 0`) gives 0 in the simulator; the game is not
  in the ledger (S1 K5). Document as undefined, or guard as `percent` does?
  And `wrap` with `n < 0` returns values in `(n, 0]`.
* **Q-M4** `snap` at a half rounds away from zero (as `Round To Integer`);
  document?
* **Q-M5** `sign(x)` reads 0 for `|x|` up to about 1e-5, because ordered
  comparisons use the `==` band (num.order-tolerance). Document?
* **Q-V1** `flat_direction` of two points on one vertical line is (0, 0, 0).
* **Q-V2** `rotate_y(v, d)` and `on_circle(c, r, d)` turn in opposite
  directions for the same `d`: `rotate_y((1,0,0), 90)` = (0,0,-1),
  `on_circle(0, 1, 90)` = (0,0,1). Which is the intended convention, and should
  the docs state it (e.g. "clockwise seen from above")?
* **Q-A1** Arrays never exceed the game's 1000 elements (`sim.array-len`):
  should `std::array`'s docs say so (`sum_by` of 1001 appended ones is 1000)?

## modifiers (no implementation yet)

* **Q-D1** How do multipliers stack (product, sum of percentages, highest)?
* **Q-D2** Which actions apply them (`Set Damage Dealt/Received`, healing,
  knockback, or `Start Damage Modification` with its own ids and cap)?
* **Q-D3** Where does the stack live, and which glue rules (death, leave,
  reset) does the mode write?
* **Q-D4** What range does each setting accept, what happens outside it, and
  how many modifiers may a player stack?
* **Q-D5** Timed modifiers: on `std::timer`, or a waiting rule? What does a
  death or a respawn do to a running one?
* **Q-D6** Health pools: their ids, cap and lifetime, and how they are freed.

## Flagship (E1)

* **Q-F1** Where is the flagship's specification (scenarios, budgets, the
  server-load target)? The plan (flagship/PLAN.md) needs it registered before
  the mode is measured (phase3.md E4: "metrics and modes are registered before
  the work they measure").
