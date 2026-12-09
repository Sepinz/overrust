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

A program that does not use `#[each]` compiles as before. A `{name}`
placeholder is only read inside an item with `#[each]` (from the
attribute to its `;` or closing `}`), so `Zone_{radius}` elsewhere is
still a struct literal; the tests pin it.

## Evidence

Qualification `p2-each-2026-12-09` (`C:\OverRust-durable\qual`,
SHA256SUMS) at `1a2007c` (this branch with `phase2/main` `cc42ee8`
merged), against `phase2/main` `cc42ee8` (its compiler is that of
`65b39c4`; `BASE.txt`). Inputs: every `.ovr` of this tree and the OverPy
corpus.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 105 suites, 1177 passed, 0 failed |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| Compiled output, four modes, 460 inputs | 3 differ, all `#[each]` programs the base refuses: `behaviour/each.ovr`, `behaviour/each_patterns.ovr`, `cases/each.ovr` (and the error output of `each_copy.err.ovr`, `each_patterns.err.ovr`) |
| Decompile, 117 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate (with and without scripts) | 0 differ |
| Behaviour (`overrust test` on the behaviour programs) | 0 changed |
| `tests/behaviour/each.ovr` and `each_patterns.ovr` in every optimisation mode | pass (`tests/simulate.rs`) |
| `overrust test`, the files with tests, default and `--fidelity strict` | 18 of 18 the same |
| Size and work | nothing to compare: no program both builds compile changes |

Merging `phase2/main` (`1b70d18`) needed the copier to follow what B3 part
2 and B4 added: `if let` patterns, a variant's struct value and closure
types. Its review found that a name a pattern binds was copied as an
expression, so under `#[each(g: score | rank)]` the pattern
`State::Cooling(score)` captured the alternative `score` and the copy read
the pattern's value instead of the global (silently). Fixed in `1a2007c`:
pattern binders are checked like locals (E0346) and never replaced
(`tests/cases/each_patterns.err.ovr`); re-review approved.

Tests added: `crates/overrust-compiler/tests/each.rs` (21 tests:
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
