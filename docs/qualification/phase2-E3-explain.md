# Qualification: Phase II E3, `overrust --explain CODE`

_2026-12-04, branch `p2/explain`, against phase2/main 98fdc80. First part
of package E item 3 of [docs/design/phase2.md](../design/phase2.md)._

## What is new

`overrust --explain CODE` prints a diagnostic's entry from
[docs/diagnostics.md](../diagnostics.md), which is built into the binary:
the section it is in, its message, any further column (an analysis
finding's confidence) and its note under "Notes on selected codes" when
there is one. Markdown is made plain: bold codes go, a link is written as
its text and path. Lines are wrapped at 76 characters. The code is case
blind; an unknown code, a missing one or an extra argument exits 2 with
a message. `--help` lists the flag and getting-started.md mentions it.

The page stays the one source: nothing is copied out of it.

## Checks

| Check | Result |
|---|---|
| Every row of every table has its table's column count (a `\|` inside a cell would break this) | ok, over 250 codes |
| No code is listed twice | ok |
| Every code explains: no markdown left, lines within 76 characters unless one word is longer | ok |
| E0464 (a note with `#[disabled]` and a link), W0119 (a note shared with E0119), W0601 (three columns), unknown codes | ok |
| Argument parsing: `--explain E0464`, `--explain E9999`, `--explain`, an extra argument | ok |

The compiler is unchanged, so compiled output is unchanged; the results
of the workspace checks are below.
