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

## 2. A first program

Save this as `hello.ovr` (it is also [examples/hello.ovr](../examples/hello.ovr)):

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
* Actions and values are the Workshop's, in snake_case: *Small Message* is
  `small_message`. Arguments can be named and given in any order; the ones
  you leave out take the Workshop's defaults.

## 3. Compile and paste

```text
overrust compile hello.ovr -o hello.ow
```

Open `hello.ow`, copy all of it, and in the game open a custom game's
**Workshop** and choose **Paste Rule Set**. In VS Code,
*OverRust: Compile and Copy Workshop Code* (`Ctrl+Shift+B`) does both steps.

If something is wrong, the compiler says where and usually how to fix it:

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

## 4. The everyday commands

| | |
|---|---|
| `overrust check main.ovr` | Errors and warnings only (what the editor shows). `--fix` writes the fixes diagnostics carry (a missing `;`, `=` in a condition) back to the source; `--fix-guesses` adds the nearest name for a misspelt one. |
| `overrust fmt *.ovr` | Format in place; `--check` lists unformatted files. |
| `overrust stats main.ovr` | Elements used, variables, the heaviest rules. |
| `overrust simulate main.ovr` | Run the program headless: every action it takes on the game. |
| `overrust cost main.ovr` | Profile: which rules, conditions and actions cost the most work, with suggestions. |
| `overrust explain main.ovr` | What optimisation saved or spent, by pass, by rule and by source line. |
| `overrust test main.ovr` | Run the `#[test]` functions in the simulator ([testing.md](testing.md)). |
| `overrust decompile game.ow` | Turn Workshop code copied from the game into OverRust. |

`simulate` runs the program in one simulated world of four players.
`cost` plays a 2v2, a full 6v6 and a heavy 6v6 brawl by default
(`--scenario` picks others). Between them you can see what a program does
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

## 5. Bigger programs

Split a program into files with `mod`: `mod zone;` in `main.ovr` includes
`zone.ovr` from the same directory, and `pub` items are shared.
[examples/zone](../examples/zone) is a small king-of-the-hill mode built
that way; [examples/streaks.ovr](../examples/streaks.ovr) shows enums,
constants, inlined functions and subroutines.

Where to go next:

* [The language guide](language.md): every construct.
* [Diagnostics](diagnostics.md): every error and warning code.
* [STATUS](STATUS.md): what works, what is verified in game, what is next.
