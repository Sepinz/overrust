# Qualification: Phase II B1, typed handles

_2026-12-04, branch `p2/typed-handles`, against phase2/main dad89de.
Package B item 1 of [docs/design/phase2.md](../design/phase2.md). Rebased before merging onto
1fd1f81, which adds only a simulator unit test and docs (S2's f32 audit)._

## What is new

Handles were already distinct types in the compiler (a text id could not
be passed where an entity was destroyed), but only `EntityId` and
`TextId` could be named in source, and the health pool had no type:
`Last Created Health Pool` returned `Any` and `Remove Health Pool From
Player` took `Any`, so an entity or a number passed there compiled.

* Every handle type can be written: `EntityId`, `TextId`, `DamageModId`,
  `HealModId`, `DamageOverTimeId` (also `DotId`), `HealOverTimeId` (also
  `HotId`) and the new `HealthPoolId`. Messages use the long names.
* `last_created_health_pool()` is a `HealthPoolId` and
  `remove_health_pool_from_player` takes one (catalog).
* An unknown type name close to a handle name gets a suggestion.

## Compatibility

A program that keeps a health pool in a global initialised to a number
(`global pool = 0;`), or compares one with a number, no longer compiles
(E0313, E0416). Entity and text ids already behaved so. No program in the
repository, the benchmarks or the OverPy corpus does it (the compare
below): OverPy's output and `migrate` keep handles in untyped variables,
which stay `Any`. The CHANGELOG and docs/language.md give the fix
(`global pool: HealthPoolId;`, compare with `null`).

A cast is not checked (`3 as EntityId` compiles), as for every type; the
language reference says so.

## Evidence

C:\OverRust-durable\qual\b1-handles-2026-12-04 (SHA256SUMS). Base:
`bin/overrust-s2pv-21158be-s1.exe` (phase2/main dad89de's tree). The run
of 1092eb3, before the review fixes, is in `prev-1092eb3/`; it was clean
too.

| Check | Result |
|---|---|
| Compiled output, four modes, OverRust inputs | identical except the new `tests/cases/handles.ovr`, which the base refuses (unknown types) |
| Decompile of every `.ow` | identical |
| OverPy corpus, 121 programs, compile and migrate, with and without scripts and hooks | identical |
| `overrust simulate` and `overrust cost` | identical except the two new cases |
| Golden `handles.ovr`: every handle name, the aliases as parameters, `null`, arrays, an untyped global holding a pool | compiles |
| Golden `handles.err.ovr`: each pair of handles that must not mix, a number, `+`, comparisons, a global initialised to `0`, arrays, a misspelt name | 14 errors |
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite (47aa7c8) | 87 suites, 902 tests, all ok |

## Review

A rust-reviewer agent found no critical issue. Fixed: the change for a
global initialised to a number is documented (HIGH: a behaviour change
for such programs; none exist in the corpus), this note existed only as
a link, the docs overstated `as Any` as the only escape (casts are
unchecked), handle names had no "did you mean", and test gaps (arrays,
an untyped global, `DamageModId` against `HealModId`, the aliases as
parameter types). Not changed: messages print `DotId` as
`DamageOverTimeId` (documented).
