# Qualification: Phase II E4, compile time of long rules

_2026-12-04, branch `p2/speed`, against phase2/main e238b8e. First part
of package E item 4 of [docs/design/phase2.md](../design/phase2.md)._

## What changed

A rule of tens of thousands of statements took time quadratic in its
length in four places. Each is now linear; nothing else changes.

* **Local substitution** removed each substituted assignment with
  `Vec::remove`, moving the rest of the rule each time, and walked a
  value's whole tree for its reads at every substitution: a chain of
  `let`s rewalked everything before it. Removed statements are now marked
  and dropped together at the end of the block, and a node's reads are
  kept by node (nodes are hash-consed and never change). The reads keep
  the order a walk first meets them, as before: `pooled_result` takes the
  first pooled one.
* **Hash-consing numbers**: the IR hashed a number's bits. A whole number's
  low 32 bits are zero, and the Fx hash's low bits (the table's bucket)
  depend only on its input's low bits, so every whole number fell into
  one bucket. The high half is now folded into the low one. Equal numbers
  still hash alike, so the table's contents are unchanged, and nothing
  iterates over it.
* **`assigned_later`** (is a `let` assigned again, so not a constant?)
  scanned every body of the program for each `let`. It still asks the
  same whole-program question, but the assigned names are collected once.
* **Name lookup** scanned every scope for a name with no binding, so each
  new name in a rule of n locals cost n. A count of bindings per name,
  kept with the scopes (bind, pop, drop, take, put, clear), answers "none"
  at once.

## Timings

`overrust stats`, release build, this machine. Base: the compiler of
e238b8e. Every input compiles to the same output with both.

| Rule | Statements | Base ms | Now ms |
|---|---|---|---|
| chained lets, `let x_i = x_(i-1) + 1` | 4,000 | 71 | 15 |
| | 16,000 | 1,083 | 73 |
| | 32,000 | 6,075 | 150 |
| | 64,000 | 29,609 | 310 |
| a let read by the next line, `let x_i = out + i; out = x_i` | 32,000 | 1,279 | 90 |
| | 64,000 | 6,563 | 189 |
| global writes, distinct numbers, `out = out + i` | 32,000 | 698 | 94 |
| unread lets, distinct numbers, `let x_i = out + i` | 32,000 | 2,545 | 88 |
| unread lets, `let x_i = out` | 32,000 | 2,126 | 55 |
| unread lets named `_x_i` | 32,000 | 2,032 | 46 |
| global writes, one number, `out = out + 1` | 32,000 | 62 | 60 |

Doubling a rule now about doubles its time. The last row was already
linear and shows nothing slowed.

## Checks

| Check | Result |
|---|---|
| compare.py (default, goal-speed, verbose-syntax, portable: 427 inputs each; decompile 108; four OverPy corpus modes, 121 programs) | output, findings and exit codes identical |
| simulate.py (simulate 427, simulate corpus 121, cost 427) | identical |
| The 18 long rules above | identical output |
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite (b9d702e) | 87 suites, 913 tests, all ok |

A new unit test checks that the memoised reads keep first-occurrence
order and that a memoised node gives the same answer.

Evidence: C:\OverRust-durable\qual\e4-speed-2026-12-04 (SHA256SUMS, the
generated inputs in `inputs/`); the run of 50bf702 is in `prev-50bf702/`.

## Review

A rust-reviewer agent checked each change for equivalence. It found that
the first version sorted the memoised reads, so `pooled_result` could
pick a different callee than before. That is fixed, and the test above
covers it. A source program could not reach it: lowering copies a call's
result to a temporary before another call, so no value read two pooled
results of different callees (two orders of `pair(1, 2) + f(x)` compiled
alike with both binaries). The reviewer found the rest sound:

* the memo cannot go stale, because the arena is append-only;
* dropping substituted statements at the end matches the old index loop;
* the collected assigned names give the same answers;
* every change to the scopes keeps the counts;
* the number hash is consistent with equality.
