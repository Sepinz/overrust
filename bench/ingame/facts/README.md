# In-game facts F1, F2, F4, F5, Q1, Q2, N3, N4, R4

Hand-written Workshop text for the next in-game sitting. They answer the
questions in `docs/research/phase3/size-study.md` §8 (F1, F2, F4, F5) and
re-ask three ledger entries the game contradicted (`num.trig-domain` N3,
`num.overflow` N4, `array.compare-arrays` R4). They are hand-written
because they put `True`, `False` and `Null` where the Workshop expects a
number. No compiler output was used to make them.

## Why there are so many pastes

The game refuses a paste at its first refused line, so the whole paste
is lost. Any row that writes a `True`, `False` or `Null` *literal* into a
Number parameter might be refused at import. Each of those forms has its
own small paste (`f1a.ow` to `f1j.ow`, `f4a.ow` to `f4j-tdm.ow`), so a
refusal costs only that row, and the refusal is itself the answer.
Arithmetic with a literal `True` (`x + True`) counts as uncertain too: A11
measured arithmetic on Bools held in variables, never on a literal.

The main pastes (`f1-coercion`, `f2-split`, `f5-alive`, `n-ledger`) hold
only forms that import already: comparisons with a `Null` or `False`
literal (any value is allowed in a comparison, and `x == Null` is in
pasted files), `First Of(Null)` as a separator (`compressed.ow`), and Bools
held in variables.

F4i and F4j use **Team Deathmatch**, because Skirmish ignores score
actions. All the other pastes use Skirmish.

## The pastes

| Paste | Mode | Rows | Uncertain form it holds |
|---|---|---|---|
| `f1-coercion.ow` | Skirmish | F1m to F1r, F4f | none (comparisons; Bools in variables) |
| `f1a.ow` | Skirmish | F1a | `Wait(True, ...)` |
| `f1b.ow` | Skirmish | F1b | `Vector(10, False, 5)` |
| `f1c.ow` | Skirmish | F1c | `Random Integer(False, True)` |
| `f1d.ow` | Skirmish | F1d | `Value In Array(a, True)`, `(a, False)` |
| `f1e.ow` | Skirmish | F1e | `Skip If(c, True)`, `Skip(True)` |
| `f1f.ow` | Skirmish | F1f | `Set Move Speed(bot, True)`, `(bot, False)` |
| `f1g.ow` | Skirmish | F1g (Right column) | HUD sort order `True` |
| `f1h.ow` | Skirmish | F1h, F1i | `x + True`, `- True`, `* True`, `/ True`, `+= True`, `-= True` |
| `f1j.ow` | Skirmish | F1j, F1j2, F1k | the same on a vector |
| `f2-split.ow` | Skirmish | F2a to F2k | none |
| `f4a.ow` | Skirmish | F4a | `a[True] = 7`, `a[False] = 7` |
| `f4b.ow` | Skirmish | F4b | `c[True] += 5`, `c[False] += 5` |
| `f4c.ow` | Skirmish | F4c | `Array Slice(a, True, True)` and similar |
| `f4d.ow` | Skirmish | F4d | `String Slice(s, True, True)` and similar |
| `f4e.ow` | Skirmish | F4e | `Absolute Value(True)`, `Round To Integer(True, Up)` |
| `f4g.ow` | Skirmish | F4g, F4h | `Players In Slot(True, Team 1)`, `(False, Team 1)` |
| `f4i-tdm.ow` | Team Deathmatch | F4i | `Set Player Score(host, False)`, `(host, True)` |
| `f4j-tdm.ow` | Team Deathmatch | F4j | `Set Match Time(True)` |
| `f5-alive.ow` | Skirmish | F5a to F5e | none |
| `n-ledger.ow` | Skirmish | N3a to R4h | none |
| `q1-mccree.ow` | Skirmish | Q1 (only if it imports) | `Hero(McCree)` |
| `q2-nearest.ow` | Skirmish | Q2 (only if it imports) | `Round To Integer(x, Nearest)` |

Every paste is self-reporting. Each has a settings block, English names,
`Game Mode Start: Immediately`, and a Top line `stage N (99 = done)`.
Q1 and Q2 have just their one row. Inputs are globals set at run time
(`Global.one`, `Global.t = True`, ...), so nothing is folded at import.
The literal under test is written where the optimisation would write it.

Each row is `INFO`: a header naming the question and a detail line
`value (simulator's prediction)`. A `[...]` in a detail line is one of
two things: a reference measured in the same run (`[Wait(1) 1.01 s]`),
or the value each competing rule would give (R4). There are no PASS/FAIL
rows. Most rows have no known result yet. Where one is known (R4a, N3,
N4), the game already disagrees with the simulator.

## How to import, run and read

Use one procedure for every paste, in an Invite Only custom game on an
English client, alone in the lobby. Write the build number down first.

1. In PowerShell, in this folder:
   `Get-Content -Raw -Encoding utf8 f1a.ow | Set-Clipboard`
   (with the paste's own file name).
2. In the custom game lobby, open **Settings** and click the **clipboard
   icon** (paste/import) at the top. Then start the game.
3. **If the import is refused**, write down the message and the line it
   names. That refusal is the paste's observation (for the small pastes
   and Q1, Q2 it is the answer). Go on to the next paste.
4. **Pick a hero for every paste, f2-split and n-ledger included.** The
   HUD cannot be read at hero select.
5. Read the page when the Top line says `stage 99` and take one
   screenshot of the whole screen. Take a second if a detail line runs
   off the edge (the longest are about 120 characters).

Notes for particular pastes:

- **f1f.ow** waits for a dummy bot, then moves it for 7.5 s. Read it
  about 12 s after you spawn.
- **f1g.ow**: the observation is the *order* of the four orange lines in
  the Right column. Z A B C means sort order True is 1. Z B A C means it
  is 0.
- **f2-split.ow**: `<` and `>` mark where each piece starts and ends.
  Count the spaces on the screenshot, zooming in if needed.
- **f4g.ow** puts a bot in Team 1 slot 1. **f4j-tdm.ow** sets the match
  time and **pauses** it. Game-mode completion is disabled in every paste.
- **f4i-tdm.ow** reads `Score Of` before setting it. The ledger entry
  `world.score-actions` (also in Team Deathmatch) already showed `Set`
  then `Modify` reading back an unexpected value, so read F4i against its
  own "after 3" reference.
- **f5-alive.ow**: **stay on the hero select screen for about 5 seconds**
  before picking a hero. A player rule samples the host every 0.25 s until
  they spawn (F5d's `samples` should be about 20). The values are stored
  and shown after spawning.

## Rows

"Unblocks" names what each outcome decides: an `--experimental`
optimisation (`const-forms`, `pack-strings`, `skip-if`), a catalog alias,
or a simulator correction. "Checker refuses" means rc.4's
`overrust check` rejects the form, so it cannot be simulated. Fill in the
Observation column at the sitting. For a small paste, an import refusal
is a valid observation.

| Row | Paste | Question | Observation | Simulator prediction | Unblocks |
|---|---|---|---|---|---|
| F1a | f1a | `Wait(True)`: 1 s, or one tick? |  | 1.01 s (and `Wait(1)` 1.01 s) | `const-forms` slot (`Wait(1)` as `Wait(True)`) |
| F1b | f1b | `Vector(10, False, 5)` has Y = 0? |  | (10.00, 0.00, 5.00), Y 0 | `const-forms` slot |
| F1c | f1c | `Random Integer(False, True)` draws only 0 and 1? |  | 0 and 1 only (11 zeros, 9 ones in its run) | `const-forms` slot |
| F1d | f1d | `Value In Array(a, True)` and `(a, False)` read index 1 and 0? |  | 20 and 10 | `const-forms` slot |
| F1e | f1e | `Skip If(c, True)` and `Skip(True)` skip one action? |  | 10 and 10 (11 = none skipped) | `skip-if` (its count `True`); `const-forms` |
| F1f | f1f | `Set Move Speed(bot, True)`: 1% (about 0.1 m in 2 s), or 0? |  | not modelled (0, 0, 0; bots do not move) | `const-forms` slot |
| F1g | f1g | HUD sort order `True` sorts as 1? |  | unknown (the simulator does not lay out texts) | `const-forms` slot |
| F1h | f1h | `x + True`, `x - True`, `x * True` for x = 5 |  | 6, 4, 5 | `const-forms` arith |
| F1i | f1h | `x += True`, `x -= True`, `x / True` |  | 6, 4, 5 | `const-forms` modify, arith (`/`) |
| F1j | f1j | `v + True`, `v - True`, `v * True` for v = (1, 2, 3), against `v + 1` ... (F1j2) |  | as with 1: (2, 3, 4), (0, 1, 2), (1, 2, 3) | `const-forms` arith on vectors, or a simulator correction |
| F1k | f1j | `v += True`, `v -= True` |  | (2, 3, 4), (0, 1, 2) | `const-forms` modify on vectors |
| F1m | f1-coercion | `0 == Null`, `7 == Null` (against `== 0`) |  | True, False | `const-forms` cmp-eq |
| F1n | f1-coercion | `0 > Null`, `7 > Null` (against `> 0`) |  | False, True | `const-forms` cmp-ord |
| F1o | f1-coercion | a string `== Null` against `== 0`; `!= Null` |  | False, False; True | `const-forms` cmp-eq (set: do strings tell Null from 0?) |
| F1p | f1-coercion | `[1, 2] == Null` against `== 0`; `[] == Null` |  | False, False; False | `const-forms` cmp-eq; `compare.empty-array` |
| F1q | f1-coercion | `False < 0`, `Null < 0`, `False <= 0` |  | False, False, True | `const-forms` cmp-ord |
| F1r | f1-coercion | `Null <= 0`, `-1 < False`, `-1 < Null` |  | True, True, True | `const-forms` cmp-ord |
| F2a, F2b | f2-split | `Ab cD0lower0UPPER`: 3 pieces, each `==` its literal and shown the same |  | 3; True, True, True; `<Ab cD>` `<lower>` `<UPPER>` | `pack-strings` |
| F2c, F2d | f2-split | double spaces kept: `two  spaces`, `a  b` (length 4) |  | 2; True, True; length 4 | `pack-strings` |
| F2e to F2g | f2-split | a space at either end kept: ` lead`, `trail `, ` both ` (lengths 5 6 6) |  | 3; True, True, True; 5 6 6 | `pack-strings` |
| F2h | f2-split | control: does `==` tell `Ab` from `ab` and `AB`? |  | False, False, True | `pack-strings` (if `==` ignores case, only the shown pieces settle F2) |
| F2i, F2j, F2k | f2-split | 20 pieces in a 128-character text: count 20, 0 unequal, first unequal -1; pieces 3 to 5, 13 and 19 shown |  | 128, 20, 0; -1; `< dEl>` `<ta >` `<e  ps>` `<Nu  >` `<tau UpUp...>` | `pack-strings` |
| F4a | f4a | `a[True] = 7` and `a[False] = 7` on [10, 20, 30] |  | 10 7 30; 7 20 30 | `const-forms` slot (index) |
| F4b | f4b | `c[True] += 5` and `c[False] += 5` |  | 10 25 30; 15 20 30 | `const-forms` slot (index) |
| F4c | f4c | `Array Slice(a, True, True)`, `(a, False, True)`, `(a, True, False)` |  | count 1 first 20; count 1 first 10; count 0 | `const-forms` slot |
| F4d | f4d | `String Slice("abcde", True, True)`, `(False, True)`, `(True, False)` |  | `<b>` `<a>` `<>` | `const-forms` slot |
| F4e | f4e | `Absolute Value(True)`, `Round To Integer(True, Up)`, `Absolute Value(False)` shown: 1 or True? |  | `<1>` `<1>` `<0>` | `const-forms` slot (a Bool shown as text) |
| F4f | f1-coercion | the same through variables (`Round` with `To Nearest`) |  | `<1>` `<1>` `<0>` | `const-forms` slot |
| F4g | f4g | `Players In Slot(True, Team 1)` is the bot in slot 1? |  | not modelled (`== slot 1` True; host and bots are stand-ins) | `const-forms` slot |
| F4h | f4g | `Players In Slot(False, Team 1)` is the host in slot 0? |  | not modelled (`== slot 0` True) | `const-forms` slot |
| F4i | f4i-tdm | `Set Player Score(host, False)` sets 0? (before, after 3, after False, after True) |  | not modelled (`Set Player Score` ignored, `Score Of` a stand-in; `world.score-actions` contradicted) | `const-forms` slot |
| F4j | f4j-tdm | `Set Match Time(True)` sets 1 s? (paused; 30 first as reference) |  | not modelled (`Match Time` a stand-in) | `const-forms` slot |
| F5a | f5-alive | Null: `Is Alive`, `Is Dead`, `Is Alive == !Is Dead` |  | False, True, True | `skip-if` (`Is Alive` as `!Is Dead`) |
| F5b | f5-alive | a destroyed dummy bot, stored: the same three |  | not modelled (bots not created; its stand-in reads False, True, True) | `skip-if` |
| F5c | f5-alive | the host at the moment they join (hero select): `Is Alive`, `Is Dead`, `Has Spawned` |  | no hero select: True, False, True | `skip-if` |
| F5d | f5-alive | the host just before spawning: `Is Alive`, `Is Dead`, samples |  | 0, 0, 0 samples (no hero select) | `skip-if` |
| F5e | f5-alive | the bot before it left (True False); after: `Entity Exists`, `== Null` |  | not modelled (False, True; exists True, == Null False) | `skip-if`; `entity.after-leave` |
| N3a | n-ledger | `(asin(2) - 90) * 1e6`, `(acos(-2) - 180) * 1e6` |  | 0, 0 | simulator correction (`num.trig-domain`) |
| N3b | n-ledger | `(asin(1) - 90) * 1e6`, `(asin(2) - asin(1)) * 1e6`, `asin(2) == 90` |  | 0, 0, True | simulator correction (`num.trig-domain`) |
| N4a | n-ledger | `x = 3e38 * 10` shown; `x / 1e30`; `3e38 / 1e30` |  | 0; 0; 300000032 | simulator correction (`num.overflow`) |
| N4b | n-ledger | `x == 1e8`, `x > 1e8`, `x < 1e8` |  | False, False, True | simulator correction (`num.overflow`) |
| R4a | n-ledger | [5, 6] in [[1, 2], [5, 6], [7]] (R4 again; game gave 2) |  | 1, True | simulator correction (`array.compare-arrays`) |
| R4b | n-ledger | [5, 6] in [[9], [5, 6]] (row 1, flattened 1, row + 1 2) |  | 1, True | simulator correction |
| R4c | n-ledger | [5, 6] in [[1, 2, 3], [5, 6]] (row 1, flattened 3, row + 1 2) |  | 1, True | simulator correction |
| R4d | n-ledger | [5, 6] in [[5], [5, 6]] (row 1; first element only 0) |  | 1, True | simulator correction |
| R4e | n-ledger | [5, 6] in [[5, 6], [1, 2]] |  | 0, True | simulator correction |
| R4f | n-ledger | Index Of 5, Index Of 2, Contains 5 in [[1, 2], [5, 6]] (flattened 2, 1) |  | 1, -1, True (a row read as its first element) | simulator correction |
| R4g | n-ledger | [5, 6] in the flat [1, 2, 5, 6] (needle read as 5: 2) |  | 2, True | simulator correction |
| R4h | n-ledger | [5, 6] in [[1, 2], [6, 5]] (order ignored: 1) |  | -1, False | simulator correction |
| Q1 | q1-mccree | does `Hero(McCree)` import? |  | checker refuses (E0700: not one of the Hero constants) | a catalog alias `McCree` for `Cassidy` |
| Q2 | q2-nearest | does `Round To Integer(x, Nearest)` import? |  | checker refuses (E0700: not one of the Rounding constants) | a catalog alias `Nearest` for `To Nearest` |

Reading R4: the competing rules give these indexes for a, b, c and d.
By row: 1, 1, 1, 1. Flattened (the index of the needle's first element
among all elements): 2, 1, 3, 0. By row plus one: 2, 2, 2, 2.

## Checks run

rc.4's `overrust check` (`C:/OverRust-durable/bench-tools/overrust-rc4.exe`)
accepts every F and N paste, Bools and Nulls in Number slots included. It
refuses Q1 and Q2 as noted above. The predictions come from
`overrust simulate X.ow --seconds 25`, which prints each `Create HUD Text`
with its strings evaluated. The simulator ignores `Create Dummy Bot`,
`Set Move Speed`, `Start Throttle In Direction` and `Set Player Score`,
and uses stand-ins for `Host Player`, `Score Of`, `Match Time` and
`Entity Exists`. The rows that depend on them have no real prediction.

## sha256

| Paste | sha256 |
|---|---|
| `f1-coercion.ow` | `e7cd095fd8de04c3a9bc84bbeac33f4fe98ee3768bf1ed82bb162dcf3b53a126` |
| `f1a.ow` | `cb6c7dc0d78c7f500b544fd9eb04d480108d3a874ec6378c0908664e25123ec5` |
| `f1b.ow` | `299fbd06957d21f11d2ba8295b19cff7832f4964b78a9a43750247fb7893e482` |
| `f1c.ow` | `0a8de750449959f42595302941c45f5ec23790e8ac9d4e8219c41ac7efd543d7` |
| `f1d.ow` | `d58692ffee57db9bd27173460fedcd0f6e88c546535b6017b9b774633b30bf08` |
| `f1e.ow` | `0e0030122ca586c38de44934aef8368275df1a32fcc93f4b2abbfae2981d45f6` |
| `f1f.ow` | `3cbc0a82306d1da4fca38e395a6fb5a964e2ebb4aa82bbb05905c981cc5b0efc` |
| `f1g.ow` | `3332ba31e96d3bb38171b1eac86c97af9df1d0f601c43c153fe9a3f599891914` |
| `f1h.ow` | `31b27f9eece81c19dd9da257d12d366a457ffe2c9b268998bbcc619a3ac879a2` |
| `f1j.ow` | `686e05822cae07783ff2c92b4886cb1c9d13aff744ef5c176dbebe82c61c3704` |
| `f2-split.ow` | `8485c5f640a96e33261a8b6262a4730933e95e8fb73cc29d2e7826018bb6d0a6` |
| `f4a.ow` | `0c497c46891d3efc2e3801603aa76b52b6a254333716d26ad7197c22f83cee47` |
| `f4b.ow` | `ba71aca16a7026aa873be43a854e216f5b25ef99dc1eef0c9d32cebc0b0f0efc` |
| `f4c.ow` | `4bbca23b6549bc451cedf1c40026593eed00173bf1ceb683771d71f99e6be4ad` |
| `f4d.ow` | `ae83b9268c97e7be5eda31ae991f1ef3dbf82885acdd9bbed707c15c6b1fdb56` |
| `f4e.ow` | `92efd4006c869031bb0422aa124fb8c771992596fbf907e555edb2a1fa219c7f` |
| `f4g.ow` | `f3cae6dc3110c3cbd9b7bd94b360d36541d7dc273b093d377c07b93eeaaaa062` |
| `f4i-tdm.ow` | `626ffd6f8a6cfcf26bd2b71022c98c68b138e61d51b0c0d7a1ba0f6646858352` |
| `f4j-tdm.ow` | `50a28bd1074c37762acd89daa8674a98c7b6b9a0468dc444c38d4ec9b221f9e7` |
| `f5-alive.ow` | `3e2e4f052f926a7409acbb81128318b579573fa7cf7f0b92c3a4844f9fe85d0f` |
| `n-ledger.ow` | `c3ad61bd18c628c65c9d7c4ba1ceb82689f488d72217815760c81ac2783e2237` |
| `q1-mccree.ow` | `67f3ccf1d0417f0f4ae93df67af94d04c655d9e8e7c64d7706ab2091b59173d1` |
| `q2-nearest.ow` | `3ac6fa16da1db9a4b2211fccedf673da5a3dcb15271eda1c845373bfba7c881c` |
