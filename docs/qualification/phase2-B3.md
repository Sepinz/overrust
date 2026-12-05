# Qualification: Phase II B3, exhaustive `match` (first part)

_2026-12-05, branch `p2/exhaustive` on `phase2/main` `a6a4c85`. Package
B item 3 of [docs/design/phase2.md](../design/phase2.md)._

## What is new

* A `match` used as a value needs no `_` arm when its arms name every
  variant of a user enum, or both `true` and `false`:
  `match phase { Phase::Lobby => 1, Phase::Playing | Phase::Ended => 2 }`
  compiles to `(Global.phase == 0) ? 1 : 2`. The last arm is taken
  without a test of its own, so a value that is none of the variants
  (`7 as Phase`) takes it; docs/language.md says so.
* E0489 lists the cases left out: "add arms for `Phase::Playing`,
  `Phase::Ended`, or `_ => value` as the last arm". Numbers, strings,
  catalog enums and arrays still need `_`.
* A function, inline or `#[subroutine]`, may end with a `match` whose
  arms are each one expression; its value is the result, as with
  `if .. else`. On `phase2/main` this was refused even with `_` (E0462).
  A function returning a struct cannot yet; its E0462 says to end it with
  `if .. else` instead.

Only programs that were refused before compile differently: a `match`
without `_` was E0489, and a function ending with a `match` was E0462.

## Review

A rust-reviewer agent read `8fd05f2` and found nothing critical or high.

* MEDIUM: an out-of-range value takes the last arm. Kept, as Rust's
  model has no such value; documented (it already was).
* LOW: a struct-returning function ending with a `match` got a
  misleading E0462. It now has help; the first wording suggested
  `return value;` in each arm, which was checked and does not compile
  for an inline function, so the help names `if .. else`, which does.
* LOW: tests for a one-variant enum, an arm after every case is named,
  and a function ending with a `match` called in a closure. Added.
* LOW, kept: coverage is by value, so two variants numbered alike count
  as one (correct at run time; E0489 may list fewer cases); a `match`
  ending a function refuses a subroutine call in an arm (E0466) where a
  tail `if` does not.

Fixed in `80af999`. Round 1's run, of `8fd05f2`, was stopped in its test
stage for these fixes and is void.

## Evidence

C:\OverRust-durable\qual\p2-exhaustive-2026-12-05b (SHA256SUMS). Base:
`bin/overrust-p2main-a6a4c85-s1.exe` (the compiler of `a6a4c85`); new:
`bin/overrust-p2ex-80af999-s1.exe`.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 90 suites, 997 tests, all ok |
| `tests/behaviour/match_exhaustive.ovr`, simulated in every optimisation mode | 17 checks ok: every variant of an enum, variants numbered by hand and in another order, or-patterns, a constant pattern, `true`/`false` in either order, a one-variant enum, an arm after full coverage, a closure, a subroutine and an inline function ending with a `match` (with and without `_`) |
| `tests/cases/match_exhaustive.err.ovr` | cases left out (enum, `Bool`, a function's tail), no finite set of cases, a struct-returning function |
| Compiled output, four modes, 430 inputs | 0 differ |
| Decompile, 109 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate with and without scripts | 0 differ |
| `overrust simulate` and cost, 430 inputs and the corpus | 0 differ |
| Behaviour and measure | 0 changed outputs |

## Left

Enums with payloads (the rest of B3), and a warning for a `match`
statement on an enum that leaves cases out without `_`.
