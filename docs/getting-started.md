# Getting started

From nothing to a program running in Overwatch in about ten minutes.

## 1. Install

OverRust is one executable with no runtime. Build it with Rust 1.85 or
newer:

```text
git clone https://github.com/overrust/overrust
cd overrust
cargo build --release        # target/release/overrust(.exe)
```

Put `target/release` on your `PATH`, or copy the executable somewhere that
is. `overrust --version` should answer.

For the editor, install the VS Code extension in
[editors/vscode](../editors/vscode/README.md). It gives you errors as you
type, hover, completion, go to definition, rename and formatting, plus a
command that compiles and copies the result for the game.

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

## 4. The everyday commands

| | |
|---|---|
| `overrust check main.ovr` | Errors and warnings only (what the editor shows). |
| `overrust fmt *.ovr` | Format in place; `--check` lists unformatted files. |
| `overrust stats main.ovr` | Elements used, variables, the heaviest rules. |
| `overrust simulate main.ovr` | Run the program headless: every action it takes on the game. |
| `overrust cost main.ovr` | Profile: which rules, conditions and actions cost the most work, with suggestions. |
| `overrust decompile game.ow` | Turn Workshop code copied from the game into OverRust. |

`simulate` and `cost` play simulated games (a 2v2, a full 6v6 and a heavy
6v6 brawl by default; `--scenario` picks others), so you can see what a
program does and what it costs before taking it into a match. They are
estimates from a model of the game; the Workshop itself is what counts.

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
