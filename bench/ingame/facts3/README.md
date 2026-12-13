# facts3: P8, the leaver's variables and a heal

`p8-leaver-heal` was written during the 2026-12-13 sitting. Report: `bench/results/2026-12-13-sitting.md`.

**As run** (run 21, sha256 `901e7e0952c1ef60a5b0cadcc1657834c3579fa22ac98bd8950e5d14167d60e4`, commit
5f89d603): 4 passed, 1 failed, code 16.

| Row | Game | Verdict |
|---|---|---|
| A joined, left ran | 1, 1 | control ok |
| A read back before the leave | tag 42, h 1, made 1 | control ok |
| A effect goes once | left 0, later -1 | control ok |
| A tag, h, destroy in the left rule | 0 (by Event Player and by the stored reference), 0, 0 | the leaver's player variables cannot be read there |
| A tag 1 s later | 0 | |
| B bot hurt | alive, 250 to 100 | control ok |
| B own heal fired | 0 of 37 in 0 events | **control failed** |
| B stamp after the heal | 1 | **inconclusive** |
| B health | 100 to 137 | the heal worked |

**Corrected (P8b, the files here).** Run 21 healed with healer Null. P9 (run 25) showed that such a heal
raises no Player Received Healing event, while a heal by the host raises one. P8b therefore heals with
the host as healer; nothing else in the rules changed. It has not been run in game.

- **Control:** "B own heal fired" reads `1 of 37`. Other heals, such as the spawn room's, may add events.
- **Question:** "B stamp after heal": 1, no rule ran inside the sequence; 2, the healed rule did.

Use any hero except Ana. `overrust check` passes; the hash and compiler are in `MANIFEST.tsv`. The
simulator makes no dummy bots, so its rows FAIL there.
