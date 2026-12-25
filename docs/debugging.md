# Debugging and tracing

OverRust programs run in the game's server, where nothing can be paused
or inspected. They also run in OverRust's simulator of the Workshop, and
there the debugger can stop them anywhere and show them in source terms:
the line, the function (inlined or a subroutine), the locals, the
globals and every player's variables. The simulator is the one `test`,
`simulate` and `analyze --simulate` use, so what the debugger shows is
what those commands see.

There are four ways in:

| | for |
|---|---|
| VS Code (`overrust` debugger) | breakpoints in the editor, the Variables and Watch views, stepping back |
| `overrust debug FILE` | a command-line debugger, interactive or scripted |
| `overrust trace FILE` | everything a run did, line by line, or where the work went |
| `overrust mcp` | the same tools for AI agents (Model Context Protocol) |

## What it can do

- **Breakpoints** on any line with code (a breakpoint on a line with no
  action of its own, such as a `let` the compiler folded, moves to the
  next line that has one, and says so). A `continue` compiles to no
  action, so a breakpoint on one is refused: put it on its `if`.
  Conditions (`score > 10`), hit
  counts (`3`, `>= 3`, `% 2`) and logpoints (`score is {score}`), which
  print instead of stopping.
- **Stepping** over, into and out of functions. Inlined functions are
  frames of their own, as subroutines are: a breakpoint on a call stops
  at the call, and Step Into enters it without running anything.
  Stepping over a loop stops at each turn.
- **Stepping back** and **reverse continue**. The simulator is
  deterministic, so the debugger goes back by running the program again
  from the start, silently, to the action before. Values you set in the
  debugger are set again in the replay.
- **Variables**: the locals in scope at the stop (with enum values by
  name, structs by field, arrays element by element, arrays of structs
  element by element with their fields), the event player
  and the event's other values, the action about to run and its
  arguments, the globals, and each player's variables. The compiler's
  own variables are grouped apart. A `#[packed]` struct shows by field
  like any other, and a field can be set on its own; a packed local
  shows as not live where its variable may hold another local's fields.
- **Watchpoints**: stop when a variable changes, showing its old and
  new value. A watchpoint is on a whole variable, so a packed struct's
  field cannot have one of its own.
- **Exception stops**: before an action that would crash the server
  (too many actions in one tick), a call that would nest too deeply, a
  failed `assert` in a test, or (when switched on) any `Log To
  Inspector`.
- **Threads**: every rule run and started subroutine, with what it is
  waiting for.

## The command-line debugger

```
overrust debug game.ovr
overrust debug game.ovr --test scores
overrust debug game.ovr --commands session.txt
```

```
(ovr) break 12
breakpoint 1 at game.ovr:12
(ovr) run
stopped at game.ovr:12 (breakpoint 1), 0.00 s, action 4
  game.ovr:12: Modify Global Variable("score", Add, 6)
(ovr) print score
score = 0
(ovr) next
stopped at game.ovr:13 (step), 0.00 s, action 5
  game.ovr:13: Wait(0.10, Ignore Condition)
(ovr) back
stopped at game.ovr:12 (step), 0.00 s, action 4
```

| command | short | does |
|---|---|---|
| `break FILE:LINE [if COND]` | `b` | set a breakpoint (`FILE:` may be left out) |
| `log FILE:LINE MESSAGE` | | a logpoint: prints MESSAGE, `{expr}`s replaced |
| `delete [FILE:LINE]` | `d` | remove one breakpoint, or all |
| `watch EXPR` | `w` | stop when the variable changes |
| `catch KIND...` / `catch none` | | exception stops: `action-limit`, `call-depth`, `assert`, `log` |
| `run`, `continue` | `c` | run to the next stop |
| `next` | `n` | the next line, over calls and waits |
| `step` | `s` | the next line, into calls |
| `finish` | `f` | out of the current function |
| `back` | | the previous line |
| `rc` | | back to the previous breakpoint hit |
| `goto N` | | to the Nth action of the run |
| `restart` | | from the start |
| `print EXPR` | `p` | evaluate an expression |
| `set NAME = EXPR` | | change a variable |
| `locals`, `globals`, `event`, `action`, `players` | | a scope's variables |
| `stack` | `bt` | the call stack |
| `threads` | | the threads and what they wait for |
| `effects [N]` | | the last N things done to the game |
| `list` | `l` | the source around the stop |
| `quit` | `q` | |

With `--commands FILE` (or commands piped in), each command is echoed
before its output, so a session can be kept as a script and its output
compared.

### Expressions

`print`, conditions, watches and logpoints take a small expression
language: names (locals first, then globals, then the event player's
variables), struct fields (`zone.radius`), array elements (`log[2]`), fields of an
array of structs' elements (`zones[1].radius`),
`players[K].NAME` (player K's variable), `event_player`, `tick`, `time`,
numbers, strings, `true`/`false`/`null`, `+ - * / %`, comparisons, `&&`,
`||` and `!`.

A local the compiler replaced by its value (a `let` of a constant, an
inlined function's parameter) shows that value; one it replaced by an
expression it could not evaluate ahead of time shows as `<inlined>`.

The Workshop has no local variables, so the compiler keeps locals in
global or player variables, and gives one variable to several locals
whose lifetimes do not overlap. A local's value is shown from its first
assignment until another local takes its variable (until its last use,
for a variable that other rules share between their waits). A local the
compiler reads in another variable (`let t = g;`, or a parameter given
`g`) shows until that variable may change. Elsewhere it shows as
`<not live here>`. One case can still show another value: with
`--goal size`, code the compiler shares between places is shown as one of
them (`--no-opt` shows it right).

A `#[subroutine]`'s parameter that its body never reads is not passed by
any call, and shows as `<never read>`; so does such a field of a struct.

Two runs of one `#[subroutine]` that overlap (it waits, and another rule
calls it meanwhile) share its variables, in the game too. Each then shows
the value the variable holds, which is what the code will read, even when
the other run wrote it (W0109 and W0110 warn about this).

In recursion, a subroutine that calls back into itself (or into a
function that calls it) saves the values it still needs on a stack
before the call, and restores them after it. The callee reuses the
caller's variables. So each caller's frame shows its saved values from
the stack, read from the top down, one frame at a time. In
`n * fact(n - 1)` the call saves a copy of `n` the expression made, and
the frame shows it as `n`. Its other locals and parameters, which nothing reads after the
call, and values the call saved
only as part of a larger expression (`(n * 2) * fact(n - 1)`), show as
`<not live here>`. A saved value can be read and used
in expressions, but not set. A frame stopped while saving or
restoring (on the call's line, between the save and the end of the
restore) also reads its values from the stack.

## VS Code

The extension (editors/vscode) contributes the `overrust` debugger. Open
a `.ovr` file and press F5, or add a launch configuration:

```json
{
  "type": "overrust",
  "request": "launch",
  "name": "Debug a test",
  "program": "${file}",
  "test": "scores",
  "stopOnEntry": false
}
```

| setting | meaning |
|---|---|
| `program` | the file to debug (OverRust or Workshop text) |
| `test` | a `#[test]` function to debug, in the test world |
| `seconds` | how long the game runs (default 60) |
| `seed` | the random seed |
| `stopOnEntry` | stop before the first action |
| `optimize` | debug the optimised build (default true) |
| `goal` | the build's `--goal`: `size`, `balanced`, `speed` or a number |

Without `goal`, a program is debugged with the `overrust.goal` setting, as
*Compile and Copy* builds it, and a test with `balanced`, as tests run.

The Debug Console evaluates expressions, and takes two commands:
`:effects [N]` (the last things the program did) and `:goto N`.

## Tracing

```
overrust trace game.ovr --seconds 5
overrust trace game.ovr --var score --no-actions
overrust trace game.ovr --test scores --line 12 --values
overrust trace game.ovr --summary
overrust trace game.ovr --goal size --experimental outline
```

A trace lists each action with its time, its number in the run, its
source line and its thread; `--var` adds variable changes (old and new
value), and thread starts and ends are always there. `--summary` prints
the actions run per source line and per thread, the busiest tick and
the changes per variable: where a run's work went. `--message-format
json` writes the trace as one JSON object. A trace (and `debug`) runs
the build `compile` writes with the same `--goal` and `--experimental`
(or `--no-opt`), so the actions it lists are the ones that build has.

A trace keeps at most `--limit` entries (100,000 by default; about 50
bytes each), and says when it was cut; the summary always counts the
whole run.

## For AI agents

`overrust mcp` serves the compiler, analysis, tests, simulator, profiler,
tracer and debugger over the Model Context Protocol. Add it to an
agent's MCP servers as the command `overrust` with the argument `mcp`.
The debugging tools (`overrust_debug_start`, `overrust_debug_command`,
`overrust_debug_stop`) take the commands of `overrust debug`.

## How it works

The debugger runs the compiled program, read back from its Workshop
text, in the simulator. The compiler's source map gives each action its
source line and the chain of calls it was inlined through; the
compiler's debug information gives the names in scope at each statement
and the Workshop variable each one lives in. The simulator calls the
debugger before each action, after each variable change and when a
thread waits or ends; without a debugger attached it costs one branch
per action. Watching a run changes nothing in it: the test suite runs
programs with and without an observer and compares every effect,
variable and count.

## Limits

- The simulator models the Workshop, not the whole game: heroes do not
  move or fight unless the program makes them (see the testing guide's
  test world). A run in the debugger is a run in the simulator.
- Stepping back replays from the start: on a long run each step back
  takes as long as running to that point (the simulator runs millions
  of actions a second).
- A value the compiler folded into the code it is used in has no
  variable to watch or set.
