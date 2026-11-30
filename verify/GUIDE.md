# In-game testing guide: everything still open, v0.1.1 to v0.7

One sitting, about 50 minutes, in one custom game lobby. This guide
lists every check that only the game can answer, for every release
from v0.1.1 to v0.7, in the order that needs the fewest steps. Each check
says which release waits on it and what its answer decides.

Take every file from this folder on `feat/v0.7`. That is the top of the
release stack, and it has every paste. `verify.ow` and `audit.ow` are
byte for byte the same on every release branch, so one run answers for
all of them.

## Before you start

* A custom game with no other players. The modes add their own bots.
* Any hero except Ana, Zenyatta or Mercy (the modes use those for bots).
* For each paste, open the file in a text editor and press `Ctrl+A`,
  then `Ctrl+C`. In the lobby, open **Settings**, click the **clipboard
  icon** at the top, and confirm. Then **Start**. Every file here has a
  settings block, so this works for all of them.
* To run the next paste, press `Esc` → **Show Lobby** → **Back to
  Lobby**, then paste again. The new paste replaces the settings and the
  rules, so nothing carries over between modes.
* If "custom game settings too large" appears just after a refused
  paste, paste again before doing anything else; it can be spurious.
* Note the result of each step in the results sheet at the end. A
  screenshot (`Print Screen`) of the whole screen is always enough.

## Part 1: pastes you only read (about 5 minutes)

These are counted or checked by the editor; nothing needs to run.

| # | Paste | What you do | What to note | Release | Decides |
|---|---|---|---|---|---|
| 1 | `hero-count.ow` | paste, open **Workshop** → gauge icon (Script Diagnostics) | the element count: **43** (OverRust) or **53** (OverPy) | v0.6, not blocking | which element counter to trust for hero constants (check E1) |
| 2 | `overpy-settings.ow` | paste; look at the lobby | did the paste work? Does the mode name read **Blizzard Arena**? Then type `Blizzard Arena` into the mode name yourself: is it accepted, refused or censored? | v0.6 | that OverPy's lobby settings, translated by OverRust, paste (compared only with OverPy's text so far). The typed name says whether OverRust must keep OverPy's invisible soft hyphen in "Blizzard" |

## Part 2: modes that run by themselves (about 20 minutes)

Paste, start, wait the time shown, take one screenshot of the whole
screen (both sides). Each row is green PASS, red FAIL, blue INFO or
yellow `??`. The top line shows `N passed  N failed`, a report code and
the stage; stage 99 (or the `/ 1` mark) means the mode has finished.

| # | Paste | What you do | Rows | Release | Decides |
|---|---|---|---|---|---|
| 3 | `verify.ow` | start, **step out of the spawn room**, stand still about 15 s | A1 to A16, I1 to I9 | v0.1.1 | the regenerated file still passes as before (only temporaries moved). No change is expected |
| 4 | `audit.ow` | start, wait about 10 s (no need to move) | X1 to X8 | v0.1.1 | the Workshop behaviours the pre-1.0 audit fixes rely on: `Append To Array` of `Array(row)` adds one row (X1 to X3), a `{` given as a Custom String argument shows a literal brace (X4), a value shown twice is drawn once (X5), a loop over a global ignores another rule's pushes during its waits (X6), `10..=0` counting down runs 11 times (X7). A FAIL means that fix is wrong and v0.1.1 waits for it. X8 shows how `Round To Integer` (to nearest) rounds 2.5, -2.5, 0.5, -0.5 and 1.5: PASS means halves round away from zero, as the simulator assumes. A FAIL there is not a compiler bug; write down the five numbers, and the simulator is changed to match before release |
| 5 | `events.ow` | start, **step out of the spawn room**, stand still about 30 s | T1 to T17 | v0.2 | the test world of `overrust test` (damage, healing, death credit, bots joining and leaving, buttons, heroes, scores). A FAIL means the simulator changes before tests rely on that row |
| 6 | `calls.ow` | start, wait about 15 s (no need to move) | C1 to C6 | v0.3 | C1 to C4: waits, `return` and recursion in subroutines are kept, or must be refused. C5: whether W0109 is needed. C6 (INFO): how deep calls can nest |
| 7 | `limits.ow` | start, wait about 20 s (no need to move) | L1 to L6 | v0.4 | L1 and L4 (INFO): the text and array limits the warnings use (128 and 1,000 assumed). L2, L3: what `text_count()` and `entity_count()` count. L5, L6: what happens to a leaving bot's rules and texts |
| 8 | `strings-numbers.ow` | start, wait 2 s | A15, A16 (PASS/FAIL), A17 (two yellow INFO lines), P1 (one yellow INFO line), and an empty HUD | v0.6, not blocking | A15: `--experimental long-strings`. A16: `--experimental f32-fold`. A17: powers of negative numbers (the simulator shows `4, -8, 0` and `-2, 1, 0`). P1: whether `Skip` counts a disabled action (the simulator says 0, not counted; OverPy's `pass` relies on it, and OverRust's `pass` mirrors OverPy's either way). Also note: **is there any blank HUD line?** There should not be: a HUD whose texts are all null shows nothing (W0914 relies on it). A paste error is an answer too: note its text |

## Part 3: watch for 15 seconds (about 5 minutes)

| # | Paste | What you do | What to look for | Release | Decides |
|---|---|---|---|---|---|
| 9 | `hud-std.ow` | start, watch about 15 s | **G1**: a bar on the left reads 100, drops to 0 after 1 s, then refills to 100 over 10 s, without anything else happening. **G2**: at the top, a countdown from 12 to 0 that ticks every second; the clock at the top right counts up; at 5 s the scores change from `0 - 0` to `3 - 1`; and the players line (`1 v 0`) is there. **F1** (INFO line on the left): the number of times a `For` with a step of 0 ran its body | v0.7 (G1, G2); v0.4 (F1), not blocking | G1, G2: the std HUD helpers update by re-evaluation alone, as their documentation says. F1: the simulator says 0, warning W0107 says the loop never ends. Whichever is wrong gets fixed |

## Not in this sitting

* **Server load** (`runtime/runtime.ow`). The first run was too noisy
  (±4 between stages) to read most constructs. Running it again
  unchanged would only repeat that, and a load reading is not reliable
  next to other modes. The v0.9 plan replaces it with a better
  measurement in a sitting of its own. Until then `condition-order`
  and `outline` stay experimental. No release waits on this.
* **Element-count calibration** (`calibration/cal0` to `cal5`) and
  `lone-else.ow` were run on 2026-11-29 and passed. Nothing is open.
* **VS Code by hand** (not in game): install the `.vsix` from a release
  build and try hover, completion, rename and `Ctrl+Shift+B`. The
  extension has been tested only headlessly. For OverPy files, try the
  `overrust.overpy` setting next to the OverPy extension.

## Why these were not combined further

Each mode puts one row per check on the screen, and a full screen of rows
is what one screenshot can read. Merging modes would push rows off the
screen. Some checks also need a mode of their own:

* E1 is an exact element count: anything else in the paste would change
  it.
* A15 can make the paste fail, and a failure must point at A15 alone.
* events, calls and limits each create and remove bots. Their join and
  leave checks (T7, T8, L5, L6) would see one another's bots.
* The settings paste replaces the lobby settings that the other modes
  need.

What could be combined safely has been. The A17 lines and the empty-HUD
check share `strings-numbers.ow`, and the F1 question shares
`hud-std.ow` with G1 and G2.

## Results sheet

Copy this, fill it in and send it back (with the screenshots):

```
1  hero-count.ow        element count: ____
2  overpy-settings.ow   paste ok? ____   mode name shown: ____
                        "Blizzard Arena" typed by hand: accepted / refused / censored
3  verify.ow            passed ___ failed ___ (screenshot)
4  audit.ow             passed ___ failed ___ (screenshot)
   X8 shows   2.5 ___   -2.5 ___   0.5 ___   -0.5 ___   1.5 ___
5  events.ow            passed ___ failed ___ (screenshot)
6  calls.ow             passed ___ failed ___ (screenshot)
7  limits.ow            passed ___ failed ___ (screenshot)
8  strings-numbers.ow   A15 ____  A16 ____  A17 lines: ____ / ____  P1: ____
                        blank HUD line seen? yes / no   paste error: ____
9  hud-std.ow           G1 bar refills over 10 s? ____  G2 countdown / clock / 3 - 1? ____
                        F1 count after 15 s: ____
game version: ____   date: ____
```

The answers go into `observed.txt`, `audit-observed.txt`, `events-observed.txt`,
`calls-observed.txt` and `limits-observed.txt`, where `conformance.rs`
holds the simulator to them.
