# A4 and A5: malformed input, time and memory

Parts of the 1.0 audit ([plan](../design/v1-requirements.md)), run on
2027-01-02 on a release build of a3b5f6d3. Package files belong to the second
reader and are not in here.

## A4: malformed input

| What | Runs | Crashes | Other faults |
|---|---|---|---|
| damaged sources: bytes and words of `.ovr`, `.ow`, `.opy`, settings, over 12 commands | 14,783 | 0 | 2, below |
| damaged messages to the language server, debugger and MCP server | 940 sessions | 0 | 0 |
| damaged translation tables (`.po`), and extreme `#[test(..)]` settings | 4,025 | 0 | 1 |
| very deep or very large input: 48 files, 3 commands each | 144 | 0 | 3 that ran without end |

"Crash" is an exit code other than 0, 1 and 2, or a panic in the output.

### Found and corrected

1. **Structs or enums that double** (`struct A { x: B, y: B }`, 40 levels) ran
   without end and took memory as they went. More than 4,096 values in one is
   now E0552. From 20 levels a program took half a second, and each further
   level twice that.
2. **Thousands of nested type arguments** (`G<G<G<..`) ran for more than 40
   seconds. Types now count towards the nesting limit of 256 (E0104).
3. **Thousands of nested blocks in OverPy input** likewise.
4. A source that is not UTF-8 said so without its line, and `trace` and `debug`
   did not begin with `error`. So did a translation table.
5. An enum field given a value with an error of its own added "internal error".

Each has a test (`crates/overrust-cli/tests/deep_input.rs`,
`crates/overrust-compiler/tests/payload_enums.rs`).

Not changed: `decompile` prints one message for each of thousands of unclosed
blocks (220 KB for 20,000 of them). It ends at once, and no real file is like it.

## A5: time and memory

Wall time and peak memory of `compile`, one run each, two at a time, while the
computer was building other programs, so these are upper bounds. The eleven
shapes are those of the size-goal study.

| Statements | Limit | Worst at the default and speed goals | Worst at `--goal size` |
|---|---|---|---|
| 2,000 | 10 s, 256 MiB | 0.06 s, 16.3 MiB | 0.37 s, 17.6 MiB (`nested`, `few_kinds`) |
| 8,000 | 60 s, 1 GiB | 0.14 s, 25.5 MiB | 1.22 s, 25.7 MiB (`nested`) |

No case is over a limit. Of the 33 at 8,000 statements, 20 are larger than the
Workshop allows and end with E0501, after the optimiser has run.

`arr.ow`, a list of 50,000 numbers in Workshop text, takes `decompile` 3.0 s,
the slowest of the battery once the three above are corrected.
