# Qualification: Phase II B2, `Option<Player>` (first part)

_2026-12-05, branch `p2/option` on `phase2/main` `56968cf`. Package B
item 2 of [docs/design/phase2.md](../design/phase2.md)._

## What is new

`Option<T>` is a `T` or nothing. `Some(p)` is the value `p` and `None` is
Null, so an option costs nothing at run time. An option is not what it
holds: using one as a player (an argument, a comparison, a player or
struct variable read or assigned through it) is an error with help on
how to take the value out.

* `if let Some(x) = e { .. } else { .. }`, `else if let`, and
  `let Some(x) = e else { .. };`, whose `else` must leave by `return`,
  `break` or `continue` (E0492).
* `.is_some()`, `.is_none()`, `.unwrap_or(d)`. `unwrap_or` reads the
  option before it evaluates `d`.
* `if let` and `let .. else` copy the value into a new local first, so
  the name keeps it whatever the body does to the option.
* Only `Option<Player>` is admitted (E0490). Null is equal to 0 and to
  False in the game, so `Option<Number>`, `Option<Bool>` and enums could
  not tell a held 0 from `None`. The other types wait on the sitting's
  Null readings (`verify/nulls.ow`, row U).
* No option may enter an array: `[Option<Player>]` as a type, an array
  literal holding one, or one given to an array function (`with`,
  `without`, `contains`, `index_of`) is E0490, until the game's handling
  of Null elements is measured. An untyped `None` is E0493, and `Some`
  takes exactly one argument (E0442).

Syntax: `Option<T>`, `if let`, `let .. else` parse and print (round trip),
and every pass over statements knows the two new forms.

## Review

A rust-reviewer agent read the change three times.

| Round | Commit | Found | Outcome |
|---|---|---|---|
| 1 | `80beb6a` | E0419 without help on struct variables; arrays of options and `Option<Any>`; `Some` argument count; blocks of a failed `if let` not lowered; `None` hiding `HudReevaluation::None` | fixed in `fc5bb5c` |
| 2 | `fc5bb5c` | HIGH: an array literal could hold options, and `[who, None]` became an `[Any]` a `[Player]` accepts, letting a Null into it. MEDIUM: `Some` ignored the expected type (an untyped value was refused); `unwrap_or` read the option after a default that changes it. LOW: no help on assignment through an option | fixed in `a2e6636` with tests; the `unwrap_or` order check fails on `fc5bb5c`, the untyped `Some` was refused there |
| 3 | `a2e6636` | MEDIUM: `with`, `without`, `append_to_array`, `contains`, `index_of` still took an option (confirmed by compiling) | fixed in `63ab32b`; `format!` and `custom_string` still print an option |

Left as limits, documented in docs/language.md: `if let` is a statement,
not a value (E0462); a `match` whose arms all return is not seen to
leave (E0492); an array typed `[Any]` holds whatever it is given, Null
included. Not changed: inside a condition, `unwrap_or` reads its receiver
twice, which repeats an inlined call (work, not a wrong value), and
E0491 names two different problems.

## Evidence

C:\OverRust-durable\qual\p2-option-2026-12-05d (SHA256SUMS). Base:
`bin/overrust-p2main-56968cf-s1.exe` (the compiler of `56968cf`); new:
`bin/overrust-p2op-63ab32b-s1.exe`. Folders `05`, `05b` and `05c` are
void (`VOID.txt` in each): a formatting failure and a test disturbed by
a concurrent run, then two runs stopped on purpose when a review found
defects.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 89 suites, 996 tests, all ok |
| `tests/behaviour/option.ovr`, simulated in every optimisation mode | 21 checks ok: `if let`, `else if let`, `let .. else` with `return`, `continue` and `break`, the three methods, the copy, `None` in a branch, subroutines in the arms, a player variable, `unwrap_or` order, `Some` of an untyped value |
| `tests/cases/option.err.ovr` | every refused form, with its code and help |
| Compiled output, four modes, 427 inputs | 0 differ |
| Decompile, 108 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate with and without scripts | 0 differ |
| `overrust simulate` and cost, 427 inputs and the corpus | 0 differ |
| Behaviour and measure | 0 changed outputs |

The inputs are those of `phase2/main`, none of which uses an option, so
existing programs compile exactly as before; the feature is shown by its
own tests.
