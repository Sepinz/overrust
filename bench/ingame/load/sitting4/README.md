# Next sitting, load parts: condition order, operand order, Call Subroutine

Not run in game; needs the owner's approval. `PREDICTIONS.md` fixes the questions, predictions and
decision rules; `MANIFEST.tsv` has the sha256 of each paste. Built with `overrust 1.0.0-rc.5`.

| Sheet row | Paste | Minutes | What |
|---|---|---|---|
| 1b | `pastes/Z1-order.ow` | 8.3 | `condition-order` and `operand-order`, each pass's output against the written form |
| 2 | `pastes/Z2-calls.ow` | 8.3 | `Call Subroutine` against the same action inline, 1500 and 3000 a tick (F3) |

Run them as the first validation set (`../validate/README.md`, "Running the sitting"): check the sha256,
Workshop Expanse, step out of the spawn room, stand still, one screenshot of the means and one of the
spreads. Tell Session 1 before and after. Transcribe the lines after `paste: Z1-order` and
`paste: Z2-calls`, then:

    python -I bench/ingame/load/sitting4/decode.py results.txt

`build.py --overrust PATH` rebuilds everything and checks that the compiler's passes write each B from its
A; another binary can change the predictions, which must then be registered again before a sitting.
