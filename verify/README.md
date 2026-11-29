# In-game verification mode

This folder holds a small Overwatch custom game that checks, inside the real
game, the Workshop behaviours OverRust relies on or would like to rely on.
It runs by itself and shows a PASS / FAIL list on screen. You do not need to
know anything about the Workshop.

| File | What it is |
|---|---|
| `verify.ow` | The mode to paste into Overwatch (game settings and rules). |
| `verify-rules-only.ow` | The same rules without game settings. A fallback, see step 3. |
| `verify.ovr` | The OverRust source the two files are compiled from. |
| `omit-end.ow` | Separate check A7, from `omit-end.ovr`. Passed in game; kept to re-check after game updates. |

A test keeps both `.ow` files in sync with the source, so they are always
current.

## Running it (about 5 minutes)

1. **Copy the mode.** Open `verify.ow` in any text editor (Notepad is fine),
   press `Ctrl+A` to select everything, then `Ctrl+C` to copy it.

2. **Create a custom game.** In Overwatch: **Play → Custom Games → Create**.

3. **Paste it.** Open **Settings** (in the lobby). At the top of the settings
   screen there is a small **clipboard icon (Paste / Import)**. Click it and
   confirm. This loads the game settings and the rules in one go.

   If the game refuses the paste, use the fallback: copy
   `verify-rules-only.ow` instead, open the **Workshop** tile in Settings,
   click the **clipboard icon** at the top of the Workshop editor and confirm.
   Then go back to Settings → **Modes**, turn every mode off except
   **Skirmish**, and pick any map.

4. **Start.** Leave the settings screens and press **Start** in the lobby.
   Pick any hero when asked.

5. **Step out of the spawn room.** A yellow line at the top asks you to.
   The checks start as soon as you are outside (the spawn room protects
   players from damage, which would spoil two checks).

6. **Wait about 15 seconds.** Two Ana bots appear next to you, get damaged,
   healed and killed. That is the test running. Do not move far away.

7. **Read the result.** At the top of the screen you will see:

   ```
   OverRust verification   N passed   M failed
   report code: X / 1   stage S
   ```

   The `/ 1` means the run finished (it shows `/ 0` while it is still
   running). `stage` counts up as the checks run (1 to 13); if the game
   stops early, the last stage you saw says which check was running. On the left there is one row per check, green **PASS**, red
   **FAIL**, blue **INFO**, or yellow **??** (a check that could not run,
   for example because the bot could not be damaged).

8. **Send the results back.** A screenshot of the whole screen is ideal
   (press `Print Screen`, or the Game Bar's screenshot button). If that is
   awkward, the **report code** number plus the five blue **INFO** lines are
   enough.

If the game closes with "The server closed due to excessive Workshop
load", tell me the last `stage` number you saw. The loops in the checks
have a safety limit so this should not happen, but the number pins down
the cause if it does.

A FAIL does not mean anything is broken on your side. It means one of the
compiler's assumptions about the game is wrong, which is exactly what this
mode is for. OverRust's default output never relies on an unverified
assumption. The checks only decide which optional optimisations may become
defaults.

## What each check means

The report code is the sum of the numbers of the failed checks, so a single
number says which checks failed. `0` means everything passed.

| Id | Code | Checks that |
|---|---:|---|
| A1 | 1 | Damage, Heal, Kill, a condition becoming true, and Start Rule do not run another rule's actions in the middle of the current rule. Shown as five rows. |
| A2 | 2 | A variable that is never set reads as 0. |
| A3 | 4 | Up / Down / Left / Right / Forward / Backward equal their documented vectors. |
| A4 | 8 | `First Of(x)` equals `x[0]`, also for an empty array. |
| A5 | 16 | Dividing or taking the modulo by 0 gives 0. |
| A6 | 32 | Reading past the end of an array gives 0. |
| A8 | 131072 | Whole numbers display without decimals (`100`, `-7`). |
| A9 | 262144 | `Is Dead(p)` equals `Not(Is Alive(p))` for a dead bot, a live player and null. |
| A10 | 524288 | A subroutine called from a damage rule sees that rule's `Event Damage` and `Victim`, and so does a subroutine it calls. |
| A11 | 1048576 | `True`, `False` and `Null` act as 1, 0 and 0 in arithmetic and in comparisons with numbers. |
| A12 | 2097152 | `Count Of` a player list equals the matching `Number Of` value (`All Players` / `Number Of Players`, living, dead, `Players On Hero` / `Number Of Heroes`), for each team. Experimental flag `player-counts`. |
| E1 | 64 | Setting and reading a variable of a player stored in a variable works. |
| P1 | 128 | A new bot in a reused slot starts with its variables at 0. |
| E2 | 256 | `For Player Variable` loops work. |
| E5 | 512 | `return` inside an `if` stops the rule. |
| E3 | 1024 | Compound assignments (`**= %= += *= -= /=`) work. |
| E4a | 2048 | `continue` works in a loop. |
| E4b | 4096 | `continue` works after an `If` inside a loop. |

The Workshop's own `Continue` action hangs when it is inside an `If`
(found by E4b on 2026-11-28), so OverRust never emits it. E4a and E4b now
check OverRust's replacement. Their loops still stop after 20 passes.
| E6 | 8192 | `Call Subroutine` runs the subroutine to completion before the next action. |
| E7 | 16384 | `match`, else-if chains and the ternary pick the right branch. |
| E8 | 32768 | Array push / remove / remove-at / index assignment work. |
| E9 | 65536 | Filter / sort / map closures work. |

The `A` ids match OverRust's optimisations that rest on game behaviour.
All of them (A1 to A8) passed on 2026-11-28 and are on by default. Re-run
the mode after a major game update to check they still hold.

The INFO rows are measurements without a right answer:

| Id | Measures |
|---|---|
| I1 | The sign of `-7 % 3` (truncated or floored modulo). |
| I2 | Number precision (`16777216 + 1`). |
| I3 | What `sqrt(-4)` returns. |
| I4 | Rounding of `0.1 * 3`. |
| I5 | The element count OverRust predicts for this mode, to compare with the count the Workshop editor shows. |

The INFO rows are on the right side of the screen.

## Check A7 (passed 2026-11-28)

`omit-end.ow` is a separate, tiny mode. It tests whether the game accepts
rules whose last `If` has no closing `End`, which saves one element per
such rule. It is separate because if the game rejects it, the paste fails,
and that must not stop the main checks.

Paste it the same way as `verify.ow` (step 3, using the Workshop editor's
clipboard icon) into a fresh custom game and start. After 3 seconds a line
at the top says **PASS A7** or **FAIL A7**. If the paste itself shows an
error, that also counts as a FAIL: tell me the error text.

## Element-count calibration

OverRust's element counts come from a cost model, not from the game. The
files in `calibration/` measure the real cost of twelve common constructs.
Nothing runs: you only paste each file and read one number.

1. Open a custom game's Workshop editor and paste `calibration/cal0.ow`
   (same clipboard icon as step 3).
2. Write down the element count the editor shows (something like
   `2 / 32768`; send the first number).
3. Repeat with `cal1.ow`, `cal2.ow`, `cal3.ow` and `cal4.ow`. Each paste replaces the
   previous one. `cal1` to `cal4` hold over a thousand items each, so
   the editor may take a few seconds.
4. Send the five numbers, in order.

`python verify/calibration/gen.py decode C0 C1 C2 C3 C4` turns them into the
cost of each construct. `cal3` repeats `cal1`'s constructs in reverse
order, so a wrong decoding shows up as a disagreement.

## Server-load calibration

`runtime/runtime.ow` measures what the server actually spends, through the
game's own `Server Load` values, so that OverRust's simulated work can be
turned into an estimate of real load. It also answers two questions that
decide which optimisations pay off: whether the game checks every rule's
conditions every tick, and whether it stops at the first false condition.

1. Paste `runtime/runtime.ow` exactly like `verify.ow` (Settings →
   clipboard icon). Start the game and pick any hero **except Ana and
   Zenyatta** (the mode creates bots of those two).
2. Stand still. The top line counts the stages from 0 to 14; each takes
   about 8 seconds, the whole run about 2 minutes. Four bots appear near
   you towards the end; that is part of the test.
3. When the top says **done**, take a screenshot showing the left-hand
   list (one row per stage: `S3 x = a + b   mean 12.34   avg 12.50`).

`python verify/runtime/gen.py decode M0 M1 ... M14` (the fifteen `mean`
numbers) turns them into the cost of each construct. Server load is noisy,
so this first run is exploratory: if the differences are too small to read,
the workloads will be made heavier.

## Rebuilding

```
overrust compile verify/verify.ovr -o verify/verify.ow
BLESS=1 cargo test -p overrust-compiler --test golden   # refreshes both .ow files
```
