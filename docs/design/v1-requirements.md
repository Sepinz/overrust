# What a stable 1.0 needs: the promise and the last audit

_Written 2027-01-01; the owner accepted the promise's four limits on 2027-01-02
(see [Decided](#decided-by-the-owner-2027-01-02)). The promise takes effect with
1.0.0, not before. The conditions for 1.0 are in
[phase3-after-rc10.md](phase3-after-rc10.md), section 4; this page writes out
the two that are documents._

## 1. The stability promise

Versions are `MAJOR.MINOR.PATCH`. What is called stable below changes in a way
that breaks a correct program, script or tool only with a new MAJOR version.

### Stable

| What | What is kept |
|---|---|
| The `.ovr` language, as [language.md](../language.md) describes it | A program that compiles without an error under 1.x compiles under every later 1.y and does the same in the game, apart from the exceptions below. For a program near a Workshop limit, see [there](#programs-near-a-workshop-limit) |
| `std`'s modules that are not marked unstable: `array`, `hud`, `math`, `players`, `round`, `timer`, `vec`, `zone` | Names, parameters, their order, and what each does. New functions may be added |
| Error and warning codes ([diagnostics.md](../diagnostics.md)) | A code keeps its meaning and is never used for something else. Its text may change |
| `#[allow(CODE)]` | A code it takes stays accepted, even if the warning is no longer given |
| The command line | Commands, options and exit codes. New ones may be added |
| JSON for machines: `--message-format json`, `stats --json`, source maps (version 1) | Fields keep their name, type and meaning. New fields may be added, so a reader must ignore those it does not know |
| `overrust.toml` and `overrust.lock`, versions 1 and 2 | See [Lockfiles](#lockfiles) |
| `.ow` text and `.opy` projects as input | What was accepted and translated correctly stays so |

### Not promised

* **The exact Workshop text.** The output may change in any version, for a
  smaller program or less work. What the program does may not.
* **Element counts, variable counts and compile time.** They are measured for
  each release. A release that makes a program much worse says so.
* **Which values the optimiser keeps in `_hoist` variables**, and every other
  name that starts with `_`.
* **`std::entity`, `std::ui`, `std::modifiers` and `std::stats`**, which are
  marked unstable, and three types in stable modules, `std::round`'s `Stage`,
  `std::timer`'s `Clock` and `std::zone`'s `Spot`, which say so themselves. Each becomes stable after two modes outside this
  project use it and it is qualified for itself.
* **Everything under `--experimental`**, and the text people read: messages,
  help, and the human output of `stats`, `cost` and `explain`.
* **The simulator as a copy of the game.** It follows what was read in the game
  ([fidelity.md](../fidelity.md)) and is corrected when a reading shows it
  wrong. A test can then give another result.
* **The Rust crates** in this repository. They are not an interface.
* **The editor extension's settings and the names of the MCP server's tools.**
  They are kept where possible.
* **How long 1.x is supported once 2.0 is out.**

### Lockfiles

There are two versions of `overrust.lock`. Version 2 is written only when a
dependency is pinned to a tag that names no version (`--tag beta`): its entry
then has `tags`. Every other lockfile is version 1.

| Case | What is kept |
|---|---|
| A later 1.y reads a file that 1.x wrote, version 1 or 2 | Always, and it gives the same commits and the same content hashes |
| `--locked` with such a file that fits `overrust.toml` | It passes and does not change the file, whether its lines end in LF or CRLF. A version 1 file from before tags were recorded passes too |
| A 1.y writes a file that needs nothing new | It keeps the lowest version that says everything, so an older 1.x can read it |
| An older 1.x reads a file that a later 1.y wrote | **Not promised.** A MINOR version may add version 3 for something that 1 and 2 cannot say. An older 1.x then stops with "update OverRust" and changes nothing |
| Release candidates | rc.10 reads both. rc.9 and older read version 1 only, and refuse version 2 with "unknown key `tags`" |

A team therefore uses one version of OverRust, or the oldest one in use writes
the lockfile.

### Programs near a Workshop limit

The game allows 32,768 elements, 128 global and 128 player variables and 128
subroutines. How many of them a program takes is not promised, so "it still
compiles" needs its own rule for a program that has few left.

* **What OverRust takes for itself gives way.** Variables for saved values and
  subroutines for repeated code are made only from what the program leaves free.
  They never cause an error. At the default and speed goals, a program that
  comes out over the element limit is optimised again for size (W0502) before it
  is refused.
* **A program that 1.x compiled and a later 1.y refuses for a limit, from the
  same source, goal and options, is a fault of 1.y.** It is corrected in a PATCH
  version, like a wrong program.
* **Except where the growth is the price of an exception below**: the smaller
  program was wrong, or the game changed. The release notes then say which
  programs grow, by how much at most in the programs measured, and what to do.
* **Not promised:** that the same number of elements, variables or subroutines
  stays free; that a program which fits only with `--goal size` ever fits with
  another goal; the size of one rule, which is estimated (W0503) and not
  checked; and the game's own limits while a mode runs (server load, entities,
  texts).

What an author can do: pin the version of OverRust for a finished mode, look at
`overrust stats` after an update, and keep some room. No figure for "enough" is
given here, because none has been measured; A3 below measures how much programs
at a limit change between versions.

### Exceptions, which may come in a MINOR version

1. **The compiler gave a wrong program.** It is corrected, or refused with an
   error, even if a source compiled before. The release notes name it and give
   the workaround.
2. **The game changed.** A patch of Overwatch can add, rename or remove values.
   OverRust follows the game.
3. **A new warning.** Warnings may be added. `analyze --deny` and similar
   checks can then fail where they passed: pin the version in CI.
4. **Security.** Input that was accepted may be refused.

What is to be removed is first deprecated: a warning names the replacement for
at least one MINOR version.

### Decided by the owner (2027-01-02)

Settled; not to be asked again.

| Question | Decision |
|---|---|
| How long is 1.x supported once 2.0 is out? | No promise of time |
| The editor extension and the names of the MCP tools | Not covered by the promise |
| `std::hud` beside the unstable `std::ui` | `hud` stays stable. If `ui` becomes stable, `hud` stays and points to it |
| `std::zone::Spot` | Marked unstable, as `Stage` and `Clock` are |
| Competitive evidence | Separate from 1.0. A technically qualified 1.0 does not wait for it, and claims nothing that rests on it |
| Who reviews the audit plan | Session 2, independently, before the audit starts. It may read this file, and no other in `docs/design` |

### To do before the promise can be made

* A test for each stable surface: a set of programs, commands and JSON outputs
  saved from 1.0.0, run by every later version. For programs it compares what
  they do in the simulator, not their text.
* Among them: lockfiles of version 1 and 2 as 1.0.0 writes them, each read with
  `--locked` and written again byte for byte; and programs that use all of each
  limit, or all but one, which must go on compiling.
* Every function of the stable modules read once for names and parameters that
  would be regretted.
* language.md checked sentence by sentence against the compiler: a promise about
  a document is as good as the document.

## 2. The final correctness audit (plan)

The last audit was finished on 2026-11-30
([v1.0-audit.md](../qualification/v1.0-audit.md)). Since then the repository had
about 480 merges and 150,000 added lines under `crates/` (tests and data
included). The new audit covers what came since, and repeats the old batteries.

It is done by someone who did not write the part (between the two sessions: the
other one). A fault is fixed on a branch of its own and qualified; the audit
then runs again for what the fix touches.

| Id | Part | How | Passes when |
|---|---|---|---|
| A1 | A wrong program without a message | Random programs at every goal with every pass off in turn, compared in the simulator with the unoptimised build; for each fault found in Phase III, a search for the same kind elsewhere | no difference left unexplained |
| A2 | What the types let through: `Any`, casts, groups of players, `null` | Every place that trusts a declared type is listed, and a test written for a value of another type | each is refused, warned about, or written down in language.md as the author's claim |
| A3 | Limits | Programs just under, at and over each limit: 32,768 elements, 128 global variables, 128 player variables, 128 subroutines, 98 KB a rule, 1,000 elements an array. At each goal, and with the optimiser's own variables and subroutines competing for the last slots. The same programs with rc.9 and rc.10, to see how much they change | never a program over a checked limit without an error; never an error for one that fits; nothing the optimiser adds causes one. 98 KB is estimated: W0503 is compared with the readings there are |
| A4 | Malformed input | The old battery plus the files that are new: packages, lockfiles, tests, scenarios, debug sessions | no crash, and a message that names the place |
| A5 | Time and memory | The old battery plus the shapes of `size-time/` at 2,000 and 8,000 statements, at each goal | every case ends in seconds and under 1 GiB; growth is named where it is worse than linear |
| A6 | Packages | Paths, links, tags that move, credentials, a cache that was changed, two processes at once. Lockfiles of version 1 and 2, with LF and CRLF, read and written by rc.9, rc.10 and the candidate; version 3 | no file written outside the cache and the project; nothing fetched that the lock does not name; the table under Lockfiles holds |
| A7 | The simulator against the game | Every behaviour in fidelity.md that is assumed or unknown and that a repository program rests on | read in the game, or named in the release notes as not read |
| A8 | Documents | Every command, code sample and number run again | no sample that fails; no number without its source |
| A9 | The release itself | Build, checksums, installers and the extension on a clean Windows, Linux and macOS, Intel Mac included | as [releasing.md](../releasing.md) says |
| A10 | In the game | One whole mode, compiled by the candidate, played through; the rule order of a subroutine that a player rule starts | both recorded; needs the owner's PC and approval |

**Stop rule.** The audit ends when one full pass finds no fault of the first
kind (A1, A2) and none that loses data. Smaller faults are listed in the release
notes. A candidate that changes compiled programs after the audit has A1 to A3
run again.

**Order.** A2 first, because the one known fault is there. Then A1, A3, A5
and A4, which need only the PC in quiet hours; A6, A8 and A9; A7 and A10 in one
sitting at the end.
