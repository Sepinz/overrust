# In-game testing guide: everything still open, v0.1.1 to v0.7

One short sitting, about 20 minutes, in one custom game lobby. This
guide lists every check that only the game can still answer, for every
release from v0.1.1 to v0.7. Each check says which release waits on it
and what its answer decides. What the sitting of 2026-12-01 settled is
summarised at the end.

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
* **Modes that need you start when you press Interact.** Wait until you
  have spawned, walk out of the spawn room, then press Interact. (Is In
  Spawn Room is already false during hero select, and false inside a
  Skirmish spawn room, so the modes cannot tell by themselves.)
* If "custom game settings too large" appears just after a refused
  paste, paste again before doing anything else; it can be spurious.
* A screenshot (`Print Screen`) of the whole screen is always enough.

## The checks

Each row is green PASS, red FAIL, blue or yellow INFO, or yellow `??`.
The top line shows `N passed  N failed`, a report code and the stage;
stage 99 (or the `/ 1` mark) means the mode has finished.

| # | Paste | What you do | What to note | Release | Decides |
|---|---|---|---|---|---|
| 1 | `verify.ow` | start, walk out of the spawn room, **press Interact**, stand still about 15 s; then open **Workshop** → gauge icon (Script Diagnostics) | the screenshot, and the element count: OverRust predicts **2706** (row I5) | v0.1.1 | that the new start still passes every row (26 of 26 last time), and that the element counter now counts hero constants as the game does (it was one short, 2700 against 2701) |
| 2 | `audit.ow` | start, wait about 10 s (no need to move) | the screenshot; the X9 line in full | v0.1.1, not blocking | X1 to X8 passed on 2026-12-01; nothing about them changed. **X9** (information) shows how near two numbers must be for the game's `==` to call them equal: `1` against `1` plus 0.0001, 0.001, 0.01 and 0.1, `1000` against `1000` plus 0.01 and 0.1, and one `<`. The optimiser folds a comparison of two different constants only when they are at least 1 (or 1 %) apart; X9 says whether that margin is wide enough |
| 3 | `events.ow` | start, walk out of the spawn room, **press Interact**, stand still about 30 s | the screenshot | v0.2 | it now runs in Team Deathmatch. Twelve rows passed last time; the other four changed: **T3** expects what was healed, **T5** expects the bot itself as Attacker of `Kill(bot, null)`, **T9** expects Press Button **not** to start an Is Button Held rule, and **T14** checks the score actions in a mode that keeps scores. A FAIL means the simulator changes again |
| 4 | `strings-numbers.ow` | start, wait 2 s | between the line ending "and the next one?" and the line starting "next line:", **is there an empty line?** | v0.6, not blocking | W0914 drops a HUD whose texts are all Null, as OverPy does, assuming it shows nothing. No gap: the assumption holds. A gap: W0914 must keep such HUDs. (A15 to A17 and P1 on the same screen were answered on 2026-12-01.) |
| 5 | `hud-std.ow` | start, wait until you have spawned, **press Interact**, then watch about 15 s | **G2 scores**: at 5 s after you pressed, the scores at the top change from `0 - 0` to `3 - 1` | v0.7 | it now runs in Team Deathmatch: Skirmish ignored the score actions, so G2's scores could not change. G1, the countdown, the clock and the players line passed on 2026-12-01 |

## Not in this sitting

* **Server load** (`runtime/runtime.ow`). The first run was too noisy
  (±4 between stages) to read most constructs. The v0.9 plan replaces it
  with a better measurement in a sitting of its own. Until then
  `condition-order` and `outline` stay experimental. No release waits on
  this.
* **A1 Kill** in `verify.ow` stays inconclusive (`??`): the death event
  has not fired in three runs. It is not a FAIL, and nothing depends on
  it beyond A1's other four rows, which pass.
* **VS Code by hand** (not in game): install the `.vsix` from a release
  build and try hover, completion, rename and `Ctrl+Shift+B`. The
  extension has been tested only headlessly. For OverPy files, try the
  `overrust.overpy` setting next to the OverPy extension.

## What the sitting of 2026-12-01 settled

Overwatch 2.25.1.0.155284, pastes from `feat/v0.7` 9748558.

* `hero-count.ow`: **53** elements. The game counts one more element for
  every second hero constant in an action, as OverPy does; OverRust's
  counter now does too (v0.1.1).
* `overpy-settings.ow`: the paste works and shows **Blizzard Arena**.
  Typing that name by hand is refused, so OverRust keeps OverPy's
  invisible soft hyphen in "Blizzard" (v0.6).
* `verify.ow`: 26 passed, 0 failed. `audit.ow`: X1 to X8 passed; X8
  confirmed that halves round away from zero, as the simulator does.
* `events.ow` (started on Interact): T1, T2, T4, T6 to T8, T10, T11, T13
  and T15 to T17 passed, T12 is one tick. T3, T5, T9 and T14 changed the
  simulator or the row (row 3 above).
* `calls.ow`: C1 to C5 passed; C5 confirms W0109. C6: the game nests at
  least 1,001 calls (the simulator stopped at 64; now at 10,000).
* `limits.ow`: 4 passed. The game keeps **128** texts (a creation beyond
  them makes nothing) and **1,000** elements of an array. The simulator
  now keeps the same.
* `strings-numbers.ow`: **A15 passed** (128-character strings paste and
  keep every character): `--experimental long-strings` is safe; making it
  a default waits until after the v1.0 feature freeze. **A16 failed**:
  `1 + 0.00001 == 1` is True, so the game's `==` has a tolerance;
  `f32-fold` stays experimental, and the optimiser no longer folds a
  comparison of two constants that are close (X9 measures how close).
  **A17**: every power of a negative base is 0, even `(-2)^2`; the
  simulator now agrees. **P1**: `Skip` counts a disabled action; the
  simulator now agrees, and OverRust's jumps already assumed it.
* `hud-std.ow` (started on Interact): G1 and G2's countdown, clock and
  players line passed. **F1**: a `For` with step 0 loops for ever, as
  W0107 says; the simulator now agrees.

## Results sheet

Copy this, fill it in and send it back (with the screenshots):

```
1  verify.ow            passed ___ failed ___   element count: ____ (2706 predicted)
2  audit.ow             passed ___ failed ___
   X9 shows   1+.0001 ___  1+.001 ___  1+.01 ___  1+.1 ___  1000+.01 ___  1000+.1 ___  1<1+.0001 ___
3  events.ow            passed ___ failed ___ (screenshot)
4  strings-numbers.ow   empty line between the two W0914 lines? yes / no
5  hud-std.ow           scores 3 - 1 at 5 s? ____
game version: ____   date: ____
```

The answers go into `observed.txt`, `audit-observed.txt` and
`events-observed.txt`, where `conformance.rs` holds the simulator to
them.
