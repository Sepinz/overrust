# Third validation set: `fitted-2026-12-13` revision 2

Not run in game. It needs the owner's approval. `PREDICTIONS.md` fixes the questions, predictions, decision
rules and their power; `MANIFEST.tsv` has the sha256 of each paste. Replaces `../validate2/` (never run).

| Order | Paste | Minutes | What |
|---|---|---|---|
| 1 | `pastes/Y1-entities.ow` | 14.7 | effects at 4 and 2 a tick, HUD text at 12, a mix, destroys that find nothing, 120 standing effects |
| 2 | `pastes/Y2-conditions.ow` | 14.7 | conditions on a clock, a changing global, Position Of and an unchanged distance; literal against read; progress bars |
| 3 | `pastes/Y3-create-destroy.ow` | 13.7 | a timing control, effect create against destroy, removing against finding nothing |

43 minutes in all, start-up included. They are ranked: Y1 alone judges the entity prices, Y2 alone the
condition price, and Y3 settles only where an effect's cost sits. Stop after any of them.

**Precondition: the host must have spawned.** Each paste waits for that before it draws its first row. If the
status rows do not appear after you spawn, paste it again; do not start from a half-drawn screen.

Run them as the first set (`../validate/README.md`, "Running the sitting"): check the sha256, Workshop
Expanse, step out of the spawn room, stand still, one screenshot of the means and one of the spreads. Y3
has 15 lines, and its spreads are 0 (one sample a block). Transcribe the lines after `paste: Y1-entities` and so on, then:

    python bench/ingame/load/validate3/decode.py results.txt

`build.py --overrust PATH --commit HASH` rebuilds everything; another binary can change the predictions,
which then have to be registered again before a sitting.
