# Qualification: Phase II B5, `#[each]` expansion

_2026-12-08, branch `p2/each` on `phase2/main` `d3f8383`. Package B
item 5 of [docs/design/phase2.md](../design/phase2.md)._

## What is new

`#[each(team: Team1 | Team2)]` on a `rule`, a `global` or `player`
variable, a `fn` or a `const` writes one copy per alternative. The
section "Expansion with `#[each]`" of docs/language.md is the reference;
in short:

* In a copy, the name `team` is the alternative, and `{team}` in an
  identifier (`score_{team}`) or a rule's title is its text. A
  placeholder in an identifier follows `_` (or another placeholder), so
  `Zone{radius}` is still a struct literal.
* Alternatives are numbers, strings, booleans, names and paths
  (`Team::Team1`, `Hero::Ana`, a `const`) and arithmetic on those.
* Several parameters, or stacked `#[each]` attributes (the same thing),
  make the product, the first parameter changing slowest, up to 64
  copies.
* A rule title without `{param}` gets ` [Team1, 0]` appended, and an
  unnamed rule's `file.ovr:12` becomes `file.ovr:12 [Team1]`. A variable,
  function or constant must write the placeholder in its name.
* Errors E0340 (unknown parameter), E0341 (no alternatives), E0342
  (duplicate name), E0343 (placeholder outside `#[each]`), E0344
  (non-constant alternative), E0345 (more than 64 copies), E0346
  (malformed). All are in docs/diagnostics.md and `--explain`.
* A diagnostic inside a copy points at the text as written and has the
  note `in the copy made with team = Team1`. Copies with the same error
  show it once, for the first copy.
* Debug information and the Workshop text use the expanded names.

The expansion is on the syntax tree, right after each file is parsed
(`overrust-syntax/src/expand.rs`), so the lowering sees ordinary items.
The language server reads the expanded tree: hover and go-to-definition
on the text as written work, and show the first copy.

A program that does not use `#[each]` compiles as before: the only change
that can reach one is an identifier written `name_{word}` (an identifier
ending in `_` followed by a braced word with no space), which was not a
single token before.

## Evidence

_To fill in by Session 1: folder, base and new binaries, and the numbers
below._

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | PENDING (Session 1) |
| Release workspace suite | PENDING (Session 1) |
| Compiled output of the 92 programs of `tests/cases`, `tests/behaviour`, `examples` and `verify` that do not use `#[each]`, base `d3f8383` and new, default options | 0 differ (checked by the author with the debug binaries) |
| Four modes over the corpus, decompile, OverPy corpus | PENDING (Session 1) |
| `tests/behaviour/each.ovr`, simulated in every optimisation mode | PENDING (Session 1) |
| Differential generators at 2,000 programs | PENDING (Session 1) |

Tests added: `crates/overrust-compiler/tests/each.rs` (14 tests:
expansion of each item kind, cross-references, the product, stacked
attributes, titles and names, every error, the limit, spans and notes,
debug info, the formatter, and `examples/hello.ovr` and `streaks.ovr`
pinned to what the base compiler wrote), `tests/cases/each.ovr` and
`each.ow`, `each.err.ovr` and `each_copy.err.ovr` (golden), and
`tests/behaviour/each.ovr` (14 checks).

## Left, and open

* `#[each]` on methods, structs and enums is E0346. `{param}` in a string
  inside a body is not replaced (a body can use the parameter as a value).
* The language server's hover on a name inside a copy shows the first
  copy; references to `score_{team}` lead to the declaration written
  once. No new server feature was built.
* Parse-time errors of the attribute (a missing `:`) are the parser's
  ordinary E01xx errors.
