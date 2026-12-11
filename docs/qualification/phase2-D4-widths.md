# Qualification: the string-width functions (Phase II D4, second half)

_2026-12-11, branch `p2/d4-width-fns` from `b777d0e` (the measured width
table)._

`strVisualLength`, `spacesForLength`, `spacesForString` and
`createCasedProgressBarIwt` were refused (E0977) because OverRust had no
widths for the game font. The readings of 2026-12-11
(`verify/widths/observed/widths.tsv`, [README](../../verify/README.md#font-width-readings-widthsow))
give the width of 368 characters, so the four compile now. This note says
what OverPy 9.7's interface is, how OverRust's results are made, and what
is and is not measured.

What OverPy does was observed by running OverPy 9.7 on probe programs as a
black box (`probes/d4probe*.py`, `d4cmp.py` and their outputs in
`C:/OverRust-durable/qual/overpy-d4-2026-12-10/probes/`); its source was not
read. OverPy's numbers were not used: every width and every padding here
comes from our table.

## Interface (observed in OverPy 9.7)

* Every argument is a literal, and the result is worked out when compiling:
  `strVisualLength(y)` is "Text must be a literal custom string",
  `spacesForLength(y)` "Length must be a literal number". A length may be
  arithmetic on literals (`1+2`, `3*4`), and `strVisualLength("...")` is a
  number, so `spacesForLength(1000 - strVisualLength("HI"))` works. Joined
  literals are one string. Arguments may be named: `text=`, `length=`.
* `strVisualLength(text)` is a number, `0` for `""`, and the sum of the
  characters' widths (`"abc"` is the sum of `a`, `b`, `c`). `spacesForString(text)` is a string of blank characters about as wide as `text`
  (`""` gives `""`), and `spacesForLength(n)` one `n` wide (`0` and negative
  give `""`; a fraction gives `""` there).
* A text with a newline is "Text must not have newlines"; one with an
  unformatted field (`{0}`) "Too few arguments in .format()"; `{{` counts as
  two characters. The prefixes `w` (full-width), `b`, `c` and `f` are applied
  first (`w"ab"` is two em wide); `l` and `t` are not literals.
* `createCasedProgressBarIwt(textCount, visibleTo, text, position, scale,
  clipping, textColor, reevaluation, nonTeamSpectators)` is an action, not a
  value. `text`, `position` and `scale` are required; `textCount` is a
  literal 2 to 6 ("Number of texts must be between 2 and 6"), 3 when left
  out. It writes one `Create Progress Bar In-World Text` for each of
  `textCount`, the k-th with the value k, the progress colour white, and for
  what is left out: all players, `Do Not Clip`, white text,
  `Visible To Position Values and Color`, `Default Visibility`. The text
  may be a literal, an f-string or a literal's `.format(...)`; the fields
  stay fields.
* For a text with no lowercase letter every row is the text, each line
  followed by U+00AD (the soft hyphen), and each line break written as two
  spaces, the break and two spaces (`"A\nB"` is `A  ­\n  B­`). The colour tag
  `<fgRRGGBBAA>` and `</fg>` stay as they are. For a lowercase letter OverPy
  draws a look-alike (the full-width `ａ` to `ｚ`, `і` for `i`, `ј` for `j`,
  `I` for `l`) and spreads the glyphs over the rows with padding between
  them, by its own widths.

## What OverRust does

* **`strVisualLength`**: the sum of the table's widths, rounded to a whole
  number of 1/512 em (the unit of the table and of OverPy's functions). Zero-width
  characters (U+200B, U+00AD) add nothing.
* **`spacesForLength`, `spacesForString`**: padding of Unicode space
  characters whose widths were read, nearest to the target.
  * Characters: the em space U+2003 (512), then at most three of the figure
    space U+2007 (291.5), the en space U+2002 (256), U+2004 (170.7), U+2005
    (128), the space (122.6), U+2008 (117.6), U+205F (113.7), the thin space
    U+2009 (102.4), U+2006 (85.1), U+202F (61.1) and the hair space U+200A
    (32). All are spaces by definition and their readings agree with it (the
    figure space as wide as a digit, U+2008 as wide as `.`, U+200A a
    sixteenth of the em). The fillers (U+3164, U+0E00, U+2800, ...) are not
    used: the readings measured their width, not whether they draw nothing.
  * Rule: for each choice of up to three of the small ones, the em spaces
    fill the rest, rounded to the nearest whole em; the least error wins,
    errors equal to within 1e-9 (rounding of the sums) are ties, so the
    bound holds exactly: `spacesForLength(16.004)` is one hair space, and a tie goes to the
    fewest characters, then to the choice that comes first (wider
    characters first). The characters are written em spaces first, then the
    small ones from the widest.
  * **Worst error: 16 units** (1/32 em, one pixel at 2560x1440), for a target
    of 16: half the smallest blank, so a target under that is the empty
    string. From a target of 32 the error is at most 14.5, from 64 at most
    10.5, from 128 at most 5.6 (checked on a 0.25 grid up to 6,000 by
    `overpy::widths::tests`, which also checks the bound of 16 for any
    target). `spacesForString` pads the unrounded sum of the widths, not the
    rounded `strVisualLength`.
  * A fraction is taken as the target; OverPy gives `""` for one (probably a
    quirk). A padding of more than 2,000 characters is an error (E0984).
* **`createCasedProgressBarIwt`**: as above, with the rows of a text with no
  lowercase letter (outside `{...}` fields and the colour tags). Checked equal
  to OverPy's output on five programs (`d4cmp.py`): a field, a line break,
  keyword arguments, a text of `""`, and non-ASCII letters (accented
  lowercase letters are not laid out by OverPy).
* **Errors.** A character with no width in the table is E0977 and is named:
  it is never guessed, and there is no case folding (both cases were read,
  and each has its own entry; they agree to a tenth of a unit). A
  non-literal, a count outside 2 to 6, a newline or a padding too long is
  E0984 (also a length that is NaN or infinite, such as `(-1) ** 0.5`). A
  lowercase letter in a cased bar is E0977, naming the letter and
  its look-alike.

## Review fixes (2026-12-11)

Found by an independent review and checked against OverPy 9.7 (probes
`d4probe25.py`, `d4probe26.py`; `d4cmp.py` now compares ten programs, all
equal):

* Literal arguments of the cased bar's `.format(...)` (and of an f-string)
  are put into the text before it is checked and laid out: strings as
  written, numbers (whole ones plainly, others to two decimals: `1.5` is
  `1.50`, `0.001` is `0`), `null` as `0`. Values that are not literals stay
  fields, numbered in the order they are used (`"{1} {0}".format(a, b)` is
  `{0} {1}` with `b`, `a`). So `"HP {}".format("abc")` is E0977.
* Braces: `{{` and `}}` are text, doubled in the result, and their contents
  are checked (`"{{abc}}"` is E0977); `{}` and `{n}` are fields; any other
  brace (`{abc}`, `{ }`, a lone `{`) is text, as OverPy lays it out.
* The digits of a `<fgRRGGBBAA>` tag may be in either case.
* Padding ties are exact (1e-9), not to a hundredth of a unit.
* A length of NaN or infinity is E0984.
* The helper that read a literal text is renamed `width_text` (it clashed
  with `literal_text` of `compressed.rs`).

## What is and is not measured

Measured (read in game, 2026-12-11, English client, 2560x1440): 368
characters of the HUD text font: ASCII, Latin-1 and Latin Extended-A, the
Unicode spaces U+2000 to U+200F, U+202F, U+205F, U+3000, the fillers, and
samples of other scripts (Greek, Cyrillic, Hebrew, Arabic, Thai, CJK, kana,
Hangul, full-width capitals, arrows, shapes). The HUD font draws every
letter as a capital, so a lowercase letter has a capital's width; U+200B and
U+00AD draw nothing. Widths came from rows of one character repeated, so
they are per-character advances.

Not measured, and so not available:

* the full-width lowercase letters (U+FF41 to U+FF5A), U+0456 and U+0458,
  which `createCasedProgressBarIwt` draws lowercase with. The layout of its
  rows also depends on how OverPy spaces those glyphs, which was not
  reverse engineered. A text with a lowercase letter is refused;
* any character outside the table, the tab (U+0009) included;
* kerning between different characters: `strVisualLength("AV")` is the sum of
  `A` and `V`;
* the header font (a different typeface, 0.9 to 2.6 times wider per glyph:
  the table does not apply), the subheader font (the table scaled by 0.745,
  within 1.7 %, not applied: the functions take the HUD text font, as
  OverPy's table does), in-world text, and clients whose language draws
  another font;
* whether the game trims leading or trailing blanks of a text (the readings
  put the blank between two bars).

## OverPy's own padding

Not reproduced. For a length OverPy composes its padding of U+2006, U+2009,
U+202F, U+0020, U+2005, U+2004, U+2000, U+2001, U+0E00 and U+3164. It
writes five U+2009 for a length of 10, where the readings give U+2009 102.4
units: five of them are 512, an em. OverPy's own widths for these two
spaces are 1 and 2 (`strVisualLength`), where the readings give 85.1 and
102.4, so paddings that use them would come out about fifty times too wide
in the HUD text font, unless OverPy's table is for another font. The width the functions
return for an ordinary text (`strVisualLength("a")`: OverPy 285, the readings
334.6) differs as well. A program that mixes OverPy's numbers with
`spacesForLength` of other numbers would need re-checking.

## Corpus

No program of the OverPy corpus (`bench/competitors/opy-corpus`, test only,
not committed) calls these functions: the compatibility matrix's
projects column is 0 for each. OverPy's own test program
`src/tests/lowercase.opy` calls `createCasedProgressBarIwt` with a text full
of lowercase letters: it is refused, E0977, and would compile if the
text were capitals.

## Tests

* `overpy::widths::tests`: the embedded table is the file, every row is
  in it (368), known widths, the length of a text, the padding's
  characters, exact paddings, the empty cases, the error bounds on a grid,
  the fewest characters.
* `overpy::lower::width_tests`: each function, keyword arguments, literal
  arithmetic, `strVisualLength` inside `spacesForLength`, macros, prefixes,
  zero-width characters, the empty string, unmeasured characters named,
  non-literals, arities, lengths not achievable, a padding too long, the
  cased bar's rows, defaults, count limits, values and line breaks, colour
  tags, lowercase refused.
* `tests/overpy_snippets.rs`: the snippets `spaces for strings`, `visual
  string length` (`!differs`), `cased uppercase progress bar text` and
  `cased lowercase progress bar text` (`!reject`).

Not yet checked in game: that the paddings measure as designed in the HUD
(they could be pasted as `Custom String`s between two bars and read like
`verify/widths.ow`), and that the fillers draw nothing.
