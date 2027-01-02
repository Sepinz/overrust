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
| The command line | Commands, options and exit codes: 0 for success, 1 where the program, a test or a check fails, 2 where the command itself is wrong (a missing file, an unknown option). What a `--goal` trades may change, its name may not. New ones may be added |
| JSON for machines: `--message-format json` (`test` too), `stats --json`, `simulate --json`, source maps (version 1). Where there is a `schema` number, it goes up if a field changes its meaning, and that waits for a MAJOR version | Fields keep their name, type and meaning. New fields may be added, so a reader must ignore those it does not know |
| `overrust.toml` | Every key of [packages.md](../packages.md) keeps its name, form and meaning, and versions are chosen by the same rule. New keys may be added; an older 1.x refuses a key it does not know and names it |
| `overrust.lock`, versions 1 and 2 | See [Lockfiles](#lockfiles) |
| `.ow` text and `.opy` projects as input | What was accepted and translated correctly stays so |

**What a program does** means: the same actions with the same values, in the
same tick of the game, and the same values in the variables the source declares.
That is what the simulator's comparison checks.

**No new keyword** takes a name that a 1.x program may use. A new word of the
language is one only where nothing could stand before. A new function of `std` or
of the built-ins gives way to the program's own function or method of that name,
and one of `std` to a package's too, whichever `use ..::*` line is first. No two
modules of `std` have one name. A new built-in type gives way to a type the
program declares. A new version of a *package* may bring in a name that another
package has: using that name is then an error (E0551), never another meaning.

### Not promised

* **The exact Workshop text.** The output may change in any version, for a
  smaller program or less work. What the program does may not.
* **Element counts, variable counts, work and compile time.** They are measured
  for each release. A release that makes a program much larger or makes it do
  much more work says so, and a large rise without a reason is a fault.
* **Server load.** It was never compared between whole programs.
* **`cost --json`**, which has no schema number yet.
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
| An older 1.x reads a file that a later 1.y wrote | **Not promised.** A MINOR version may add version 3 for something that 1 and 2 cannot say. An older 1.x then stops with "update OverRust" and changes nothing (rc.10 does not keep this for `overrust remove` of the last dependency, which deletes the file; corrected after it). A mode without dependencies does not read the file |
| Release candidates | rc.10 reads both. rc.9 and older read version 1 only, and refuse version 2 with "unknown key `tags`" |

A team therefore uses one version of OverRust, or the oldest one in use writes
the lockfile.

### Programs near a Workshop limit

The game allows 32,768 elements, 128 global and 128 player variables and 128
subroutines. How many of them a program takes is not promised, so "it still
compiles" needs its own rule for a program that has few left.

* **What the optimiser adds gives way.** Variables for saved values and
  subroutines for repeated code are made only from what the program leaves free,
  and never cause an error. This is not so for what a program *needs*: its
  locals, and the temporaries the compiler makes to run it in the right order (a
  `for` over players with a wait in it, say). Without a free slot those are an
  error (E0500).
* **Over the element limit** at the default or speed goal, a program is
  optimised again for size before it is refused (W0502). That is less than
  `--goal size` does: it does not share repeated code in subroutines. A program
  refused there may still fit with `--goal size`, and the error says so.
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
  saved from 1.0.0, run by every later version. Of a program its source and
  1.0.0's output are saved; the old output and the new one then run in the same,
  newest simulator. Saved results would fail whenever the simulator is corrected.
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

Session 2 reviewed this plan on 2027-01-02 before any part began; what it asked
for is worked in. Nobody audits what they wrote.

| Id | Part | Who | How | Passes when |
|---|---|---|---|---|
| A7 | The simulator against the game, **first part** | 1, list checked by 2 | Every behaviour in fidelity.md that is assumed or unknown and that a repository program rests on, and every rewrite of the optimiser that is right only if such a behaviour holds | each is read in the game, switched off by default, or named in the release notes as not read |
| A10 | In the game | 2 | The rule order of a subroutine that a player rule starts; the flagship mode played through, at the default goal and, with the final candidate, at `--goal size`. What is expected is written down before. Needs the owner's PC and approval | every row passes. A failed row blocks until its cause is named and, if it is ours, corrected |
| A2 | What the types let through: `Any`, casts, groups of players, `null` | 2 | Every place that trusts a declared type is listed, and a test written for a value of another type | each is refused, or warned about wherever the program itself shows the wrong value (not where the source itself types the target of an assignment `Any` or `[Player]`: there the game's rule for a group holds, as language.md says); each kind where `Any` reaches a typed place without a cast and without a warning is listed for the owner; language.md names by kind what is left. With `Any` or a cast, the optimised program still does what the unoptimised one does. A hole that needs neither `Any` nor a cast is a fault, whatever a document says |
| A1 | A wrong program without a message | 2 | Seeds, number, size and the constructs that must occur are fixed before. First faults are planted on purpose, one for each kind found in Phase III: the method must find them. Then random programs, the number fixed before the run, at every goal and with every pass off in turn. Judged by the independent reference model and by expectations written by hand, not only by our own unoptimised build, which shares the parser, the lowering and `std` | every planted fault found; every difference is corrected, or shown to be a fault of the judge |
| A11 | Other ways in and out | 2 | `.opy` programs we wrote or whose licence allows it against OverPy's own output, by the approved black-box way, and totals only for the corpora; `.ow` read and written again; `decompile`, `migrate` and `fmt`: what comes out must do the same | every difference is corrected, or shown to be a fault of the judge |
| A3 | Limits | 2 | Programs just under, at and over each limit: 32,768 elements, 128 global variables, 128 player variables, 128 subroutines, 98 KB a rule, 1,000 elements an array. At each goal, with the optimiser's own variables and subroutines competing for the last slots. The same programs with rc.9 and rc.10, to see how much they change. As `.ovr`, `.opy` and `.ow` | never a program over a checked limit without an error; one that `--goal size` builds is built at the other goals or refused with a message that names that goal; nothing the optimiser adds causes one. 98 KB is estimated: W0503 is compared with the readings there are |
| A4 | Malformed input | 1; package files 2 | The old battery plus the files that are new: packages, lockfiles, tests, scenarios, debug sessions | no crash, and a message that names the place |
| A5 | Time and memory | 1 | The old battery plus the shapes of `size-time/` at 2,000 and 8,000 statements, at each goal | on the owner's PC: 2,000 statements in 10 s and 256 MiB, 8,000 in 60 s and 1 GiB. A case over that blocks if an ordinary program could have its shape, and is listed with its figure if not |
| A6 | Packages and security | 2 | Paths, links, tags that move, credentials, a cache that was changed, two processes at once; the MCP server, the language server and `__script__` with hostile input, in a folder nobody has trusted. Scripts and hooks of an `.opy` project, `#!include` and links out of the project, credentials in messages and lockfiles, the installers' checksums. Lockfiles of version 1 and 2, with LF and CRLF, read and written by rc.9, rc.10 and the candidate; version 3 | no file written outside the cache and the project; nothing fetched that the lock does not name; nothing run that the user did not ask for; the table under Lockfiles holds |
| A8 | Documents | 1 | Every command and code sample run again; a list of the numbers in README.md, STATUS.md and the public pages, each with its source; the exit codes in one table; language.md sentence by sentence | no sample that fails; no number without its source |
| A9 | The release itself | 2 | Build, checksums, installers and the extension on a clean Windows, Linux and macOS, Intel Mac included; the same program gives the same bytes on all four and in two runs. An update over rc.9 and rc.10 with their caches and lockfiles | as [releasing.md](../releasing.md) says |

**One commit.** The last pass runs on one frozen commit, whose hash stands in
every report. Before it, a fault is corrected on a branch of its own, qualified
by the other session, and the parts it touches run again.

**Stop rule.** The audit ends when one full pass on that commit finds nothing
that blocks. These block, from any part: a wrong program without a message; a
promise of section 1 that does not hold; an error for a program that fits, or
none for one that does not; a crash; lost data; a security hole; a failed row in
the game whose cause is not named. Everything else is listed in the release
notes. A change after that pass that can alter a compiled program has A1, A2, A3
and A11 run again, and the flagship mode played again; one to the simulator, A1
and A7; one to packages, A6. A9 always.

**Order.** The readings of A10 and A7 come first, because they can change the
simulator that judges the rest. Then A2, A1, A11, A3, A6 on one side and A4, A5,
A8 on the other, one heavy job at a time; A9 last. If the game cannot be played
yet, A2, A4 and A8 may begin: they do not rest on the simulator's order of rules.
