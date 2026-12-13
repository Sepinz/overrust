# In-game validation of the fitted price table `fitted-2026-12`

Purpose: test, in one sitting, how well `overrust cost --prices fitted-2026-12` (phase3/cost-model
c0d9477) predicts `Server Load Average`, against today's registered work units, on workloads the fit
never saw. The predictions and the decision rules are fixed in `PREDICTIONS.md` before any data. Do
not change them after the first paste; record deviations there.

Nothing here has been run in game.

## Files

| Path | What |
|---|---|
| `pastes/V1-actions.ow` | assumption (a): actions at matched values (V:act_vm, V:act_rm) and `x = 1` against nothing at 1000 and 3000 a tick |
| `pastes/V2-entities-hud.ow` | assumption (b), HUD text: pairs at 4 and 9 a tick, 1 create + 8 destroys, in-world text pairs at 4 |
| `pastes/V3-entities-kinds.ow` | assumption (b), unmeasured kinds: `Destroy All In-World Text` against 8 destroys, icons, effects, beams at 4 pairs a tick |
| `pastes/V4-composites.ow` | optional: three mixed workloads derived from `bench/p3/gen/src` (sources in `composites/src/`, OverRust output beside them) |
| `pastes/V5-ui-local.ow` | optional, RFC 0002 in-game question 4: 24 HUD texts reading `Local Player` against 24 per player (host and 3 bots); a bound, decided by section 4 (c) of `PREDICTIONS.md` |
| `controls/P-value.ow`, `controls/F3-AA.ow` | the committed controls, copied by sha256 (`9a036ef9...`, `e4d05de8...`) |
| `parts/` | each experiment's A and B as standalone programs: what `overrust cost` sized |
| `predictions.json`, `PREDICTIONS.md` | the predictions (generated tables) and the decision rules |
| `MANIFEST.tsv` | sha256 of every `.ow`, `overrust check` result, rules, minutes, the binary |
| `build.py` | writes all of the above; `decode.py` applies the rules to a sitting's numbers |

Every paste runs P:value (positive control, the paste's load scale) and F3-AA (A/A null) first, then
its tests, each in A B B A A B B A blocks of 16 s. The embedded controls are the committed ones:
`build.py` regenerates `verify/load/calibration/P-value.ow` and `bench/ingame/load/F3-AA.ow` byte for
byte from the same imported definitions before it uses them, and stops if it cannot. The standalone
copies in `controls/` are a fallback (4.8 minutes each) if a validation paste closes before its
controls finish.

## Running the sitting

Order (core about 44 minutes, V4 adds about 13, V5 about 9):

1. `pastes/V1-actions.ow` (14.8 min)
2. `pastes/V2-entities-hud.ow` (14.8 min)
3. `pastes/V3-entities-kinds.ow` (14.8 min)
4. optional: `pastes/V4-composites.ow` (12.8 min; it adds 3 dummy bots for V:cx_players only)
5. optional: `pastes/V5-ui-local.ow` (8.5 min; 3 dummy bots in both arms of V:ui_local)

Check each paste's sha256 against `MANIFEST.tsv` before pasting. In game, do what
`verify/README.md` ("Server-load sitting") says for load harness v2: Workshop Expanse, paste, start,
step out of the spawn room and stand still until the first line says done; then one screenshot of the
means, press Interact, one of the spreads. Do not run anything else meanwhile. The guard stops any
experiment whose average passes 180; the doses keep every predicted B level far below it (the largest
fitted B level is about 23 above the harness's own load; an unmeasured entity kind at 4 pairs a tick
would have to cost 15 times a HUD text pair to reach the guard).

Transcribe each paste's lines under a `paste:` line, as `verify/load/parse.py` describes them:

```
paste: V1-actions
P:value n=3200 | 23.4 36.2 36.0 23.1 | 23.0 35.9 36.5 23.7 | d 12.9
F3-AA | ...
V:act_vm | ...
```

Then:

```
python bench/ingame/load/validate/decode.py results.txt
```

It prints each experiment's B - A with its 95% interval, the paste's validity (F3-AA, P:value, the
scale kappa), each verdict against both models (unscaled and scaled by kappa), and the derived
results: the two dose series, the action price from V:act_vm and V:act_rm with the additivity check,
the price multiplier of each entity kind, and which model is closer for each composite.
`verify/load/decode.py` cannot read these ids (its parser knows only `experiments.py`'s), which is why
this decoder exists; it uses the same pairing and interval method.

## Rebuilding

```
git -C C:\Projects\OverRust worktree add <scratch>\cm origin/phase3/cost-model
cd <scratch>\cm && cargo build --release -j 6
python bench/ingame/load/validate/build.py --overrust <target>\release\overrust.exe [--block 20]
```

With the binary of `MANIFEST.tsv` (sha256 `3562856b...`, rebuilt from c0d9477 on 2026-12-13; the
first build, `d374adf5...`, gives the same V1-V4 bytes, see Deviations in `PREDICTIONS.md`) the outputs are reproduced byte for byte. A
different binary may change the simulated work and so the predictions: then the pre-registration no
longer holds and has to be redone before the sitting. It runs no game and no timed benchmark.

## Open questions

1. **Visibility.** Every entity is visible to `Null`, as in the measured HUD row. Do entities visible to
   all players cost more (network), and should a later sitting price that separately?
2. **`Destroy All HUD Text`** is not tested: it would wipe the harness's display. Does it behave like
   `Destroy All In-World Text`?
3. **Destroys that find nothing (V:hud_dh) against destroys that remove an entity.** The split
   between create and destroy is only inferred, from V:iwt_dall together with V:iwt4.
4. **Literal against read, add against read.** These designs cannot separate them (V:act_vm minus
   V:act_rm is P:value's own mix): audit section 5, item 2 still needs P:action_read.
5. **16 s blocks.** First sitting at 16 s; the resolution of 1.73 is scaled from the 20 s figure, not
   measured. If the controls show a much larger spread, rerun at `--block 20`.
6. **Paste length.** About 13 minutes of harness time each. Two large pastes closed at 17-22 minutes on
   2026-12-01 for an unknown reason; these stay below that, but if one closes, note the minute.
7. **Scale between pastes.** Each paste is a new server; kappa per paste shows whether the load scale
   moves within a sitting, which the table's 12.4% session term assumes it does only between sittings.
8. **V:cx_players** reads all players: in game the host and 3 invincible bots, in the simulator the
   skirmish's 4 players, who die and respawn now and then.
7. **`Local Player` texts with real clients (V5).** V5's viewers are the host and 3 bots; bots have
   no client. If the game evaluates a `Local Player` text per connected client, V5 cannot see it: a
   lobby of humans has to repeat it. The text cap fixes the dose (111 of 128 texts), so its expected
   difference (fitted -1.72) is inside the resolution: V5 is a bound, not a price.
