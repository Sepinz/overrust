# facts3: P8, and the next sitting's rows 1, 3, 4 and 5

## The next sitting (written 2026-12-17, not run)

Pre-registered readings and what each answer decides: `PREDICTIONS-next.md`. Hashes and compiler:
`MANIFEST.tsv` (all compiled with `overrust 1.0.0-rc.5`). Simulator runs: `sim/`.

| Sheet row | Paste | Question | Est. |
|---|---|---|---|
| 1a | `s12-a21.ow` | does evaluation stop at a decisive operand: rule condition lists (S12), `And`/`Or` in values (A21) | 4 min |
| 3 | `qs1-settings.ow` | Q-S1: one Workshop setting written at six places | 5 min |
| 4 | `g11-depth3.ow` (`--no-opt`) | G11: `Event Player` three call levels down from each-player rules; `Last Created Entity` at three levels | 2.5 min |
| 5 | `f1j-repeat.ow` | F1j repeat beside an unobscured `v + 1` (settled on 2026-12-13; optional) | 1.5 min |

The load parts of rows 1 and 2 are in `../load/sitting4/`.

How to run each:

- **s12-a21:** Skirmish on Workshop Expanse (pinned in its settings). Pick a hero, stay where you spawn,
  touch nothing for about 2 minutes (each trial reads Server Load Peak). Screenshot at stage 99. The
  simulator cannot judge it: `python -I sim_check.py --overrust PATH` gives the simulator's word for
  each row (`sim/s12-a21-rows.tsv`).
- **qs1-settings:** screenshot the import result; before starting, open Settings > Workshop Settings
  and count the "S1 value" entries (screenshot). Start, screenshot at stage 99. Back in the lobby set
  "S1 value" and "S1 control" to 37, start again, screenshot at stage 99.
- **g11-depth3:** any hero except Ana. Two Ana bots of your team appear 3 m away. Stand still;
  screenshot at stage 99 (about 6 s after you spawn).
- **f1j-repeat:** screenshot at stage 99 (about 2 s after you spawn).

## P8, the leaver's variables and a heal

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
