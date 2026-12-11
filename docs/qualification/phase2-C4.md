# Qualification: translated strings (Phase II C4)

_2026-12-04, branch `p2/translations` from `phase2/main` `3016f21`._

## What it adds

* **`tr!("text", args...)`** is `format!` with the text translated:
  `overrust compile --translation fr.po` writes the program with the
  translations of a gettext file. Without `--translation`, `tr!` writes
  what `format!` writes.
* **The table** (`overrust_compiler::po`) reads the header's `Language:`,
  `msgctxt`, `msgid`, `msgstr`, strings continued on the next lines, the
  escapes `\n \t \r \" \\`, and the `fuzzy` flag (a fuzzy entry is left
  out, as gettext leaves it out); an empty `msgstr` is untranslated.
  Plural forms, unknown keywords and escapes, a text translated twice and
  an entry without a `msgstr` are refused, naming the line. A table
  without `Language:` takes the file's name.
* **A translation must show the arguments its text shows** (`{}`, `{n}`,
  `{name}`), in any order (`{1} … {0}`); one that shows others is not
  used (W0437). A text the table lacks is written as it is (W0436). A
  long translation is split into nested custom strings like any text.
* **OverPy**: `#!translations en fr ...` is accepted, and `_("...")`,
  `_("context", "...")` (a gettext context), `t"..."` and their
  `.format(...)` are written in one language: the source's (the first
  listed), or the `--translation` table's when `#!translations` lists its
  language (`fr` names `fr_FR` and `fr-FR` too). W0915 says which, and
  that OverPy shows each player their own language. An argument of `_`
  may be a macro that is a string. Refused (E0973): `_` of a run-time
  value, `#!translateWithPlayerVar`, and, as OverPy refuses them, a
  translated string without `#!translations`. `#!translations` with no
  language is E0978.
* **The viewer's language** was not chosen at run time then. The probe
  `verify/language-detect.ow` (C4b) measures whether a HUD text computes
  from the viewer's text language (lengths and comparisons of the game's
  own strings), which per-viewer translation would rely on. It is added
  to the locale sitting (row 2h). Done since: see
  [Per player at run time](#per-player-at-run-time).

## Checks

* `crates/overrust-compiler/tests/translations.rs`, 14 tests:
  * every `format!` of every `.ovr` in the repository written as `tr!`
    compiles to the same output with the same findings, without a table,
    and with a table that translates nothing (W0436 besides);
  * translations, arguments in another order, a translation longer than
    one custom string, a missing and a mismatched translation, the entry
    without a context, a malformed translation (a lone `}`, an open `{`:
    W0437), E0430, E0431, E0433;
  * OverPy: the source language without a table, a listed table (the
    context entry too, `w` applied to the translation), an unlisted
    table, regional codes, W0436 and W0437, each refusal, no finding
    reported twice for `_(f"...").format(...)`;
  * the probe paste is the compiled `verify/language-detect.ovr`, and each
    measured row's text is computed in its HUD, not stored first.
* `po.rs`, 5 unit tests: entries, header, continued lines, contexts,
  fuzzy and empty entries (a fuzzy entry right after another, a context
  at the end), the file-name language, a byte-order mark, each refusal
  with its line (two headers, two `msgstr`s), placeholder sets, which
  are taken as written (`{ 0 }` is not `{0}`) and refuse a lone `}` or
  an open `{`.
* The OverPy preprocessor tests: `#!translations` is accepted,
  `#!translations` alone is E0978, `#!translateWithPlayerVar` is E0973.
* The conformance snippet `translations` is marked `!differs` (it was
  `!reject`); the compatibility matrix rows say `Partial`.
  `the_qualification_report_carries_the_whole_matrix` now compares the
  features of the v0.6.0 report's Appendix A with the matrix, not their
  status: the appendix is the matrix as v0.6.0 was qualified, and keeps
  the v0.6.0 statuses.
* OverPy's own test programs `translations.opy` and `translations2.opy`
  (corpus, run as black boxes): their `_()`, `_("context", ...)` and
  `t"..."` strings now compile; what still fails them is `_` of a
  run-time value, `#!translateWithPlayerVar`, `debug()` and the other
  refusals they already had.
* **Against `3016f21`** (`compare.txt`): compiled output, exit codes and
  W06xx findings of 421 inputs in the default, `--goal speed`,
  `--verbose-syntax` and `--portable` modes, and the decompiled source,
  findings and exit code of 87 `.ow`, are identical.
* From the command line (`cli.txt`): `tr!` with and without a table,
  an OverPy program with and without one, and `migrate`.
* `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked
  -- -D warnings` (`clippy.log`), `cargo test --release --workspace
  --locked` (`workspace.log`) and `cargo +1.88 check --workspace
  --all-targets --locked` (`msrv.log`) are clean: 81 suites, 811
  passed, 0 failed, 2 ignored.

## Review

An independent review found one high point, four medium and several low.

* `lower_with_test` took eight arguments (clippy): they are one `With`.
* A refusal message and a help line had lost their line continuations:
  fixed, with a test of the message.
* `_(f"...").format(...)` could report a finding twice: the parts are
  read before anything is translated.
* A translation with a lone `}` or an open `{` passed the placeholder
  check and then failed to compile: it is now not used (W0437).
* Placeholders were trimmed (`{ 0 }` taken for `{0}`, which the game
  prints literally): they are taken as written.
* Two `msgstr`s in an entry got the wrong message; a second header was
  accepted: both fixed.
* Left: `.po` escapes other than `
 	  \" \` are refused (clearly);
  a translated text is located at the whole literal, `{name}` too.

## Open

* Per player: row 2p was read in one client (below); two clients of
  different languages at once are not read.
* `__()` and `___()` (OverPy) are not designed yet; `migrate` writes
  translated strings as plain text in the source language.
* The language server and the playground compile without a table.

Evidence: `C:\OverRust-durable\qual\translations-c4-2026-12-04\`.

## Per player at run time

_2026-12-10, branch `p2/tr-runtime` from `phase2/main` `070f431`.
Row 2p was read in game on 2026-12-11, in one client (see In game
below); the design below is what that reading tested._

### What was measured, and what it decides

Row 2j of the locale sitting (2026-12-07, game 2.25.1.0.155284, all 15
text languages, host alone; `C:\OverRust-durable\evidence\sitting-2026-12-05\observed\2j`):

* `String("Hello")`, `"Goodbye"`, `"Victory"` and `"Defeat"` are written
  in the viewer's text language, and `String Length` of each, computed in
  a HUD text (D2), gives these lengths (UTF-16 code units):

  | language | Hello | Goodbye | Victory | Defeat |
  |---|---|---|---|---|
  | en-US, ko-KR | 5 | 7 | 7 | 6 |
  | de-DE | 5 | 7 | 4 | 10 |
  | fr-FR | 7 | 9 | 8 | 7 |
  | es-ES, es-MX | 4 | 5 | 8 | 7 |
  | it-IT | 4 | 11 | 8 | 9 |
  | ru-RU | 6 | 11 | 6 | 9 |
  | pl-PL | 5 | 8 | 10 | 9 |
  | pt-BR | 3 | 5 | 7 | 7 |
  | tr-TR | 7 | 9 | 5 | 7 |
  | ja-JP | 5 | 5 | 2 | 2 |
  | th-TH | 5 | 6 | 6 | 3 |
  | zh-TW, zh-CN | 2 | 2 | 2 | 2 |

* A choice made in the HUD from such a value (D6, `If-Then-Else` on
  `String Contains`) follows the language; with `Local Player` in the same
  text the length is still the viewer's (D7).
* **ko-KR writes these strings in English**: every row reads as in en-US
  (D1, D6). The Workshop copy of row 2h translates heroes, maps and modes
  in ko-KR, but that is the editor's text, not a value measured at run
  time. Nothing measured tells a ko-KR viewer from an en-US one, so none
  is guessed: a ko-KR table is never chosen, and ko-KR players see what
  en-US players see (the `en` table, else the text as written), which
  W0438 says. (OverPy, run as a black box, chooses its language from
  `Color(White)` written as text; how a colour is written in ko-KR at run
  time has not been measured either.)
* es-ES and es-MX write the same strings; zh-CN and zh-TW the same lengths
  (their characters differ, but nothing compared characters there). Each
  pair is one choice: one table serves both (W0438 says who else sees
  it), and two tables for one pair are refused.
* The server's copy (D3) agreed with the HUD for one viewer; with players
  of different languages it has not been read. A value computed when the
  player joins (D4) is the server's too, and was 0 0 0 0 because the join
  rule runs before the initialisation rule
  (`evidence/join-tick-2026-12-07`). The choice therefore computes nothing
  per player at join, and stores nothing: it is made where the text is
  evaluated.

### Design

`--per-player-language` with one or more `--translation` tables
(`overrust_compiler::viewer`). Each translated text becomes

```
If-Then-Else(<fr test>, <French text>, If-Then-Else(<de test>, <German text>, <text as written>))
```

where a language's test is the fewest of the four lengths that tell its
row of the table from every other row (`String Length(String("Defeat"))
== 6` for en-US; `Hello == 7 && Victory == 8` for fr-FR; at most two for
any language). The tests exclude every measured language, not only those
with tables, so a viewer whose language has no table sees the text as
written. The arguments are evaluated once for all the texts (one shown
twice by a translation and random is drawn once, as before); a branch
whose text is the source's is left out.

Opt-in, not automatic for several tables, because: it rests on game
behaviour not yet seen with two languages in one lobby; it costs a test
per table at each text (about 6 to 11 elements a table); and one
`--translation` must keep meaning "this build in this language"
(unchanged output), so the number of tables cannot be what switches it.
Two `--translation` without the flag are refused, with the flag named.
The C4 design's intent (one table per language, chosen at run time)
becomes the default once row 2p passes.

The choice is written wherever the text is. In a HUD or in-world text it
is evaluated for each viewer (row 2j). In a message, or stored in a
variable first, which language it is chosen in has not been measured
(rows L4 and L5 of row 2p read it); the language documentation says to
write `tr!` in the HUD text itself. The `hoist` pass no longer moves an
expression that reads a game string into a temporary: the server would
evaluate it once for everyone. No program in the repository changed
(below).

OverPy: with `#!translations`, the tables of the listed languages are
chosen among, the first listed language's text for the others (W0916
for a table not listed and a listed language without a table; W0915 is
not said). `_` of a run-time value and `#!translateWithPlayerVar` stay
refused (E0973): the choice is among literal texts, and OverRust keeps no
language variable.

### Checks

* `viewer.rs`, 6 unit tests: language codes (`fr`, `fr_FR`, `es`,
  `zh`, `en_GB`, unknown), and, evaluating the tests against the measured
  lengths of all 15 languages, that every language sees its own table
  (ko-KR the `en` one), a language without a table the text as written,
  a ko table never, one table for each regional pair, two refused, and
  the fewest words per test.
* `tests/translations_per_player.rs`, 10 tests: the HUD text's exact
  choice; arguments in each translation's order and an inline `{name}`;
  a random argument drawn once; no branch for a translation equal to the
  text; W0438 once per program and not without translated texts; the
  game strings of a choice not hoisted; the option changing nothing in
  the examples, `verify/` and the behaviour programs without `tr!`;
  OverPy's `_()`, `t"...".format()`, unlisted tables and listed languages
  without a table (W0916), the refusals kept; the paste
  `verify/translations.ow` is the compiled program, its rows L1 to L4 a
  choice among 12 tables.
* `overrust-cli/tests/translations.rs`, 3 tests: the simulator, which
  writes the game's strings in English (it models no other language),
  sees the `en` table, else the text as written, through `overrust test`;
  the refusals from the command line (two tables without the flag, the
  flag without a table, `nl`, two tables for one language), a ko table
  never chosen, one table unchanged; `--explain W0438` and `W0916`.
  The simulator cannot show another language: that is checked on the
  compiled text and by row 2p.
* OverPy's `tests/translations.opy` (corpus, black box, not committed),
  with its `fr`, `es` and `zh_cn` tables and `--per-player-language`:
  still refused, by the same errors as at `070f431`: `_` of a run-time
  value (E0973, 5), `debug()` (E0971, 3), `bigMessage(text=...)` with one
  argument (E0955, 16) and the bare name `getAllPlayers` (E0942, 2); its
  literal translated strings compile, chosen per player. Its
  `translations2.opy` (12 tables) is refused by `#!translateWithPlayerVar`,
  `_` of a run-time value and `debug()`.
* **Against `070f431`**: all 146 `.ovr` and `.opy` of the repository in
  the default, `--goal speed`, `--portable` and `--verbose-syntax` modes
  (584 compilations): output, findings and exit code identical.
* `cargo fmt --check` and `cargo test --release --workspace --locked`
  pass (1363 tests, 5 ignored, none failed). `cargo clippy --workspace
  --all-targets -- -D warnings` (clippy 0.1.100) reports only a
  one-element `for` in an `unnest.rs` test, present at `070f431`; it is
  fixed on `phase2/main` by `p2/clippy-loop`, and this branch is rebased
  onto it.

### In game

Row 2p, `verify/translations.ow` (README "Per-player translation
readings"), was read on 2026-12-11 (`verify/translations-observed.txt`).
It was one client, first in English and then in French, so it is not
two viewers at once. In each reading the HUD text (L1), the text with
`Local Player` (L2), the message (L4) and the stored text (L5) named the
client's language. L6 gave the lengths of the game's strings and L7 the
viewer's name. L3, the in-world text, was not seen on the first reading
(the paste drew it at the host's own eye). A follow-up check in English,
with the text 4 m in front of where the host looks, passed.

Not yet read: two clients of different languages in one lobby, each
reading their own. Until then the feature stays opt-in.
