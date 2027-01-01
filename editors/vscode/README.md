# OverRust for VS Code

Editor support for [OverRust](https://github.com/Sepinz/overrust/blob/main/README.md), the Rust-inspired language
for the Overwatch Workshop.

* **Diagnostics as you type**, the same ones `overrust check` prints, with
  quick fixes for misspelt names. The static analysis's findings (W06xx:
  loops that never wait, recursion, leaked texts and effects, races
  across waits...) appear too; heuristic ones are faint hints, not
  problems.
* **Hover** for types, signatures, doc comments and the Workshop name of
  every action and value.
* **Go to definition, find references, highlights and rename** across the
  files of a program (`mod` included).
* **Completion** for variables, functions, catalog actions and values,
  `Enum::` variants, `.` methods and `on` events; **signature help** while
  typing arguments.
* **Formatting** (on save by default) and an **outline** of each file.
* **Element hints:** each line shows the Workshop elements it costs at its
  end, and what it costs unoptimised when optimisation changed it. **Type
  hints** show what a `let` without a type was inferred to be, and
  **parameter hints** name the parameter each argument of a call goes to
  (VS Code's `editor.inlayHints.enabled` controls them).
* **Semantic highlighting** tells a function from a variable, a
  parameter, an enum variant or an event, and the game's own names from
  the program's.
* **Folding** of blocks, items and runs of comments; **workspace symbols**
  (`Ctrl+T`) over the open programs and the `.ovr` files of the folder;
  **call hierarchy** (callers and callees of a function or rule).
* **Run test:** a lens above each `#[test]` function runs `overrust test`
  for it and shows the report in the *OverRust* output.
* **Test Explorer:** the *Testing* view lists the `#[test]` functions of
  every `.ovr` file of the workspace, by file, as the language server
  finds them (the list follows edits, saves and files created or
  deleted). *Run* runs each chosen test on its own (`overrust test ROOT
  --filter NAME --exact --message-format json`, from the program's root
  file) and shows it passed, failed (with the assert's message, its line,
  and the last actions on the game) or skipped; an `#[ignore]` test is
  skipped unless it is run by itself. Stopping a run stops the test that
  is running (it and the rest show as skipped). *Debug* starts the
  debugger on one test (its verdict shows in the debug session, not in
  the Testing view).

  The lens and the Test Explorer need `overrust test --exact`, new after
  1.0.0-rc.3. With an older `overrust` they fall back to `--filter` alone
  (noted in the *OverRust* output), which also runs the tests whose names
  contain the name; only that test's result is shown.
* **Quick fixes** come from the compiler: a missing `;`, `=` in a
  condition, and the nearest name for a misspelt one (see
  [diagnostics](https://github.com/Sepinz/overrust/blob/main/docs/diagnostics.md#fixes)).
* **Commands:** *Compile and Copy Workshop Code* (`Ctrl+Shift+B`, or the
  button in the editor title) puts the compiled program on the clipboard,
  ready for *Paste Rule Set* in the game. *Show Cost Profile*,
  *Simulate*, *Run Tests*, *Explain Optimisation* and *Analyze* show
  `overrust cost`, `simulate`, `test`, `explain` and `analyze --all
  --simulate` for the file.

**OverPy projects** (`.opy`) get OverRust's diagnostics as you type too,
and the commands work on them. Open any file of the project: a
file with `#!mainFile` is checked as part of its main file. Hover,
completion and the other features are for OverRust files only. If the
OverPy extension already reports errors for you, turn `overrust.overpy`
off.

Everything comes from the `overrust` executable (`overrust lsp`), so the
editor and the compiler always agree.

## Install

Download the `.vsix` for your system from the
[releases page](https://github.com/Sepinz/overrust/releases) and run
`code --install-extension overrust-<platform>.vsix` (or *Extensions >
... > Install from VSIX*). It bundles the compiler.

To build it yourself, with `overrust` on your `PATH` (or `overrust.path`
set to it):

```text
cd editors/vscode
npm install
npx @vscode/vsce package
code --install-extension overrust-1.0.0-rc.10.vsix
```

A copy of the binary in `editors/vscode/bin/` before packaging is
bundled, as the release workflow does.

## Settings

| Setting | Default | |
|---|---|---|
| `overrust.path` | `overrust` | The executable. Left at `overrust`, the bundled one is used if there is one, else `overrust` on `PATH`. |
| `overrust.goal` | `balanced` | `--goal` for *Compile and Copy* and for debugging a program. |
| `overrust.overpy` | `true` | Check OverPy (`.opy`) files too (restart the extension after changing it). |
| `overrust.simulateSeconds` | `10` | Game seconds *Simulate* runs. |
| `overrust.costSeconds` | empty | Game seconds *Cost Profile* runs each scenario; empty leaves it to `overrust cost` (60 s, past a warmup). |
| `overrust.elementHints` | `true` | Show each line's elements at its end (type and parameter hints are not affected). |
| `overrust.trace.server` | `off` | Log protocol messages to the *OverRust* output. |

## Tests

```text
npm run test:grammar    # tokenizes the repository's programs with this grammar
npm run test:server     # drives `overrust lsp` with VS Code's JSON-RPC library
```
