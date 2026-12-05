# Qualification: `custom_string` called directly (Phase II)

_2026-12-05, branch `p2/custom-string` from `phase2/main` `3064dfb`._

## What was wrong

`custom_string("a")` compiled to `Custom String(Custom String("a"))`: the
literal was lowered as a text before the call saw it. No Workshop parser
reads that, so a program calling `custom_string` itself could not be
pasted.

## What changes

* The call takes its first argument as written and builds one
  `Custom String` from it, filling `{0}`, `{1}` and `{2}` from the other
  arguments and splitting at the length limit as `format!` does.
* It keeps the game's brace rules, not `format!`'s: `{0}` to `{2}` are
  placeholders and every other brace is text, so
  `custom_string("{{0}} {}", 5)` shows `{5} {}`. docs/language.md says so.
* A first argument that is not a text written in place is E0451, as the
  game takes no other. A text given as the receiver is reported at the
  call.
* An argument no placeholder shows is E0435 ("argument never shown by the
  text"); a placeholder whose argument is missing is E0433.
* An argument that is not deterministic and is shown twice goes through
  a temporary, as in `format!`, so a random value is drawn once.

## Review

A reviewer agent read `a091529`. It found the double draw of an argument
shown twice, that unused arguments and missing ones were silently
accepted, and that a receiver text was reported at the wrong place. All
are fixed in `6e9b41b`, each with a test; `e4f6175` documents the brace
rules.

## Evidence

C:\OverRust-durable\qual\p2-custom-string-2026-12-05b (SHA256SUMS).
Base: `bin/overrust-s8h-bd2839c-s1.exe` (the compiler of `3064dfb`); new:
`bin/overrust-p2cs-e4f6175-s1.exe`. The run of `a091529` is kept in
`prev-a091529/`. The folder `p2-custom-string-2026-12-05` is void: its
branch was switched during the run.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 88 suites, 990 tests, all ok |
| `tests/custom_string_call.rs` | 6 ok: placeholders filled, a long text split, a text not written in place refused, unused and missing arguments reported, an argument shown twice evaluated once, a receiver text reported at the call |
| Compiled output, four modes, 427 inputs | 0 differ |
| Decompile, 108 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate with and without scripts | 0 differ |
| `overrust simulate` and cost, 427 inputs and the corpus | 0 differ |
| Behaviour and measure | 0 changed outputs |

No input of the corpus calls `custom_string` itself, so nothing else
moves: the change is shown by its own tests.
