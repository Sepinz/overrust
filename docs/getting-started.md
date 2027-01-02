# Getting started

From nothing to a program running in Overwatch in about ten minutes.

## 1. Install

OverRust is one executable with no runtime.

**With VS Code** (the easiest way): download the `.vsix` for your system
(`win32-x64`, `linux-x64`, `darwin-arm64` or `darwin-x64`) from the
[releases page](https://github.com/Sepinz/overrust/releases) and
install it with *Extensions > ... > Install from VSIX*, or
`code --install-extension overrust-win32-x64.vsix`. The compiler is
inside; nothing else to install. You get errors as you type, hover,
completion, go to definition, rename and formatting, plus a command that
compiles and copies the result for the game.

**For the command line**, one command installs the newest release into
`~/.overrust/bin`, checks it against the release's `SHA256SUMS.txt` and
puts it on your `PATH`. On Linux and macOS:

```sh
curl -fsSL https://sepinz.github.io/overrust/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://sepinz.github.io/overrust/install.ps1 | iex
```

`OVERRUST_VERSION=v1.0.0-rc.4` picks a release, `OVERRUST_HOME` another
folder, and `OVERRUST_NO_MODIFY_PATH=1` leaves your `PATH` alone. Give
them to the shell that runs the script (`curl … | OVERRUST_VERSION=v1.0.0-rc.4
sh`), or in PowerShell set them first (`$env:OVERRUST_VERSION =
'v1.0.0-rc.4'`). A copy installed this way is not quarantined on macOS.

**By hand**: download the archive for your system from the
same page (`overrust-<version>-<target>.zip` on Windows, `.tar.gz`
elsewhere). It unpacks into a folder of the same name that holds
`overrust` (`overrust.exe` on Windows), the licenses and the changelog.
Put `overrust` on your `PATH`; `overrust --version` should answer.
`SHA256SUMS.txt` on the release lists each file's checksum.

On macOS the binary is not signed, so a downloaded copy is quarantined.
Clear that once with `xattr -d com.apple.quarantine overrust`, or build
from source.

**From source**, with Rust 1.88 or newer:

```text
git clone https://github.com/Sepinz/overrust
cd overrust
cargo build --release        # target/release/overrust(.exe)
```

The extension finds a compiler on your `PATH` when it has none bundled;
`overrust.path` names another one.

## 2. A first project

```text
overrust new koth
cd koth
overrust test
```

`overrust new` writes a small mode to start from:

| | |
|---|---|
| `overrust.toml` | The package: its name, the OverRust release it needs and its dependencies ([packages.md](packages.md)). |
| `main.ovr` | The mode: lobby `settings`, a rule that counts eliminations and a test of that rule. |
| `README.md` | How to check, test and build it. |
| `.gitignore` | Keeps the built `mode.txt` out of Git. |

`overrust test` runs the `#[test]` functions in the simulator
([testing.md](testing.md)). `overrust check` reports errors and warnings.
Inside the folder, commands need no file name. `overrust new NAME --lib`
starts a library instead ([packages.md](packages.md)).

In VS Code, open the folder (*File > Open Folder*): errors show as you
type, and the tests appear in the Test Explorer.

## 3. Compile and paste

```text
overrust compile -o mode.txt
```

Open `mode.txt`, copy all of it, and in the game open a custom game's
**Workshop** and choose **Paste Rule Set**. In VS Code,
*OverRust: Compile and Copy Workshop Code* (`Ctrl+Shift+B`) does both steps.

## 4. A single file

A program needs no project. Save this as `hello.ovr` (it is also
[examples/hello.ovr](../examples/hello.ovr)):

```rust
player deaths: Number = 0;

rule "Welcome" on joined {
    small_message(event_player(), format!("Welcome, {}!", event_player()));
    create_hud_text(
        visible_to: event_player(),
        header: format!("Deaths: {deaths}"),
        location: HudLocation::Right,
    );
}

rule "Count deaths" on died {
    deaths += 1;
}
```

* `player deaths` is a player variable: every player has their own.
  Inside a player rule, `deaths` means the event player's.
* `rule "…" on joined` runs when a player joins; `on died` when one dies.
  Without `on`, a rule runs once for the whole game.
* Actions and values are the Workshop's, but their names are OverRust's
  own: often the Workshop name in snake_case (*Small Message* is
  `small_message`), sometimes shorter (*Sine From Degrees* is `sin_deg`).
  They differ from OverPy's names too. Each entry of
  [the reference](reference/README.md) gives the Workshop name, and a
  Workshop or OverPy name written by mistake gets an error whose "did you
  mean" names the OverRust one. Arguments can be named and given in any
  order; the ones you leave out take the Workshop's defaults.

`overrust compile hello.ovr -o hello.ow` builds it. If something is
wrong, the compiler says where and usually how to fix it:

```text
error[E0410]: cannot find `death` in this scope
  --> hello.ovr:13:5
   |
13 |     death += 1;
   |     ^^^^^ not found
   |
   = help: did you mean `deaths`?
```

`overrust --explain E0410` says more about a code.

## 5. The everyday commands

| | |
|---|---|
| `overrust check main.ovr` | Errors and warnings only (what the editor shows). `--fix` writes the fixes diagnostics carry (a missing `;`, `=` in a condition) back to the source; `--fix-guesses` adds the nearest name for a misspelt one. |
| `overrust fmt *.ovr` | Format in place; `--check` lists unformatted files. |
| `overrust stats main.ovr` | Elements used, variables, subroutines, strings, the heaviest rules, and the largest rules by estimated size against the game's 98 KB per rule (provisional, as W0503's; `rule_sizes` in `--json` has every rule). `--by-function` adds where the elements go, by source function and rule, std functions included (own and total elements, calls; a clearly labelled glue row; they add up to the program); `--variables` where the variables go (declared, struct fields, pooled locals, a rule's own locals, subroutine slots, hoist temporaries; each column adds up to its total); `--json` writes the whole report as one JSON object; `--top N` limits the rows. Report only: the compiled text is unchanged. What one call of each std function costs is in [std-costs.md](std-costs.md). Given Workshop text (`game.ow`), it reports the text as written, not an optimised version of it; `--optimise` reports that instead. The `mode` line says which. |
| `overrust simulate main.ovr` | Run the program headless: every action it takes on the game. |
| `overrust cost main.ovr` | Profile: which rules, conditions and actions cost the most work, with suggestions. |
| `overrust explain main.ovr` | What optimisation saved or spent, by pass, by rule and by source line. |
| `overrust test main.ovr` | Run the `#[test]` functions in the simulator ([testing.md](testing.md)). |
| `overrust decompile game.ow` | Turn Workshop code copied from the game into OverRust. |

`simulate` runs the program in one simulated world of four players, with
an event for each every few seconds and no deaths (this default world is
not `skirmish`, in which a player dies every 10 s). `--scenario NAME` runs
one named world instead (`skirmish`, `duel`, `full`, `brawl`, `bots`); a
list is an error, as `simulate` runs one world.
Rules whose event never happened in the run (nobody leaves the default
world, so a `Player Left Match` rule never runs there) are named in a note
on standard error, by `compare` too: the run says nothing about them.
`cost` plays a 2v2, a full 6v6 and a heavy 6v6 brawl by default
(`--scenario` picks others), for 60 s each (`--seconds`): long enough to
leave a warmup. If a run ends while a rule is still in a wait it began at
the start, as a warmup's is, the report says so and how long to run. Between them you can see what a program does
and what it costs before taking it into a match. They are
estimates from a model of the game; the Workshop itself is what counts.

`cost` counts work by class (actions, values, condition checks, custom
strings, raycasts, array elements visited, entities created, ...), each
per second and in the busiest tick. Rule conditions are counted twice:
every tick, as the simulator runs them, and "on change", as a Blizzard
developer described the game doing it (checked again only when an input
may have changed; unverified until in-game checks A18 to A20).
`--conditions on-change` ranks by the second. The game's `Server Load` is
estimated only with `--prices FILE`, prices measured in game by the load
harness (`verify/load/`); the report then gives the load each scenario
adds, with its 95% interval, and names the classes without a price.
`--json` writes the whole report as JSON.

`--prices fitted-2026-12-13` is the opt-in alternative to today's work units
(named `registered`, the default, which prints no load): a fitted, versioned
price table in the harness's load units (`Server Load Average`), fitted to
the load figures recorded to 2026-12-13. **It is experimental and has not
been validated on independent data.** In it an action's own cost is about 0
(assumed 0), a value in a rule condition costs about 4 action-side values on
average (about 2 to 6, depending on what it reads: a clock the most), a
Create plus Destroy of a HUD text, an in-world text or an icon about 650 to
700, and of an effect or a beam about 3,000. Each scenario gets an estimate with an interval from the fit's
covariance and a 12.4% between-session term, 3.18 standard deviations each way
because the data are four sittings. It covers the priced classes only (a second
interval adds the fit's own bounds for the classes assumed 0), and with a whole
sitting left out, intervals made this way held about 90% of its readings (24 of
26). Effects, beams and icons were measured in one sitting, so how far their
prices move between sittings is unknown; `--json` gains `load_estimate`
(only with the flag), with each price's experiment and session. Only create and destroy pairs were measured, at 4 a tick (HUD texts at 4 and 9): the two halves have no prices of their own, and the report marks a program's rate as extrapolated outside those doses. A destroy action beyond one per create has a small price of its own. Work with no
price is counted and reported as **not priced**, never as 0: Nearest
Walkable Position, progress bars, player state re-issues, array copies and bots present
(so the estimate is low by their load). Actions, condition checks, calls,
`Start Rule` and reevaluation are reported as **assumed 0**: the fit's
intervals for them hold 0 (the one for `Start Rule` is mostly negative, which
is a misfit). One **known underestimate**: a condition on `Distance Between`
whose inputs do not change is charged nothing, and in game 50 such rules added
3 to 7 load; the report counts a program's rules of that form. A condition that gives a player as a point (`Distance Between(Event Player, p)`) is charged every check by this table only: the registered `on change` counts miss that the player walks, and stay so to keep figures comparable (`cond.unchanged` in [fidelity.md](fidelity.md)). The table is a draft (chi2/dof 2.8; the bar is 2), and the
tick budget (`sched.tick-budget`, 100,000 units of an action 1 and a value
0.25) stays in the registered units: it has no fit yet, because no closure
has been tied to a measured amount of work.

The table before it, `fitted-2026-12`, still works so that old figures can be
reproduced, but it is **superseded**: a pre-registered validation in game
falsified its prices of effects and beams (about 4 times too low), of
destroys that find nothing, and of `Destroy All`. The report says so.

A scenario stops at the first tick that passes one of the simulator's caps
(50,000 actions, the provisional budget of 100,000 work units, nested calls,
memory bounds), and its figures then cover only the ticks that ran: the
report prints `WARNING: clipped in the NAME scenario`, with the cap and the
tick, and `clipping: none` when none did. Do not compare the work of a
clipped scenario: two builds that both clip report the same figure. `--json`
has `clipped` at the top, and in each scenario a `clipped` object:
`clipped`, `ticks` (clipped), `by_cap` (the count for each cap), `cap`,
`limit`, `first_tick`, `ticks_run` and `ticks_requested`. See
[fidelity.md](fidelity.md#clipped-runs).

`simulate --json` writes the result of the run as one line of JSON on
standard output (the text report is not printed), with every number as the
simulator computed it, not rounded to two decimals. Numbers are the
game's 32-bit values written exactly as 64-bit numbers: 0.1 appears as
`0.10000000149011612`. The object starts with `"schema": 2`, which changes
if a field changes meaning (schema 2 added `clipped`). It works with
`--seconds`, `--scenario` (one world), `--no-opt` and the other compile
options. The object has:

* `config`: `scenario` (`"default"` or the world's name), `seconds`,
  `ticks`, `players`, `event_period`, `rare_event_period`,
  `death_period`, `bots`, and `seed` (a string: it may exceed 2^53).
* `stop`: `null` when the run reached its end, otherwise `reason`
  (`action_limit`, `work_limit`, `call_depth`, `resource_limit`,
  `halted`), `tick`, `seconds`, `message` and `source`.
* `clipped`: whether a simulator cap cut the run short, always present:
  `clipped`, `ticks` (clipped: 0, or 1, a run stopping at its first),
  `by_cap` (that count for `sched.action-cap`, `sched.tick-budget`,
  `sim.call-depth`, `sim.array-len` and `sim.effects`), `cap` and `limit`
  (`null` when not clipped), `first_tick`, `ticks_run` and
  `ticks_requested`. The `work` of a clipped run covers `ticks_run` ticks,
  where its `*_per_tick` figures divide by `ticks_requested`; do not compare
  it with another run's. The text report prints a `WARNING: clipped` line.
* `effects_total`: the number of actions on the game. `effects`: those
  actions (all of them, or the first `--limit N`), each with `tick`, `seconds`,
  `action`, `args`, `text` (as the text report shows it) and `source`
  (`null` when unknown).
* `globals`: each named global (the compiler's `_` temporaries left out)
  with its Workshop variable `index`, `name`, `value` and `text` (the
  text report's rendering). `player_variables`: one entry per player
  (`player`, `variables`), the same shape.
* `work`: `actions`, `values`, `actions_per_tick`, `values_per_tick`,
  `peak_actions`, `peak_values`. `reliance`: what the run rests on that
  is not measured in game (`id`, `evidence`, `count`, `first_tick`,
  `source`, `summary`).

Values: a number is a JSON number, a Boolean `true`/`false`, null `null`,
text a string, a vector `[x, y, z]`, an array a nested array, a player
`{"player": n}`, an enum constant `{"enum": "name"}` and a value the
simulator does not model `{"opaque": "#xxxxxx"}`. A three-number array and
a vector look alike; `text` tells them apart (`{1, 2, 3}` or `(1, 2, 3)`).

### Exit codes

For scripts and CI, every command ends with one of three:

| Code | Meaning |
|---|---|
| 0 | It did what was asked. Warnings do not change that |
| 1 | The program has an error, a test failed, `fmt --check` found a file not formatted, `analyze --deny` found something, `compare` found a difference, or a package could not be fetched |
| 2 | The command itself cannot run: an unknown option, a file that cannot be read, no package here, a `--filter` that fits no test. `compare` also where one of the two programs does not compile |

## 6. Bigger programs

Split a program into files with `mod`: `mod zone;` in `main.ovr` includes
`zone.ovr` from the same directory, and `pub` items are shared.
[examples/zone](../examples/zone) is a small king-of-the-hill mode built
that way; [examples/streaks.ovr](../examples/streaks.ovr) shows enums,
constants, inlined functions and subroutines;
[examples/koth-std](../examples/koth-std) is a whole king-of-the-hill mode
on the standard library's `Stage`, `Clock` and `Circle`.

Where to go next:

* [The tutorial](tutorial.md): a small team mode, built and tested in five steps.
* [The language guide](language.md): every construct.
* [Diagnostics](diagnostics.md): every error and warning code.
* [STATUS](STATUS.md): what works, what is verified in game, what is next.
