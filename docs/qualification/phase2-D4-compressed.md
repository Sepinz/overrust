# Qualification: Phase II D4 (first half), `compressed` with an encoding of our own

_2026-12-10, branch `p2/d4-compressed` from `phase2/main` `25fa34c`.
Package D item 4 of [docs/design/phase2.md](../design/phase2.md), the
`compressed` half; the string-width functions are the other half and are
not touched._

**Status: passed in game (2026-12-11).** The compiler and the simulator
agree on every array tried (see Tests), and `verify/compressed.ow` showed
the game keeping the 35 characters of the encoding: K1 to K16 all PASS
(`verify/compressed-observed.txt`). The first run did not load, its one
rule of rows being over the game's rule size limit; the rows are now three
rules (see `verify/README.md`).

## What is new

`compressed([...])` writes an array of number literals, or of `vect(...)`
literals, as text decoded when the program runs, instead of the plain
array (warning W0906). `decompressNumbers(compress([...]))` and
`decompressVectors(compress([...]))` written together are the same call.
OverPy was run only as a black box (`probes/d4probe1.py`, output
`d4probe1.txt` in `C:\OverRust-durable\qual\overpy-d4-2026-12-10`): it
shows that OverPy decodes a Custom String with `String Split`,
`Index Of String Char` and `Char In String` against an alphabet string,
which is all this design takes from it. The alphabet, the layout of the
groups and the arithmetic are ours.

## The encoding

* Each value `x` of the array becomes the integer `k = x * 10^dec`, where
  `dec` is the fewest decimals (at most 7) with which every value of the
  array is `k / 10^dec` exactly (the nearest double to that decimal, so
  the decimal literal and the decoded value are the same number). A vector
  is three values.
* `k - min` (`min` the least `k`) is written in `width` characters, base
  35, most significant first, with the alphabet
  `123456789!?.,:;'()[]*+-/=^_#$%&@|~` and a backtick, in that order. An
  array cannot be written when `k` ranges over more than 16,777,216, when
  a `k` is beyond 16,777,216, or for `-0` or a value with more than 7
  decimals (see Exactness).
* The groups (one per value, or per vector) are joined with the digit `0`
  into texts of at most 128 characters, one Custom String each.
* The decoder is `Mapped Array(groups, number)`: `groups` is `String
  Split(text, First Of(Null))` for each text (the separator is the number
  0 as a text, as render.ow V14 measured: `x0y0z` has 3 parts), joined by
  `Append To Array`. `number` reads each digit as `Index Of String
  Char(alphabet, Char In String(Current Array Element, j))` (for width 1,
  of the element itself), builds the number by Horner's rule (`acc * 35 +
  digit`), adds `min` when it is not 0 and divides by `10^dec` when `dec`
  is not 0. A vector is `Vector` of three such numbers.

Example: `compressed([3, 1, 4, 1, 5])` is
`Mapped Array(String Split(Custom String("301040105"), First Of(Null)), Index Of String Char(Custom String("<alphabet>"), Current Array Element))`
(`min` 1 is added back, so it is `... + 1` in full).

### Exactness

Every integer on the way is at most 2^24 = 16,777,216, which the game's
32-bit numbers hold exactly (check I2: `16777216 + 1` stays 16777216), so
each addition and multiplication is exact. The one division is of two
exact integers, so its result is the 32-bit number nearest `k / 10^dec`;
the decimal literal it replaces is read as the same number, up to the
game's own reading of a decimal, which is not measured (its `==` also has
a tolerance, `num.eq-tolerance`, so a one-ulp difference would not show
as unequal; `verify/compressed.ow` compares to 0.0000005 for that reason).
The compiler checks each value is `k / 10^dec` in doubles and refuses the
array otherwise.

### The characters

The text holds only the digits `0` to `9` and ASCII punctuation. Left out
on purpose:

| Left out | Why |
|---|---|
| letters | the game's text filter blocks or censors some words (research/workshop.md 1.8, OverPy inserts U+00AD in them), and a case change could alter a letter; with none, no word can form |
| space, controls (tab, newline, carriage return, U+007F) | a text may be trimmed or its line ends changed; not measured |
| `{` `}` | a placeholder (check Q4) |
| `\` `"` | the escapes of a text (they round-trip through the emitter's `\\` and `\"`, not through anything measured here) |
| `<` `>` | text tags; the game removes `<` from typed text (the `#!setupTags` setup rule exists for that) |
| everything outside ASCII | non-BMP and normalised characters; the game's own handling is not measured |

What is used was **not measured** when this was written, and is now: the
26 punctuation characters, one by one, through `Char In String`, `Index Of
String Char` and `String Split` (K2 to K8 passed in game, 2026-12-11).
Measured: digits and letters in those functions (A13, I9, V13 to V15), the
number 0 as a separator (V14), 128 characters in a literal (A15), 32-bit
integers (I2). The case for the punctuation is that every one of them is
written by OverPy 9.7 in the Custom Strings it decodes in game (seen in
its output, d4probe1.txt); that is evidence about OverPy's users, not a
measurement of ours. The simulator says so: a run that reads punctuation
in those functions rested on `text.punctuation` (assumed, `docs/fidelity.md`);
since the read of 2026-12-11 that entry is measured for these 26 marks, and
the six the encoding avoids (`{ } \ " < >`) are `text.punctuation-other`,
still assumed.

Grouped by kind, so a failure says which kind to drop (indices in the
alphabet):

| Class | Characters | Indices | Row |
|---|---|---|---|
| digits | `1` to `9` | 0 to 8 | K1 |
| marks | `! ? . , : ;` | 9 to 14 | K2 |
| quotes, brackets | `' ( ) [ ]` | 15 to 19 | K3 |
| operators | `* + - / = ^ _` | 20 to 26 | K4 |
| symbols | `# $ % & @ \| ~` and the backtick | 27 to 34 | K5 |

Dropping a class is a one-line change of `ALPHABET` in
`crates/overrust-compiler/src/overpy/lower/compressed.rs` (the base is its
length), then `BLESS=1 cargo test -p overrust-compiler --test
compressed_paste` and a `verify/compressed.opy` row edit.

### When it falls back

The plain array is written, with W0906 saying why, when: the array is
empty, or has more than 1000 elements; an element is not a number literal
(or a `vect` of three), or numbers and vectors are mixed; a value has more
than 7 decimals, is `-0`, or `k` is beyond 16,777,216; the values range
over more than 16,777,216 steps of the finest decimal; the call is inside a
lambda (a second `Mapped Array` would be a nest the game refuses); or the
encoding would not save elements. Nothing is warned when it compresses.

## Element savings

A Custom String is 5 elements (its value, its text and three Null
arguments), a number literal 2, an `Array` 2, so a plain array of `n`
numbers is `2 + 2n`. Counted by the compiler's own counter on the compiled
output (`the_estimate_is_the_count`, `the_figures_in_the_note`):

| Array | Plain | Compressed |
|---|---|---|
| 50 integers under 1000 (2 characters each) | 102 | 42 |
| 30 values 0 to 6 (1 character each) | 62 | 16 |
| 40 quarters from -25 to 25 (3 characters each, 2 decimals) | 82 | 62 |
| 30 vectors (steps of 3.5 and 2.25, 2 decimals) | 212 | 160 |
| 300 integers under 1000 | 602 | 87 |
| 990 values of 1 character | 1982 | 151 |

The fewest numbers that save, with no `min` and no decimals: 8 at width 1,
16 at width 2, 23 at width 3 (a `min` or decimals add 3 elements each). A
text of 128 characters costs 9 elements (the `String Split`, its text, the
separator and the `Append To Array`) for 42 numbers of 2 characters.
Vectors save least: each coordinate has its own digits to read, so 30
vectors is 25% smaller, not 5 times.

The decoder runs wherever the expression is evaluated, so it belongs in a
rule that runs once (an initialising rule), not in a condition or a loop:
it reads about 10 values per digit of every number.

## Tests

* `overpy/lower/compressed.rs`: the alphabet (35 distinct characters, no
  letter, none of `{ } \ " < >`), the decimals chosen, every width,
  refusals, 400 random arrays decoded back in doubles, the estimate equal
  to the compiler's count.
* `tests/compressed.rs`: compile and simulate 60 random number arrays and
  40 vector arrays (all widths, decimals, negatives), the edges of every
  width, decimals, 600 numbers in several texts, the `decompress` pair, the
  fallbacks and their reasons, a lambda, the characters of the output, and
  that the decoder rests on no unmeasured punctuation
  (`the_decoder_rests_on_no_unmeasured_punctuation`).
* `tests/compressed_paste.rs`: `verify/compressed.ow` is the compiled
  `verify/compressed.opy`; its 14 compressed rows each compress; their texts
  hold every character and every pair of characters; the simulator shows
  PASS in all 16 rows.

## What the sitting must confirm

Paste `verify/compressed.ow` (see its header and verify/README.md). It
shows 16 rows, K1 to K16, each PASS or FAIL after about 6 seconds, with the
count of elements decoded and the second element.

| Row | Confirms | If it fails |
|---|---|---|
| K1 to K5 | each class of characters survives `Char In String` and `Index Of String Char` | drop that class (see above), and say which characters came out wrong in `verify/compressed-observed.txt` |
| K6 | all 35 characters together, up and down | a character is read as another when beside others |
| K7, K8 | every pair of characters one after the other | the game changes some sequences (an emoticon, `//`, `/*`); the second half has a 0 first so that its numbers begin at pair 613, not at the least |
| K9, K10 | negatives, quarters and hundredths, seven decimals: the division and the offset | the game's numbers differ from the decimal literal; read `second` to see the digits |
| K11 | five characters per number, up to 16,777,215 | the 32-bit integer limit is lower than 2^24 |
| K12 | vectors | `Vector` of three decoded numbers |
| K13 | 300 numbers over 7 texts | `Append To Array` of arrays, `String Split` on a number |
| K14 | 990 elements, close to the limit of 1000 | the array is cut |
| K16 | 60 vectors with one character per coordinate (a 3-character group) | the group is read by position, not as one digit |
| K15 | a text of 360 characters kept whole through a variable | decides whether several texts could be joined in one Custom String (saving about 3 elements per text); not used by the encoding |

Also to note: whether the paste hangs or stalls for more than a few
seconds (the decoder reads about 10 values per digit; K7 and K8 read 613
numbers of 2 digits each), and the elements the game reports for the mode.

Nothing else depended on the sitting. Every row passed (2026-12-11), so this
note moved from "pending in-game check" to measured, the `text.punctuation` entry of
`docs/fidelity.md` becomes measured, and the evidence in the table above
is cited by id.

## Not done

* Several texts joined into one Custom String (needs K15).
* A value that is not a literal: `compressed` of a computed array is the
  plain array. The decoder is a constant expression, so only literals can
  be compressed at compile time.
* `compress(...)` alone, or `#!useVariableForCompressionAlphabet`: the
  first stays plain (W0906); the second is still ignored (there is
  nothing to put in a variable that the game could not already keep in
  the text).
* A larger alphabet with letters (base 61 or so would give width 2 up to
  3,720 and save a third more); it would need the profanity filter and
  case behaviour measured.
