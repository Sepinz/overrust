# Qualification: locale probe pastes (Phase II C1)

_2026-12-03, branch `p2/locale` from `phase2/main` `f144b28`._

## What it adds

* `overrust_catalog::probe`: `locale_probes()` writes seven Workshop
  pastes holding every action, value, event and enum constant of the
  catalog, one per rule, named by what it holds (`a:wait`,
  `v:event_player`, `c:Hero:Ana`, `ev:ongoing_global`, `k:*` for the
  keywords). Rule names are not translated, so a copy taken out of a
  client in another text language is aligned by rule name.
* `probe::align` reads such a copy back without assuming any keyword:
  a brace tree, sections by order, statements ending at `;`, an
  optional quoted comment. Assignments the game writes infix and
  operator values are kept as `infix: <statement>`.
* `verify/locale/1-syntax.ow` to `7-extension-constants.ow` and a README
  with the steps for the sitting. Rebuilt with the `locale_probe`
  example; a copy becomes `catalog/locales/<lang>.tsv` with the
  `locale_align` example.

No compiler code changes: `overrust-catalog` gains a module, and the
compiler only gains a test file. Compiled output cannot move.

## Checks

* `crates/overrust-compiler/tests/locale_probes.rs`, 6 tests: the pastes
  on disk are what the generator writes; each parses without errors and
  all of them together stay under the element limit (about 6,000
  elements, 1,157 rules); every catalog element has exactly one rule;
  reading the English pastes back gives every catalog name; assignments
  written infix still read; a copy with every keyword translated reads
  by rule name.
* `locale_align` on the seven English pastes joined: 1,293 keys, no
  problems.
* `cargo fmt --check` and `cargo clippy --workspace --all-targets
  --locked -- -D warnings` are clean (`clippy.log`). `cargo test
  --release --workspace --locked`: 78 suites, 767 passed, 0 failed,
  2 ignored (`workspace.log`). `cargo +1.88 check --workspace
  --all-targets --locked` is clean (`msrv.log`).

## Open until the sitting

* Whether the game accepts the event values (`5-event-values.ow`) in
  `Ongoing - Global`, and the `settings { extensions { ... } }` block in
  `7-extension-constants.ow`. Each paste stands alone, so a refusal
  costs only that file.
* How the game writes a copy back (assignments, numbers, spacing): the
  English copy `observed/en-US.txt` shows it, and the aligner already
  takes both forms of an assignment.
* Settings keys and `Texture` names are not in the pastes: the catalog
  does not list them yet.

Evidence: `C:\OverRust-durable\qual\locale-c1-2026-12-03\`.
