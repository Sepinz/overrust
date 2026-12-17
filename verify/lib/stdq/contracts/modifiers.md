# Contract (pending): `modifiers`

**No implementation exists yet.** `git branch -r` on 2026-12-17 shows no
modifiers branch, and rc5-docs dec9ee20 has no `std/modifiers.ovr` or package.
This page is the contract to fill in from Session 1's docs and code when they
land; until then every row is a question, derived only from what
`docs/design/phase3.md` (D1, "`modifiers` ... follows in M3") says:
"stacking damage, healing and knockback multipliers; 14 projects; custom
health pools (11 projects, 31-96 lines each) are a few functions in it, not a
library". Nothing below is assumed to be its behaviour.

## Rows to settle from its docs (each a question until then)

| Row | What the contract must state | Question |
|---|---|---|
| D1 | How multipliers stack: product, sum of percentages, or highest wins; order independence | Q-D1 |
| D2 | What a modifier is applied with: `Set Damage Dealt`/`Set Damage Received`/`Set Healing Dealt`/`Set Healing Received`/`Set Knockback Dealt`/`Received`, or `Start Damage Modification` (an entity-like id with its own cap) | Q-D2 |
| D3 | Ownership: who holds the stack (player variable, pool), and the glue rules (death, leave, reset) the mode writes, as `entity` has E1-E3 | Q-D3 |
| D4 | Limits: the game's range for each setting (percent, 0..1000?), how a stack that leaves the range is clamped, and the number of stacked modifiers per player | Q-D4 |
| D5 | Duration: timed modifiers on `std::timer` (`Countdown`) or a waiting rule; what a death or a respawn does to a running one | Q-D5 |
| D6 | Health pools: `Add Health Pool To Player` ids, their cap and lifetime, and whether they share a pool with entities | Q-D6 |
| D7 | Resource use: variables per player, elements per call, subroutines, any entity/text/damage-modification slots | (measured once it exists) |

## Checks ready to run once it lands (PLAN.md "modifiers")

* Property tests: random stacks of add/remove in random order against a
  stack model written from D1; the effective multiplier after every step
  (read through `Damage Dealt`/`Received` values the simulator exposes, or
  through damage done to a dummy in `overrust test`, `damage` firing events).
* Limit tests at each D4 bound and 0..3 steps around it; a stack of the D4
  maximum and 1..3 more.
* Interaction: `modifiers` + `timer` (timed buffs) + `entity` (a buff aura
  effect in a pool) + `round` (reset at a round change), in modes/arena.ovr's
  style; budgets and compile identity as for the others.
* In-game paste (S3, to write when it exists): what the simulator cannot
  settle: the game's clamp of each setting, how `Set Damage Received` and
  `Start Damage Modification` combine, and whether a death resets the
  settings (the ledger has no row for any of these).

## Questions for Session 1

Q-D1 to Q-D6 (QUESTIONS.md).
