# In-game facts F1, F2, F4, F5, Q1, Q2, N3, N4, R4

Hand-written Workshop text for the next in-game sitting. They answer the
questions in `docs/research/phase3/size-study.md` §8 (F1, F2, F4, F5) and
re-ask three ledger entries the game contradicted (`num.trig-domain` N3,
`num.overflow` N4, `array.compare-arrays` R4). They are hand-written
because they put `True`, `False` and `Null` where the Workshop expects a
number; no compiler output was used.

## The pastes

| Paste | Purpose | Rows |
|---|---|---|
| `f1-coercion.ow` | F1: a Bool or Null in a Number parameter; Bool arithmetic on a number and a vector; Null for 0 in comparisons | Left F1a to F1r, F1f last; Right F1g (five lines) |
| `f2-split.ow` | F2: `String Split` on `First Of(Null)` (the text `0`, as `pack-strings` and `compressed.ow` split) of texts with letter case, double spaces and edge spaces; 20 pieces in 128 characters | Left F2a to F2k |
| `f4-slots.ow` | F4: True and False as indexes, bounds and amounts | Left F4a to F4j |
| `f5-alive.ow` | F5: `Is Alive` against `Is Dead` for Null, a player who left, the host at hero select | Left F5a to F5e |
| `n-ledger.ow` | N3, N4, R4: the three contradicted ledger entries, measured rather than judged | Left N3a to R4h |
| `q1-mccree.ow` | Q1: does a paste naming `Hero(McCree)` import? (written fresh, nothing else in it) | Left Q1 (only if it imports) |
| `q2-nearest.ow` | Q2: does `Round To Integer(x, Nearest)` import? (`To Nearest` is the spelling in every other paste) | Left Q2 (only if it imports) |

Every paste has the settings block of `verify/numerics.ow` (Skirmish,
`Game Mode Start: Immediately`) and English names. Inputs are globals set
at run time (`Global.one`, `Global.t = True`, ...) so that nothing is
folded at import; the literal under test (`True`, `False`, `Null`) is
written where the optimisation would write it.

Each row is `INFO`: a header naming the question and a detail line
`value (simulator's prediction)`. A `[...]` in the detail is a reference
measured in the same run (for example `[Wait(1) 1.01 s]`) or the value
each competing rule would give (R4). There are no PASS/FAIL rows: the
prior result for most is unknown, and where it is known (R4a, N3, N4) the
game already disagreed with the simulator.

## How to run and read them

Paste each one separately (Workshop > Paste), in an Invite Only custom
game, English client, alone in the lobby. Write the build number down.

- **If the import is refused**, the observation for that paste is the
  refusal: write down the message and the line it names. The game stops at
  the first refused line, so for F1 and F4 remove (or disable) that
  action, re-paste, and repeat until it imports; record each refused line.
  For Q1 and Q2 the refusal *is* the answer.
- **f1-coercion.ow**: pick any hero. The Top line counts stages; read the
  page when it says `stage 99` (about 12 s after spawning; F1f, the last
  row, waits for a dummy bot and moves it for 7.5 s). Screenshot the
  whole screen: the Left column (F1a to F1r) and the Right column, where
  the *order* of the four orange F1g lines is the observation (Z A B C:
  sort order True is 1; Z B A C: it is 0).
- **f2-split.ow**: no hero needed; read after `stage 99` (2 s). Screenshot
  the Left column. The `<` `>` mark where each piece starts and ends, so
  count spaces on the screenshot (zoom if needed).
- **f4-slots.ow**: pick a hero; `stage 99` about 3 s after spawning. F4g
  makes a bot in Team 1 slot 1; F4j sets and **pauses** the match time
  (game-mode completion is disabled, so the match does not end).
- **f5-alive.ow**: **stay on the hero select screen for about 5 seconds**
  before picking (the rule samples every 0.25 s until you spawn: F5d's
  `samples` should be about 20). Then pick a hero; `stage 99` about 4 s
  later. The HUD is not readable at hero select, so the values are stored
  and shown after spawning. Optional: after the run, note anything the
  game showed while you were in hero select.
- **n-ledger.ow**: no hero needed; `stage 99` after 1 s.
- **q1-mccree.ow, q2-nearest.ow**: paste; the observation is "imported"
  or the refusal message. If imported, start and screenshot the one line
  (Q1 shows the hero's name, Q2 the rounded 2.4).

One screenshot per paste at `stage 99` is enough; take a second one if a
detail line is cut off at the screen edge (the longest are about 110
characters).

## Rows

"Unblocks" names what each outcome decides: an `--experimental`
optimisation (`const-forms`, `pack-strings`, `skip-if`), a catalog alias,
or a simulator correction. "Checker refuses" means `overrust check`
rejects the form, so it cannot be simulated. Fill in the Observation
column at the sitting.

| Row | Question | Observation | Simulator prediction | Unblocks |
|---|---|---|---|---|
| F1a | `Wait(True)`: 1 s, or one tick? |  | 1.01 s (and `Wait(1)` 1.01 s) | `const-forms` slot (`Wait(1)` as `Wait(True)`) |
| F1b | `Vector(10, False, 5)` has Y = 0? |  | (10.00, 0.00, 5.00), Y 0 | `const-forms` slot |
| F1c | `Random Integer(False, True)` draws only 0 and 1? |  | 0 and 1 only (11 zeros, 9 ones in its run) | `const-forms` slot |
| F1d | `Value In Array(a, True)` and `(a, False)` index 1 and 0? |  | 20 and 10 | `const-forms` slot |
| F1e | `Skip If(c, True)` and `Skip(True)` skip one action? |  | 10 and 10 (11 = none skipped) | `skip-if` (its count `True`); `const-forms` |
| F1f | `Set Move Speed(bot, True)`: 1% (about 0.1 m in 2 s), or 0? |  | not modelled (0, 0, 0; bots do not move) | `const-forms` slot |
| F1g | HUD sort order `True` sorts as 1? |  | unknown (the simulator does not lay out texts) | `const-forms` slot |
| F1h | `x + True`, `x - True`, `x * True` for x = 5 |  | 6, 4, 5 | `const-forms` arith |
| F1i | `x += True`, `x -= True`, `x / True` |  | 6, 4, 5 | `const-forms` modify, arith (`/`) |
| F1j | `v + True`, `v - True`, `v * True` for v = (1, 2, 3), against `v + 1` ... (F1j2) |  | as with 1: (2, 3, 4), (0, 1, 2), (1, 2, 3) | `const-forms` arith on vectors, or a simulator correction |
| F1k | `v += True`, `v -= True` |  | (2, 3, 4), (0, 1, 2) | `const-forms` modify on vectors |
| F1m | `0 == Null`, `7 == Null` (against `== 0`) |  | True, False | `const-forms` cmp-eq |
| F1n | `0 > Null`, `7 > Null` (against `> 0`) |  | False, True | `const-forms` cmp-ord |
| F1o | a string `== Null` against `== 0`; `!= Null` |  | False, False; True | `const-forms` cmp-eq (set: strings tell Null from 0?) |
| F1p | `[1, 2] == Null` against `== 0`; `[] == Null` |  | False, False; False | `const-forms` cmp-eq; `compare.empty-array` |
| F1q | `False < 0`, `Null < 0`, `False <= 0` |  | False, False, True | `const-forms` cmp-ord |
| F1r | `Null <= 0`, `-1 < False`, `-1 < Null` |  | True, True, True | `const-forms` cmp-ord |
| F2a, F2b | `Ab cD0lower0UPPER`: 3 pieces, each `==` its literal and shown the same |  | 3; True, True, True; `<Ab cD>` `<lower>` `<UPPER>` | `pack-strings` |
| F2c, F2d | double spaces kept: `two  spaces`, `a  b` (length 4) |  | 2; True, True; length 4 | `pack-strings` |
| F2e to F2g | a space at either end kept: ` lead`, `trail `, ` both ` (lengths 5 6 6) |  | 3; True, True, True; 5 6 6 | `pack-strings` |
| F2h | control: does `==` tell `Ab` from `ab` and `AB`? |  | False, False, True | `pack-strings` (if `==` ignores case, only the shown pieces settle F2) |
| F2i, F2j, F2k | 20 pieces in a 128-character text: count 20, 0 unequal, first unequal -1; pieces 3 to 5, 13 and 19 shown |  | 128, 20, 0; -1; `< dEl>` `<ta >` `<e  ps>` `<Nu  >` `<tau UpUp...>` | `pack-strings` |
| F4a | `a[True] = 7` and `a[False] = 7` on [10, 20, 30] |  | 10 7 30; 7 20 30 | `const-forms` slot (index) |
| F4b | `c[True] += 5` and `c[False] += 5` |  | 10 25 30; 15 20 30 | `const-forms` slot (index) |
| F4c | `Array Slice(a, True, True)`, `(a, False, True)`, `(a, True, False)` |  | count 1 first 20; count 1 first 10; count 0 | `const-forms` slot |
| F4d | `String Slice("abcde", True, True)`, `(False, True)`, `(True, False)` |  | `<b>` `<a>` `<>` | `const-forms` slot |
| F4e | `Absolute Value(True)`, `Round To Integer(True, Up)`, `Absolute Value(False)` shown: 1 or True? |  | `<1>` `<1>` `<0>` | `const-forms` slot (a Bool shown as text) |
| F4f | the same through variables (`Round` with `To Nearest`) |  | `<1>` `<1>` `<0>` | `const-forms` slot |
| F4g | `Players In Slot(True, Team 1)` is the bot in slot 1? |  | not modelled (`== slot 1` True; host and bots are stand-ins) | `const-forms` slot |
| F4h | `Players In Slot(False, Team 1)` is the host in slot 0? |  | not modelled (`== slot 0` True) | `const-forms` slot |
| F4i | `Set Player Score(host, False)` sets 0? (after 3, False, True) |  | not modelled (`Set Player Score` ignored, `Score Of` a stand-in; `world.score-actions` is contradicted) | `const-forms` slot |
| F4j | `Set Match Time(True)` sets 1 s? (paused; 30 first as reference) |  | not modelled (`Match Time` a stand-in) | `const-forms` slot |
| F5a | Null: `Is Alive`, `Is Dead`, `Is Alive == !Is Dead` |  | False, True, True | `skip-if` (`Is Alive` as `!Is Dead`) |
| F5b | a destroyed dummy bot, stored: the same three |  | not modelled (bots not created; its stand-in reads False, True, True) | `skip-if` |
| F5c | the host at the moment they join (hero select): `Is Alive`, `Is Dead`, `Has Spawned` |  | no hero select: True, False, True | `skip-if` |
| F5d | the host just before spawning: `Is Alive`, `Is Dead`, samples |  | 0, 0, 0 samples (no hero select) | `skip-if` |
| F5e | the bot before it left (True False); after: `Entity Exists`, `== Null` |  | not modelled (False, True; exists True, == Null False) | `skip-if`; `entity.after-leave` |
| N3a | `(asin(2) - 90) * 1e6`, `(acos(-2) - 180) * 1e6` |  | 0, 0 | simulator correction (`num.trig-domain`) |
| N3b | `(asin(1) - 90) * 1e6`, `(asin(2) - asin(1)) * 1e6`, `asin(2) == 90` |  | 0, 0, True | simulator correction (`num.trig-domain`) |
| N4a | `x = 3e38 * 10` shown; `x / 1e30`; `3e38 / 1e30` |  | 0; 0; 300000032 | simulator correction (`num.overflow`) |
| N4b | `x == 1e8`, `x > 1e8`, `x < 1e8` |  | False, False, True | simulator correction (`num.overflow`) |
| R4a | [5, 6] in [[1, 2], [5, 6], [7]] (R4 again; game gave 2) |  | 1, True | simulator correction (`array.compare-arrays`) |
| R4b | [5, 6] in [[9], [5, 6]] (row 1, flattened 1, row + 1 2) |  | 1, True | simulator correction |
| R4c | [5, 6] in [[1, 2, 3], [5, 6]] (row 1, flattened 3, row + 1 2) |  | 1, True | simulator correction |
| R4d | [5, 6] in [[5], [5, 6]] (row 1; first element only 0) |  | 1, True | simulator correction |
| R4e | [5, 6] in [[5, 6], [1, 2]] |  | 0, True | simulator correction |
| R4f | Index Of 5, Index Of 2, Contains 5 in [[1, 2], [5, 6]] (flattened 2, 1) |  | 1, -1, True (a row read as its first element) | simulator correction |
| R4g | [5, 6] in the flat [1, 2, 5, 6] (needle read as 5: 2) |  | 2, True | simulator correction |
| R4h | [5, 6] in [[1, 2], [6, 5]] (order ignored: 1) |  | -1, False | simulator correction |
| Q1 | does `Hero(McCree)` import? |  | checker refuses (E0700: not one of the Hero constants) | a catalog alias `McCree` for `Cassidy` |
| Q2 | does `Round To Integer(x, Nearest)` import? |  | checker refuses (E0700: not one of the Rounding constants) | a catalog alias `Nearest` for `To Nearest` |

Reading R4: the competing rules give these indexes for a, b, c, d:
by row 1, 1, 1, 1; flattened (index of the needle's first element among
all elements) 2, 1, 3, 0; by row plus one 2, 2, 2, 2.

## Checks run

`overrust check` (rc.4, `C:/OverRust-durable/bench-tools/overrust-rc4.exe`)
accepts the five F and N pastes, Bools and Nulls in Number slots included,
and refuses Q1 and Q2 as noted. The predictions come from
`overrust simulate X.ow --seconds 25`, which prints each `Create HUD Text`
with its evaluated strings. The simulator ignores `Create Dummy Bot`,
`Set Move Speed`, `Start Throttle In Direction` and `Set Player Score`,
and uses stand-ins for `Host Player`, `Score Of`, `Match Time` and
`Entity Exists`, so the rows that depend on them have no real prediction.

## sha256

| Paste | sha256 |
|---|---|
| `f1-coercion.ow` | `05491b62ee02b2dc2f73537679b54d4ad8bb78442b08ee10364141d649936384` |
| `f2-split.ow` | `78d6089d0f7811caba8d9b28aa73470e90e069ac6632fb643edcabdde6bfd76f` |
| `f4-slots.ow` | `aa343cfec9577b6fa7c92a039b071bcdb0f14e3079873146180a243cfa5a5ed5` |
| `f5-alive.ow` | `3e2e4f052f926a7409acbb81128318b579573fa7cf7f0b92c3a4844f9fe85d0f` |
| `n-ledger.ow` | `b6e4e9120b7cb0b8e04406e4cdaa00d775b35180c513211178061888cd9586ed` |
| `q1-mccree.ow` | `67f3ccf1d0417f0f4ae93df67af94d04c655d9e8e7c64d7706ab2091b59173d1` |
| `q2-nearest.ow` | `3ac6fa16da1db9a4b2211fccedf673da5a3dcb15271eda1c845373bfba7c881c` |
