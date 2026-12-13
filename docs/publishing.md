# Share your mode on workshop.codes

How to go from a finished project to a listing on
[workshop.codes](https://workshop.codes), the community site where
Workshop modes are shared by their share codes.

## 1. Check the limits

Run these in the project folder before every release:

```text
overrust check
overrust test
overrust stats
overrust analyze
```

* `overrust check` must report no errors. Read the warnings too.
* `overrust test` runs the `#[test]` functions in the simulator
  ([testing.md](testing.md)).
* `overrust stats` prints the element count against the game's limit
  (32,768), the global and player variables used (128 of each), and the
  heaviest rules. The compiler refuses a program over these limits
  ([language.md](language.md#workshop-limits)).
* `overrust analyze` reports what can crash a server or slow it down:
  loops that never wait, heavy ticks, effects and texts never removed.
  `overrust analyze --simulate` also runs the program in simulated games.

The game also limits the size of one rule (under 98 KB as its Script
Diagnostics measures it, which is far more than the rule's text: about 30 bytes per number literal, 37 per global variable read, 31 per player variable read, 34 per bare variable name, 16 per value call, 23 per enum literal, 10 per action and 1 per character of a string); a paste over it is refused with "CUSTOM GAME SETTINGS TOO LARGE". The compiler
estimates this and warns (W0503) when a rule is near or over the limit; the
estimate is provisional, so a rule it does not warn of can still be refused
when it is pasted.

## 2. Compile the final paste

```text
overrust compile -o mode.txt
```

writes the Workshop text to `mode.txt`.

```text
overrust compile --copy
```

copies it to the clipboard instead. Inside a project folder neither
needs a file name. In VS Code, *OverRust: Compile and Copy Workshop Code*
(`Ctrl+Shift+B`) does the same.

Publish the default build. `--no-opt` and `--test NAME` are for
debugging; `--experimental` enables optimisations not yet verified in
the game. `overrust compile --help` lists every option.

## 3. Get a share code

1. In the game, create a custom game and open its **Workshop**.
2. Choose **Paste Rule Set** with the text on the clipboard.
3. Play it once: check the lobby settings and that the rules run.
4. From the custom game's settings, create a share code. The game
   uploads the settings, rules included, and gives a short code that
   other players enter to import them.

Keep a note of which code belongs to which version of your source.

## 4. Keep the source in Git

`overrust new` writes a `.gitignore` that keeps the built `mode.txt` out
of Git: the source is what you keep. Commit `overrust.toml`,
`overrust.lock` and the `.ovr` files.

Tag each version you publish, with the version from `overrust.toml`:

```text
git tag v1.2.0
git push origin v1.2.0
```

A tag lets you rebuild the exact text behind a share code, and gives a
bug report a version to point at. If the source is public, link the
repository in the listing so others can read it, report problems and
build it themselves.

## 5. The listing

A workshop.codes listing should tell a player what the mode is, how to
get it and what changed. Have these ready:

* **The share code**, from step 3.
* **A description**: what the mode is, how to play, the controls, the
  heroes and maps it supports, and the number of players.
* **A changelog**: what each version changed, newest first, with the
  share code of each.
* **Credits**: who made it, and anyone whose ideas, code or assets it
  uses.
* **The source link**, if it is open source.

### Template

Copy this into the listing's text and fill it in. The last line is
optional.

```markdown
## About

<What the mode is, in one or two sentences.>

## How to play

- <Goal of the game.>
- <Controls: which button does what.>
- <Players: how many, which heroes, which maps.>

## Changelog

### v1.2.0 (<date>), code `<SHARE CODE>`

- <What changed.>

### v1.1.0 (<date>), code `<SHARE CODE>`

- <What changed.>

## Credits

- <Your name>: design and code.
- <Others and what they contributed.>

## Source

<https://github.com/you/your-mode> (tag `v1.2.0`)

---

Made with [OverRust](https://sepinz.github.io/overrust).
```

The lobby description that `overrust new` writes into the `settings`
block (`"NAME, made with OverRust."`) is shown in the game. Edit it in
the source like any other setting.
