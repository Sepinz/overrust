# Qualification: Phase II B2, `Option<Player>` (second part)

_2026-12-07, branch `p2/option-2` on `phase2/main` `ad40a6f`. Package B
item 2 of [docs/design/phase2.md](../design/phase2.md); the first part is
[phase2-B2.md](phase2-B2.md)._

## What is new

* `match` on an option, with `Some(x)` and `None` arms, as a statement or
  a value.
* `if let` as a value.
* `?` on an option. In a rule it stops the rule when there is no value;
  in a function or subroutine that returns an `Option` it returns `None`.
  It leaves only where Rust would reach it: in `c && o?`, `c || o?` or
  one arm of a value `if` or `match`, it runs only on the path that
  reaches it.
* E0496: `?` where it cannot leave. That covers a condition the game
  evaluates again (`while`, a rule condition, an `else if`), an argument
  the game keeps re-evaluating (HUD text and other live arguments), a
  closure, and a function that does not return an `Option`. A `?` in the
  body of a function called from a live argument is allowed; only a `?`
  in the argument itself is refused.

Syntax: `?` parses and prints, and the generated round trip covers it.

## Review

A rust-reviewer agent read the change three times.

| Round | Commit | Found | Outcome |
|---|---|---|---|
| 1 | `764623e` | HIGH: a `?` in an inlined function ran on every path inside `&&`, `\|\|` and value arms (its `Break` was taken for local-only work). HIGH: a subroutine called only through `?` got no context (`scan_calls_expr` did not descend into it). MEDIUM: `?` in a live argument and in an `else if` condition was not refused | fixed in `9b049ba`; the new behaviour checks fail on `764623e` (3 FAILs) |
| 2 | `9b049ba` | MEDIUM: a false E0496 for a `?` in the body of an inlined function called from a live argument | fixed in `5c9e45f` (the live-argument depth is saved at each inlined call), with tests |
| 3 | `5c9e45f` | Nothing above LOW; approved | see the limits below |

The generator also found a printer defect that the change exposed: a
leading `if` inside a method chain lost its parentheses. It was fixed
in `9b049ba`.

Limits:

* `create_hud_text` with a picked player is checked to compile, not run.
* A `?` two inlined calls deep inside a live argument is not tested.
* The printer writes `(..)?` with more parentheses than it needs; this is
  harmless.
* One E0496 is given per statement.

## Evidence

C:\OverRust-durable\qual\p2-option-2-2026-12-07e (SHA256SUMS).

* Base: `bin/overrust-p2main-ad40a6f-s1.exe`.
* New: `bin/overrust-p2op2-afbeb2b-s1.exe`.

Four earlier folders are void (`VOID.txt` in each):

| Folder | Why it is void |
|---|---|
| `07` | Stopped on purpose for the round 1 findings. |
| `07b` | Stopped on purpose for the round 2 finding. |
| `07c` | The long fuzz run failed on a constant-only enum written as a value. The base compiler wrote the same text, so the bug predates the branch. It was fixed on its own branch ([phase2-enum-values.md](phase2-enum-values.md)), merged as `ad40a6f`, and merged into this branch (`afbeb2b`). |
| `07d` | Stopped on purpose when a narrow fix for that bug was found incomplete. That fix was reverted here (`dd78ba7`). |

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 92 suites, 1017 tests, all ok |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| `tests/behaviour/option_match.ovr`, simulated in every optimisation mode | 19 checks ok |
| `tests/behaviour/option_try.ovr`, simulated in every optimisation mode | 17 checks ok |
| `tests/cases/option_match.err.ovr`, `option_try.err.ovr` | every refused form, with its code and help |
| Compiled output, four modes, 436 inputs | 0 differ |
| Decompile, 109 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate, with and without scripts | 0 differ |
| `overrust simulate` and cost, 436 inputs and the corpus | 0 differ |
| Behaviour and measure | 0 changed outputs |

No input of `phase2/main` uses `match` on an option, `if let` as a
value or `?`, so existing programs compile exactly as before.
