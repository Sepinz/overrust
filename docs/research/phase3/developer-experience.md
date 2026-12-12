# Phase III survey: developer experience

_2026-12-12, survey of v1.0.0-rc.4. The rc.4 binary was run on deliberate
errors, a scaffolded package, the examples, the debugger, decompile and
migrate. Installers, the VS Code extension and the site were not exercised
in this survey (they were checked at release). The comparison with other tools
is from public knowledge only; no competitor source was read._

## Where OverRust already leads

1. **Test runner, debugger and simulator.** `overrust new` + `overrust test`
   passes in 35 ms; `#[test(players: 2, seed: 7, seconds: 30)]`; JUnit/JSON
   output; VS Code Test Explorer with Run and Debug. `overrust debug` has
   source breakpoints (moved to the next line with code), reverse stepping,
   watchpoints, conditional breakpoints and logpoints; F5 works with no
   `launch.json`. Other Workshop tools offer "paste and watch the Inspector".
2. **Diagnostics with stable codes.** Examples: E0451 argument type mismatch
   naming the parameter; E0541 naming the missing trait impl and offering
   one; "did you mean `small_message`?"; E0501 element limit (44,800 >
   32,768) pointing at `overrust stats`; `--explain`, `check --fix`,
   `analyze` hazards with confidence.
3. **Speed and one binary.** `check` on 800 rules: 54 ms. The language server
   is the same binary.
4. **Language server breadth** (`crates/overrust-lsp/src/server.rs:671-693`):
   hover, definition, references, rename, completion, signature help,
   formatting, symbols, inlay hints (per-line element cost), folding,
   call hierarchy, code lens, semantic tokens, code actions.
5. **Interop.** `compile file.opy`, `migrate`, `decompile` in 15 languages,
   browser playground with Test/Simulate/Analyze, `overrust mcp`.
6. **Honest simulator.** Runs list the unmeasured behaviour they relied on;
   `--fidelity strict` can fail on it.

## Friction, ranked

1. **The extension is not on the VS Code Marketplace or Open VSX.** Users
   download a per-platform `.vsix`; nothing publishes it. OverPy and OSTW
   install in one click. The biggest first-hour gap.
2. **Names differ from the Workshop's, and the docs say they don't.**
   `getting-started.md:85` says Workshop names become snake_case; in practice
   `sine_from_degrees` is `sin_deg` and `teleport_player` suggests
   `event_player`. There is no lookup from Workshop or OverPy names.
3. **The first-hour path skips `overrust new`.** Getting started has ~7
   manual steps (save, compile `-o`, open, copy, paste). No `--copy`, no
   watch mode. The `new` template writes `overrust = "0.7"`
   (`crates/overrust-pkg/src/manifest.rs:524`) and no `settings`,
   `.gitignore` or README.
4. **No whole-mode tutorial; few examples.** Examples are 19, 98 and 55
   lines; the site offers hello, streaks and koth. The language guide is a
   reference.
5. **Website gaps.** The menu (`site/build.mjs:55-92`) omits `std.md`,
   `packages.md`, `optimisation.md` and `fidelity.md` (which every test run
   points to) but publishes the concluded `ROADMAP.md` ("after v0.1.0").
   `std.md` has no per-function examples.
6. **Long in-game loop.** Compile, copy, lobby settings, paste, start, play,
   back to lobby, paste again. Source maps exist but nothing maps Inspector
   output or in-game errors back to source; `compile --test` asserts are not
   documented as an author workflow.
7. **Output rough edges.** Bare `rests on ` in `overrust test`; 800 copies
   of one error are not grouped; E0501 does not name the heaviest rules;
   `migrate` output is not formatted; `decompile` types everything `Any`.
8. **Editor polish.** Grammar lacks `trait`, `where`, `subroutine`; `Option`,
   `Some`, `None` get the generic colour
   (`syntaxes/overrust.tmLanguage.json:135`). Only 10 snippets. `Ctrl+Shift+B`
   overrides Run Build Task. `.opy` files get diagnostics only.
9. **Playground editor is a textarea** (`site/src/editor.js`) without
   completion; the language server could run in WASM.
10. **Language gaps felt by authors.** `settings {}` is copied raw (no typed
    lobby/hero settings); `Option` only of `Player`; rules over 98 KB not
    checked.

## Against the alternatives

| | OverRust clearly better | OverRust worse |
|---|---|---|
| In-game editor | types, limits before pasting, tests, debugger, version control | instant loop, nothing to install, names match the wiki |
| OverPy | speed, diagnostics, tests, debugger, packages; builds `.opy` | Marketplace extension, community, closer names, many published projects |
| OSTW | one binary vs .NET; simulator and tests; rename, call hierarchy | Marketplace extension, mature typed language with classes, community code |
| workshop.codes | correctness tooling | discovery and sharing: no gallery or publish path |

## Quick wins (days)

`compile --copy`, `overrust watch`; fix the `new` template version; lead
getting-started with `overrust new`; accept Workshop/OverPy names as aliases
in E0443; fix `rests on`, group repeated diagnostics; add std, packages,
fidelity, optimisation to the site menu and retire stale pages; grammar and
snippet updates; more playground examples.

## Large investments

1. Publish the extension to the Marketplace and Open VSX.
2. A whole-mode tutorial and a gallery of 5–10 real-size modes.
3. Map in-game output back to source (debug builds with tags, Inspector log
   to source lines).
4. A generated std API reference with examples, on the site and in hover.
5. The language server in the playground (WASM).
6. Typed, checked `settings`.
