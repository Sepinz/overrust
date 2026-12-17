# Contract: `std::round` (Round, Phase)

Candidate: rc5-docs dec9ee20, `std/round.ovr` (66 lines), docs
`docs/std.md#stdmod-round`, the koth port's friction log
(`docs/research/phase3/koth-port-friction.md` F1, F7). Status words as in timer.md.

## What it promises

| Row | Promise | Status | Checked by |
|---|---|---|---|
| R1 | `Round::new()`: round 1, in setup, phase begun now | documented | `limit_r1_*`; props |
| R2 | `begin()`, `end()`, `next()` put the round in the phase they name (playing, over, setup) and restart the phase clock; `next()` adds one to the number | documented, per function | props `round_seq_*` (all transitions) |
| R3 | `phase_time()` = seconds since the phase began; 0 right after each change | documented | `limit_r3_*`; props |
| R4 | `number()` counts rounds from 1 | documented | `limit_r4_*` (0..3 `next()`s) |
| R5 | Order of calls | **not documented**: every transition is accepted (sim: `end` then `begin` plays again, `begin` twice stays playing, `next` from playing skips over); no call refuses or reports a wrong order | probes `probe_r5_*` (Q-R1) |
| R6 | A `Round` global declared without `= Round::new()` | **not documented**: sim reads setup and round **0**, not 1 (friction F7) | `probe_r6_*` (Q-R2) |

Exactly one of `in_setup()`, `is_playing()`, `is_over()` holds at any time
(props check it on every step).

## Limits

* Phases are fixed (setup, playing, over); a mode with overtime or more phases
  keeps a flag beside it (friction F1). The D2 extension ("phases with time
  limits, win conditions, overtime, best-of-N") is not in this candidate.
* `phase_time()` reads `Total Time Elapsed`, so it inherits timer.md's clock
  limits (T-limits, Q-T3). A round's phase that spans one of the game's own
  round transitions is unmeasured.
* `number` is a 32-bit number: exact up to 16,777,216 rounds (num.f32).

## Resource use

Three variables where the mode declares it (phase, number, since), whether the
mode reads them or not (friction F1: koth never reads `number`/`since`); `new()`
in a global's initialiser adds the compiler's initialiser rule. Methods 2-6
elements (std-costs.md). No texts, no entities, no rules.

## Failure behaviour

Nothing is refused and nothing is reported: a wrong order of calls silently
moves the phase (R5). The round number never resets.

## Questions for Session 1

Q-R1, Q-R2, Q-R3 (QUESTIONS.md).
