# What the simulator knows of the game

<!-- Generated from `crates/overrust-workshop/src/sim/fidelity.rs`:
`BLESS=1 cargo test -p overrust-workshop fidelity` rewrites it. -->

`overrust simulate`, `test`, `cost` and `compare` run programs in a
simulator, not in the game. Where the simulator has to choose a
behaviour that is not measured in game, a run records it, and the
commands report what each run rested on:

* *contradicted*: the game is known to behave otherwise;
* *unknown*: there is no basis for the choice;
* *assumed*: a choice applied the same way everywhere, reasonable
  but not checked.

`overrust test --fidelity strict` fails a test that passes only by
relying on something contradicted or unknown. Measured and derived
behaviour is not reported. A test that relies on the rule order
(`sched.order-mixed`) or on when a condition sees a sampled value
(`cond.sampled`, `cond.volatile`) is run again under the
alternative (player rules first; such conditions re-checked every
4 ticks): it fails if its verdict changes, and that reliance no
longer fails it if the verdict holds. A test with players in its
world is always run again with them joining at the earliest and
at the latest delay measured in game, 49 and 84 ticks after the
first pass (`sched.join-tick`): the recorded reliance sees only
some of the ways a run can depend on the join tick, so strict does
not wait for it.

## Behaviours

| Identifier | Evidence | What the simulator does | Basis |
|---|---|---|---|
| `num.eq-tolerance` | unknown | `==` compared two numbers less than 0.1% apart, judged equal within 1/65536 (absolute) | check A16 and numerics.ow N6, N8: `1 + 0.00001` is equal to 1; check X9 (2026-12-09): `1 + 0.0001`, `1 + 0.001` and `1000 + 0.01` are not. An absolute band in [1.0014e-5, 1e-4) fits all of them, a band relative to the larger number does not (it holds 1000 + 0.01 equal); its exact size and its form at large magnitudes are not measured |
| `num.order-tolerance` | derived | `<`, `<=`, `>` or `>=` took two numbers within the `==` band as equal (the band's size: `num.eq-tolerance`) | numerics.ow N8 (2026-12-09): `1 < 1.00001` False and `1 >= 1.00001` True; check X9: `1 < 1 + 0.0001` True. `<=` and `>` are taken the same way, not checked |
| `num.order-false` | measured | an ordered comparison (`<`, `<=`) of a False with 0, or of -1 with a False, took the False as below the number; a Null as 0; equality still took False as 0 | n-ledger.ow F1q, F1r (facts f1-coercion.ow, 2026-12-12, game 2.26.0.0): with `Global.f` False, `Global.f < 0` True and `Global.f <= 0` True, with the literal False `-1 < False` False (and `False == 0` True, check A11); Null ordered as 0 in every row (`Null < 0` False, `Null <= 0` True, `-1 < Null` True). A False does not order as 0: it is below 0 and below -1. Only those two numbers were measured; a model in which any Bool is below any Number predicts the same three rows, so the rows cannot tell it from "False below every number" (`num.order-bool`) |
| `num.order-bool` | unknown | an ordered comparison with a Bool operand other than the three measured rows took a False below every number (a False against a False, equal), and a True as 1: assumed | n-ledger.ow F1q, F1r measured `False < 0`, `False <= 0` and `-1 < False` only; `>`, `>=`, False against any other number, against False or True, and True in an ordered comparison are not measured (True reads as 1 in arithmetic and as an argument, many contexts, F1a to F1e, F4e). The simulator's reading, a False below every number, is the most plausible extension, not a measurement; a type-rank model (any Bool below any Number) fits the three rows equally |
| `num.modulo-negative-divisor` | measured | a modulo by a negative number took the sign of the dividend (truncated) | check I1 measured `-7 % 3` (-1, truncated); numerics.ow N1 (2026-12-09, again 2026-12-10): `7 % -3` showed 1 and `-7 % -3` -1 |
| `num.zero-to-zero` | measured | `Raise To Power(0, 0)` gave 0 | numerics.ow N2 (2026-12-09): `Raise To Power(0, 0)` showed 0 |
| `num.overflow` | measured | a number beyond `value::NUMBER_CEILING` (1e30, the simulator's M) was held at the ceiling and written as 100000000 in a text; a run that made a number above 1e8 records that the ceiling may have begun lower (`num.ceiling-value`) | numerics.ow N4 (2026-12-09): `3e38 * 10` showed 100000000, not 0; n-ledger.ow N4a, N4b (2026-12-12, game 2.26.0.0): `3e38 * 10`, `3e38` (built as `3 * 1e10 * 1e10 * 1e10 * 1e8`) and `1e30` (`1e10 * 1e10 * 1e10`) all acted as one value M: every quotient of two of them was 1 (`3e38 / 1e30` 1, not 300000032), `x > 1e8` True, `x == 1e8` and `x < 1e8` False; the HUD printed M as 100000000. The game holds a number that large at a ceiling; it does not overflow to 0 |
| `num.ceiling-value` | unknown | a result above 1e8 may have been held at M by the game: the simulator holds only a number beyond 1e30 there (`value::NUMBER_CEILING`, shown as 100000000, and -100000000 negative) and leaves the others as they are | n-ledger.ow N4 (2026-12-12): M is above 1e8 and the ceiling begins somewhere in (1e8, 1e30]; neither is determined, nor what M plus or times a number gives, nor what a number between 1e8 and the ceiling shows in a text, nor whether the ceiling has a negative side (the sign here is the simulator's) |
| `num.subnormal` | derived | a number smaller than the least normal 32-bit number (about 1.2e-38) was flushed to 0 | numerics.ow N5 (2026-12-09): `1e-20 * 1e-20` (1e-40), scaled back by 1e40, showed 0; other results between the least subnormal (1.4e-45) and the least normal number are flushed the same way, not checked |
| `num.trig-domain` | measured | `Arcsine In Degrees(2)` gave 183.11 millionths under 90 and `Arccosine In Degrees(-2)` 167.85 millionths under 180, as the simulator's inferred single-precision values 89.99981689453125 and 179.99983215332031 | numerics.ow N3 (2026-12-09): `asin(2)` showed 90.00 and `acos(-2)` 180.00, neither equal to 90 or 180; n-ledger.ow N3a, N3b (2026-12-12, game 2.26.0.0): `(asin(2) - 90) * 1e6` -183.11, `(acos(-2) - 180) * 1e6` -167.85, `asin(2) - asin(1)` exactly 0, `asin(2) == 90` False (the row N3b, which gives `asin(1)`, was partly under the title box). Measured: `Arcsine In Degrees(2)` and `Arccosine In Degrees(-2)` are not 90 and 180, but 183.11 and 167.85 millionths less (so the argument is clamped); the single-precision values 90 - 24 * 2^-17 and 180 - 11 * 2^-16 are inferred from those two differences |
| `num.trig-ends` | unknown | an arcsine or arccosine of -1, 1 or beyond, other than the two measured arguments, was taken of the clamped argument: the end value of the measured ones for the arcsine from 1 up and the arccosine from -1 down, exact for the others | n-ledger.ow N3 (2026-12-12) measured only the arcsine of 2 and the arccosine of -2, in degrees; the arcsine of 1 (it rests on a partly hidden row), of other numbers from 1 up, and of -1 and below, the arccosine of -1, of other numbers up to -1 and of 1 and above, and the radian forms are not measured |
| `num.coercion` | unknown | a vector, array, player, string or unknown value was used as a number (a vector's X, an array's first element, a player's slot + 1, a string 0) | null, numbers and booleans as numbers are measured (checks A2, A11), and `Absolute Value` of a vector is its length (numerics.ow N9, 2026-12-09, not this entry); other uses are not |
| `array.set-past-end` | measured | a write past an array's end filled the gap with 0 | numerics.ow N13 (2026-12-09, again 2026-12-10): a write at index 3 of an empty array gave length 4, `arr[1]` 0; arrays.ow R7: a write at index 2 of 0 gave 0, 0, 5 |
| `array.negative-index` | measured | a negative index read 0 | numerics.ow N12 (2026-12-09, again 2026-12-10): `arr[-1]` read 0 (reads out of range are 0: check A6) |
| `array.negative-write` | unknown | a write at a negative index did nothing | not checked in game (a read at a negative index is 0: numerics.ow N12) |
| `array.fractional-index` | derived | a fractional index was read rounded to the nearest, halves away from zero | numerics.ow N12 (2026-12-09): index 1.5 read index 2; arrays.ow R5: a slice from 1.5 began at index 2; rounding to the nearest, halves away from zero as `Round To Integer` (check X8), fits both; other fractions are not checked |
| `array.fractional-write` | unknown | a write at a fractional index was rounded as a read is, to the nearest | not checked in game (reads: numerics.ow N12) |
| `array.index-non-array` | derived | Value In Array, or a write at an index, of a value that is not an array: 0 and null were the empty array, any other value an array of itself | arrays.ow R6 (2026-12-09, again 2026-12-10): `0[0]` 0, `0[1]` 0, `7[0]` 7, `7[1]` 0; R7: a write at index 2 of 0 made [0, 0, 5]; render.ow V10, V11: `First Of` 7 and Null, `7[0]`; reads of other values (a vector, a string, a player) and writes into a number other than 0 are taken the same way, not checked |
| `array.count-non-array` | derived | `Count Of` of a value that is not an array and not a player, number or null gave 0 | nesting/t9 (2026-12-10): `Count Of(Host Player)` showed 0; render.ow V7 (2026-12-09, again 2026-12-10): `Count Of` of 7 and of Null showed 0. `First Of` of a number or a boolean is the value itself (t7, t8, V10), so only the count differs from an array of one. A boolean, vector, string, enum or other value is taken the same way, not checked |
| `text.array` | measured | an array written into a Custom String showed its first element (an array's own first, and so on), or nothing when empty | render.ow V1 to V4 (2026-12-05): `{1, 2, 3}` showed `1`, `{5}` `5`, an empty array nothing, `{{1, 2}, {3}}` `1` |
| `text.vector` | measured | a vector written into a Custom String showed each component with two decimals | render.ow V6 (2026-12-05): `Up` and `First Of(Up)` showed `(0.00, 1.00, 0.00)`; V5: 3 showed `3` and 0.5 `0.50`, so only a vector's components always have two decimals. geometry.ow G10 (2026-12-05, 2026-12-09, 2026-12-12): a direction from angles (90, 0) showed `(1.00, 0.00, -0.00)`: the game writes a tiny negative component (the single-precision cosine of 90 degrees) as `-0.00`, as the simulator writes -0.001. Not checked: an exact -0.0 (the simulator writes it as `-0.00`) and rounding at the third decimal (the simulator rounds its f64 at .xx5, where the game's f32 may differ) |
| `text.pattern` | derived | a vector or an array given to `String Split` or `String Replace` as a separator, pattern or replacement was taken as its text in a Custom String | render.ow V13 to V15 (2026-12-05): `String Split` on `First Of(Up)` split at `(0.00, 1.00, 0.00)`, on `Empty Array` left the text whole, and `String Replace` by `Empty Array` removed the pattern; a non-empty array taken as its first element's text (V1) is not checked |
| `text.punctuation` | measured | `Char In String`, `Index Of String Char` and `String Split` read a text with ASCII punctuation other than { } \ " < > in it one character at a time, as for letters, with each character kept and told from every other | compressed.ow K1 to K16 (2026-12-11, the three-rule paste of p2/compressed-split): all passed. K2 to K5 read the 26 marks ! ? . , : ; ' ( ) [ ] * + - / = ^ _ # $ % & @ | ~ ` back through `Char In String`, `Index Of String Char` and `String Split`; K6 to K8 told them and the digits 1 to 9, and every pair of the 35, apart. Letters, digits and spaces were read before (checks A13, I9; render.ow V13 to V15). The other six ASCII marks are `text.punctuation-other` |
| `text.punctuation-other` | assumed | `Char In String`, `Index Of String Char` and `String Split` read a text with { } \ " < > in it one character at a time, as for letters, with each character kept and told from every other | not checked in game: compressed.ow leaves out { } \ " < > (the compiler's alphabet avoids them: a placeholder, escapes, a text tag), so only the other 26 ASCII marks were read (`text.punctuation`) |
| `compare.empty-array` | measured | a number or Null compared with an empty array was not equal to it | render.ow V8 (2026-12-05): 0, 7 and Null are not equal to `Empty Array` |
| `logic.operand` | derived | `And` or `Or` gave one of its operands rather than True or False | render.ow V9 (2026-12-05): `Or(3, 0)` showed 3, `Or(0, 5)` 5, `And(True, 5)` 5 and `And(False, 5)` False: each gave an operand, the first that decides (`Or` a true one, `And` a false one) or else the second; other operands are taken the same way, not checked |
| `array.slice-bounds` | derived | an Array Slice started before 0 or at a fraction, or ran past the end: it kept the part of [start, start + length) inside the array, the start rounded to the nearest as an index is | arrays.ow R5 (2026-12-09): `slice(-1, 2)` of 4 elements has 1, `slice(2, 10)` 2, `slice(1.5, 1)` begins at index 2; other starts before 0 or fractions are taken by the same rule, not each checked |
| `array.slice-count` | unknown | an Array Slice had a negative or fractional length: rounded down, and a negative one taken as 0 | not checked in game |
| `array.compare-arrays` | unknown | `==` of two arrays, and `Remove From Array` of an array, compared the arrays element by element | n-ledger.ow R4 (2026-12-12) measured `Array Contains` and `Index Of Array Value` (`array.contains-rows`, `array.index-of-flat`); `==` of two arrays and `Remove From Array` of an array value are not measured |
| `array.contains-rows` | measured | `Array Contains` compared whole elements: an array needle matched only an equal array element (element by element), a number never matched an array element (other single values were not tried) | n-ledger.ow R4a to R4h (2026-12-12, game 2.26.0.0; R4a repeats arrays.ow R4 of 2026-12-09): `Array Contains` of an array needle was True for an equal row ([5, 6] in [[1, 2], [5, 6], [7]], in [[9], [5, 6]], in [[1, 2, 3], [5, 6]], in [[5], [5, 6]], in [[5, 6], [1, 2]]) and False for the same elements in another order ([[1, 2], [6, 5]]) or flat ([1, 2, 5, 6]); a number needle (5 in [[1, 2], [5, 6]]) was False |
| `array.index-of-flat` | measured | `Index Of Array Value` searched the haystack with its arrays spread into their elements, one level (the depth measured), for the first element of the needle (the needle itself if it is not an array), and gave the position in that flat list (one level of rows was measured) | n-ledger.ow R4a to R4h (2026-12-12, game 2.26.0.0; R4a repeats arrays.ow R4 of 2026-12-09), arrays.ow R4 (2026-12-12, row 4a): `Index Of Array Value` of an array needle searched the flattened haystack for the needle's first element: [5, 6] in [[1, 2], [5, 6], [7]] 2, in [[9], [5, 6]] 1, in [[1, 2, 3], [5, 6]] 3, in [[5], [5, 6]] 0, in [[5, 6], [1, 2]] 0, in [[1, 2], [6, 5]] 3 (the 5), in the flat [1, 2, 5, 6] 2; the number 5 in [[1, 2], [5, 6]] 2 and 2 in it 1 |
| `array.index-of-edge` | unknown | `Index Of Array Value` took an empty needle as searching for 0 (as `First Of` of an empty array is 0), spread rows at every depth (one level was measured), and compared the single values as `==` does | n-ledger.ow R4 (2026-12-12) measured arrays of numbers one level deep, needles of numbers and of arrays of numbers; an empty needle, a needle whose first element is an array, rows nested deeper, and rows of other values are not measured |
| `array.contains-deep` | assumed | `Array Contains` compared elements that hold arrays within arrays (two levels or more) element by element, as it does rows of numbers | n-ledger.ow R4 (2026-12-12) measured rows of numbers, one level of arrays; rows that hold arrays themselves were not tried |
| `array.nested-cap` | derived | an array of arrays holding more than 1,000 numbers in all was kept whole: only its rows count against the limit | the limit of 1,000 elements is measured for flat arrays (check L4); arrays.ow R2 (PASS in the sittings of 2026-12-05, 2026-12-09, the batch of 2026-12-10 and 2026-12-12): 400 rows of three numbers, 1,200 numbers in all, were kept whole (400 rows, last row of length 3, last value 1197), and R3 popped a row back whole. So the limit counts rows, not the numbers inside them, at that size. Not measured: rows of 1,000 or more, a row that holds arrays, other shapes |
| `array.write-cap` | assumed | a write at index 65,536 or more stopped the run (the simulator's limit, not the game's) | appends keep 1,000 elements (check L4); what a write at a larger index does is not checked |
| `sched.tick-budget` | assumed | a tick stopped when its work passed the simulator's provisional budget | the game closes a server on work inside one tick (v0.9 load sittings); the prices (an action 1 unit, a value 0.25) and the budget (100,000 units) are provisional, not fitted: S7 fits them from load sitting 2 |
| `sched.action-cap` | assumed | a tick stopped after the simulator's action limit | the game closes a server on work inside one tick, not on an action count (v0.9 load sittings) |
| `sched.join-tick` | assumed | a rule's outcome depended on the tick the players joined in, which in the game varies from run to run | evidence/join-tick-2026-12-07 (J): the host joined 49 to 84 ticks after the global rules' first pass in eight runs, lobby AI over the 21 to 26 ticks after; the simulator joins the host a fixed 60 ticks after, each further player one tick later |
| `sched.join-slot` | measured | a dummy bot made before the players joined held the host's slot in Team 1: it left the match when the host joined | evidence/join-tick-2026-12-07 (S): a dummy bot made in the first pass in a starting player's slot is gone once the player joins and the player holds that slot; bots in other slots stay |
| `sched.join-slot-other` | measured | a dummy bot made before the players joined held the slot of a starting player other than the host, or a Team 2 slot: it left the match when that player joined, as the host's does | evidence/join-tick-2026-12-07 (O, runs o1 to o6): first-pass bots in Team 1 slot 1 and Team 2 slot 0 are gone once lobby AI joins those slots, as the host's is; with the host alone they stay |
| `sched.join-slot-left` | measured | a dummy bot that gave way to a joining player fired `Player Left Match` for the rules of the program with no team, slot or hero filter, and for no filtered rule | evidence/join-tick-2026-12-07 (O, runs o1 to o6): `Player Left Match` fires once for each bot that gives way; its `Event Player` is already a missing entity (`Is Dummy Bot` False, `Hero Of` 0, `Team Of` All Teams, `Slot Of` 0); evidence/join-filter-2026-12-08 (JF, runs f1 to f4, two repeats): with the host alone one leave was counted by a rule filtered All/All and with two lobby AI three; every filtered rule read 0 (Team 1, Team 2, Slot 1, Ana, Mercy, and Team 1 with Slot 0). A bot that gave way fires only the rules with no team, slot or hero filter |
| `sched.join-slot-tick` | measured | a dummy bot that gave way to a joining player stayed for the tick the player joined (`Entity Exists`, `Number Of Players`, `All Players`) and left at the start of the next; `Players In Slot` read it for the host's join and the joining player for any other | evidence/join-filter-2026-12-08 (JF F4 to F6, runs f1 to f4, exact repeats): in the tick a player joined, the bot was still there (`Entity Exists` 1) and `Number Of Players` of the team counted it with the player; one tick later it was gone. `Players In Slot` read the bot for the host's join (code 33: bot exists, occupant a dummy bot, 3 on Team 1) and the joining AI for a lobby AI's (31 in Team 1 slot 1, 21 in Team 2 slot 0); the next samples read 20 20 20, 20 20 20 and 10 10 10. evidence/join-tick-2026-12-07 (O5, O6) put the bot's leave 1 tick (16 ms, the host) to 2 ticks (31 ms, lobby AI) after the join; JF's samples show it gone at the second tick for both. Measured for the host alone and for each AI's own samples; a run with the host and both AI differs in the join order (`sched.join-order`). Not measured: a slot other than the three read, and `Players In Slot` of all teams in that tick (it lists both, in player order) |
| `sched.join-order` | contradicted | starting players joined in world order, the host first, one tick apart | evidence/join-filter-2026-12-08 (JF, runs f3, f4): with the host and two lobby AI the players joined in the order Team 2 AI, Team 1 AI, the host (codes 10, 1, 0), as in o5 and o6, so the host's second sample, after the Team 1 AI's bot had gone, read 20 (two on Team 1). The simulator joins the host first, then the others in world order, one tick apart, so the same sample reads 30. Evidence from the join-delay runs (J6) has the host before the lobby AI, so the order is not settled for other setups and the simulator keeps world order. Recorded when a join gives way a bot while other starting players are still to join |
| `sched.destroy-left` | assumed | a bot destroyed by `Destroy Dummy Bot` or `Destroy All Dummy Bots` fired `Player Left Match` for every rule of the program, a filtered one too, matched against the bot's team, slot and hero as it left; a bot that gave way and was destroyed in the join tick fired it once; recorded when a filtered rule exists, `Destroy All Dummy Bots` ran, or a displaced bot was destroyed | verify/events.ovr T8 (PASS in the sittings of 2026-12-05 and 2026-12-09; 2026-12-12 by its report code): `Destroy Dummy Bot` fired `Player Left Match` once for a rule with no filter and `Number Of Players` dropped by one. Not measured: a rule with a team, slot or hero filter (JF measured it only for a bot that gave way to a joining player), `Destroy All Dummy Bots`, and a destroy of a bot that gave way in the same tick (it fires once, not twice) |
| `world.match-time` | measured | after a `Set Match Time` the value `Match Time` read the time set less the time since it ran; before any `Set Match Time` it is `oracle:match_time` | facts f4j-tdm.ow F4j (2026-12-12, game 2.26.0.0, Team Deathmatch, after the host spawned): `Set Match Time(30)` then `Pause Match Time` in the same tick; `Match Time` read 29.75 after `Wait(0.25)`; `Set Match Time(True)` then read 0.75 after another `Wait(0.25)`: a True sets 1 second, and the clock kept counting down in both (the pause did not stop it there). The round did not end (it stayed at FIGHT, 0 was not reached). The simulator's own ticks differ from that by 0.006 s (`world.match-time-tick`). The hud-std countdown of check 9b (IG01) is `Total Time Elapsed`, not `Match Time`, and is no evidence for it |
| `world.match-time-tick` | assumed | `Match Time` after a `Set Match Time` was the time set less the ticks since, times 0.016 s: 0.006 s below the game's reading after 0.25 s; recorded at each such read | F4j read 29.75 and 0.75 after `Wait(0.25)`; the simulator counts the clock in its own ticks of 0.016 s, 16 of them for that wait (0.256 s), so it reads 29.744 and 0.744, shown as 29.74 and 0.74. The game's tick is not measured (the 31 ms of JT O6 for two ticks fits 1/64 s) |
| `world.match-time-negative` | assumed | `Set Match Time` of a negative number set 0 | no reading of a `Set Match Time` with a negative number; F4j set 30 and True |
| `world.match-time-end` | unknown | `Match Time` held at 0 once the time set ran out (recorded when a read finds it at 0): the mode did not end the round or the match, `Pause Match Time` and `Unpause Match Time` were ignored (recorded as ignored actions), and nothing but `Set Match Time` changed the clock | F4j read the clock only between 30 s and 0.75 s: what `Match Time` reads at 0 and after, what the mode does then (the round or the match ending, overtime) and `Pause Match Time` or `Unpause Match Time` anywhere but right after a `Set Match Time` (where it did not stop the clock) are not measured, nor is the start value, nor a `Set Match Time` in hero select, nor the mode changing the clock by itself |
| `num.f32` | measured | an arithmetic result was rounded to a 32-bit float (`value::f32_num`), as the two measured ones were | checks I2 (IG01, S05, S09, S12): `16777216 + 1` equals 16777216; A16 (IG01): `0.5 / 0.7 == 0.71428573`. Two results were measured; that every result is a 32-bit float is the reading they fit |
| `num.power-negative-base` | measured | `Raise To Power` of a negative base to any power, and of 0 to a negative power, gave 0 | check A17 (IG01, S05, S09): `Raise To Power` of -2 by 2, 0 and 1, and of 0 by -1, all gave 0 |
| `num.sqrt-negative` | measured | `Square Root` of a negative number gave 0 | check I3 (IG01, S05, S09, S12): `Square Root(-4)` gave 0 |
| `sched.for-step-zero` | measured | a `For` loop with a step of 0 never ended (the run stops at the action limit if the body has no wait) | check F1 of hud-std 9b (IG01) and hud-std F1 (S05): a `For` with a step of 0 looped for ever (its body ran on at about twice a second with a `Wait 0.5` in it) |
| `exec.skip-disabled` | measured | `Skip(n)` passed a disabled action as one of its n | check P1 of strings-numbers.ow (IG01 row 8, S05 row 4, S09 row 4; not the P1 of verify.ow or packed.ow): `Skip(1)` counted the disabled action, 1 (1 yes, 0 no) |
| `sched.filter-ends-instance` | measured | a running instance of a rule with a team, slot or hero filter ended when its player stopped matching it; one with a condition went on | check A22c (IG01 twice, S12): an endless loop under a hero filter ran 0 times while the player was another hero, under a condition 13 times in the same 1.5 s; A22b: a wait with Restart When True under either resumed on return |
| `world.press-button` | measured | `Press Button` did not make `Is Button Held` true | check T9 (S05, S09, S12): `Press Button` started no rule that waits on `Is Button Held` and left it False |
| `event.damage-delay` | measured | the `Player Took Damage` and `Player Dealt Damage` of an action ran one tick after it | check T12 (IG01 row 5b, S09, S12): the event of a `Damage` reached its rule 0.02 s later, one tick being 0.016 s (the display rounds). S05's reading (-34.17 s, `took_at` never set) is not evidence |
| `world.hero-select` | contradicted | a player was alive, had spawned and was in the match from the join; `Is In Spawn Room` was False for every player (a script query) | f5-alive.ow F5c (2026-12-12) and S05 2i run C: in hero select `Is Alive` was True, `Is Dead` False and `Has Spawned` False; `Is In Spawn Room` was False there and inside a Skirmish spawn room (IG01 5a). The simulator has no hero select, so the first two agree and `Has Spawned` differs, which nothing records |
| `entity.left-player` | measured | a player who left kept their handle: `Entity Exists` of it was False and it was not equal to Null | nulls.ow U14 (S05, S09, B10): a player who left was not equal to Null and `Entity Exists` of them was False; facts f5-alive.ow F5e (2026-12-12): the same one second after the bot left. Their `Is Alive` and `Is Dead` are `world.alive-left` |
| `world.status-restart` | measured | a re-issued `Set Status` started its duration again (only where the held value of `Has Status` follows the action; the action itself is ignored) | check A24a (IG01 rows 10b and 11, 2026-12-01; S12 v09.ow, 2026-12-12): a `Set Status` re-issued after 1.5 s of 2 left the player rooted at 2.5 s (True): the duration restarts. The simulator ignores `Set Status` as an action (recorded as `ignored:set_status`) but its held value of `Has Status` restarts on a re-issue and reads True at 2.5 s too; nothing else of a status is measured |
| `entity.pools` | measured | texts were counted per text, apart from effects, icons and beams; a freed slot was reusable at once with a new id | pools.ow (S12): E1a, E1b, E1c: the 128 texts are counted per text, not per viewer (one text for everyone counted 1; 127 of 200 for nobody fitted beside it); E2b: 128 texts and 128 effects fit together; E3a, E3b: a slot freed at the cap was reusable in the same tick and in the next, with a new id; E3c is `entity.cap` |
| `entity.bot-death-keeps` | measured | a death or a respawn of a bot removed none of its entities | pools.ow E5b, E5c (S12): a bot's death and its respawn removed no text or entity its rules made, and re-ran none; its leaving did (`entity.after-leave`) |
| `array.append-cap` | measured | an append to an array of 1,000 elements did nothing | check L4 (IG01): appending 1,100 elements kept 1,000; the array is capped at 1,000 elements |
| `event.kill-null` | measured | `Kill(p, Null)` made the victim its own `Attacker` | check T5 (S05, S09, S12): `Kill(player, Null)` fired `Player Died` whose `Attacker` was not Null: the victim itself |
| `sched.order-mixed` | derived | a global rule and a player rule used one variable in one tick, one writing it: the waits that end in the tick resumed first, then the global rules ran in list order, then the player rules, each player rule player by player (`Order::ResumedFirst`); a test run with `--fidelity strict` also runs it with the player rules first | global rules run in list order (check E9); schedule.ow Q2 (2026-12-09, again 2026-12-10): three rules listed global, each player, global, whose condition a global rule's write after a wait made true, ran 1, 2, then the player rule; the simulator resumes the waits that end in a tick first, then checks the global rules' conditions, then the player rules' (Q1 to Q3 agree); with one player in game, and Abort When False against a resume in the same tick, not checked |
| `cond.sampled` | contradicted | a rule started, ended or restarted on a change of `Position Of` or a ray cast its conditions read, seen in the tick it happened | check A20: a condition on `Position Of` saw 0.24 of 330 rises, on a ray cast 0.20, with `Update Every Frame` 0.99 |
| `cond.volatile` | unknown | a rule started, ended or restarted on a change of a value that changes without an event (time, random values, facing, health ...), seen in the tick it happened | checks A18 and A19 show conditions re-checked when a variable changes; how the game samples other values that change without an event is not checked |
| `sched.restart-event-rule` | derived | a player-event rule waited with Restart When True: it was not restarted, the wait running out as with Ignore Condition | schedule.ow Q3 (2026-12-09): a waiting `Player Joined Match` rule whose condition fell and rose again was not restarted (1 start, 1 finish); other events are taken the same way, not checked |
| `event.synthetic` | assumed | a player event fired on the default world's random schedule | stand-in world: events on a pseudo-random schedule, not caused by players |
| `event.synthetic-death` | assumed | a player died on the default world's random schedule | stand-in world |
| `event.kill-death` | measured | `Kill` fired `Player Died` | verify.ow A1 (2026-12-09): the death event from `Kill` fired (Kill PASS; it had not in the three earlier runs, F6); events.ow T4 to T6 measured its Attacker and credit |
| `world.respawn-time` | assumed | a dead player respawned after 2 s | the game's respawn time depends on mode and settings |
| `world.bot-behaviour` | assumed | a dummy bot joined as a player that stands still, runs its player rules, and is hurt, healed or killed only by actions | the bot world (`--scenario bots`): T7/T8 measured a bot's join and leave events and L5 that its player rule runs and stops when it leaves; what a bot does by itself (moving, fighting) and what players do to it are not modelled. With the host alone in game, a bot's `Player Died` count was that of the actions which killed it (events.ow T6, T4, T5: 1 by `Damage`, then 2 and 3 by `Kill`), so no bot is known to die by itself, though one read dead a second after it spawned, not explained (f5-alive.ow F5e); so the stand-in world's random events and deaths, which stand for players fighting, leave bots out |
| `world.bot-entity` | measured | `Last Created Entity` after `Create Dummy Bot` was the new bot | events.ow T18 (2026-12-09): `Last Created Entity` after `Create Dummy Bot` was the bot (entity 406, bot entity 406) |
| `world.damage-modifiers` | unknown | a `Damage` or `Heal` amount was multiplied by the dealer's dealt and the target's received modifier (negative percentages as 0) | not checked in game: whether Damage and Heal actions follow the damage and healing modifiers, and how they combine |
| `world.respawn-settings` | unknown | a respawn followed `Set Respawn Max Time` (the shorter of it and 2 s) or `Disable Built-In Game Mode Respawning` (no respawn until enabled, then the full delay) | not checked in game: how Set Respawn Max Time combines with the mode's respawn time, and whether disabling respawning cancels one already pending |
| `world.heal-amount` | contradicted | a `Heal` restored its whole amount (up to the maximum), where the game healed 0.7 of it in T3 | events.ow T3 (2026-12-01 and 2026-12-09): `Heal(bot, host, 20)` with 30 missing healed 14, as both healing events reported, with no modifier set (a factor of 0.7); the cause (the mode, the healer, the hero, a cap) is not established |
| `world.score-actions` | contradicted | `Set Player Score` and `Modify Player Score` set and added to `Score Of` as written | events.ow T14 (2026-12-09, Team Deathmatch): `Set Player Score` 5 then `Modify Player Score` +2 read back 1 (`Modify Team Score` worked); Score Of before the actions was not read, so the rule is not established |
| `world.set-health` | unknown | `Set Player Health` set a living player's health, held within 0 and the maximum; at 0 the player stayed alive | not checked in game: whether Set Player Health is bounded by the health pools, acts on a dead player, or kills at 0 |
| `world.hero-health` | measured | a player's maximum health, and `Max Health Of Type`, were their hero's measured pools | heroes.ow (2026-12-09, build 2.26.0.0 - 135905.1, row 2g): `Max Health` and the health, armour and shield pools of all 55 heroes, each Max Health the sum of its pools (verify/heroes-observed.txt) |
| `world.health-pools` | assumed | `Damage` or `Heal` on a hero with armour or shields was taken from the total, without armour's reduction, or a hero change gave the new hero's pools full | the pools' sizes are measured (heroes.ow); armour's damage reduction, the order in which damage and healing take the pools, and the health after a hero change are not |
| `world.alive-null` | measured | `Is Alive` of Null was True and `Is Dead` of Null False, so `Is Alive` is `!Is Dead` for every value | f5-alive.ow F5a (2026-12-12, game 2.26.0.0): `Is Alive(Null)` True, `Is Dead(Null)` False, and `Is Alive(x) == !Is Dead(x)` held for Null (F5a), the host at hero select (F5c, F5d) and a bot read dead a second after it spawned, for a reason not explained (F5e). A destroyed bot's reading (F5b) is low confidence and not counted here (`world.alive-left`) |
| `world.alive-left` | unknown | `Is Alive` and `Is Dead` of a player who left gave the player's state when they left | f5-alive.ow F5b (2026-12-12): the stored player of a destroyed bot read Is Alive True? and Is Dead 0? (partly under the title box: low confidence); `Entity Exists` of it was False and it was not == Null (F5e); the host at hero select read Is Alive True, Is Dead 0, Has Spawned False (F5c), which the simulator has no hero select for |
| `entity.reevaluation` | assumed | a living text, effect or icon re-evaluated, once per tick after the rules from the tick after its creation, the parts its option names whose arguments can change, in its creator's context with the event values that run had, `Local Player` as at its creation; once for all its viewers, though the game may evaluate a part per viewer (a `Local Player` string most plausibly); its constant parts cost nothing (check A25 measured that they show, not what they cost); counted as `reevaluation` work, not as values, and not shown | the Workshop names the parts a text, effect or icon re-evaluates, not when or how often; entities.ow N1 (2026-12-09, two runs): a text re-evaluating its string showed the time counting on, the same text with None kept its creation time, as assumed; entities.ow N2 (2026-12-11, row 2t): a text a bot's damage rule made showed the bot's name and the damage, 30, from its creation until the bot left 2.7 s later, so it re-evaluates in its creator's context with that run's event values; that it is every tick and the cost are not measured |
| `entity.after-leave` | derived | a player left the match, and the texts, effects and icons their own rules had made went with them | entities.ow N3 (2026-12-09, run 2): a HUD text made by a bot's own player rule went when the bot left; check L6: a text made by another rule for a leaving player stays; pools.ow E5a to E5d (2026-12-12, game 2.26.0.0): a bot's own rule made a text, an effect and an icon, and a global rule a text and an effect for the bot: after the bot left the entity count was +1 of +3 and the text count +1 of +2, so two of the bot's entities and its text went; that they were its own effect and icon (the icon's `Entity Exists` was False, the effect's True either way) is derived, and beams and in-world texts are taken to go the same way, not checked |
| `chase.reevaluation` | assumed | a re-evaluating chase evaluated its destination and rate every tick, before the rules, from the tick after it started (the game may reuse the start's evaluation for its first step) until a stop: it never ends on arrival; counted as `reevaluation` work for the rule that started it | not checked in game: when a chase re-evaluates its destination and rate, and whether it ends on arrival |
| `entity.ongoing-reevaluation` | assumed | a `Start ...` action, health pool, `Set Objective Description` or `Create Projectile Effect` with a re-evaluating option ran: what it keeps evaluating was neither evaluated nor counted as work | the parts of these options (direction and turn rate, receivers and percent, ...) are not modelled |
| `entity.exists-destroyed` | derived | `Entity Exists` of a destroyed effect was True (effects only: `entity.exists-destroyed-other` for the rest) | nulls.ow U14 (2026-12-09): one second after `Destroy Effect`, `Entity Exists` of the effect showed True (and the value was not == Null); beams and other entities made by actions are taken the same way, not checked; an icon `Destroy Icon` removed is `entity.exists-destroyed-other`, since an icon of a bot that left did not exist (`entity.exists-icon-left`) |
| `entity.exists-destroyed-other` | unknown | `Entity Exists` of an icon, beam or other entity a destroy action removed was True, as an effect's is | nulls.ow U14 (2026-12-09) saw only an effect; pools.ow E5d (2026-12-12) saw the icon of a bot that left not exist while its effect did, so an icon is not like an effect there; whether an icon `Destroy Icon` removed, a beam or another entity still exists is not measured |
| `entity.exists-icon-left` | measured | `Entity Exists` of an icon made by a player's own rule, after the player left, was False | pools.ow E5d (2026-12-12, game 2.26.0.0): a bot's own rule made a yellow ring (effect) and a skull icon on it; after `Destroy Dummy Bot`, `Entity Exists` read False for the icon (digits 101). The ring's True carries no information: a destroyed effect still exists (U14) |
| `entity.cap` | measured | an effect, beam effect or icon was refused over the 128 alive at once, counting all three kinds together, and `Last Created Entity` read null | entities.ow N4 to N6 (2026-12-09): of 200 effects, icons or beam effects created with none of the others alive, 128 existed, and `Last Created Entity` changed 129 times (once at the first refusal, then not); pools.ow E2a (2026-12-12, game 2.26.0.0): 100 effects, 100 icons and 100 beams gave new ids 100, 28, 0 and a count of 128, so the three kinds share the 128; E3c: a creation at the cap left `Last Created Entity` Null |
| `geom.zero-vector` | measured | `Angle Between Vectors` of a zero vector was taken as of normalized vectors, the zero vector staying zero (as `Normalize`): 90 | geometry.ow G1 (2026-12-09, again 2026-12-10): `Angle Between Vectors` of a zero vector and forward showed 90 |
| `geom.half-turn` | measured | `Angle Difference` of a half turn was +180 (the result lies in (-180, 180]) | geometry.ow G2 (2026-12-09, again 2026-12-10): `Angle Difference(0, 180)` and `(0, -180)` showed 180 |
| `world.nearest-player` | unknown | `Closest Player To` or `Farthest Player From` chose among players at the same distance (the first in player order), or met a distance that is not a number | Closest Player To and Farthest Player From are documented as the player closest to, or farthest from, a position, optionally of a team (workshop.codes wiki); geometry.ow (2026-12-09, again 2026-12-10) measured that a dead player counts (G6) and that an empty team gives null (G7; `Farthest Player From` is taken the same way); a tie (it needs two players) is not checked |
| `world.within-radius` | unknown | `Players Within Radius` without a line-of-sight check met a player near the radius but not at it (within 0.1% of the larger, at least 0.001; counted only if strictly inside) had a negative radius (nobody), or met a radius or distance that is not a number | Players Within Radius is documented as the players within the radius of a position, optionally of a team (workshop.codes wiki); a player exactly at the radius does not count (geometry.ow G5, 2026-12-09: the distance taken as the radius left the host out, 0.01 more took them in); a dead player counts (G6); within float noise of the radius and a negative radius are not checked; the order of the result is not documented either, and the simulator gives player (slot) order without recording it (it decides `First Of` and indexing, unmeasured) |
| `limit.rule-size` | derived | a rule's size in the game's measure was estimated per kind: 30 bytes per number literal, 37 per global read, 31 per player variable read, 34 per bare name, 16 per value call, 23 per enum literal, 13 per string and 1 per character, 1 per comment character, 10 per action or condition; it warned at 1.03 times that reaching 98 KB (W0503); provisional (no reading isolates a bare name; global reads rest on large rules and refused probes; the game's unit, 1000 or 1024 bytes, is not known) | Script Diagnostics' size of the largest rule, in KB: verify.ow 78, outline.ow 72, compressed.ow 101 (refused) and 43, promo-o9 95 (loaded), and the probes verify/rulesize/k-*.ow read 2026-12-12 (evidence/sitting-2026-12-12/pastes/rulesize/READINGS.tsv: acts 13 and 27, vals 35 and 75, lits 32 and 70, strs 39 and 82, strl 39 and 83, deep 39 and 83, cmt 40 and 86, dact 42 and 89, refp 63, refused: refg a and b, refp b); widths.ow and debug.ow loaded. Points in `rule_size::POINTS` and `PROBES`; fitted by non-negative least squares on relative error (evidence/rsize-2026-12-12/fit4.py), within 2% of each reading |

## Clipped runs

The simulator stops a run at the first tick that passes one of its caps.
Nothing runs after that tick, and the tick that passed the cap did less
than the program asked for. The figures of such a run (`overrust cost`,
`simulate`, and a script that sums them) cover only the ticks that ran, up
to and including the clipped one, so they are the cap's, not the program's:
two builds that both clip in the same tick report the same work whatever
their real difference (two real-world programs gave exactly 2,584,000
actions a second on both of two builds, hiding a -11.6% difference that an
older simulator saw). The reports say so (reporting only: no cap, tick or
figure changed):

| cap | stops a run at | evidence |
|---|---|---|
| `sched.action-cap` | more than 50,000 actions in one tick (`Config::max_actions_per_tick`) | assumed, the entry above |
| `sched.tick-budget` | more than 100,000 work units in one tick (an action 1, a value 0.25) | provisional, not fitted, the entry above |
| `sim.call-depth` | subroutine calls nested more than 10,000 deep | the simulator's own bound, not the game's |
| `sim.array-len` | a variable grown past 65,536 elements, or a write at that index or beyond (`array.write-cap`) | the simulator's memory bound, not the game's |
| `sim.effects` | more than 1,048,576 actions on the game in one run | the simulator's memory bound, not the game's |

A run stops at its first clipped tick, so it clips one tick at most
(`ticks` 0 or 1) and the ticks after it are not run (`ticks_run` of
`ticks_requested`). `overrust cost` prints `clipping: none` or a `WARNING:
clipped in the NAME scenario` line for each scenario clipped, a `clipped at
tick` row, and the same in `--json` as `clipped` (see `overrust help cost`);
`overrust simulate` prints the warning and `--json` has `clipped` (schema 2,
[getting-started](getting-started.md)); `overrust compare` names a world in
which a side was clipped, since it compares only the ticks before the cut;
`analyze --simulate` already raises W0650, W0652 and W0653 for these stops.
The scripts that compare work refuse a clipped run or leave it out
(`bench/clipping.py`). The per-tick figures of `simulate` divide by the ticks
asked for, as they always did; read `ticks_run` beside them.

Not caps in this sense: the limits of 1,000 array elements, 128 entities and
128 texts act within a tick (the entries `array.*`, `entity.cap`), and a run
the debugger halts (`halted`) is not clipped.

## Entity limits

How many of each kind of entity the simulator lets be alive at once.
Where the game's limit is not measured the simulator applies none;
a run with more than 128 effects, beam effects and icons alive
records `entity.cap`.

| Entity | Limit | Basis |
|---|---|---|
| HUD text | 128, with the other texts | measured (check L1, 2026-12-01) |
| in-world text | 128, with the other texts | measured (check L1, 2026-12-01) |
| progress bar HUD text | 128, with the other texts | derived (taken to count as the other texts; not measured) |
| progress bar in-world text | 128, with the other texts | derived (taken to count as the other texts; not measured) |
| effect | 128, with effects, beams and icons (shared) | measured (check N4 and N6, 2026-12-09; shared 128: E2a, 2026-12-12) |
| icon | 128, with effects, beams and icons (shared) | measured (check N5, 2026-12-09; shared 128: E2a, 2026-12-12) |
| damage modification | none applied | not measured |
| healing modification | none applied | not measured |
| damage over time | none applied | ends by itself; not tracked |
| heal over time | none applied | ends by itself; not tracked |
| health pool | none applied | not measured |
| assist | none applied | not measured |

## Unmodelled values (`oracle:<value>`, unknown)

A value the simulator does not compute, such as `Ultimate Charge
Percent`, gets a deterministic stand-in drawn from the value, its
arguments and the seed. The identifier names the value as the
catalog does (`oracle:ultimate_charge_percent`). How long a draw
holds is the simulator's reading of what the value is, not a
measurement (`sim/oracle.rs`): *static* for the run (no action sets
it); *per player* (of each player argument and the hero it plays);
*not while the game is in progress* (false: the simulator's game is
always in progress, and the documentation's phases exclude one
another; declaring a victory or a draw changes neither, and the run
records the action as ignored, so code waiting on a phase, such as
`Wait Until(Is Match Complete)`, never runs); *slow* (drawn again
about every 5 seconds, each value at its own tick, the same for
every player); or *per tick*. A value given a player where it
expects a position is drawn per tick. The ledger does not record
that a draw held: a rule gated on a held stand-in fires, or not, for
the whole run, by the seed.

Held values follow the state they depend on (`sim/held.rs`, the
tables below): an action that gives a value sets it; one whose
result is not known draws it again for the players it names, or the
match; `Entity Exists`, `Max Health of Type` and the death counts
are derived from state the simulator models; and a change the
simulator does not follow is recorded as an ignored action.

List stand-ins keep a list's shape, by assumption, not as game
facts: `All Heroes` holds every hero, and `Allowed Heroes` too until
an action sets it; the role lists split every hero in three by the
seed; lists of players hold some of the players; other lists hold 1
to 8 opaque elements (8 is arbitrary).

* Static: `Direction From Angles`, `Horizontal Angle From Direction`, `Vertical Angle From Direction`, `Nearest Walkable Position`, `Number Of Slots`, `Input Binding String`, `Hero Icon String`, `Ability Icon String`, `Icon String`, `All Heroes`, `All Tank Heroes`, `All Damage Heroes`, `All Support Heroes`, `Current Map`, `Current Game Mode`, `Spawn Points`.
* Per player: `Max Health Of Type`, `Max Ammo`, `Allowed Heroes`.
* Not while the game is in progress: `Is In Setup`, `Is Assembling Heroes`, `Is Waiting For Players`, `Is Match Complete`, `Is Between Rounds`.
* Held for the match, until an action changes it: `Player Carrying Flag`, `Match Round`, `Is Team On Offense`, `Is Team On Defense`, `Is Control Mode Point Locked`, `Control Mode Scoring Team`, `Objective Index`, `Objective Position`, `Is Objective Complete`, `Is Flag At Base`, `Is Flag Being Carried`, `Is CTF Mode In Sudden Death`.
* Slow: `Is Duplicating`, `Hero Being Duplicated`, `Is Portrait On Fire`, `Has Status`, `Weapon`, `Number Of Deaths`, `Number Of Eliminations`, `Number Of Final Blows`, `Player Stat`, `Player Hero Stat`, `Entity Exists`.
* Per tick: `Horizontal Angle Towards`, `Vertical Angle Towards`, `World Vector Of`, `Local Vector Of`, `Ray Cast Hit Position`, `Ray Cast Hit Normal`, `Ray Cast Hit Player`, `Is In Line of Sight`, `Players in View Angle`, `Is In View Angle`, `Player Closest To Reticle`, `Eye Position`, `Facing Direction Of`, `Horizontal Facing Angle Of`, `Vertical Facing Angle Of`, `Throttle Of`, `Velocity Of`, `Speed Of`, `Speed Of In Direction`, `Horizontal Speed Of`, `Vertical Speed Of`, `Altitude Of`, `Local Player`, `Is On Ground`, `Is In Air`, `Is On Wall`, `Is Standing`, `Is Crouching`, `Is Jumping`, `Is Moving`, `Is Meleeing`, `Is Reloading`, `Is Firing Primary`, `Is Firing Secondary`, `Is Using Ability 1`, `Is Using Ability 2`, `Is Using Ultimate`, `Is In Alternate Form`, `Is Communicating`, `Is Communicating Any`, `Is Communicating Any Emote`, `Is Communicating Any Spray`, `Is Communicating Any Voice line`, `Health Of Type`, `Ultimate Charge Percent`, `Ability Cooldown`, `Ability Charge`, `Ability Resource`, `Ammo`, `Damage Over Time Count`, `Heal Over Time Count`, `Match Time`, `Server Load`, `Server Load Average`, `Server Load Peak`, `Control Mode Scoring Percentage`, `Payload Position`, `Payload Progress Percentage`, `Point Capture Percentage`, `Flag Position`.

What each held value is kept for, the numbers a draw takes (bounds are arbitrary unless the definition gives them), and where it comes from (`sim/held.rs`). A value is kept for each player it names, each entity, or the match, and for each variant (a status, a clip); an action reaches only the values its row below names, for the players of its first argument, or the match.

| Value | Kept for | Numbers | Per hero | Source |
|---|---|---|---|---|
| `Max Health Of Type` | Player | - | yes | derived |
| `Max Ammo` | Player | whole, 0 to 50 | yes | drawn |
| `Weapon` | Player | whole, 1 to 2 | yes | drawn |
| `Allowed Heroes` | Player | - | - | drawn |
| `Has Status` | Player | - | - | drawn |
| `Number Of Deaths` | Player | - | - | drawn with Counts |
| `Number Of Eliminations` | Player | - | - | drawn with Counts |
| `Number Of Final Blows` | Player | - | - | drawn with Counts |
| `Player Stat` | Player | - | - | derived |
| `Player Hero Stat` | Player | - | - | derived |
| `Is Duplicating` | Player | - | yes | drawn with Duplicate |
| `Hero Being Duplicated` | Player | - | yes | drawn with Duplicate |
| `Is Portrait On Fire` | Player | - | - | drawn |
| `Entity Exists` | Entity | - | - | derived |
| `Match Round` | Match | whole, 1 to 5 | - | drawn |
| `Is Team On Offense` | Match | - | - | drawn with Sides |
| `Is Team On Defense` | Match | - | - | drawn with Sides |
| `Is Control Mode Point Locked` | Match | - | - | drawn |
| `Control Mode Scoring Team` | Match | - | - | drawn |
| `Objective Index` | Match | whole, 0 to 2 | - | drawn |
| `Objective Position` | Match | - | - | drawn |
| `Is Objective Complete` | Match | - | - | drawn |
| `Is Flag At Base` | Match | - | - | drawn with Flag |
| `Is Flag Being Carried` | Match | - | - | drawn with Flag |
| `Player Carrying Flag` | Match | - | - | drawn with Flag |
| `Is CTF Mode In Sudden Death` | Match | - | - | drawn |

| Action | Value | Change |
|---|---|---|
| `Set Max Ammo` | `Max Ammo` | sets it to argument 3, for argument 2, until the hero changes |
| `Set Player Allowed Heroes` | `Allowed Heroes` | sets it to argument 2, until set again |
| `Reset Player Hero Availability` | `Allowed Heroes` | sets it to every hero, until set again |
| `Set Status` | `Has Status` | sets it to true, for argument 3, for argument 4 seconds, then false until set again |
| `Clear Status` | `Has Status` | sets it to false, for argument 2, until set again |
| `Set Weapon` | `Weapon` | sets it to argument 2, until the hero changes |
| `Set Max Health` | `Max Health Of Type` | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Add Health Pool To Player` | `Max Health Of Type` | not followed, recorded as ignored: the world's Max Health does not count health pools either: the world ignores them |
| `Remove Health Pool From Player` | `Max Health Of Type` | not followed, recorded as ignored: the world's Max Health does not count health pools either: the world ignores them |
| `Remove All Health Pools From Player` | `Max Health Of Type` | not followed, recorded as ignored: the world's Max Health does not count health pools either: the world ignores them |
| `Damage` | the counts and statistics | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Heal` | the counts and statistics | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Kill` | the counts and statistics | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Start Damage Over Time` | the counts and statistics | not followed, recorded as ignored: damage and healing over time are not modelled |
| `Start Heal Over Time` | the counts and statistics | not followed, recorded as ignored: damage and healing over time are not modelled |
| `Start Forcing Player To Be Hero` | `Max Health Of Type` | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Start Forcing Player To Be Hero` | `Max Ammo` | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Start Forcing Player To Be Hero` | `Weapon` | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Start Forcing Player To Be Hero` | `Is Duplicating` | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Start Forcing Player To Be Hero` | `Hero Being Duplicated` | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Stop Forcing Player To Be Hero` | `Max Health Of Type` | not followed, recorded as ignored: stopping a forced hero is not modelled: the scripted world keeps the forced hero |
| `Stop Forcing Player To Be Hero` | `Max Ammo` | not followed, recorded as ignored: stopping a forced hero is not modelled: the scripted world keeps the forced hero |
| `Stop Forcing Player To Be Hero` | `Weapon` | not followed, recorded as ignored: stopping a forced hero is not modelled: the scripted world keeps the forced hero |
| `Stop Forcing Player To Be Hero` | `Is Duplicating` | not followed, recorded as ignored: stopping a forced hero is not modelled: the scripted world keeps the forced hero |
| `Stop Forcing Player To Be Hero` | `Hero Being Duplicated` | not followed, recorded as ignored: stopping a forced hero is not modelled: the scripted world keeps the forced hero |
| `Create Dummy Bot` | `Entity Exists` | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Destroy Dummy Bot` | `Entity Exists` | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Destroy All Dummy Bots` | `Entity Exists` | follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match) |
| `Remove Player` | `Entity Exists` | not followed, recorded as ignored: the world keeps the player in the match: the world ignores it |
| `Move Player to Team` | `Is Flag At Base` | drawn again (the result is not known) |
| `Move Player to Team` | `Is Flag Being Carried` | drawn again (the result is not known) |
| `Move Player to Team` | `Player Carrying Flag` | drawn again (the result is not known) |
| `Declare Round Victory` | the round, objectives, sides and flags | drawn again (the result is not known) |
| `Declare Round Draw` | the round, objectives, sides and flags | drawn again (the result is not known) |
| `Declare Match Draw` | the round, objectives, sides and flags | drawn again (the result is not known) |
| `Declare Player Victory` | the round, objectives, sides and flags | drawn again (the result is not known) |
| `Declare Team Victory` | the round, objectives, sides and flags | drawn again (the result is not known) |
| `Go To Assemble Heroes` | the round, objectives, sides and flags | drawn again (the result is not known) |
| `Restart Match` | the round, objectives, sides and flags | drawn again (the result is not known) |
| `Start Game Mode` | the round, objectives, sides and flags | drawn again (the result is not known) |
| `Return to Lobby` | the round, objectives, sides and flags | drawn again (the result is not known) |
| `Restart Match` | the counts and statistics | not followed, recorded as ignored: the counts and statistics are not reset |
| `Start Game Mode` | the counts and statistics | not followed, recorded as ignored: the counts and statistics are not reset |
| `Return to Lobby` | the counts and statistics | not followed, recorded as ignored: the counts and statistics are not reset |
| `Declare Round Victory` | the phases | not followed, recorded as ignored: the phases stay false: the simulator's game is always in progress |
| `Declare Round Draw` | the phases | not followed, recorded as ignored: the phases stay false: the simulator's game is always in progress |
| `Declare Match Draw` | the phases | not followed, recorded as ignored: the phases stay false: the simulator's game is always in progress |
| `Declare Player Victory` | the phases | not followed, recorded as ignored: the phases stay false: the simulator's game is always in progress |
| `Declare Team Victory` | the phases | not followed, recorded as ignored: the phases stay false: the simulator's game is always in progress |
| `Go To Assemble Heroes` | the phases | not followed, recorded as ignored: the phases stay false: the simulator's game is always in progress |
| `Restart Match` | the phases | not followed, recorded as ignored: the phases stay false: the simulator's game is always in progress |
| `Start Game Mode` | the phases | not followed, recorded as ignored: the phases stay false: the simulator's game is always in progress |
| `Return to Lobby` | the phases | not followed, recorded as ignored: the phases stay false: the simulator's game is always in progress |
| `Enable Built-In Game Mode Completion` | the phases | not followed, recorded as ignored: the phases stay false: the simulator's game is always in progress |
| `Disable Built-In Game Mode Completion` | the phases | not followed, recorded as ignored: the phases stay false: the simulator's game is always in progress |

Creating and destroying the entities the simulator tracks changes `Entity Exists`. A death the world makes adds one death to the victim and (assumed) one elimination and one final blow to the player credited; the world's damage, healing and deaths draw `Player Stat` and `Player Hero Stat` again for the players involved, every statistic (which ones move is not modelled). `Set Player Allowed Heroes` leaving out the hero a player plays is recorded as ignored: the game would change the hero. Held values no action changes (play the simulator does not model changes them): `Is Portrait On Fire`; and every static value.

Every other action was reviewed against every held value and changes none in the simulator:

* `Wait`, `Wait Until`, `Abort`, `Abort If`, `Abort If Condition Is False`, `Abort If Condition Is True`, `Loop`, `Loop If`, `Loop If Condition Is False`, `Loop If Condition Is True`, `Skip`, `Skip If`, `If`, `Else If`, `Else`, `End`, `While`, `For Global Variable`, `For Player Variable`, `Break`, `Continue`, `Call Subroutine`, `Start Rule`: control flow, waits, subroutines and rules: no game state.
* `Set Global Variable`, `Set Global Variable At Index`, `Modify Global Variable`, `Modify Global Variable At Index`, `Chase Global Variable At Rate`, `Chase Global Variable Over Time`, `Stop Chasing Global Variable`, `Set Player Variable`, `Set Player Variable At Index`, `Modify Player Variable`, `Modify Player Variable At Index`, `Chase Player Variable At Rate`, `Chase Player Variable Over Time`, `Stop Chasing Player Variable`: variables and chases: the workshop's own state.
* `Big Message`, `Small Message`, `Create HUD Text`, `Create In-World Text`, `Create Progress Bar HUD Text`, `Create Progress Bar In-World Text`, `Destroy HUD Text`, `Destroy All HUD Text`, `Destroy In-World Text`, `Destroy All In-World Text`, `Destroy Progress Bar HUD Text`, `Destroy All Progress Bar HUD Text`, `Destroy Progress Bar In-World Text`, `Destroy All Progress Bar In-World Text`, `Set Objective Description`, `Log To Inspector`, `Enable Inspector Recording`, `Disable Inspector Recording`, `Communicate`, `Create Effect`, `Create Beam Effect`, `Play Effect`, `Create Icon`, `Destroy Effect`, `Destroy All Effects`, `Destroy Icon`, `Destroy All Icons`: messages, texts, icons and effects, and the inspector: what players see; `Entity Exists` of the entities the simulator tracks follows their creation and destruction (`entities.rs`), and no other held value.
* `Create Projectile`, `Create Homing Projectile`, `Create Projectile Effect`: projectiles: one ends by itself, untracked; its `Entity Exists` is one held draw.
* `Resurrect`, `Respawn`, `Set Player Health`, `Stop Damage Over Time`, `Stop All Damage Over Time`, `Stop Heal Over Time`, `Stop All Heal Over Time`: health and life, modelled by the world without a statistic: setting health is neither damage nor healing (assumed); what a death, resurrection or respawn clears in game (statuses, a set maximum, duplication) is not established and not modelled; not recorded as ignored, since the world runs these actions, and a held value read after one is still `oracle:<value>`.
* `Start Damage Modification`, `Stop Damage Modification`, `Stop All Damage Modifications`, `Start Healing Modification`, `Stop Healing Modification`, `Stop All Healing Modifications`, `Set Environment Credit Player`, `Set Damage Dealt`, `Set Damage Received`, `Set Healing Dealt`, `Set Healing Received`, `Set Knockback Dealt`, `Set Knockback Received`: how much damage, healing and knockback amount to: a statistic grows by a drawn step whatever the amount (assumed), and the world credits no environmental kills.
* `Start Assist`, `Stop Assist`, `Stop All Assists`: assists: `Assist Count` is modelled (`entities.rs`); the assist statistics are drawn and do not follow them (not modelled; not recorded as ignored, since the world runs these actions, and a statistic read is still `oracle:<value>`).
* `Set Invisible`, `Teleport`, `Apply Impulse`, `Set Move Speed`, `Set Gravity`, `Set Jump Vertical Speed`, `Set Aim Speed`, `Set Projectile Speed`, `Set Projectile Gravity`, `Set Facing`, `Start Facing`, `Stop Facing`, `Start Accelerating`, `Stop Accelerating`, `Start Forcing Player Position`, `Stop Forcing Player Position`, `Start Throttle In Direction`, `Stop Throttle In Direction`, `Start Forcing Throttle`, `Stop Forcing Throttle`, `Start Transforming Throttle`, `Stop Transforming Throttle`, `Start Camera`, `Stop Camera`, `Attach Players`, `Detach Players`, `Start Scaling Player`, `Stop Scaling Player`, `Start Scaling Barriers`, `Stop Scaling Barriers`, `Set Slow Motion`, `Disable Movement Collision With Environment`, `Enable Movement Collision With Environment`, `Disable Movement Collision With Players`, `Enable Movement Collision With Players`: movement, facing, camera and scale: values that change per tick.
* `Allow Button`, `Disallow Button`, `Press Button`, `Start Holding Button`, `Stop Holding Button`, `Cancel Primary Action`, `Set Ability Cooldown`, `Set Ability Charge`, `Set Ability Resource`, `Set Ability 1 Enabled`, `Set Ability 2 Enabled`, `Set Primary Fire Enabled`, `Set Secondary Fire Enabled`, `Set Ultimate Ability Enabled`, `Set Melee Enabled`, `Set Jump Enabled`, `Set Crouch Enabled`, `Set Reload Enabled`, `Set Ultimate Charge`, `Set Ammo`: buttons, abilities, ultimate charge and ammunition: values that change per tick (`Max Ammo` is not the ammunition held).
* `Start Forcing Dummy Bot Name`, `Stop Forcing Dummy Bot Name`, `Preload Hero`, `Set Respawn Max Time`, `Start Forcing Spawn Room`, `Stop Forcing Spawn Room`, `Disable Built-In Game Mode Respawning`, `Enable Built-In Game Mode Respawning`: a bot's name, a hero preloaded, where and when players respawn: no held value.
* `Start Forcing Player Outlines`, `Stop Forcing Player Outlines`, `Start Modifying Hero Voice Lines`, `Stop Modifying Hero Voice Lines`, `Disable Nameplates`, `Enable Nameplates`, `Disable Death Spectate All Players`, `Enable Death Spectate All Players`, `Disable Death Spectate Target HUD`, `Enable Death Spectate Target HUD`, `Disable Game Mode HUD`, `Enable Game Mode HUD`, `Disable Game Mode In-World UI`, `Enable Game Mode In-World UI`, `Disable Hero HUD`, `Enable Hero HUD`, `Disable Kill Feed`, `Enable Kill Feed`, `Disable Messages`, `Enable Messages`, `Disable Scoreboard`, `Enable Scoreboard`, `Disable Text Chat`, `Enable Text Chat`, `Disable Voice Chat`, `Enable Voice Chat`, `Disable Built-In Game Mode Announcer`, `Enable Built-In Game Mode Announcer`, `Disable Built-In Game Mode Music`, `Enable Built-In Game Mode Music`: what players see and hear: no held value.
* `Disable Built-In Game Mode Scoring`, `Enable Built-In Game Mode Scoring`, `Pause Match Time`, `Unpause Match Time`, `Set Match Time`, `Modify Player Score`, `Set Player Score`, `Modify Team Score`, `Set Team Score`: the mode's own scoring, the match time and scores: in game they change the match's state only through play (a capture, time running out, a score limit), which the simulator does not model; the match's state holds until an action changes the match (not modelled, except that `Set Match Time` is followed: `Match Time` counts down from it, `world.match-time`. The score actions are run by the scripted world and recorded as ignored in the others (`SCRIPTED_ONLY`); `Pause Match Time` and `Unpause Match Time` are recorded as ignored (`IGNORED`); the scoring toggles are neither run nor recorded. In every world a match value read afterwards, other than `Match Time` after a `Set Match Time`, is still `oracle:<value>`).

## Ignored actions (`ignored:<action>`, contradicted)

These actions change state the simulator models, and it does not
apply them:

* `Add Health Pool To Player`
* `Remove Health Pool From Player`
* `Remove All Health Pools From Player`
* `Start Damage Modification`
* `Start Healing Modification`
* `Start Damage Over Time`
* `Start Heal Over Time`
* `Set Status`
* `Clear Status`
* `Apply Impulse`
* `Start Accelerating`
* `Set Move Speed`
* `Set Gravity`
* `Start Forcing Player Position`
* `Attach Players`
* `Start Throttle In Direction`
* `Start Forcing Throttle`
* `Remove Player`
* `Pause Match Time`
* `Unpause Match Time`

The scripted world of OverRust's own conformance tests and load
harness (`sim/script.rs`) applies these; the world the commands use
ignores them:

* `Create Dummy Bot`
* `Destroy Dummy Bot`
* `Destroy All Dummy Bots`
* `Start Forcing Player To Be Hero`
* `Move Player to Team`
* `Set Player Score`
* `Modify Player Score`
* `Set Team Score`
* `Modify Team Score`
