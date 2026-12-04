# Qualification: Phase II E3, `overrust --explain CODE`

_2026-12-04, branch `p2/explain`, against phase2/main 98fdc80. First part
of package E item 3 of [docs/design/phase2.md](../design/phase2.md)._

## What is new

`overrust --explain CODE` prints a diagnostic's entry from
[docs/diagnostics.md](../diagnostics.md), which is built into the binary:
the section it is in, its message, any further column (an analysis
finding's confidence), the paragraphs of its section that name it (the
v0.9 server-stability paragraph for W0612, W0615, W0616 and W0654) and
its note under "Notes on selected codes" when there is one. Markdown is made plain: bold codes go, a link is written as
its text and path, `\|` is `|`. Lines are wrapped at 76 characters. The code is case
blind; an unknown code, a missing one or an extra argument exits 2 with
a message; `--explain --help` explains the flag. `--help` lists the flag and getting-started.md mentions it.

The page stays the one source: nothing is copied out of it.

## Checks

| Check | Result |
|---|---|
| Every row of every table has its table's column count (a `\|` inside a cell would break this) | ok, over 250 codes |
| No code is listed twice | ok |
| Every code explains: no markdown left, lines within 76 characters unless one word is longer | ok |
| E0464 (a note with `#[disabled]` and a link), W0119 (a note shared with E0119), W0601 (three columns), unknown codes | ok |
| E0452 (`\|` in a cell), W0654 (a paragraph of its section), every bold-headed note found for each code it names | ok |
| Argument parsing: `--explain E0464`, `w0601`, `E9999`, nothing, `--help`, an extra argument | ok |

The compiler is unchanged, so compiled output is unchanged.

| Workspace check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite (006a1ce) | 87 suites, 912 tests, all ok |

Evidence: C:\OverRust-durable\qual\e3-explain-2026-12-04 (SHA256SUMS);
the run of 3842106 is in `prev-3842106/` (the review fixes were edited in
while it ran).

## Review

A rust-reviewer agent found no critical or high issue and nothing that
can panic. Fixed: `\|` was printed escaped (E0452, E0466); paragraphs
outside the notes (the v0.9 lints) were not shown; nothing checked that
every note is found; `--explain --help`. Not changed: `--explain` is read
only as the first argument, like `help`, `fmt` and `lsp`; wrapping joins
runs of spaces.
