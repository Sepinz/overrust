# In-game testing guide: everything still open, v0.1.1 to v0.9

One sitting: about 20 minutes of short checks in one custom game lobby,
then load sitting 2 (step 8: 20 pastes, one per game, about 80 minutes),
which measures server load. Row 2m adds the 14 text languages, 15
restarts with the one back to English (about 70 minutes). Steps 6 and 7 (about 75 minutes) ran on
2026-12-01 and are repeated only to add a session. This guide lists every check that only the game can
still answer, for every release from v0.1.1 to v0.9. Each check says which release waits on it
and what its answer decides. What the sitting of 2026-12-01 settled is
summarised at the end.

Take every file from this folder on `feat/v0.7` for steps 1 to 5, or on
`feat/v0.9` for everything: each has every paste of the releases below
it. `verify.ow` and `audit.ow` are
byte for byte the same on every release branch, so one run answers for
all of them.

## Follow-up check: finishing Phase II (about 5 minutes)

The sitting of 2026-12-11 read rows 2p, 2q, 2r and 2t (results in
`translations-observed.txt`, `debug-observed.txt`, `widths/observed/` and
`entities-observed.txt`). The three follow-up items below are done
(2026-12-11):

1. **Done: 2s** `compressed.ow` (D4). K1 to K16 all PASS on the rerun of
   the three-rule paste (`compressed-observed.txt`).
2. **Done: 2q again** `debug.ow`. Row **D10** passed in the follow-up
   check (the paste now waits for the host).
3. **Done: 2p again** `translations.ow`. Row **L3** passed in one English
   client (the in-world text, 4 m in front of where the host looks). Two
   clients of different languages in one lobby, each reading their own,
   are still unread.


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
| 1 | `verify.ow` | start, walk out of the spawn room, **press Interact**, stand still about 15 s; then open **Workshop** → gauge icon (Script Diagnostics) | the screenshot, and the element count: OverRust predicts **2686** (row I5) | v0.1.1 | **Read 2026-12-09:** 27 passed, 0 failed. The mode predicted 2713 and Script Diagnostics showed 2713, a match. The 2706 this guide gave then was stale (`evidence/sitting-2026-12-09/NOTES.md`, row 1). that the new start still passes every row (26 of 26 last time), and that the element counter now counts hero constants as the game does (it was one short, 2700 against 2701) |
| 2 | `audit.ow` | start, wait about 10 s (no need to move) | the screenshot; the X9 line in full | v0.1.1, not blocking | X1 to X8 passed on 2026-12-01; nothing about them changed. **X9** (information) shows how near two numbers must be for the game's `==` to call them equal: `1` against `1` plus 0.0001, 0.001, 0.01 and 0.1, `1000` against `1000` plus 0.01 and 0.1, and one `<`. The optimiser folds a comparison of two different constants only when they are at least 1 (or 1 %) apart; X9 says whether that margin is wide enough |
| 2b | `numerics.ow` | start, wait about 10 s (no need to move) | the screenshot | Phase II (S2), not blocking | N1 to N13: the numeric behaviours the simulator models but nobody has measured (modulo by a negative number, `0 ^ 0`, arcsine of 2, overflow, tiny numbers, `!=` and vectors and array searches near equality, `<` near equality, a vector used as a number, rounding, `-7 / 0`, odd array indices). A FAIL changes the simulator to what the row shows; see the table in README.md |
| 2c | `arrays.ow` | start, wait about 15 s (no need to move) | the screenshot | Phase II (S2, A3), not blocking | R1 to R7: whether A3's spill stack of 990 numbers survives push and pop, whether the 1,000-element limit counts the numbers inside rows (decides whether A3 may save arrays), `Index Of` on rows, `Array Slice` bounds, and what indexing or writing at an index of a plain number does (decides whether packed structs, A5, may skip their first write). See README.md |
| 2d | `recursion-spill.ow`, then `struct-arrays.ow` | start each, wait about 3 s | the message: `DONE ok`, or what it says instead | Phase II (A3, A4), not blocking | **Read:** `recursion-spill` on 2026-12-09, with checks 17 and failures 0, which is `DONE ok` (`evidence/sitting-2026-12-09/NOTES.md`, row 2d). `struct-arrays` was refused on 2026-12-09 and imported on 2026-12-10, with checks 53 and failures 0 (`evidence/batch-2026-12-09b/NOTES.md`). Both were pasted with a settings block prepended. `recursion-spill.ow` is unchanged since. `struct-arrays.ow` has been recompiled: it gained `sum` rows (a921ef8) and changed with P3's hoisting. Re-pasting it is the open R1 item. recursion that saves values on a stack (per player, and waiting) and methods on arrays of structs work in game as in the simulator |
| 2e | `schedule.ow` | start, wait about 5 s (no need to move) | the screenshot | Phase II (S3), not blocking | Q1 to Q3: in which order global and Each Player rules run in the first tick and later (A23, which O4 and O6 wait on), and whether `Restart When True` restarts a waiting player-event rule. See README.md |
| 2f | `packed.ow` | start, wait about 5 s (no need to move) | the screenshot | Phase II (A5), not blocking | P1 to P7: whether `#[packed]` structs (each struct variable one array variable) read, write, copy and compare as the simulator says, for globals, locals across a wait and the host's player variables. See README.md |
| 2g | `heroes.ow` | start, walk out of the spawn room and stay out; wait until the top line's count stops rising (about 1.5 s per hero, a little over a minute) | screenshots of every line (three columns), and the game version | Phase II (S4), not blocking | per-hero health: for each hero, `Max Health` and the health, armour and shield pools. The simulator now assumes one 200-point pool for every hero (`world.hero-health`); these readings become its hero data. Nothing passes or fails. See README.md |
| 2h | `locale/1-syntax.ow` to `locale/7-extension-constants.ow`, all into **one** mode, in order | in an **English** client, paste each file (a refused one: note it and go on); copy the whole mode back out and save it as `locale/observed/en-US.txt`; then for each other text language, switch the game's text language, open the same custom game and save a copy as `locale/observed/<language>.txt` | which files were refused; the saved copies | Phase II (C1), not blocking | how the game writes every catalog element in each text language (it builds `catalog/locales/<language>.tsv` for `--workshop-language`); whether event values work in `Ongoing - Global` (`5-event-values.ow`); whether a `settings { extensions { … } }` block is accepted (`7-extension-constants.ow`); how the game writes a copy back. The same copies also settle, per language, what the reader (C3) assumes: whether `disabled` before a condition is the same word as before an action; whether the comparison operators (`==`, `<`, ...) stay symbols (a language that writes them as words is read only in function form); and whether block keywords (`rule`, `event`, `actions`, `variables`) are translated, which language detection relies on. **Optional**: in one non-English client, paste a single rule whose names are all lower case and note whether it is accepted (whether the game reads names in any case there, as in English). Take `1-syntax.ow` from the current phase2/main: it gained a disabled condition line (C3). See `locale/README.md` |
| 2j | `language-detect.ow` (on phase2/main since C4, 85c9f50) | in **each** text language of row 2h, English too, during 2h's language switches (changing the text language restarts the client): paste it into a new custom game, **start** it, and read rows D1 to D8 on the left | the rows D1 to D8 for each language, with the language's name | Phase II (C4), not blocking | whether a HUD computes from its viewer's language, which decides whether per-viewer translation (`tr!`) is possible. Nothing passes or fails. D1: the words `Hello`, `Goodbye`, `Victory`, `Defeat` as shown (all four are in the locale tables of row 2h); D2: their lengths computed in the HUD; D3: the same computed once on the server; D4: computed on the server when the host joined; D5: `String Contains` and `Index Of String Char` on `Hello`, in the HUD; D6: `english` or `other`, chosen in the HUD; D7: a length joined with Local Player; D8: Local Player. If D2 and D5 change with the language while D3 and D4 do not, a HUD sees the viewer's language |
| 2i | `entities.ow` | start, wait about 30 s (no need to move); watch the N1 to N3 texts on the left while it runs: an Ana bot joins, takes damage and leaves | what N1 to N3 showed (below), and the screenshot with the INFO rows on the right | Phase II (S6), not blocking | how the game keeps re-evaluating what a program created. **N1**: does the re-evaluated time count on while the fixed one stays? **N2**: a text the bot's damage made: whose name, and what damage, does it show a second later (the simulator assumes the bot's name and no event values: 0)? **N3**: does the bot's text keep counting after the bot leaves? **N4 to N6** (INFO): how many effects, icons and beam effects the game keeps of 200 (F19; the simulator keeps them all and records `entity.cap` past 128). See README.md |
| 2k | `render.ow` | start, wait about 2 s (no need to move) | screenshots that show rows V1 to V22 (left and right columns) | Phase II (D2), not blocking | what OverPy's `debug()`, `arrayToString` and `buttonToString` rely on, which OverRust refuses until these are read: how the game writes arrays, vectors, Null and input bindings into a Custom String, and what `Count Of`, `First Of`, `Value In Array`, `And`, `Or`, `If-Then-Else`, `String Split`, `String Replace`, `String Slice` and `Mapped Array` do with values they were not made for. Nothing passes or fails. See README.md |
| 2l | `geometry.ow` | start alone, wait about 5 s (no need to move; row G6 kills you once and brings you back; row G7 needs the other team empty) | the screenshot, rows G1 to G10 | Phase II (S2), not blocking | G1 to G7: what the Workshop documentation leaves open about the geometry values the simulator now computes (the angle with a zero vector, which sign a half turn takes in `Angle Difference`, whether `Closest Player To` and `Players Within Radius` count a dead player and a player exactly at the radius, what the closest player of an empty team is). A FAIL changes the simulator to what the row shows. INFO rows G8 to G10 (nothing passes or fails) read the angle conventions, so `Direction From Angles` and the horizontal and vertical angle values can be computed; see README.md |
| 2m | `locale/lists/lists-0.txt` to `lists-4.txt`; `locale/settings-import/c-<language>.ow`; `locale/names/tr-TR.ow` | in **English**, in an Invite Only lobby. **Step 0**: import `lists-0.txt` through **Settings** (clipboard icon): Skirmish with only the doubtful maps disabled (the catalog's UNVERIFIED ones, Practice Range, the event and Workshop maps). If it imports, copy the settings out: the game drops a map a mode does not take, and the copy shows which Skirmish kept. This tries Skirmish only: another mode can still refuse one in step 1, where the per-mode drops below find it. If it is refused, the game refuses such a map: note its message, run `python bench/settings_list_presets.py verify/locale/lists --drop Skirmish:NAME` and import `lists-0.txt` again until it imports (a message that names no map: drop the 13 half at a time to find it); before step 1, list each mode's maps (from the lobby's map list) in `locale/lists/keep.txt` and run the script again. **Step 1**: import each `lists-<n>.txt` (1 to 4), save it as a preset (`OR LISTS <n>`), and copy the settings out. A refused one: note the message; `--drop MODE:NAME` (or `--drop NAME` for every mode) rewrites the five files, the committed ones included, with every drop so far (`drops.txt` keeps them); `--mode MODE` rewrites all five files with that one mode, to find which mode refused; run the script again without `--mode` before importing them for the other languages. **Step 2**: for each of the 14 other text languages (set it in Battle.net; the game restarts; 15 restarts with the one back to English): apply each `OR LISTS` preset and copy it out; in the nine languages that have one, import `c-<language>.ow`. Do **tr-TR last**: import `names/tr-TR.ow`, start it, stand still, read K1 on the left, and save it as a preset (`OR NAMES TR`); back in English, apply that preset and copy the mode out | step 0's result; the copies (`<language>-l1` to `l4`, every language, English too); per language, C imported, or refused at which line with the game's message (the game stops at the first line it refuses, so a refusal at the first `Off` leaves `On` untried); K1; in the English copy of `OR NAMES TR`, the value written for `Hız` and the effect written for `Küre` | Phase II (C, settings and names), not blocking | **Lists**: the settings tables hold two hero and map names, so a program with a hero or map list (`verify/promo-o9.ovr`: Lijiang Tower) is E0520 in every other language; the copies give every name, and the English ones show which maps each mode keeps. **C**: a mode switch written with the language's `On`/`Off` word, where that word differs from the word the copies write for `Disabled` (de-DE, es-ES, es-MX, ja-JP, pt-BR, th-TH, tr-TR, zh-CN, zh-TW): each that imports is added to `SWITCH_IMPORTED`; until then such a switch is E0520 there. **Names**: tr-TR writes Speed Of and Velocity Of both `Hız`, and Sphere and Orb both `Küre`. The English copy says which the game made (`K1 0` on screen means Speed Of, `K1 (0.00, 0.00, 0.00)` Velocity Of); OverRust then writes the one the game reads (both stay E0520 until then) |
| 2n | `nulls.ow` | start, wait about 6 s (no need to move): U1 to U7 on the left, U8 to U13 on the right, U14 on the left 2 s later | screenshots that show every row | Phase II (B2), not blocking | **Read** on 2026-12-09 and 2026-12-10, with the same values (`nulls-observed.txt`). U1 to U14: which values the game's `==` calls equal to Null (players, handles, heroes, teams, buttons, colours, vectors, the map, the mode, texts; a bot that left, a destroyed effect), which decides the types `Option<T>` may hold. Nothing passes or fails. See README.md |
| 2o | `const-tables.ow` (compiled with `--experimental const-tables`) | start, wait about 3 s (no need to move; the host must be in the game: T3 and T7 read the host's rules) | the screenshot, rows T1 to T7; T7's detail should read `44 (44)   early 0 (0)` | Phase II (B6), not blocking | whether `--experimental const-tables` may be promoted: a FAIL in any row means it is not. See README.md |
| 2p | `translations.ow` | start, wait about 2 s (no need to move); ideally with a second client in another text language in the same lobby, both reading; otherwise once in English and once in another language (during row 2h's language switches, as for 2j) | per client: its text language and rows L1 to L7 | Phase II (C4), not blocking | whether `--per-player-language` shows each player their own table: L1 to L3 (HUD, HUD with Local Player, in-world text) should name the viewer's language (ko-KR: `en-US`). L4 (a message) and L5 (a text stored on the server) are information: which language a text evaluated outside a HUD gets. See README.md |
| 2q | `debug.ow` (OverPy `debug.opy` compiled by OverRust) | start, wait about 2 s (no need to move) | screenshots that show rows D1 to D11 on the right and the three `debug` texts on the left | Phase II (D2), not blocking | whether OverRust's `arrayToString`, `buttonToString` and `debug`, built from row 2k's readings, show in game what the simulator predicts: each row's title has the prediction between `<` and `>`, and the game's value follows `game`. D9 also shows whether a Custom String longer than 128 characters is shown whole. See README.md |
| 2r | `widths.ow` | in **English**, full screen at native resolution, default HUD scale. Start, wait until you have spawned (the camera rises and looks at the sky; the rows are magenta, in two columns); take a screenshot of the whole screen, press **Interact** for the next page; 13 pages, about 3 minutes. If a cloud or the sun is behind a column, take that page again | the 13 screenshots (any order: the first row of each column has as many bars as the page number) | Phase II (D4), not blocking | the width of 368 characters in the HUD's text font, and of 36 in the subheader and header fonts, which OverPy's `strVisualLength`, `spacesForLength`, `spacesForString` and `createCasedProgressBarIwt` compute from (refused, E0977, until read). `widths/analyse.py` reads them off the screenshots. See README.md |
| 2s | `compressed.ow` (OverPy `compressed.opy` compiled by OverRust) | start, wait about 6 s (no need to move) | screenshots that show rows K1 to K16 (K1 to K7 on the right, K8 to K16 on the left) | Phase II (D4), not blocking | whether the game keeps the 35 ASCII characters of OverRust's `compressed` encoding and reads them back one at a time: each row decodes an array and compares it with the plain array, showing PASS or FAIL, its count and its second value. Note any server-load spike when the rows appear. See README.md |
| 2t | `entities.ow` | start, wait about 30 s (no need to move); an Ana bot joins, takes damage and leaves. Watch the N2 text on the left | what N2 shows when it appears (whose name, what damage), and again about a second later; the screenshot | Phase II (S6), not blocking | N2 was missed on 2026-12-09. A text made by the bot's damage event: does it re-evaluate in the bot's context (the bot's name), and does it keep the event's damage, or read 0 on later ticks as the simulator assumes? It settles the context part of `entity.reevaluation` (assumed). N1 and N3 to N6 are already recorded; nothing else is needed from this paste |
| 3 | `events.ow` | start, walk out of the spawn room, **press Interact**, stand still about 30 s | the screenshot | v0.2 | it now runs in Team Deathmatch. Twelve rows passed last time; the other four changed: **T3** expects what was healed, **T5** expects the bot itself as Attacker of `Kill(bot, null)`, **T9** expects Press Button **not** to start an Is Button Held rule, and **T14** checks the score actions in a mode that keeps scores. New row **T18**: Last Created Entity after Create Dummy Bot is the bot (`world.bot-entity`). A FAIL means the simulator changes again |
| 4 | `strings-numbers.ow` | start, wait 2 s | between the line ending "and the next one?" and the line starting "next line:", **is there an empty line?** | v0.6, not blocking | **Read 2026-12-09:** no empty line, so the W0914 assumption holds (`evidence/sitting-2026-12-09/NOTES.md`, row 4). W0914 drops a HUD whose texts are all Null, as OverPy does, assuming it shows nothing. No gap: the assumption holds. A gap: W0914 must keep such HUDs. (A15 to A17 and P1 on the same screen were answered on 2026-12-01.) |
| 5 | `hud-std.ow` | start, wait until you have spawned, **press Interact**, then watch about 15 s | **G2 scores**: at 5 s after you pressed, the scores at the top change from `0 - 0` to `3 - 1` | v0.7 | **Read 2026-12-09 (Team Deathmatch):** the scores went from 0 - 0 to 3 - 1 between 4 and 6 s after the press, a PASS (`evidence/sitting-2026-12-09/NOTES.md`, row 5). it now runs in Team Deathmatch: Skirmish ignored the score actions, so G2's scores could not change. G1, the countdown, the clock and the players line passed on 2026-12-01 |

## v0.9: server load, a sitting of its own (about 4 minutes a paste)

The harness was fixed and run on 2026-12-01 (one paste per game; see
`docs/qualification/v0.9.0.md`, "Load harness fixed, and measured").
Repeat it only to add a session: each paste is its own small game, so a
closure loses one experiment. Paste the files of `load/calibration/` and
`load/optimisations/` one at a time, a new custom game for each.

Run this on another day if you like, but on its own: no other mode in
between, and nothing else running on the PC. You stand still; the modes
add, move and remove their own bots. Both pastes pin the map to
**Workshop Expanse** and force the host to **Soldier: 76** after the
countdown, so every session runs on the same map and hero (the map
setting worked in game on 2026-12-01). Note the server region too (it changes the
server, and so the load).

A block is **disturbed** if during it you moved, jumped, shot or used
an ability, opened a menu, the scoreboard or the chat, another window or
a notification took focus, or the game froze or stuttered. Note the
experiment and block (`block 3 of 8` on the top line) when it happens,
before you see the numbers; nothing else is a reason to leave a block
out.

| # | Paste | Time | What to note |
|---|---|---|---|
| 6 | `load/calibration/*.ow`, one per game | about 4 minutes each | two screenshots when the top line says **done**: one as it is, one after pressing **Interact** once |
| 7 | `load/optimisations/*.ow`, one per game | about 4 minutes each | the same two screenshots |
| 8 | **Load sitting 2** (Phase II, S7b): `load/load2/*.ow` (16), then `calibration/P-reevaluation.ow`, `calibration/S12.ow`, `calibration/S13.ow` and `optimisations/O7.ow` again, one per game | about 4 minutes each, about 80 minutes in all | the same two screenshots |

Step by step: [README.md](README.md#server-load-sitting). Paste 6
prices each construct the cost model counts (P: lines) and answers
A18 to A20 and S12 to S14; paste 7 measures each v0.9 pass before and
after (O lines: a negative `d` is a saving). Shorter versions (40 and 20
minutes, 16 s blocks) are one command away; a session cut short can be
resumed from the experiment on the top line. Keep the screenshots of
each paste apart (first paste, resumed paste): they are decoded together
as one session, one file each, and the experiment it stopped in is kept
from the resumed paste only.

Row 8 is what the refit of 2026-12-01's figures (S7a,
`docs/design/simulator-fidelity.md`) could not separate. It asks:

* what an action costs apart from the value it carries
  (`L2-action_value`);
* what a rule check costs apart from its condition values
  (`L2-checks_values`, with `X-team` as its control; by the simulator's
  count it adds 320 checks a tick at the same condition values);
* whether a condition's cost grows linearly with its values
  (`L2-condition_value_5`, `_21`);
* which of S12's condition forms the game re-checks while nothing it
  reads changes (`L2-S12_sum`, `_vector`, `_distance`): near 0 if it
  re-checks on change only, near the cost of 1200, 500 and 300 condition
  values a tick if it re-checks every tick;
* what re-issuing a bot's state costs, at two doses besides O7's
  (`L2-reissue_2`, `_4`);
* what bots cost by themselves (`L2-bots_2`, besides S13's four). The
  simulator's work vector counts neither: the re-issue pastes simulate
  exactly in proportion to O7 and the bot pastes to zero, so both are
  read from the dose ratio and the residuals (or as the proposed
  classes of `refit.py --proposed`), assuming the cost is linear in the
  dose;
* whether the simulator counts indexed reads and writes at depth 1
  and 2, as OverRust writes them, at the right cost (`L2-index_*`: they
  move value and action only, not array element);
* whether appending to an array costs by its length (`L2-append_long`).

The four re-runs give P:reevaluation its first figure and S12, S13 and
O7 a second session. Nothing passes or fails here: the figures are read
by `verify/load/refit.py` with the simulated work of the same pastes.
Run it under the same conditions as rows 6 and 7 (nothing else running).
Transcribe all 20 pastes of row 8, re-runs included, into one results
file and decode them together, then refit with the series that include
load2 (the session number goes on from 2026-12-01's 1 and 2):

    python verify/load/decode.py results.txt --figures load2.tsv --figures-session 3
    python verify/load/refit.py <series dir> --figures load2.tsv

Send the screenshots; `verify/load/decode.py` turns the lines into a
report with 95% t-intervals, Holm-adjusted verdicts for the hypotheses
(A18 to S14, O2 to O10) and a prices file. A pass is considered for the
default only when its saving is significant after the Holm adjustment
**and** is seen again in a second session; until then no saving is
claimed.

## Not in this sitting

* **The first server-load run** (`runtime/runtime.ow`, 2026-11-29) was
  too noisy (±4 between stages) to read most constructs. Steps 6 and 7
  replace it; until they have run, `condition-order` and `outline` stay
  experimental.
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
  keep every character): `long-strings` is safe, and a default pass
  since Phase II. **A16 failed**:
  `1 + 0.00001 == 1` is True, so the game's `==` has a tolerance;
  `f32-fold` stays experimental, and the optimiser no longer folds a
  comparison of two constants that are close (X9 measures how close).
  **A17**: every power of a negative base is 0, even `(-2)^2`; the
  simulator now agrees. **P1**: `Skip` counts a disabled action; the
  simulator now agrees, and OverRust's jumps already assumed it.
* `v09.ow` (v0.9; started on Interact, the file as committed): 10
  passed, 1 failed. **A22c failed, twice**: a hero filter ends a running
  instance when its player stops matching, a condition does not (0 loop
  passes against 13); `event-filter` rewrites only rules that cannot be
  running then, and the simulator now models it. A24c passed (the host
  lifted once and every tick, 4.59 and 4.49 m/s). A26c was not exercised
  (no objective in Skirmish); the promotion audit did it.
* `promo-*.ow` (v0.9 promotion audit, 2026-12-01): O6 6 of 6 and the raw
  rows in Skirmish. O9: 0 differences in Control, Escort and Deathmatch,
  396 samples with players on the objective. O7: **`Start Accelerating`
  twice in a tick stacks** (3.85 m against 1.33 m in 0.5 s; one stop left
  the host rising), and a long `Set Status` twice then one `Clear Status`
  differed in one run of two. Both are out of `no-churn` now, for good;
  the other eight actions matched. See `docs/qualification/v0.9.0.md`,
  "Promotion audit". Following it, `living-players` and a conservative
  `loop-builtins` are defaults; `no-churn` stays experimental.
* `hud-std.ow` (started on Interact): G1 and G2's countdown, clock and
  players line passed. **F1**: a `For` with step 0 loops for ever, as
  W0107 says; the simulator now agrees.

## Results sheet

Copy this, fill it in and send it back (with the screenshots):

```
1  verify.ow            passed ___ failed ___   element count: ____ (2686 predicted; 2713 read and predicted on 2026-12-09)
2  audit.ow             passed ___ failed ___
   X9 shows   1+.0001 ___  1+.001 ___  1+.01 ___  1+.1 ___  1000+.01 ___  1000+.1 ___  1<1+.0001 ___
2b numerics.ow          passed ___ failed ___ (screenshot)
2c arrays.ow            passed ___ failed ___ (screenshot)
2d recursion-spill.ow   message: ________   struct-arrays.ow message: ________
2e schedule.ow          passed ___ failed ___ (screenshot)
2f packed.ow            passed ___ failed ___ (screenshot)
2g heroes.ow            all heroes read? ____ (screenshots of every line)
2h locale/1-7          refused: ____   copies saved: en-US ___ other languages: ____
                        optional: lower-case rule accepted in ________? ___
2j language-detect.ow   per language (name ________): D1 ____ D2 ____ D3 ____ D4 ____
                        D5 ____ D6 ____ D7 ____ D8 ____   (one line per language)
2i entities.ow          N1 re-evaluated counts on? ___ fixed stays? ___
                        N2 name ________ damage at first ___ a second later ___
                        N3 bot text counts on after the bot left? ___
                        N4 effects kept ___ new ids ___  N5 icons ___ ___  N6 beams ___ ___
2k render.ow            screenshots of V1 to V22
2l geometry.ow          passed ___ failed ___ (screenshot)
2m locale lists         step 0: imported / refused at ________   drops so far: ________
                        copies l1-l4 saved: en-US ___ others: ____
   import C             per language: imported / refused at line ___ (message ________)
                        de ___ es-ES ___ es-MX ___ ja ___ pt-BR ___ th ___ tr ___ zh-CN ___ zh-TW ___
   names (tr-TR)        K1 shows ________   English copy of OR NAMES TR: Hız is ________
                        Küre is Sphere / Orb
2n nulls.ow             screenshots of U1 to U14
2o const-tables.ow      passed ___ failed ___   T7 detail: ________ (screenshot)
2p translations.ow      per client (language ________): L1 ____ L2 ____ L3 ____ L4 ____ L5 ____ L6 ____ L7 ____
2q debug.ow             screenshots of D1 to D11 and the three debug texts; any row whose game value
                        differs from the <prediction>: ________
2r widths.ow            13 screenshots taken? ____   resolution ________   pages retaken: ____
2t entities.ow          N2 name ________ damage at first ___ a second later ___
2s compressed.ow        per row K1 to K16: PASS / FAIL, count, second value (screenshots)
2q debug.ow again      D10 shows ________
2p translations again  L3 shows ________   (two clients at once? languages ____ / ____)
3  events.ow            passed ___ failed ___ (screenshot)
4  strings-numbers.ow   empty line between the two W0914 lines? yes / no
5  hud-std.ow           scores 3 - 1 at 5 s? ____
6  load/calibration.ow  done? ____ (two screenshots)   disturbed blocks (id, block): ____
                        map, hero and server region: ____
7  load/optimisations.ow done? ____ (two screenshots)  disturbed blocks (id, block): ____
game version: ____   date: ____
```

The answers go into `observed.txt`, `audit-observed.txt`,
`numerics-observed.txt`, `arrays-observed.txt`, `geometry-observed.txt`, `schedule-observed.txt`,
`packed-observed.txt`, `const-tables-observed.txt`, `entities-observed.txt` and `events-observed.txt`, where the tests hold
the simulator to them. The hero lines go into `heroes-observed.txt`, one
line per hero (`hero | max health | health | armour | shields`). The
locale copies are the evidence themselves: save them under
`locale/observed/` as they are, and row 2m's (`<language>-l1` to `l4`,
the import C results with the game's messages, K1 and the English copy
of `OR NAMES TR`) in a dated evidence folder, as the settings sittings
did.
