# Source maps

`overrust compile --source-map FILE` writes, next to the Workshop text,
where each line of that text came from. Editors, profilers, test runners
and debuggers use it to point at the source line behind an action the game
shows, an action a simulation counted, or a line of Workshop text.

```sh
overrust compile main.ovr -o main.ow --source-map main.map
```

## Format

One JSON object:

```json
{"version":1,"file":"main.ow","sources":["main.ovr"],
 "origins":[[0,11,5,-1],[0,4,5,0],[0,13,5,-1],[0,4,5,2]],
 "lines":[[18,1],[22,3]]}
```

| Field | Meaning |
|---|---|
| `version` | Format version, `1`. A new version is used only if an existing field changes meaning; new fields may be added to version 1. |
| `file` | The output file, as given to `-o` (`-` for standard output). |
| `sources` | The source files, as the compiler opened them. |
| `origins` | `[source, line, column, parent]` for each place code came from. |
| `lines` | `[output line, origin]` for each output line with a known origin, in output order. |

In an origin:

- `source` is an index into `sources`;
- `line` and `column` are where the source statement starts, both 1-based,
  with the column counted in characters (as in `--message-format json`);
- `parent` is the origin this statement was inlined into, or `-1`. The
  statements of an inlined function have the call as their parent, and the
  call has its own parent if it was itself inlined, so following `parent`
  gives the whole call chain, innermost first. A parent always comes
  before its children in `origins`.

In a line, `output line` is a line of the Workshop text, starting at 1, and
`origin` an index into `origins`.

In the example, output line 18 comes from line 4 (inside a function)
inlined at line 11, and output line 22 from the same line 4 inlined at
line 13.

## What maps where

- An action maps to the statement it was compiled from. A statement that
  compiles to several actions maps each of them to itself.
- The `If`, `Else If`, `Else` and `End` lines of an `if` map to the `if`;
  the `While`/`For` line and the `End` of a loop map to the loop.
- The actions of an inlined function map to the statements of its body,
  with the call as their parent. The `While` and `Break` that implement
  an early `return` map to the call.
- Compiling Workshop text maps its output to the input's lines.
- Rule headers, conditions and the settings block have no entry.
- Optimisations keep origins: an action that was folded or simplified
  keeps the origin of the statement it came from. When an optimisation
  merges several statements into one (outlining a repeated sequence into a
  subroutine, hoisting a computation out of a loop), the result has the
  origin of one of them, or none; `overrust explain` reports what each
  optimisation did and where.

OverPy input has no origins yet, so its map has empty `origins` and
`lines`.
