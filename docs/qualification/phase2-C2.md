# Qualification: writing in a text language (Phase II C2)

_2026-12-03, branch `p2/locale-write` from `phase2/main` `d782f98`._

## What it adds

* `overrust_catalog::locale::Lang`: what one text language calls every
  action, value, event, constant and keyword, indexed by catalog id.
  `Lang::english()` comes from the catalog; `Lang::from_table` reads a
  `locale_align` table and accepts it only whole: a missing, repeated or
  unknown key, or a number written other than `12345.678`, refuses it.
  An element the copy showed only as an operator (`infix: ...`) has no
  name.
* The emitter takes `EmitOptions::lang` and writes every keyword
  (`rule`, `event`, `variables`, `Global.`, `disabled`, ...), name,
  constant, event and event filter (team, slot or hero) through it.
  With no language it writes the same English literals as before.
* `overrust compile --workshop-language <en-US | table.tsv>`. What the
  language cannot write is E0520, and nothing is output: an element
  with no name, an event filter not in the table, and a `settings`
  block in a language other than English (settings names are not in
  the tables yet).
* The aligner now writes keyword keys by meaning (`k:variables`,
  `k:global`, `k:event`, `k:global_prefix`, `k:number`,
  `k:disabled_rule`, `k:disabled_action`, ...) instead of by position.
  `1-syntax.ow` gains a disabled action, from which `disabled` before an
  action is read.

## Checks

* `crates/overrust-compiler/tests/locale_write.rs`:
  * every `.ovr` in the repository compiles to the same text with
    `en-US` as with no language, infix and function form, and never
    raises E0520;
  * the seven probe pastes, read and written in a made-up language that
    writes every name `«English»`: no catalog name is written bare,
    every keyword is written from the table, and taking the marks off
    gives the English text back byte for byte;
  * the compiler writes a small program in that language and refuses
    one with a settings block (E0520, no output).
* `locale_probes.rs`: the English pastes aligned make a table that loads
  and agrees with the catalog on every name it has.
* `locale::tests`: English reads back from its own table; a gap, a
  decimal comma and an unknown key are refused.
* From the command line (`cli.txt`): `en-US`, and the table aligned from
  the English pastes, write `examples/hello.ovr` byte for byte as the
  default does (and so does `verify/arrays.ovr`, which has settings);
  the marked table translates it; a table missing `a:wait`, the code
  `de-DE`, and settings written with the marked table, even saved as
  `en-US.tsv`, are refused.
* **Against `d782f98`, 420 inputs** (`compare.txt`), in the default,
  `--goal speed`, `--verbose-syntax` and `--portable` modes: compiled
  output, exit codes and W06xx findings are identical.
* `cargo fmt --check` and `cargo clippy --workspace --all-targets
  --locked -- -D warnings` are clean (`clippy.log`). `cargo test
  --release --workspace --locked`: 79 suites, 776 passed, 0 failed,
  2 ignored (`workspace.log`). `cargo +1.88 check --workspace
  --all-targets --locked` is clean (`msrv.log`).

## Review

An independent review of `5c62871` found nothing critical or high and
eight medium and low points. Six were fixed in the second commit, and
everything above was run again on it:

* a table text may not be empty (but for the game string `Empty`), and
  only actions and values may be an operator form;
* whether a table is English is decided by its names, not its code, so
  a table saved as `en-US.tsv` cannot skip the settings check;
* a byte-order mark at the start of a table is ignored;
* the aligner takes the variables block's labels only when it has both
  (`global` and `player` are told apart by order), and the subroutines
  block only when every line is `<index>: <name>`;
* in English, event filters are written as they are, so English never
  raises E0520 for a filter the tables do not list.

Left as they are: the E0520 that a table with operator forms gives
under `--verbose-syntax` (correct; see Open), and the lookup of `If`,
`End` and the like by name once per statement when a language is set
(negligible, and nothing changes without one).

## Open

* Real tables: they wait for the sitting (row 2h). Until then the only
  built-in language is English.
* Settings: their names are not probed (the catalog does not list
  them), so a program with a `settings` block is written only in
  English.
* The pastes write every element by name, so the English copy names
  them all (no `infix:` entry). If the game copies some back only as
  operators (`Add` as `+`), those have no name in that language: in
  infix mode the emitter writes them as operators anyway, and a program
  that needs the name (function form, `^=` under `--portable`) is
  refused with E0520 rather than written half in English. The sitting
  shows whether this happens.
* The language server and the playground do not take a language yet.

Evidence: `C:\OverRust-durable\qual\locale-c2-2026-12-03\`.
