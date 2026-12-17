# Using OverRust with AI assistants

AI writes, OverRust checks. An assistant can write OverRust code
quickly, but it does not know what the game accepts. The compiler and
the simulator do. `overrust mcp` gives an assistant both, so it can
check and test its own code before you paste anything into the game.

## Why check

* **Assistants invent Workshop functions.** They write names that look
  right and do not exist. `overrust check` reports each one, often with
  the name it meant:

  ```text
  error[E0443]: cannot find function `set_player_variable`
   --> main.ovr:3:5
    |
  3 |     set_player_variable(event_player(), 0, 1);
    |     ^^^^^^^^^^^^^^^^^^^ not found
    |
    = help: did you mean `set_player_var`?
  ```

* **OverRust's names differ from the Workshop's.** The Workshop's
  *Wait* is `wait`, *Modify Global Variable* is `modify_global_var`, and
  *All Teams* is `Team::AllTeams`. The suggestions above map one to the
  other. They are guesses by spelling, so read them: for a name with no
  close match the guess can be unrelated. The
  [reference](reference/README.md) gives each OverRust name with the
  Workshop name the game shows.
* **The game has limits.** 32,768 elements, 128 global and 128 player
  variables ([language.md](language.md#workshop-limits)), and a server
  that crashes when a tick does too much work. The compiler checks the
  first two; `overrust analyze` finds heavy ticks, loops that never wait
  and effects never removed.
* **Pasting is slow.** A mistake found in the game costs a paste, a
  lobby and a test by hand. The same mistake found by `check` or a test
  costs a second.

## Connect the server

`overrust mcp` is a Model Context Protocol server on standard input and
output. Any assistant that supports MCP servers can run it. `overrust`
must be on your `PATH` (see [getting-started.md](getting-started.md)),
or give its full path as the command.

Most assistants take a JSON entry like this one. Where it goes, and the
name of the outer key, depend on the assistant: see its documentation
for adding an MCP server.

```json
{
  "mcpServers": {
    "overrust": {
      "command": "overrust",
      "args": ["mcp"]
    }
  }
}
```

The server tells the assistant how to use it when it starts, and serves
the documentation as resources (`overrust://docs/language`,
`overrust://docs/diagnostics`, and others).

## The tools

Every tool that works on a program (all but `overrust_compare`,
`overrust_debug_command`, `overrust_debug_stop` and `overrust_docs`) takes `path`, a file (`.ovr`, `.ow`, `.opy` or `.txt`),
or `source`, the program's text. `overrust_compare` takes `a`/`a_source`
and `b`/`b_source`. With `source`, OverRust and Workshop text
are told apart by their rules (`rule "..." {` against `rule("...")`);
`file_name` (for example `"main.ovr"` or `"mode.txt"`) settles it.

| Tool | What it does | Arguments besides `path`/`source` |
|---|---|---|
| `overrust_check` | every diagnostic, with the lines they point at | `no_opt` |
| `overrust_compile` | the Workshop text to paste, then diagnostics | `no_opt`, `portable`, `test` |
| `overrust_stats` | element count against the limit, variables and subroutines declared and used, heaviest rules, each rule's estimated size against 98 KB (provisional); Workshop text as written (its `mode` line says so) | `optimise` (Workshop text: after the optimiser) |
| `overrust_analyze` | server crashes, infinite loops, leaks, races | `simulate`, `all`, `seconds` |
| `overrust_test` | runs the `#[test]` functions in the simulator | `filter`, `seed`, `ignored` |
| `overrust_simulate` | runs the program and lists what it does to the game | `seconds`, `test`, `scenario` (one world), `json`, `limit` (with `json`) |
| `overrust_cost` | where the elements and the server's work go (Workshop text as written) | `seconds`, `test`, `optimise` |
| `overrust_explain` | what optimisation saved or spent on each line | `no_opt` |
| `overrust_trace` | each action, variable change and thread of a run | `test`, `seconds`, `seed`, `rule`, `line`, `var`, `values`, `summary`, `from`, `limit`, `json` |
| `overrust_format` | the formatted source (the file is not changed) | |
| `overrust_decompile` | OverRust source from Workshop text copied from the game | |
| `overrust_compare` | runs two programs and reports the first difference | `a`/`a_source`, `b`/`b_source`, `file_name`, `seconds` |
| `overrust_debug_start` | starts a debugging session; returns its number | `test`, `seconds`, `seed`, `breakpoints`, `watch`, `stop_on_entry`, `optimize` |
| `overrust_debug_command` | runs debugger commands (`next`, `print x`, `locals`, `back`...) | `session`, `command` or `commands` |
| `overrust_debug_stop` | ends a session | `session` |
| `overrust_docs` | the documentation; without `topic`, lists the topics | `topic` |

The tools run the command-line commands of the same names, so a tool
gives the same answer as `overrust check`, `overrust test` and the
others in a terminal ([debugging.md](debugging.md) covers trace and the
debugger). A call stops after two minutes.

## The loop

1. **Write.** The assistant edits the `.ovr` files.
2. **Check.** `overrust_check` after every edit, until there are no
   errors.
3. **Test.** `overrust_test` runs the tests; `overrust_simulate` shows
   what a run does. A failing test names the assert's line and the last
   actions before it.
4. **Fix.** Back to 1 until check and tests pass. `overrust_trace` and
   the debugger tools show why a run goes wrong.
5. **Measure.** `overrust_stats` for the element count;
   `overrust_analyze` for server hazards.
6. **Paste.** `overrust compile -o mode.txt` or `overrust compile
   --copy`, then **Paste Rule Set** in the game's Workshop. Play it.

Only step 6 needs the game. Ask the assistant to add a `#[test]` for
each rule it writes ([testing.md](testing.md)): the tests keep the next
change honest.

`overrust check --fix-guesses` replaces each misspelt name with the
nearest known one. Read its changes: the nearest name is not always the
right one.

## A prompt to start with

```text
You are writing an Overwatch Workshop mode in OverRust, a Rust-like
language that compiles to Workshop text. Use the overrust MCP tools.

- Read the language guide first (overrust_docs, topic "language").
  OverRust's names differ from the Workshop's: look names up in the
  topics "actions", "values" and "constants" instead of guessing.
- Run overrust_check after every edit and fix every error before going
  on. When a diagnostic says "did you mean", check that the suggestion
  does what you want.
- Write a #[test] for each rule and run overrust_test.
- Before you finish, run overrust_stats and overrust_analyze and report
  the element count and any findings.
- Do not say the mode works in the game: say which checks and tests
  passed.

The mode: <describe it here>.
```
