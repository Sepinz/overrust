# OverPy: observed behaviour

Researched November 2026 against OverPy 9.7 (the npm package, run with
node in `bench/competitors/overpy`, which is not committed). This file
records what OverPy *does*, as seen from outside: the Workshop text it
writes for a given source. It is the evidence behind OverRust's OverPy
front end (`compiler/src/overpy/`), which is written from these
observations and from OverPy's documentation, not from OverPy's source.

## Method

* **Probes.** `node bench/opy_eval.js 'snippet'` compiles a snippet with
  OverPy and prints the Workshop text. By default it adds
  `#!disableOptimizations`, so the output shows the translation itself;
  `--opt` keeps OverPy's optimiser on (a probe rule then needs a side
  effect, or the optimiser removes it). `--player` wraps the snippet in a
  player rule; `--raw` passes it unchanged.
* **Names.** `bench/overpy_names.py` generates `catalog/overpy.tsv`, the
  OverPy spelling of every Workshop action, value and constant. Each
  constant is checked by compiling it and reading back the Workshop name.
* **Corpus.** `bench/opy_corpus.py` fetches public OverPy projects (each
  under its own licence, used only for testing) into
  `bench/competitors/opy-corpus`.
* **Differential test.** `bench/opy_diff.py` compiles each main file with
  OverPy (W1), runs W1 through the OverRust optimiser (W2), compiles the
  `.opy` with OverRust (W3) and migrates it to OverRust source (M). Then
  `overrust compare` runs W2, W3 and M against W1 in every simulated
  world and reports the first difference: an effect, its arguments or
  tick, or the final value of a variable both programs name. Results are
  in [overpy.md](../overpy.md).
* **Errors.** `bench/opy_errors.py` groups OverRust's diagnostics over
  the corpus, which ranks the gaps by how many programs they affect.

## Observations

Each observation below was made with a probe, and each is covered by a
lowering test (`compiler/src/overpy/lower/tests.rs`) or a corpus program.

### Strings

* Escapes: `\n`, `\r`, `\t`, `\"`, `\'`, `\\`, `\xHH` and `\uHHHH`, as
  usual; also `\b` (U+0008), `\f` (U+000C) and `\z` (U+00AD, the soft
  hyphen). Any other escape is an error.
* In Workshop text, OverPy writes a carriage return as `\r`.
* `l"..."` is one of the game's own strings: `String("...")`.
* The same random expression in two fields of one string is two draws:
  OverPy does not merge equal fields when they are not deterministic.
* With its optimiser on, OverPy writes `Null` for an empty string in HUD
  text arguments. (OverRust keeps `""` until the in-game check shows the
  two look the same.)

### Rules and subroutines

* `#!rulePrefix "p"` applies to the rules after it, subroutine rules
  included: `[p] name`.
* A `def` without `@Name` is a rule named `Subroutine name`.
* `#!include` of a file already included (or of the file itself) is
  skipped with a warning: each file is included once.

### Control flow

* `if [not] RULE_CONDITION:` with only `return`, `goto RULE_START` or
  `loop()` under it is one action: `Abort If Condition Is True/False` or
  `Loop If Condition Is True/False`, with or without the optimiser.
* `if c: goto label` is one `Skip If(c, n)`.
* `else if c:` is compiled as `else:`; `c` is dropped.
* An `elif` or `else` with no `if` before it is written as a bare
  `Else If` / `Else`.
* A switch whose cases all do nothing is removed.

### The optimiser

OverPy's optimiser, as seen in its output:

* splits `and` conditions into separate rule conditions;
* rewrites `p == true` as `p`, `0 + x` as `x`, `x[0]` as `First Of(x)`;
* rewrites `len(getLivingPlayers(t))` and its relatives as
  `Number Of Living Players(t)` and the other `Number Of` values
  (OverRust does this behind `--experimental player-counts`, check A12);
* writes `x = x op c` as a Modify action;
* truncates `1 / 1.5` and similar to 15 significant digits.

OverRust's optimiser does the rewrites that do not change behaviour and
leaves out the ones that depend on the game until they are checked in
game (`verify/`).

### Not representable

* `Gamemode.__removed_from_ow2__` and its relatives are written as
  `Game Mode(  removed from ow2  )`, which is not a Workshop constant.
* `__script__("file.js")` runs JavaScript while compiling.
