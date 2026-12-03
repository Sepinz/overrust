# Qualification: reading a text language (Phase II C3)

_2026-12-04, branch `p2/locale-read` from `phase2/main` `8ded8a2`._

## What it adds

* `overrust_workshop::parse_workshop_in(text, base, readers, diags)`
  reads Workshop text written in English or in one of the languages
  offered (`Reader::new(lang)` for a `Lang` table), and returns the code
  of the language it read. `parse_workshop` is `parse_workshop_in` with
  none offered.
* **English reads as before**, on its own code path: the keywords are
  compared word for word as they always were, and nothing is built for
  reading unless another language is offered.
* **The language is told from the text**: each language offered scores
  one for every block keyword where a block opens (`rule(`,
  `variables {`, and in a rule `event {`, `conditions {`, `actions {`)
  and every event name it knows; the best is read. A tie goes to English,
  else to the first offered, with W0710.
* **Names** are matched per class (actions, values, events, the constants
  of each enum), longest first, over the source's tokens, under a key
  that lowercases (Unicode `to_lowercase`, so `Ä` is `ä`) and treats any
  run of spaces or tabs as one space. A name may hold punctuation (`«`,
  `'`, `・`). In value position the longest name of any class wins
  (`Team 1` is the constant, not the value `Team`), and a name two
  elements of the winning class share is an error naming both; a clash
  in a class that loses is none.
* **Keywords and names that begin alike**: a keyword (`disabled`) a name
  begins with does not swallow the name; the name wins where it is
  followed as the name would be (an action by `(` or `;`, a value by an
  operator).
* **Disabled** rules, actions and conditions read as in English (a
  disabled condition is dropped with W0700). The syntax paste gains a
  disabled condition, from which the aligner reads `k:disabled_condition`.
* **Event filters and the game's strings** (`String("...")`) come back
  under their English names; one the table does not have is kept as
  written (W0709).
* **Settings** in another language are kept as written (W0708): their
  names are not in the tables.
* `overrust decompile --workshop-language <table.tsv>` (repeatable)
  reads those languages besides English. A table of English is skipped.
* The emitter (C2) now writes the text of `String("...")` read from
  Workshop text in the language set; before, it stayed English. One the
  catalog does not list is E0520.

## Checks

* `crates/overrust-compiler/tests/locale_read.rs`, 16 tests:
  * every `.ow` in the repository and the output of every `.ovr` reads
    with the same diagnostics and the same program whether or not other
    languages (a made-up one, and a table of English) are offered; so do
    four malformed texts (error recovery);
  * every one of those texts and the seven probe pastes, written in a
    made-up language that writes every name and keyword `«English»` and
    read back, is the program English reads, in infix and function form,
    with the same findings but for W0708 on settings (only texts using
    the game string `{0} - {1}`, which the catalog does not list, are
    left out: the emitter refuses them);
  * a language whose names are English with `Ä` in front, read from text
    written all in lower case (`äwait`, `ärule`);
  * a language whose names have no spaces or punctuation (`Team1`,
    `OngoingGlobal`): the pastes read back;
  * detection (English, the marked language, a tie, a language not
    offered), a value two values share, an event two events share, a
    clash in a losing class, a keyword an action begins with, disabled
    elements, event filters and game strings the table lacks, settings,
    spacing inside names, W0707 in another language;
  * the decompiler gives the same source from the marked copy of every
    `.ow` as from the English.
* From the command line (`cli.txt`): `decompile` of a copy written in the
  marked language, with and without `--workshop-language`.
* **Against `8ded8a2`** (`compare.txt`): compiled output, exit codes and
  W06xx findings of 420 inputs in the default, `--goal speed`,
  `--verbose-syntax` and `--portable` modes, and the decompiled source,
  findings and exit code of every `.ow`, are identical.
* `cargo fmt --check` and `cargo clippy --workspace --all-targets
  --locked -- -D warnings` are clean (`clippy.log`). `cargo test
  --release --workspace --locked`: 80 suites, 792 passed, 0 failed,
  2 ignored (`workspace.log`). `cargo +1.88 check --workspace
  --all-targets --locked` is clean (`msrv.log`).
* The English pastes, regenerated with the disabled condition and
  aligned, give a complete table (`en-US.tsv`, 1289 keys).

## Review

An independent review found two high points, three medium and a few low.

* That English error recovery changed: it did not (the English branch of
  `recover_top` keeps its word list); four malformed texts are now
  checked with other languages offered.
* W0710 on English text when a table of English is offered: fixed (no
  note when English is read).
* A clash in a class that loses on length was an error: fixed (lengths
  are compared before a clash is raised).
* A name with characters other than spaces and tabs between words: the
  gaps the lexer leaves are ASCII white space, now accepted alike.
* `Global.` looked up twice: once now. The allocation per position in
  another language is left (linear; the reviewer measured about 12 ms
  for 20,000 actions).

## Open

* The tables wait for the sitting (row 2h). It also shows whether:
  the comparison operators are written as symbols in every language
  (assumed: a language that writes them as words is read only in
  function form); copies keep the keywords translated (detection relies
  on them and on event names); `disabled` before a condition is the same
  word as before an action; names read in any case in other languages.
* The game string `{0} - {1}` (in `tests/cases/game_strings.ow`) is not
  in the catalog's list, so it can be written only in English.
* Settings are not translated either way.
* The language server, the playground and the other commands that read
  Workshop text (`simulate`, `explain`, `test`, `cost`) read English
  only; they can take `parse_workshop_in` when there is a reason.

Evidence: `C:\OverRust-durable\qual\locale-c3-2026-12-04\`.
