# Rule-size probes

The game limits a rule to under 98 KB as Script Diagnostics measures it
("size of largest rule"). That figure is not the rule's text. These pastes
measure what it is made of; the model is `crates/overrust-workshop/src/rule_size.rs`
and its readings are in `POINTS` and `PROBES` there. Each paste holds one
big rule whose condition is never true, so nothing runs: import it, open
Workshop > Script Diagnostics, and note "size of largest rule" and "total
element count".

| Pastes | What | Status |
|---|---|---|
| `r1.ow` to `r14.ow` | number-heavy shapes, sized by the first model | not read; superseded by `k-*` |
| `k-*.ow` (23, `MANIFEST.tsv` sha256 6991d378) | one kind each, two sizes | read 2026-12-12 (`evidence/sitting-2026-12-12/pastes/rulesize/READINGS.tsv`) |
| `k2-*.ow` (7, `MANIFEST-k2.tsv`) | narrower: global reads, player reads, bare subroutine names | open (work-packages question 9, RS3) |
| `points/` | the large pastes the model was fitted to | read earlier |

`gen.py` writes the pastes and the manifests (`--check` fails if one is out
of date); `kinds.py` holds the probe shapes.

## The refusal, and the reset trap

When a rule is over the limit the game answers an import with **"CUSTOM
GAME SETTINGS TOO LARGE"**. The rules are still applied, the Workshop
editor lists them, and Script Diagnostics repeats the error: there is no
KB figure. A refused paste is therefore a lower bound (98 KB or more),
not a reading.

**The next import fails the same way, whatever its size**, until a clean
paste is imported in between. Import `k-empty.ow` (an empty rule) after
every refusal and before the next probe; on 2026-12-12 `k-refp-a.ow`
failed this way right after `k-refg-a.ow`, and read 63 KB once `k-empty.ow`
had been imported.

## What was read (2026-12-12)

The k-* probes read as the model of the day (numbers, values, enum
literals fitted; the rest guessed) did not predict them: global reads and
player reads cost far more than guessed, actions about a third, and
strings, deep nesting and comments came close. The model was refitted to
all readings (22, within 2%); see the fit table in
`evidence/rsize-2026-12-12/NOTES.md`. `k-dcond-*` (disabled conditions)
read 38 and 81 KB; the reader drops disabled conditions, so they are not
modelled.
