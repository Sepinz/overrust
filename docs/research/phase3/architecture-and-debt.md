# Phase III survey: architecture and technical debt

_2026-12-12, read-only survey of v1.0.0-rc.4 (`b28c11e`). "Measured" means
counted with grep/awk/wc; the ranking at the end is judgement._

## Crate map (measured)

| Crate | Lines (incl. tests) | Files |
|---|---|---|
| compiler | 78,265 | 173 |
| workshop | 30,599 | 57 |
| cli | 11,974 | 32 |
| debug | 8,690 | 16 |
| syntax | 8,119 | 13 |
| lsp | 6,941 | 18 |
| catalog | 5,347 | 12 |
| pkg | 5,295 | 16 |

`compiler/src/lower` 19.9k, `compiler/src/overpy` 14.9k, `compiler/tests`
26.7k, `workshop/src/sim` 20.6k. No external dependencies (D1 holds).

Dependencies: syntax and pkg depend on nothing; catalog → syntax;
workshop → catalog, syntax; compiler → syntax, catalog, workshop;
lsp → syntax, compiler, catalog; debug → syntax, catalog, workshop,
compiler, **lsp** (only for JSON and framing, `debug/src/dap.rs:15-16`);
cli → all.

Largest files: `debug/src/engine.rs` 2902, `compiler/src/lower/mod.rs` 2817,
`workshop/src/sim/mod.rs` 2702, `workshop/src/parse.rs` 2547,
`syntax/src/parser.rs` 2398, `lower/call.rs` 2241, `lower/structs.rs` 2085,
`compiler/tests/differential.rs` 1992.

`docs/ARCHITECTURE.md` is partly stale (last changed 2026-12-08): its
dependency table misses lsp→compiler and debug→lsp; D12 says four
experimental flags (there are 14); D24 contradicts itself on caching;
nothing on std, packages, MCP, server-load passes, generics, payload enums
or recursion spilling.

## Pipeline and coupling

`compile()` is one 167-line function (`compiler/src/lib.rs:384-550`):
parse → lower (with test) → optimise + substitute → allocate → fit within
limits / nest out / verify → analysis → split long numbers → count → emit.

- **The `Lowerer` is a god object**: ~240 lines of fields
  (`lower/mod.rs:204`), extended in 20 files. Name resolution, type checking,
  inlining and lowering are one pass with no typed intermediate tree. The LSP
  index is a side effect of lowering; `analyze()` lowers again for names;
  the debugger reads `Lowered` internals.
- **A new AST node ripples widely**: match sites per file include
  `print.rs` 90, `expand.rs` 85, `lower/effects.rs` 85, `lower/scan.rs` 71,
  `lower/stmt.rs` 61, `parser.rs` 54, `decompile.rs` 53, plus ~15 more.
- **The simulator and the optimiser share assumptions** (`sim/churn.rs`,
  `sim/reeval.rs` vs `serverload/churn.rs`, `reeval.rs`, A24/A25): a wrong
  belief passes the differential tests; only in-game checks catch it. The
  optimiser also runs the simulator for profiling.

Duplication: two JSON writers (`cli/src/json.rs`, `lsp/src/json.rs`); six
hand-written parsers (language, Workshop, OverPy, TOML, JSON, debugger
expressions); MCP tool schemas written by hand (`cli/src/mcp/tools.rs:704`,
270-line `list`) repeating `help.rs` and `args.rs`; the LSP and the CLI build
compile options separately (`lsp/server.rs:848` vs `cli/main.rs` five
places).

## Debt (measured)

- 51 `.rs` files over 800 lines (45 in `src/`); 35 functions ≥150 lines, the
  largest `cli/args.rs:233 parse_args` (435), `lower/call.rs:1251
  user_call_val` (392), `debug/engine.rs:1700 variables` (289),
  `mcp/tools.rs:704 list` (270), `opt.rs:313 simplify` (253).
- TODO/FIXME/HACK: 0 real. `unwrap()` outside tests: compiler 11, pkg 7,
  catalog 1. `panic!`/`unreachable!`: compiler 23 (invariants), catalog 3 (by
  design). `#[allow]`: 19, local.
- Never-promoted flags: `global-rules` (a no-op kept as a flag), `const-tables`,
  `no-churn`, `packed-structs`, `outline`, `condition-order`, `f32-fold`,
  `operand-order`, `event-filter`, `reevaluation`, `inspector-off`. Promoted
  ones keep their flag for compatibility.
- CI (`ci.yml:4-6`) runs on pushes to main and on PRs only.

## Tests (measured)

`#[test]` counts, src / tests: compiler 284 / 555 (93 files), workshop 246 /
0, cli 147 / 47, pkg 62 / 7, lsp 14 / 64, debug 4 / 62, syntax 56 / 5,
catalog 37 / 0.

Generator-driven suites sized by environment variables: `differential.rs`
(`DIFFERENTIAL_PROGRAMS`, default 16), `robustness.rs` (`FUZZ_ITERS`, 3,000),
`structs_differential`, `payload_differential`, `loop_builtins_typed`,
`conditions`, `eval_order`, `accounting_neutral`, `debug_neutral`,
`serverload_patterns`, `fold_semantics`, `fold_exact`,
`debug/tests/model_values.rs`. Six measurement tests are `#[ignore]`.

Helpers: `tests/common/mod.rs` is used by 6 of 93 files; `fn root` is
defined 16 times, `fn compile` 13, `fn programs` 12; a hand-rolled RNG is
copied into ~10 files.

## Extension points

- **New std module: easy** — `std/<m>.ovr`, one line in `MODULES`
  (`stdlib.rs:11`), a required `std/tests/<m>.ovr`, regenerate `docs/std.md`.
  The editor cannot go to definition inside std (`lsp/features.rs:176`).
  Every function is inlined at each call site (D7).
- **New language feature: hard** — AST, parser, printer, `expand.rs`, the
  Lowerer, effects/scan, decompiler, LSP, grammar, goldens, usually a new
  generator.
- **New LSP feature: easy** — dispatch arm, capability, debounce list.
- **New catalog action: medium** — the definition plus names in all 14 locale
  tables, accepted whole (`catalog/locale.rs:7`), so an in-game names probe.

## Ranked debt for Phase III (judgement)

1. Every function is inlined; no shared library code. Element cost grows with
   call sites, against the libraries goal.
2. The Lowerer god object with no typed intermediate tree.
3. Stale ARCHITECTURE.md.
4. New catalog actions need names in 14 languages.
5. Simulator and optimiser share assumptions (risk if passes are promoted).
6. Scattered test helpers.
7. JSON duplicated and living in the lsp crate (forces debug→lsp).
8. Monolithic CLI argument parsing and hand-written MCP schemas.
9. Lingering experimental flags, including a no-op.
10. CI does not run on pushes to phase branches; generator tests run at small
    defaults.

Surprises: no TODO markers in ~155k lines; no external crates despite an LSP,
DAP, MCP server, Git fetching, SHA-256 and TOML; the OverPy front end lives
inside the compiler crate; the workshop crate has no `tests/` directory.
