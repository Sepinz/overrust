# What a stable 1.0 needs: the promise and the last audit

_Draft for the owner, 2027-01-01. Nothing here is promised yet: the promise
takes effect with 1.0.0, if the owner accepts it. The conditions for 1.0 are in
[phase3-after-rc10.md](phase3-after-rc10.md), section 4; this page writes out
the two that are documents._

## 1. The stability promise (proposed text)

Versions are `MAJOR.MINOR.PATCH`. What is called stable below changes in a way
that breaks a correct program, script or tool only with a new MAJOR version.

### Stable

| What | What is kept |
|---|---|
| The `.ovr` language, as [language.md](../language.md) describes it | A program that compiles without an error under 1.x compiles under every later 1.y and does the same in the game, apart from the exceptions below |
| `std`'s modules that are not marked unstable: `array`, `hud`, `math`, `players`, `round`, `timer`, `vec`, `zone` | Names, parameters, their order, and what each does. New functions may be added |
| Error and warning codes ([diagnostics.md](../diagnostics.md)) | A code keeps its meaning and is never used for something else. Its text may change |
| `#[allow(CODE)]` | A code it takes stays accepted, even if the warning is no longer given |
| The command line | Commands, options and exit codes. New ones may be added |
| JSON for machines: `--message-format json`, `stats --json`, source maps (version 1) | Fields keep their name, type and meaning. New fields may be added, so a reader must ignore those it does not know |
| `overrust.toml` and `overrust.lock` (version 1) | Files that 1.x wrote are read by every later 1.y |
| `.ow` text and `.opy` projects as input | What was accepted and translated correctly stays so |

### Not promised

* **The exact Workshop text.** The output may change in any version, for a
  smaller program or less work. What the program does may not.
* **Element counts, variable counts and compile time.** They are measured for
  each release. A release that makes a program much worse says so.
* **Which values the optimiser keeps in `_hoist` variables**, and every other
  name that starts with `_`.
* **`std::entity`, `std::ui`, `std::modifiers` and `std::stats`**, which are
  marked unstable, and two types in stable modules, `std::round`'s `Stage` and
  `std::timer`'s `Clock`, which say so themselves. Each becomes stable after two modes outside this
  project use it and it is qualified for itself.
* **Everything under `--experimental`**, and the text people read: messages,
  help, and the human output of `stats`, `cost` and `explain`.
* **The simulator as a copy of the game.** It follows what was read in the game
  ([fidelity.md](../fidelity.md)) and is corrected when a reading shows it
  wrong. A test can then give another result.
* **The Rust crates** in this repository. They are not an interface.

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

### Open questions for the owner

| Question | Proposal |
|---|---|
| How long is 1.x supported once 2.0 is out? | No promise of time. Saying one that one maintainer cannot keep is worse than saying none |
| Does the editor extension fall under the promise? | No: its settings are kept where possible, but not promised |
| Are the MCP tools' names promised? | No, until somebody outside is known to rely on them |
| `std::hud` beside the unstable `std::ui`: both? | Keep `hud` stable. If `ui` becomes stable, `hud` stays and points to it |
| `std::zone::Spot` (a zone that moves) is new and not marked unstable | Mark it, as `Stage` and `Clock` are, or decide that it stays as it is |

### To do before the promise can be made

* A test for each stable surface: a set of programs, commands and JSON outputs
  saved from 1.0.0, run by every later version. For programs it compares what
  they do in the simulator, not their text.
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
| A3 | Limits | Programs just under, at and over each limit: 32,768 elements, 128 global variables, 128 player variables, 128 subroutines, 98 KB a rule, 1,000 elements an array | never a program over a limit without an error; never an error for one under it |
| A4 | Malformed input | The old battery plus the files that are new: packages, lockfiles, tests, scenarios, debug sessions | no crash, and a message that names the place |
| A5 | Time and memory | The old battery plus the shapes of `size-time/` at 2,000 and 8,000 statements, at each goal | every case ends in seconds and under 1 GiB; growth is named where it is worse than linear |
| A6 | Packages | Paths, links, tags that move, credentials, a cache that was changed, two processes at once | no file written outside the cache and the project; nothing fetched that the lock does not name |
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
