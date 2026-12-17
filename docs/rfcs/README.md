# RFCs: library and language proposals for outside review

An RFC describes an API (an official library, or a language change a
library needs) before anything is built, so that design partners can
change it while changing it is cheap ([phase3.md](../design/phase3.md),
Principle 2 and A2). Design notes in [docs/design/](../design/) decide how
the project works inside; an RFC is the part outside authors are asked to
read and answer.

## Files

`NNNN-name.md`, numbered in the order they are opened, never reused. Each
RFC has the sections of the existing ones: summary, motivation with its
evidence, a guide-level API with examples, the reference-level design,
resource accounting, limits and failure behaviour, alternatives,
unresolved questions, the Principle 3 checklist, and the questions for
design partners. Examples are checked with `overrust check` on the
compiler of the RFC's branch; anything the current compiler refuses is
marked as needing a language feature.

[sketches/](sketches/) holds the code an RFC's examples are checked
against: a sketch of each library as a package, and a demo mode that uses
them (`cd docs/rfcs/sketches/demo && overrust check`). A sketch is not the
library: it has no tests and no in-game sheet, and it changes with the
RFC.

## Status

The status line at the top of each RFC is one of:

| Status | Meaning |
|---|---|
| **Draft** | Open for comment. Nothing is implemented, and nothing in it is promised. |
| **Accepted** | The owner has accepted the API shape (below). Implementation may start; names and details can still change with partners' feedback until the library is frozen. |
| **Frozen** | Implemented, and used by modes written by outside authors (Principle 2): the API changes only with a new major version. |
| **Withdrawn** / **Superseded by NNNN** | Kept for the record. |

## Discussion

1. The RFC is opened as a pull request on a `phase3/*` branch and shared
   with the design partners (A2) through the feedback channel (GitHub
   Discussions, one thread per RFC), with its "Design partner questions"
   section as the starting point.
2. Answers are recorded in the RFC itself (a short "Feedback" section with
   the date, who, and what changed), not only in the thread, so the file
   stays the record.
3. The author revises the draft; each revision keeps the status Draft.

## What "accepted" means

The owner accepts an RFC when:

- the decision it depends on is made (for 0001 and 0002, the library
  architecture in [library-architecture.md](../design/library-architecture.md));
- at least two design partners have answered its questions, and the
  answers are recorded;
- its unresolved questions are either answered or listed as not blocking,
  with the in-game ones on a sheet for a sitting.

Accepted is not frozen: an accepted library is built as an unstable std
module or an official package, ships with its Principle 3 checklist met,
and freezes only after outside modes use it.

## Index

| RFC | Title | Status |
|---|---|---|
| [0001](0001-entity.md) | `entity`: typed handles, pools, cleanup and the server-load throttle | Implemented, unstable (provisional API) |
| [0002](0002-ui.md) | `ui`: HUD and in-world text, bars, panels and the text budget | Implemented, unstable (provisional API) |
