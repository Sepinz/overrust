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
* **The viewer's language** is not chosen at run time yet. The probe
  `verify/language-detect.ow` (C4b) measures whether a HUD text computes
  from the viewer's text language (lengths and comparisons of the game's
  own strings), which per-viewer translation would rely on. It is added
  to the locale sitting (row 2h).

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

* Showing each player their own language waits for the probe's results.
* `__()` and `___()` (OverPy) are not designed yet; `migrate` writes
  translated strings as plain text in the source language.
* The language server and the playground compile without a table.

Evidence: `C:\OverRust-durable\qual\translations-c4-2026-12-04\`.
