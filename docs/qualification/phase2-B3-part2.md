# Qualification: Phase II B3, enums with payloads (second part)

_2026-12-08, branch `p2/payload-enums` on `phase2/main` `6bcd832`. Package
B item 3 of [docs/design/phase2.md](../design/phase2.md); the first part is
[phase2-B3.md](phase2-B3.md)._

## What is new

* **Enums with payloads.** A variant may carry fields, unnamed
  (`Cooldown(Number)`) or named (`Chasing { target: Player }`):

  ```rust
  enum State { Idle, Chasing { target: Player }, Cooldown(Number) }
  ```

  * Built with `State::Idle`, `State::Cooldown(5)` and
    `State::Chasing { target: p }`; fields are evaluated in the order
    written.
  * Taken apart by `match` (statement or value) and `if let` (statement
    or value, with `else` and `else if let`). Patterns are
    `State::Idle`, `State::Cooldown(t)`, `State::Chasing { target }`,
    `State::Chasing { target: who }`, `_` for a field not wanted and `..`
    for fields left out. The names are copies taken when the arm starts.
  * `==` and `!=` against a variant that carries nothing
    (`state == State::Idle`), which tests the tag.
  * Stored in globals, player variables, locals, struct fields, fields
    of other enums' variants, parameters and results of functions and
    subroutines, and arrays; `impl State { .. }` adds methods.
* **W0111.** A `match` statement that names some cases of an enum, a
  `Bool` or an option, and has no `_` arm, warns and lists the cases left
  out.
* Syntax: variants with fields, `Enum::Variant { .. }` values and
  patterns, `if let <pattern> = value`. The formatter keeps all of them.

Programs that use neither feature compile to the same bytes: the golden
files did not change, and a test adds an unused enum with payloads to a
program and compares the output.

## Design

[docs/language.md](../language.md#enums-with-payloads) is the user-facing
description. How it is stored:

* An enum with payloads is a struct to the compiler. Its leaves are a
  tag (leaf 0, the variant's number; `= n` is honoured) and *slots*.
  Everything that already holds a struct (variables, locals, fields,
  parameters, results, arrays as one array per leaf, packed variables)
  holds it with no enum-specific code; `--experimental packed-structs`
  packs an enum variable like any other.
* **Slot sharing.** The fields of a variant, flattened to leaves, take
  the first slot of their exact type that no other leaf of the variant
  has taken; the slots are the union over the variants. `Chasing {
  target: Player }` and `Cooldown(Number)` need a player slot and a
  number slot: `state_tag`, `state_s0`, `state_s1`. A variant with two
  numbers beside one with a number and a player needs two number slots
  and one player slot. Types are shared only when equal (a `Bool` does
  not share a `Number` slot).
* **Writes.** A value built in an assignment writes the tag and its own
  fields only; the slots the variant does not use keep what they held,
  and no pattern reads them (a packed variable is written whole, with zeros there). A value built in a `let`, an argument or a
  comparison fills them with 0 or Null, which costs nothing for a
  constant that is never written. A variable without an initialiser is
  all zeros: tag 0.
* **Arms.** `match` is a chain of tests of the tag; the fields an arm
  binds are read into locals at the start of the arm, so the arm may
  assign the enum without changing them. A name the arm never uses is
  not copied (it is bound to nothing, so W0108 says it is never read, as
  for any unused variable: write `target: _` or `..`). When every variant is named the last arm is taken without
  a test, as for a payload-less enum in a value `match`. The scrutinee
  is read once into locals if it does not keep its value (a call, a
  random pick, an element chosen by a changing index).

## Refused

| Code | What |
|---|---|
| E0497 | a variant holds the enum itself, directly or through a struct or enum |
| E0498 | `==` or `!=` between two values, or against a variant that has fields; `==`, `!=`, `contains` and `index_of` on a struct or array that holds a payload enum (stale slots would be compared) |
| E0499 | a variant written without its fields, with the wrong shape or count, or a pattern that leaves fields out without `..`, binds a non-name, or joins variants that bind names |
| E0420 | reading a variant's field as `state.target` (use a pattern); no such field in a variant |
| E0335 | an array of structs as a variant's field; an `if let` or `match` that produces an enum value (as for structs) |
| E0462 | a function returning an enum that ends with a `match` (as for structs) |

Not done: a `match` or `if let` that produces an enum value, so
`state = match state { .. }` is written with an assignment in each arm;
`let` patterns (`let State::Cooldown(t) = s else { .. }`); patterns
inside patterns (`State::Wrapped(State::Idle)`); comparing two values
with `==`; an `if let` enum pattern as the tail value of a function
(use `match`, or assign in the branches).

## What the debugger needs

For Session 2. Debug info records a payload enum as a plain struct whose
fields are `tag`, `s0`, `s1`, ..., so a debugger shows stale slots as
fields. It needs, per enum type: the variants (name, tag value) and, per
variant, its fields with their slot indices and types. It would then show
`State::Cooldown(5)` by the tag and print only that variant's fields. The
compiler has this as `StructDef::variants` (`VariantDef`, `VarField::slots`
in `lower/payload.rs`); it is not yet in the debug-info format.

## Evidence

Session 1, 2026-12-08, at `edf0601` against `phase2/main` `6bcd832`:
C:\OverRust-durable\qual\p2-payload-enums-2026-12-08c (SHA256SUMS).
Base `bin/overrust-p2main-6bcd832-s1.exe`, new `bin/overrust-p2pe-edf0601-s1.exe`.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 98 suites, 1,073 tests, all ok |
| `tests/behaviour/payload_enums.ovr`, simulated in every optimisation mode and packed | 68 checks, ok |
| `tests/cases/payload_enums.ovr` and `.err.ovr` | goldens |
| `tests/payload_enums.rs`, `tests/match_warning.rs` | layout, writes, copies, refusals and their codes, malformed input, W0111, unchanged output |
| `tests/payload_differential.rs`: random programs against a model of Rust, every mode, with a wait | 40 programs by default (150 run once, 0 wrong) |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| Compiled output, four modes, 440 inputs | 0 differ |
| Decompile, 109 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate, with and without scripts | 0 differ |
| `overrust simulate` and cost, 440 inputs and the corpus | 0 differ in output; cost differs only for `tests/behaviour/option_match.ovr` (its new W0111) |
| Behaviour and measure | 0 changed outputs |
| `overrust test`, the 8 files with tests, default and `--fidelity strict` | 16 of 16 the same |
| W0111 in the repository's own files | one: `tests/behaviour/option_match.ovr:91`, a deliberate `Some`-only match |

The element and variable cost of a payload enum against a hand-written tag
and slots was not measured; the layout is the same (a tag and shared slots).

Qualifications `p2-payload-enums-2026-12-08` and `-08b` are void
(`VOID.txt`): the first was stopped on review round 1, the second failed the
200000-iteration fuzz (a panic on a malformed variant, fixed in `edf0601`).

## Review

A rust-reviewer agent read each round.

| Round | Commit | Found | Outcome |
|---|---|---|---|
| 1 | `e01beb1` | BLOCK: struct `==`/`!=` and `contains`/`index_of` compared stale slots of other variants; a silent drop on a leaf-count mismatch; tests weaker than claimed | `e1d0263`: those comparisons are refused (E0498); a mismatch is an error; more tests |
| 2 | `e1d0263` | no remaining stale read; MEDIUM: a spurious internal error after a real type error | left (noise on programs that already fail) |
| fuzz | `e1d0263` | panics at `payload.rs:1097` and `:656` on malformed input | `edf0601`: checked leaf counts and paths, regression tests |

Left open, LOW: `contains`/`index_of` of a payload-less variant on an array of
payload enums is refused, though a tag-only test would be sound; the
debugger shows a payload enum as its tag and slots until Session 2 adds the
variant map.
