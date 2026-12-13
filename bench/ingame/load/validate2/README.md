# Second validation set: the refit `fitted-2026-12-13`

**Superseded by `../validate3/`; never run, and not to be run** (why: the note at the top of `PREDICTIONS.md`).

Not run in game. It needs the owner's approval. `PREDICTIONS.md` fixes the questions, predictions and
decision rules; `MANIFEST.tsv` has the sha256 of each paste.

| Order | Paste | Minutes | What |
|---|---|---|---|
| 1 | `pastes/W1-doses.ow` | 14.8 | HUD text at 6 and 12 a tick, effects at 2, a mix of kinds |
| 2 | `pastes/W2-bars.ow` | 12.7 | progress bars, destroys of effects that find nothing |
| 3 | `pastes/W3-create-destroy.ow` | 10.5 | effect and beam create against destroy, removing against finding nothing |

38 minutes in all, start-up included. If time is short, drop W2 (the table's verdict is then
inconclusive, because W:eff_dh is missing).

Run them as the first set (`../validate/README.md`, "Running the sitting"): check the sha256, Workshop
Expanse, step out of the spawn room, stand still, one screenshot of the means and one of the spreads. W3
keeps one sample a block, so its spreads are 0, and it has 11 lines. The predicted load is at most about
34 above the harness's own; effects at 4 a tick (+42.65, not repeated here) averaged 67 and peaked at 152
under the guard of 180. Progress bars have no prediction: at 4 a tick they would have to cost more than 3 times
an effect to reach the guard.

Transcribe the lines after `paste: W1-doses` and so on, then:

    python bench/ingame/load/validate2/decode.py results.txt

The pastes wait for the host to spawn before they draw their first row. `build.py --overrust PATH
--commit HASH` rebuilds everything; another binary can change the predictions, which then have to be
registered again before a sitting.
