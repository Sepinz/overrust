# Qualification: Phase II D2, the readings for the sitting

_2026-12-04, branch `p2/d2-render`, against phase2/main 3b2a67c.
Package D item 2 of [docs/design/phase2.md](../design/phase2.md)._

## What is new

D2 (`debug()`, `arrayToString`, `buttonToString`) waits on the game:
OverPy's output for them (read as a black box,
`C:\OverRust-durable\qual\overpy-d2-2026-12-04\probes`) relies on
behaviour nobody has measured. This branch adds the paste that measures
it, `verify/render.ow` (from `verify/render.ovr`), as row 2k of the
sitting. Its 22 rows show, between `<` and `>`, how the game writes
arrays, vectors, Null, players and input bindings into a Custom String,
and what `Count Of`, `First Of`, `Value In Array`, `And`, `Or`,
`If-Then-Else`, `String Split`, `String Replace`, `String Slice` and
`Mapped Array` do with values they were not made for. Nothing passes or
fails. The compiler is unchanged: the three stay refused (E0971).

## Review

Two rounds by a reviewer agent, against OverPy's probe output (not its
source). The first found half of the behaviours missing (`And` and `Or`
as values, `String Split` on `First Of(Up)`, `First Of(Null)` and
`Empty Array`, `String Replace` by `Empty Array`, reads past the end,
nested Custom Strings, `Mapped Array` of a text, bindings evaluated in
the viewer's HUD) and three wrong claims in the README; all were fixed.
The second found that the rows would not fit on one side of the screen
(now left, right and top), that the binding was not split in the shape
`buttonToString` builds, `Or(0, 5)`, and a player as text; all were
added. Not read: the length limit of a Custom String (check A15 passed
at 128 characters) and `debug()`'s layout, which only looks different.

## Evidence

C:\OverRust-durable\qual\d2-render-2026-12-04 (SHA256SUMS).

| Check | Result |
|---|---|
| `tests/render_paste.rs`: the paste is the compiled source, with no diagnostics | ok |
| fmt, clippy `-D warnings` | ok |
| Release workspace suite (d372faf) | 85 suites, 881 tests, all ok |

Earlier runs are kept: `prev-b27deec/` and `prev-3eb34f8/` were stopped
when a review changed the paste. `prev-4f78c3c/` failed two tests on the
paste itself: its HUD location was an `if` expression, which compiled to
an `If-Then-Else` without optimisation. The paste now writes each
location as a constant. The compiler accepting that `if` at all is a bug
of its own (a constant-only argument given a value), fixed separately.
