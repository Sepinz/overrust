# A8: the documents

Part of the 1.0 audit ([plan](../design/v1-requirements.md)). Done on
2027-01-02, for a second reader to check.

## Code samples

Every OverRust sample of README.md, getting-started.md, language.md,
testing.md, packages.md, diagnostics.md and std.md (29) is compiled by
`crates/overrust-cli/tests/docs_samples.rs`, from now on with every test run.
Excerpts get the names the text around them explains. The tutorial, `std::entity`
and `std::ui` had tests of their own already. debugging.md, source-maps.md and
optimisation.md have no OverRust samples.

Found: language.md called `position()`, which does not exist. Two more lines
were only fragments (`break` outside a loop, a variable called as a function).
All are corrected.

## Figures of the public pages

| Figure (README.md) | Source |
|---|---|
| 24 elements and 1 player variable for the sample | `overrust stats` on it, 2027-01-02 |
| download about 5 MB, 13 MB unpacked | the files of 1.0.0-rc.10: 4.3 to 4.7 MB; its Windows program 12.6 MB. **Was wrong**: "a native binary of about 5 MB" held for 1.0.0-rc.1 to rc.3 |
| 30.5, 140.8, 369.1, 992.2 ms | [bench/results/2026-12-02.md](../../bench/results/2026-12-02.md) |
| 92 projects, 5.33 s against 28.1 s, 1.2% | [v0.9.0.md](v0.9.0.md), [overpy.md](../overpy.md); the element counts as the [erratum](errata-stats-as-written.md) says |
| 32.4 ms, 18.7 MB | [bench/results/2026-12-11-phase2.md](../../bench/results/2026-12-11-phase2.md) |
| compile time 4 to 22%, memory 3 to 8% above rc.1 | [phase2-final.md](phase2-final.md) |
| 32.5% faster | [v1.0.0-rc.5.md](v1.0.0-rc.5.md) |
| 2.2 times slower at size | [phase3-work-packages.md](../design/phase3-work-packages.md) |
| +0.05%, 30 of 42, +0.66%, 79 of 152 | [errata-rule-order-work.md](errata-rule-order-work.md) |
| +88.4% | [v1.0.0-rc.9.md](v1.0.0-rc.9.md), with the old order of rules, as the page says |
| 98 KB, 22 readings, 15% | [phase2-final.md](phase2-final.md), [phase3-work-packages.md](../design/phase3-work-packages.md), [diagnostics.md](../diagnostics.md) |

STATUS.md gave five figures of the editor, the formatter and the parser from
before 0.1.1 without a source in the repository: 25 to 30 ms a request on 16,500
lines, 280,000 tokens, 46 ms and 5 to 8 ms for 1,000 rules. They are taken out.

## Exit codes

Measured for every command with a program in order, one with an error, a file
that is not there, and an option that does not exist:

| | in order | the program is wrong | no such file | no such option |
|---|---|---|---|---|
| `compile`, `check`, `stats`, `simulate`, `cost`, `explain`, `test`, `analyze`, `decompile`, `migrate` | 0 | 1 | 2 | 2 |
| `fmt` | 0 | 1 | **1** | 2 |
| `trace`, `debug` | 0 | 1 | **1** | 2 |
| `compare` | 0 | 2 | 2 | 2 |
| `fetch`, `update`, `tree`, `remove` (no such file: no package here) | 0 | 1 | **1** | 2 |

Bold: not what 1.0 promises (2 where the command itself is wrong). Corrected
after this table was measured; getting-started.md now lists the codes. `compare` gives 1 where two programs differ and 2 where it cannot
compare them, as `diff` does. A test that fails, `fmt --check` on a file not
formatted, and a finding as sure as `--deny` give 1. `test --filter` that fits
no test gives 2.

## Command lines and help

The 213 `overrust ...` command lines of the README and of `docs/` name a
command and options that exist (two name `overrust load`, as something planned
or not built). Read the other way, four options were not in the help of a command
that takes them: `test --fidelity`, `simulate --limit`, `check --tick-budget`,
and `--test NAME` of `check`, `stats`, `simulate`, `cost` and `explain`.
`crates/overrust-cli/tests/exit_codes.rs` holds both the help and the table
above from now on.

## The language page

114 statements of language.md that a program can show (an error code, a
warning, a result) are programs in `crates/overrust-cli/tests/data/language_claims.txt`,
each with what must happen; all hold, and a test keeps them so. 15 of them run
in the simulator. What the page says of the game itself (read in game, dates)
is not repeated here: [v1-a7-assumptions.md](v1-a7-assumptions.md) has it. Not
tried one by one: what the page says of names in the Workshop text, of costs,
and the longer conditions of W0109.
