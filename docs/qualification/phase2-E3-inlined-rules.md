# Qualification: Phase II E3, analysis findings name their rules

_2026-12-04, branch `p2/inlined-rules`, against phase2/main 773cb0d.
Second part of package E item 3 of [docs/design/phase2.md](../design/phase2.md);
the first is [phase2-E3-explain.md](phase2-E3-explain.md)._

## What is new

A function is inlined into each rule that calls it, so the analysis finds
a problem in it once per rule. Before, the repeats were dropped and the
one shown did not say which rules run the function. Now the findings that
make one diagnostic (same code, place and message, the key repeats were
dropped by) are shown once, with a label at the call in each rule they
were found in:

```text
warning[W0601] proven: this loop never waits and never ends
  --> spin.ovr:4:5
   |
 4 |     while true {
   |     ^^^^^^^^^^^^
...
14 |     spin();
   |     ------- inlined into rule `first` here
...
18 |     outer();
   |     -------- inlined into rule `second` here
```

* The label is on the call in the rule's own body: `second` calls
  `outer`, which calls `spin`.
* A rule that allows the code (`#[allow(W0601)]`) is not named.
* After five labels the rest are counted in a note.
* A finding with no position (Workshop text has none) is never merged
  with another: its note names its rule.

Two changes outside the analysis come with this:

* **Text output:** a label in another file than its diagnostic was left
  out. It is now a note with its place
  (`= note: inlined into rule `r` here: main.ovr:2:5`). This also shows
  the analysis's existing "`rule` writes it" labels for programs of
  several files, and "first defined here" for a definition in another
  module.
* **JSON** (`--message-format json`): each diagnostic has `"related"`,
  its labels with their places.

Compiling Workshop text did not drop repeats, so it could print one
warning twice, word for word. It now prints it once.

## Checks

| Check | Result |
|---|---|
| compare.py (default, goal-speed, verbose-syntax, portable: 427 inputs each; decompile 108; four OverPy corpus modes, 121 programs) | compiled output and exit codes identical; W06xx headers differ for 4 inputs: a repeated warning gone (below) |
| simulate.py (simulate 427, simulate corpus 121, cost 427) | stdout and exit codes identical; stderr differs for 9, 10 and 9 (below) |
| stderr.py: `compile` and `analyze --all` on the 427 inputs | 3 labels in 2 inputs; 10 inputs' diagnostics differ |
| blocks.py: every input whose diagnostics differ, under compile, simulate and cost | 0 unexplained |
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite (9091869) | 87 suites, 920 tests, all ok |

blocks.py compares each changed input's diagnostics, with their source
excerpts left out. The new diagnostics must equal the base's with exact
repeats removed, the new labels added, and labels in other files written
as notes. They are, for all of them:

* four Workshop texts (`19.ow` to `22.ow`) lose one repeated W0604 each;
* six multi-file OverPy corpus programs gain notes naming the places
  where their analysis labels were left out before (12 to 19 notes each);
* `verify/heroes.ovr` gains a label in its one finding;
* `eval_order_args.ovr` gains one under `analyze --all` only.

The first run (16b91ed) is in `prev-16b91ed/` with its note. It merged
the positionless W0609 findings of four rules of `91.ow` into one. The
fix and the review's other points are 9091869.

Tests:

* a function inlined into two rules, one through another function, and
  a third rule that allows the code;
* a finding in a rule's own body, which gets no label;
* seven calls, which show five labels and a count;
* Workshop text whose two rules' positionless findings stay two;
* a label in another file, rendered as a note;
* JSON `related`.

Evidence: C:\OverRust-durable\qual\e3-inlined-rules-2026-12-04
(SHA256SUMS).

## Review

A rust-reviewer agent found the grouping sound: the diagnostic kept is
the one the old deduplication kept, and allows and nested inlining are
handled. It raised five points, all fixed and checked again:

* the text output left out labels in another file;
* grouping by confidence could leave a label out;
* JSON had no labels;
* labels were not capped;
* tests were missing.

The positionless merge was found by the qualification run, not the
review.
