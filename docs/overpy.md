# OverPy projects in OverRust

OverRust compiles OverPy projects as they are. You do not need to rewrite
anything to use the OverRust optimiser, simulator and profiler. When you
want to move to OverRust itself, `overrust migrate` translates the project.

```
overrust compile main.opy -o main.ow    # build an OverPy project
overrust check main.opy                 # diagnostics only
overrust cost main.opy                  # profile it in the simulator
overrust simulate main.opy --seconds 10
overrust compare a.ow main.opy          # same behaviour as OverPy's build?
overrust migrate main.opy -o main.ovr   # translate to OverRust source
```

Any `.opy` file of a project works as the input. If a file starts with
`#!mainFile "..."`, the named main file is compiled instead, as OverPy does.
`#!include` paths are resolved from the main file's folder first, then
from the including file's folder.

## How it works

The OverPy front end is OverRust's own code, in Rust, inside the
`overrust` binary. It is written from OverPy's documentation and from the
Workshop code that OverPy produces. No OverPy source is read, copied or
ported.

Compiling an OverPy project needs nothing else: no Node.js, no OverPy
install, no network and no other program. OverPy itself is used only by
the differential tests in `bench/` (through `bench/opy_eval.js`), to
produce the reference output that OverRust's result is compared with.
The two places where OverPy runs JavaScript, `__script__` and
`#!postCompileHook`, are refused with an error (E0970, E0973) rather than
skipped, unless they are allowed (see below).

### Scripts and post-compile hooks

`--allow-scripts` runs a program's `__script__` macros, and
`--allow-hooks` its `#!postCompileHook`, with Node.js 22.13 or later (`node`
on the path, or the program `OVERRUST_NODE` names). They behave as in
OverPy 9.7, as observed:

* A macro's script is found from the folder of the file that defines the
  macro; a hook's from the main file's folder, wherever the directive is.
* A macro's arguments are given to the script as written, evaluated as
  JavaScript (defines in them are not expanded). The script also sees
  `vect(x, y, z)` and the tables `Hero`, `Gamemode`, `Color`, `Team` and
  `Button` OverPy gives it. A hook sees `content`, the compiled text.
* A script ends with an expression that must be a string. A macro's
  result is read where the macro is used, as source: it can define
  macros, write rules or several statements, or values in an array.
* A script runs in a new context each time and is stopped after 30
  seconds (`OVERRUST_SCRIPT_TIMEOUT_MS`).
* Allowing scripts is running the program author's code: allow them only
  for programs you trust. This is not a sandbox against a hostile
  script. It limits what one can do: Node.js runs with its permission
  model, so a script cannot read or write files or start programs, and
  with only the environment variables it needs to start (not your
  tokens or other settings). A script can still reach the network,
  which OverPy's interpreter cannot.
* `migrate --allow-scripts` writes each macro's result into the migrated
  program. A hook edits Workshop text, so `migrate` refuses it.

A hook was written for OverPy's output and sees OverRust's, which is not
the same text: a replacement of particular text may find something else
or nothing. Check the output of a program with a hook.

The pipeline is: lexer → token preprocessor (`#!include`, `#!define`) →
parser → lowering to the Workshop IR. From the IR onwards, an OverPy
program takes the same path as an OverRust program: the optimiser,
variable allocation, the emitter, the simulator, `cost` and `compare`.

`migrate` takes the same IR and passes it to the decompiler, which writes
OverRust source. The result behaves the same as the original. However,
OverPy macros and defines appear expanded in the result: it is a
mechanical translation, not a hand-written one.

The spelling of each Workshop element in OverPy is a table:
`catalog/overpy.tsv`. `bench/overpy_names.py` generates this table by
running OverPy 9.7 on probe programs. Each constant spelling is
verified: the probe compiles it and checks the Workshop name it produces.

## Compatibility inventory

The full checklist, one row per feature of OverPy's documentation with
the conformance tests for each, is the [compatibility
matrix](overpy-matrix.md).

**Supported** means the result matches OverPy's output in behaviour, as
checked by the differential tests below. **Partial** means it compiles,
with the difference stated. **Unsupported** means it is reported as an
error, with the reason.

### Supported

* Rules and their annotations:
  * `@Event`, `@Team`, `@Slot`, `@Hero` (including `@Hero all`);
  * `@Condition`, `@Disabled`, `@Name`;
  * `@SuppressWarnings`, `@Delimiter` (accepted);
  * `@NewPage`: empty disabled rules before the rule start it on a new
    page (100 rules) of the editor's rule list, as OverPy writes them (a
    whole page before a first rule, observed).
* `#!rulePrefixTemplate`, evaluated for each rule when the program is
  compiled, as OverPy evaluates it (observed): the variables `$rule`,
  `$prefix`, `$file` and `$path` (from the main file's folder, without
  `.opy`), each also as `…Upper`, `…Lower` and `…Title`, and
  `$isDelimiter`; strings, f-strings, numbers, `x if c else y`,
  `and`/`or`/`not`, `==`/`!=`, arithmetic and `"…".format(…)`. Anything
  else, or a second template, is an error (E0980, E0979). With nothing
  after it, a rule is `[{$pathTitle}] name`.
* `#!debugElementCount`: the output starts with a comment giving the
  program's elements and each rule's, largest first, and each rule,
  condition and action is followed by a `// n elements` comment (the
  game ignores comments). The counts are of OverRust's optimised output.
* Subroutines: `def name():`, plus `subroutine` declarations.
* `#!include "file.opy"`, and `#!include "folder/"`, which includes every
  `.opy` file directly in the folder in name order (observed). A
  `#!rulePrefix` set in an included file ends with that file (observed).
* `#!setupTags` and `#!setupTx` (the same thing, observed).
* String prefixes `f`, `w` (fullwidth), `b` (big letters: the first
  letter that has a larger look-alike is replaced, as OverPy does; E0948
  if there is none), `c` (case-sensitive: lowercase letters become the
  look-alikes OverPy writes) and `p` (plain). Joined literals take the
  first one's prefixes; a prefix on a later one is an error (E0975), as
  in OverPy.
* Variable declarations:
  * `globalvar`, `playervar` and `subroutine`, with or without an
    explicit index;
  * initial values `globalvar x = v`, written as OverPy writes them: an
    "Initialize global variables" rule and an "Initialize player
    variables" rule, placed first;
  * type annotations are accepted.
* Default variable names `A`–`Z` and `AA`–`DX`.
* Control flow:
  * `if`/`elif`/`else`, `while`, `for x in range(...)`;
  * `do:` … `while c`;
  * `switch`/`case`/`default` with fall-through, as OverPy writes it
    (`Skip` into a jump table); a switch whose cases all do nothing is
    left out;
  * `break`, `continue`, `return`, `pass`;
  * labels and `goto label`, `goto loc + n`; `if c: goto label` is one
    `Skip If`. In a rule that skips, `pass` is OverPy's `"pass"` disabled
    `Abort`, so a `Skip` counts the same actions as in OverPy's output
    (whether the game counts disabled actions is check P1, in
    `verify/strings-numbers.ow`, of the in-game
    guide; either way both builds then agree); elsewhere it emits nothing;
  * `goto RULE_START` (`Loop`);
  * `RULE_CONDITION` / `ruleCondition` (the rule's conditions);
  * `if [not] RULE_CONDITION:` with only `return`, `goto RULE_START` or
    `loop()` under it: one `Abort If Condition Is True/False` or `Loop If
    Condition Is True/False` action;
  * `while RULE_CONDITION` at the end of a `do` (`Loop If Condition Is
    True`).
* Statements:
  * `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `**=`, `x++`, `x--`;
  * `a[i] = v`, and nested `a[i][j] = v` (written with slice + append,
    as OverPy writes it);
  * `.append()`, `.remove()`, `del a[i]`.
* Expressions:
  * Python operator precedence;
  * `x if c else y`, `in` / `not in`;
  * list literals, dict lookup `{k: v, default: d}[x]`;
  * list comprehensions `[e for x in xs if c]`, and the indexed form
    `[e for x, i in xs]`;
  * `lambda` arguments of `filter`, `map`, `sorted`, `all`, `any`;
  * `round`, `floor`, `ceil`, `len`.
* Strings:
  * plain strings, and adjacent literals joined;
  * OverPy's escapes: `\n`, `\r`, `\t`, `\"`, `\'`, `\\`, `\xHH`, `\uHHHH`,
    and `\b` (U+0008), `\f` (U+000C), `\z` (U+00AD, the soft hyphen);
    any other escape is an error, as in OverPy;
  * f-strings and `"...".format()` (fields `{}`, `{0}`, `{{`);
  * `w"..."` (full width, spaces as U+2001, fields kept);
  * `l"..."` and `l"...".format()` (the game's localized strings);
  * `#!setupTags` (`<fg…>` / `<tx…>` tags, with OverPy's setup rule).
    Only well-formed tags are rewritten, and a texture id shorter than 14
    digits is written in full (`<tx2DD21>` is `<txC0000000002DD21>`), as
    OverPy does;
  * `\&name;` string entities, for the names OverPy's documentation and
    public programs use (`black_square`, `fullwidth_space`,
    `zero_width_space`). OverPy's full list is not published, so any
    other name is an error (E0900), as an unknown one is in OverPy.
* Every Workshop action and value under its OverPy name, with OverPy's
  default arguments. This includes:
  * member forms (`eventPlayer.setHealth(...)`);
  * the `__internalName__` forms;
  * the aliases `getAllPlayers`, `printLog`, `updateEveryTick`,
    `buttonString`, `angleToDirection`, `getCurrentHero`,
    `hasStatusEffect`, and the `HoT`/`DoT` names (`startHoT`,
    `getLastDoT`, ...).
* Every Workshop constant under its OverPy name: `Hero.ANA`, `Stat.*`,
  `HeroStat.*`, `Throttle.*`, `AsyncBehavior.*`, `ChaseReeval.*`,
  extension constants, and so on. The constants `Math.PI`, `Math.E` and
  `Math.INFINITY` are included.
* OverPy built-ins that are not Workshop elements:
  * `chase(var, dest, rate=|duration=, reeval)`, `stopChasingVariable`;
  * `async(sub, behavior)` and `startRule(sub)`;
  * `hudHeader`, `hudSubheader`, `hudSubtext`;
  * `raycast(...).getHitPosition()` and the other raycast methods;
  * `createWorkshopSetting(int[a:b] | float[a:b] | bool | enum[...] | Hero, ...)`;
  * `getRealPlayersInRadius`, `getRealClosestPlayer`,
    `.getRealPlayerClosestToReticle`.
* User enums: members with and without values, and members that refer to
  other members; `len(E)` and `E.toArray()`; an enum named like a
  built-in one (`enum Team:`) adds members to it.
* `#!allowMacroRedeclaration`: without it, a `#!define` or `enum` given
  twice is an error (E0976); with it, the later one wins. A `macro` given
  twice is always an error. All as in OverPy.
* `splitDictArray({...}, [...])` and `tabular([...], [...])`.
* `hudHeader`/`hudSubheader`/`hudSubtext` keyword arguments (`visibleTo`,
  `text`, `location`, `sortOrder`, `color`, `reevaluation`,
  `specVisibility`), and `HudPosition.ACTUALLY_LEFT` (`Left`, with
  OverPy's padding after the subtext).
* Macros: value macros, block macros and member macros
  (`macro Player.name(...)` using `self`).
* Preprocessor:
  * `#!include`: a file is included once; a later include of the same
    file is skipped with warning W0907 (this also ends include cycles);
  * `#!define` and `#!defineMember`, with or without parameters, with
    `\` continuations. Defines are textual, as in OverPy:
    * they expand inside f-string fields;
    * a plain define also expands after a `.`, and a member define also
      expands bare;
  * `#!mainFile`;
  * `#!rulePrefix "p"`: the rules and subroutines after it are named
    `[p] name`, until the next `#!rulePrefix`; a rule without a name and
    a `@Delimiter` rule keep their name (observed).
* A `def` without `@Name` is named `Subroutine name`, as OverPy names it.
* `\` line continuations, including with spaces after the `\`.
* Lobby settings, `settings {...}` and `settings "file.json"` (relative
  to the file that names it), with `#!extension`s written into them.
  Values are worked out when compiling, as OverPy works them out:
  `#!define`s, macros (`percent(x)`), `enum` members, arithmetic, string
  concatenation, f-strings, `sqrt`, `abs`, `floor`, `ceil`, `round`,
  `min`, `max` and the trigonometric functions, with JavaScript's
  results (`round(-2.5)` is -2). Map variants are written by id, from
  their names (`{"antarcticPeninsula": ["morning"]}`). How each key and
  value is written comes from `catalog/overpy_settings.tsv`, observed
  from OverPy's output by `bench/opy_settings.py`: a key or value it
  lacks is written as given, as OverPy writes one it does not know,
  with warning W0912. A value OverRust cannot work out is an error
  (E0974). "Blizzard" gets a soft hyphen after its first letter in
  settings text, as in OverPy's output: the game refuses the mode name
  `Blizzard Arena` typed without it (2026-12-01). On the corpus, every settings
  block OverRust compiles is the one OverPy writes, line for line
  (`bench/opy_settings_diff.py`: 57 of 57).
* OverPy's lenient indentation:
  * a block is every following line indented more than its header, so
    lines inside one block need not line up;
  * a header with nothing indented under it is an empty block (warning
    W0905).

### Partial

| Feature | What OverRust does |
|---|---|
| `else if c:` | OverPy 9.7 compiles this as `else:` and drops `c`. OverRust does the same, so the program behaves the same, and warns (W0904): you probably meant `elif`. |
| `compressed([...])` | Written as text decoded when the program runs, in an encoding of OverRust's own (not OverPy's): an array of number literals or of `vect(...)` literals becomes a few Custom Strings of digits and ASCII punctuation, read back with `String Split`, `Index Of String Char` and `Char In String`; 50 integers under 1000 are 42 elements instead of 102. Where it would not save elements, or a value cannot be written exactly (more than 7 decimals, beyond 16,777,216, not a literal), or inside a lambda, it is the plain array with warning W0906 saying why. The game keeps every character of the encoding: K1 to K16 passed in game on 2026-12-11 ([qualification](qualification/phase2-D4-compressed.md)). |
| `a not b` (an operator missing before `not`, often across a `\` line break) | OverPy drops `a` and reads `not b`. OverRust does the same, so the program behaves the same, and warns (W0913). |
| A HUD with no text (`hudSubtext(p, "")`) | OverPy writes a `""` HUD text as null and leaves out a HUD with no text. OverRust does the same, so the program behaves the same, and warns (W0914). |
| `#!optimizeForSize`, `#!optimizeStrict`, `#!suppressWarnings`, `#!replace0By…`, … | Ignored: they change only how OverPy writes its output, and the OverRust optimiser and `--goal` make those choices. A directive OverPy does not know is ignored with warning W0911 (OverPy refuses it). |
| `#!disableOptimizations`, `#!enableOptimizations` | Followed in one thing: how an update at an array index is written, since that changes what it does at index -1 (see [Array index -1](#array-index--1)). They do not turn off OverRust's own optimiser. As in OverPy, one holds for the rules after it, included files too; inside a block, to the end of that block (the section says which block); and a macro takes the setting where it is used. |
| `compress(...)`, `decompressNumbers`, `decompressVectors` | `decompressNumbers(compress([...]))` and `decompressVectors(compress([...]))` written together are `compressed([...])`. Otherwise `compress` gives the plain array (warning W0906), and the decompressions give it back, so a value goes through the pair unchanged. |
| `elif` / `else` with no `if` before it | OverPy writes a bare `Else If` / `Else` there. OverRust assumes the game jumps over it to its `End`, leaves the block out, and warns (W0908; W0705 when reading such Workshop text). The game does: check A14 (`verify/lone-else.ow`) passed. |
| `debug(value)` | A HUD text on the left (sort order -9999, white) showing `source = value` on one line, kept up to date; an array is a list as `arrayToString` writes it, at most 6 elements. OverPy writes two lines padded with em spaces and spells the label's lowercase letters with look-alike characters; the game's layout of either is not measured, and OverRust keeps the plain text. A label over 60 characters is cut with `...`. |
| `arrayToString(array)` | `[a, b, c]`, at most 12 elements then `, ...+n`; an empty array `[]`; a value that is not an array as itself. Built from what the game was seen to do (render.ow V1 to V22, 2026-12-05): each element read by `Value In Array` and shown only when `Count Of` says it is there, nested at most four Custom Strings deep. A nested array shows its first element (`[1, 3]` for `[[1, 2], [3]]`), as the game writes an array, where OverPy writes `[1, …+1]`: telling an array element from a vector or a text needs `Count Of` of those, which is not measured. `...` is ASCII. A value other than a variable or constant is computed once, as the element of a `Mapped Array` over an array of one, so the result is that array, which shows as its text (as OverPy's does); inside a lambda it is computed again for each read, since a second `Mapped Array` there is a nest the game refuses. Not yet read in game (`verify/debug.ow`, pending). |
| `buttonToString(button)` | `[{binding}]`: `[SPACE]`, `[F]`, and for a mouse button its icon between brackets (`[[LMB]]`, as row V21 showed). OverPy writes a mouse icon without brackets and renames `LSHIFT`, `LCONTROL`, `LALT`; telling an icon from a one-letter key needs the length of a backslash-prefixed text of a key, which the sitting did not read (V18 read 26 for the icon, a length no plain rule explains), so OverRust keeps the game's own names. |
| `strVisualLength("text")` | The width of the literal text, worked out when compiling, in 1/512 of the HUD font's em space as OverPy's is, but from the widths read in game on 2026-12-11 (368 characters, `verify/widths/observed/widths.tsv`), not OverPy's table, so the numbers differ: the sum of each character's width, rounded to a whole number. Literal text only, as in OverPy (E0984); it may be a macro for one, with a prefix `w`, `b`, `c` or `f` (without values). A character the table does not have is refused, named (E0977). It does not allow for kerning between different characters (not measured), and the header font is not covered. See [the qualification note](qualification/phase2-D4-widths.md). |
| `spacesForLength(n)` | A string of blank characters about `n` wide (a literal number or arithmetic on literals, and `strVisualLength(...)` of a literal, as in OverPy), made of the Unicode spaces whose widths were measured: em spaces, then at most three smaller ones, the combination nearest to `n`. The error is at most 16 units (1/32 em, a pixel at 2560x1440) for any `n`, at most 14.5 from 32 up and 5.6 from 128 up; `n` of 16 or less is the empty string, as is a negative one. A fraction is a target as any other (OverPy gives an empty string for one). OverPy's own padding characters differ. The string is at most 2,000 characters (E0984). |
| `spacesForString("text")` | The padding of `spacesForLength(strVisualLength("text"))`, for the same literal texts as `strVisualLength`, and refused the same way for a character not measured (E0977). |
| `createCasedProgressBarIwt(textCount, visibleTo, text, position, scale, clipping, textColor, reevaluation, nonTeamSpectators)` | Written as OverPy writes it, an action: `textCount` (a literal 2 to 6, 3 if left out) `Create Progress Bar In-World Text`, the k-th with the value k, the progress colour white, and OverPy's defaults for what is left out (not clipped, white text, `Visible To Position Values and Color`). The text is a literal, an f-string or a literal's `.format(...)`; each row is the same text, every line followed by a soft hyphen and a line break written as two spaces, the break and two spaces, as OverPy writes them for a text with no lowercase letter. OverPy writes a lowercase letter with a look-alike glyph (the full-width letters) laid out by widths in several rows; those widths are not measured, so a text with a lowercase letter outside the colour tags `<fgRRGGBBAA>` and `</fg>` and the `{...}` fields is refused, naming the letter (E0977). Literal `.format` arguments are put into the text first, and braces other than `{}`, `{n}`, `{{` and `}}` are text, as in OverPy. |
| `#!translations`, `_("...")`, `_("context", "...")`, `t"..."` | Partly supported. Written in one language (W0915): the source's, or with `--translation FILE.po` (OverPy keeps them as `<main>.<lang>.po`) the table's, when `#!translations` lists it. With `--per-player-language` and a table for each language, each player sees their own, chosen from their game strings where the text is shown (pending an in-game check; ko-KR players see the `en` table, W0438; W0916 for a table not listed or a listed language without a table). `_` of a run-time value and `#!translateWithPlayerVar` are refused (E0973); so is a translated string without `#!translations`, as OverPy refuses it. |
| Element totals | Usually lower than OverPy's (see the table below). Some programs come out larger, mostly through extra string fields. |

### Array index -1

In the game a read at index -1 gives 0, a `Set ... At Index` at -1 writes
the first element, and a `Modify ... At Index` at -1 reads and writes the
first element. So `xs[i] = xs[i] + 5` written as a Set and as a Modify
differ when `i` is -1 (often from `indexOf` finding nothing). With `xs`
`[10, 20, 30]`:

| Source | `xs` after an update by 5 at -1 | Written as |
|---|---|---|
| `.opy` | `[15, 20, 30]`, as from OverPy | one Modify |
| `.opy` under `#!disableOptimizations` | `[5, 20, 30]`, as from OverPy | a Set, more elements |
| `.ovr`, `xs[i] = xs[i] + 5` | `[5, 20, 30]`: the assignment as it reads (a read outside the array is 0) | a Modify where the index is known not to be negative, else a Set |
| `.ovr`, `xs[i] += 5` | `[15, 20, 30]` | one Modify |
| Workshop text | what its own action does | the action it has |

A program moved from `.opy` to `.ovr` can therefore change at index -1.
Test the index first (`if i >= 0 { xs[i] += 5; }`), which does the same in
all of them.

The `.opy` forms are `xs[i] = xs[i] op y`, `xs[i] op= y`, `++`, `--`,
`min=`, `max=`, `.append(y)` and `.remove(y)`, on a global or a player
variable (observed, OverPy 9.7). Where the index or the player is random,
`op=`, `++`, `--`, `min=`, `max=`, `.append(y)` and `.remove(y)` are one
Modify in both, with the directive too, as a Set would pick it twice;
`xs[i] = xs[i] op y` picks it twice as it is written.

An update of a group of players, `getPlayers(Team.ALL).ps[i] += 5` or
`getPlayers(Team.ALL).n += 5`, is also a Set under the directive, as from
OverPy. There the two forms differ always, not only at -1 (read in game,
2026-12-23). The Modify adds to each player's own value. The Set gives
neither that nor one value for all: a read of a group's variable is the
first player's value, and the results fit the Set working its value out again
for each player in turn, after the write to the one before. From 100, 200
and 400, with the player at 400 first, the Modify gives 105, 205 and 405,
the Set 410, 410 and 405. `overrust migrate` writes that Set out,
`all_players().n = (all_players() as Any).n + 5`. In `.ovr`, to give all of
them one value, work it out in a statement of its own:
`let v = (all_players() as Any).n + 5; all_players().n = v;`. (rc.7 and
earlier write `v` back into the Set; there, compile with
`--no-opt=inline-locals`.)

Where the directive holds, as in OverPy:

* at file level, for the rules after it, those of included files too;
* in a block, to the end of that block. Its column says which block: at the
  column of an `if`, `elif`, `else`, `while` or `for` line it belongs to the
  block that line is in, so it also holds for the branches after it and for
  what follows. The body of a `do` counts as part of the block around it;
* in a `switch`, each case starts with the setting before the switch, and
  after the switch the last directive of all its cases holds;
* a macro takes the setting where it is used. A directive in it goes on from
  there, to the end of the block that uses the macro. But one before the
  macro's first statement works only when the macro is used directly in a
  rule or `def`: used inside an `if`, `else`, `for` or `while` it changes
  nothing, not even the macro's own lines, and inside a `do` or a `case` it
  holds only after the `do` or the `switch`.

Differences left:

* `x += 5` on a global, or on a variable of what is known to be one player
  (`eventPlayer.n += 5`), under the directive: OverPy writes a Set, OverRust
  the shorter Modify. Both do the same;
* `++` and `--` on a whole variable of a random player, with or without
  the directive: OverPy writes a Set, which picks one player to read and
  another to write; OverRust writes the Modify, one player;
* `xs[i] += y` with a random index that comes out of a `macro` or is passed
  to one, with or without the directive: OverPy writes a Set, which picks one
  element to read and another to write; OverRust writes the Modify, one
  element;
* `xs[i] = xs[i].exclude(y)` without the directive: OverPy writes a Modify,
  OverRust a Set, so at -1 they differ;
* a write to a literal `xs[-1]` without the directive: OverPy refuses it,
  OverRust compiles it. With the directive both write the Set.

### Lists never given a value

In the game a variable starts at 0, and appending to it keeps that 0: 5
appended to a variable never set gives `[0, 5]` (read in game, 2026-12-31).
In `.ovr` a list declared without a value is started as an empty array. In
`.opy` it is not, as a `.opy` variable has no type that says it is a list, and
OverPy 9.7 writes no start for it either (observed):

| Source | after `xs.append(5)` or `xs.push(5)` |
|---|---|
| `.opy`, `globalvar xs` or `playervar xs`, never assigned | `[0, 5]`; OverRust adds nothing and gives no warning |
| `.opy`, `xs = []` run first | `[5]` |
| `.ovr`, `global xs: [Number];` | `[5]` |
| `.ovr`, `global xs: Any;` | `[0, 5]` |

`overrust migrate` writes such a variable as `Any`, so the program keeps what
it did. Giving it a list type afterwards (`xs: [Number]`) removes the extra 0:
check code that counted on it, such as a loop that starts at 1.

### Unsupported (reported as an error)

| Feature | Why |
|---|---|
| `__script__("file.js")` without `--allow-scripts` | It runs JavaScript during compilation (E0970). Allow it (see [Scripts and post-compile hooks](#scripts-and-post-compile-hooks)), or generate its output once and include it. |
| Two `else:` blocks after one `if` | This form comes from decompiled code that jumps into the middle of a block. OverRust's IR has no such form. |
| `#!postCompileHook` without `--allow-hooks` | It runs JavaScript over the output (E0973). |
| `Texture.NAME` | OverPy writes a `<TX...>` tag from its own table of ids, which OverRust does not have (E0949). Write the tag in a string with `#!setupTags`, e.g. `"<TXC00000000020AF8>"`. |
| `Gamemode.__removed_from_ow2__` and the other `__removed_from_ow2__` constants | OverPy writes `Game Mode(  removed from ow2  )`, which is not a Workshop constant. |
| Names made by `__script__` | They exist only when the script runs (see `__script__`). |

## Differential testing

`bench/opy_corpus.py` fetches a corpus of public OverPy projects into
`bench/competitors/opy-corpus`. These are real, published programs, each
under its own licence, and they are used only for testing (they are not
committed).

The corpus is limited to projects with an OSI-approved or public-domain
licence, or whose authors have explicitly permitted compatibility testing.
`bench/opy_corpus.tsv` is its provenance manifest: one line per project with
the repository, the pinned commit, the SPDX licence, the licence file and its
SHA-256, any recorded permission and the date it was checked.
`python bench/opy_corpus.py --verify` checks every clone against it (the
commit, the licence file's hash and its wording), and `--manifest` re-hashes
the licence files after a deliberate update.

`bench/opy_diff.py` then builds every main file in three ways:

| | Program |
|---|---|
| W1 | OverPy's own output |
| W2 | W1 through the OverRust optimiser |
| W3 | the `.opy` compiled by OverRust's front end |

"Works" has five levels, and the corpus reports each one separately:

| Level | Meaning | Where it is measured |
|---|---|---|
| Parses | the `.opy` is read without a syntax error | `overrust check`, `bench/opy_errors.py` |
| Compiles | Workshop text comes out (W3 is not `fail`) | the W3 column |
| Migrates | `overrust migrate` writes OverRust source that compiles | the Migrated column |
| Same in the simulator | the same effects, HUDs and final variables as OverPy's output, in four simulated worlds | `=` in the table |
| Same in the game | confirmed by playing it | not yet claimed for any corpus program; the assumptions the simulator makes are the checks in `verify/` |

`overrust compare` runs W1 against W2 and W1 against W3 in every
simulated world (duel, skirmish, full, brawl). It reports the first
difference in what the programs do: effects, HUDs, variables, the
messages they send. The table below is the latest run; the
counted-element columns come from the game's counting rules.

<!-- opy-diff-table -->

| Program | OverPy | W2 | W3 | Migrated |
|---|---:|---:|---:|:---:|
| `Overwatch-1-Classic__ow1_classic/src/dev_main.opy` | 22281 | 22135= | 22587= | = |
| `Overwatch-1-Classic__ow1_classic/src/ow1c_main.opy` | 20620 | 20474= | 20933= | = |
| `LeSqueed__FSJQS-6v6/src/main.opy` | 10827 | 10740= | 10785= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/dev_lobby.opy` | 0 | 0= | 0= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/dev_main.opy` | 13787 | 13627= | 13942= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/dev_workshop.opy` | 13787 | 13627= | 13942= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/main.opy` | 13355 | 13198= | 13521= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/main_lobby.opy` | 0 | 0= | 0= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/main_workshop.opy` | 13355 | 13198= | 13521= | = |
| `Overwatch-1-Emulator__ow1-emulator/archive/references/doom_sumo_ow1_2.0.opy` | 5068 | 4927= | 4948= | = |
| `Overwatch-1-Emulator__ow1-emulator/archive/references/role_lock.opy` | 987 | 979= | 979= | = |
| `Overwatch-1-Emulator__ow1-emulator/archive/references/scrimtime.opy` | 8904 | 8795= | 8818= | = |
| `Overwatch-1-Emulator__ow1-emulator/archive/references/txcxx.opy` | 17009 | 16915= | 16934= | = |
| `6v6-Adjustments__6v6-adjustments/references/doom_sumo_ow1_2.0.opy` | 5068 | 4927= | 4948= | = |
| `6v6-Adjustments__6v6-adjustments/references/role_lock.opy` | 987 | 979= | 979= | = |
| `6v6-Adjustments__6v6-adjustments/references/scrimtime.opy` | 8904 | 8795= | 8818= | = |
| `6v6-Adjustments__6v6-adjustments/src/dev_main.opy` | 6873 | 6779= | 7142= | = |
| `bkan0n__workshop-skills/skills/overpy/examples/project/main.opy` | 6 | 6= | 6= | = |
| `bkan0n__workshop-skills/examples/overpy/project/main.opy` | 6 | 6= | 6= | = |
| `WallerTrevor__zombies/Zombies collection/PvE 3.0 OSTW all maps/tools/build/count-optimized.opy` | 23055 | 22770= | 23769= | = |
| `WallerTrevor__zombies/Zombies collection/PvE 3.0 OSTW all maps/tools/build/count-plain.opy` | 24129 | 23578= | 23769= | = |
| `WallerTrevor__zombies/Zombies collection/PvE 3.0 OSTW all maps/tools/build/decompiled.opy` | 24129 | 23578= | 23769= | = |
| `WallerTrevor__zombies/Zombies collection/PvE 3.0 OSTW all maps/tools/build/optimized.opy` | 23055 | 22770= | 23769= | = |
| `anyingiit__ow-ahehn/main.opy` | 1467 | 1466= | 1467= | = |
| `anyingiit__ow-ahehn/test.opy` | 8 | 8= | 9= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/main.opy` | 29603 | 29508= | fail | fail |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/Attack On Objective (MCB1F).opy` | 2040 | 2008= | 2055= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/GLITCH IN THE SYSTEM V1.6.7(HHHPHB).opy` | 9130 | 8971= | 8931= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/Heat Street PvE Talents (KFVAY).opy` | 29038 | 28642= | 28649= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/Jazzy's New Abilities.opy` | 32720 | 32188= | 31009= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/Ladies from Hades (WZSM07).opy` | 31711 | fail | fail | fail |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/Lordy's ZSM (KT6ZY)/2026-10-30 Lordy's ZSM (KT6ZY).opy` | 31135 | 30801= | 30780= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/ZSM Chaos (A3YV07)/2026-10-30 ZSM Chaos (A3YV07).opy` | 31414 | 31121= | 31114= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/ZSMM (786TW)/2026-10-30 ZSMM (786TW).opy` | 32264 | 31888= | 31852= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/ZSMM-remixed (QZD5F)/2026-10-30 ZSMM-remixed (QZD5F).opy` | 32260 | 31864= | 31822= | = |
| `ballhallaa__ballkour/src/blizzard-world-winter.opy` | 11644 | 10409= | 10495= | = |
| `ballhallaa__ballkour/src/paraíso.opy` | 11271 | 10101= | 10289= | = |
| `ballhallaa__ballkour/src/watchpoint-gibraltar.opy` | 11177 | 9954= | 10010= | = |
| `Zezombye__overpy/examples/broken_weapons.opy` | 463 | 454= | 455= | = |
| `Zezombye__overpy/examples/clientToServer.opy` | 198 | 198= | 198= | = |
| `Zezombye__overpy/examples/crosshair.opy` | 40 | 40= | 40= | = |
| `Zezombye__overpy/examples/inputhud.opy` | 66 | 66= | 67= | = |
| `Zezombye__overpy/examples/parabola.opy` | 335 | 331= | 331= | = |
| `Zezombye__overpy/examples/pixelart.opy` | 2379 | 2013= | 2008= | = |
| `Zezombye__overpy/examples/santa.opy` | 4297 | 4187= | 4184= | = |
| `Zezombye__overpy/src/tests/customGameSettings.opy` | 0 | 0= | 0= | = |
| `Zezombye__overpy/src/tests/example.opy` | 260 | 260= | fail | fail |
| `Zezombye__overpy/src/tests/extensions.opy` | 15 | 15= | 15= | = |
| `Zezombye__overpy/src/tests/include.opy` | 24 | 24= | fail | fail |
| `Zezombye__overpy/src/tests/postCompileHook.opy` | 2 | 2= | fail | fail |
| `Zezombye__overpy/src/tests/rulePrefix.opy` | 28 | 28= | 28= | = |
| `Zezombye__overpy/src/tests/shionSettings.opy` | 0 | 0= | 0= | = |
| `Zezombye__overpy/src/tests/translations.opy` | 728 | 659= | fail | fail |
| `Zezombye__overpy/src/tests/translations2.opy` | 229 | 221= | fail | fail |
| `Zezombye__overpy/src/tests/workshopSettings.opy` | 335 | 335= | 335= | = |
| `Zezombye__overpy/src/tests/z_1v1arena.opy` | 18090 | 17961= | 17980= | = |
| `Zezombye__overpy/src/tests/z_1v1buildyourhero.opy` | 10025 | 9986= | 10049= | = |
| `Zezombye__overpy/src/tests/z_anapaintball.opy` | 22267 | 21878= | 21344= | = |
| `Zezombye__overpy/src/tests/z_basewars.opy` | 9528 | 9421= | 9498= | = |
| `Zezombye__overpy/src/tests/z_fivenightsatecopoint.opy` | 8314 | 8297= | 8322= | = |
| `Zezombye__overpy/src/tests/z_heatstreet.opy` | 29043 | 28647= | 28657= | = |
| `Zezombye__overpy/src/tests/z_islandparty.opy` | 11529 | 11442= | 11485= | = |
| `Zezombye__overpy/src/tests/z_junkensteinsvictory.opy` | 32758 | 32010= | 32287= | = |
| `Zezombye__overpy/src/tests/z_lootquest.opy` | 28545 | 27995= | 28124! | ! |
| `Zezombye__overpy/src/tests/z_mauganipplepve.opy` | 6405 | 6368= | 6302= | = |
| `Zezombye__overpy/src/tests/z_owware.opy` | 28026 | 27446= | 27282! | ! |
| `Zezombye__overpy/src/tests/z_pictionary.opy` | 6313 | 5909= | 5926= | = |
| `Zezombye__overpy/src/tests/z_uno.opy` | 14528 | 14254= | 14010= | = |
| `Zezombye__overpy/src/tests/decompiler/results/customGameSettings.opy` | 1 | 1= | 1= | = |
| `Zezombye__overpy/src/tests/decompiler/results/mysteryUltimates.opy` | 2384 | 2360= | 2358= | = |
| `Zezombye__overpy/src/tests/decompiler/results/shionSettings.opy` | 1 | 1= | 1= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_1v1arena.opy` | 18093 | 17961= | 17980= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_1v1buildyourhero.opy` | 10109 | 10070= | 10049= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_anapaintball.opy` | 22267 | 21878= | 21338= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_basewars.opy` | 9534 | 9427= | 9498= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_fivenightsatecopoint.opy` | 8314 | 8297= | 8320= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_heatstreet.opy` | 29046 | 28650= | 28625= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_islandparty.opy` | 11529 | 11442= | 11465= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_junkensteinsvictory.opy` | 32758 | 32010= | 32247= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_lootquest.opy` | 28638 | 28085= | 28106= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_mauganipplepve.opy` | 6405 | 6368= | 6298= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_owware.opy` | 28026 | 27446= | 27244! | ! |
| `Zezombye__overpy/src/tests/decompiler/results/z_pictionary.opy` | 6327 | 5923= | 5926= | = |
| `Zezombye__overpy/src/tests/decompiler/results/z_uno.opy` | 14533 | 14257= | 14008= | = |
| `Zezombye__overpy/src/languageServer/docs/feature-showcase.opy` | 164 | 163= | fail | fail |
| `Zezombye__overpy/src/languageServer/docs/showcase-include.opy` | 0 | 0= | 0= | = |
| `Zezombye__overpy/modules/bots/example_gamemode.opy` | 7158 | 7151= | 8291= | = |
| `Zezombye__overpy/modules/bots/pathfinding/pathmap_generator.opy` | 977 | 977= | 982= | = |
| `Zezombye__overpy/examples/meipocalypse/settings.opy` | 0 | 0= | 0= | = |
| `nebulaOW__parkour-framework/fake_ta.opy` | 14511 | 14240= | 14282= | = |
| `nebulaOW__parkour-framework/main.opy` | 524 | 519= | 519= | = |
| `nebulaOW__parkour-framework/shootything.opy` | 199 | 199= | 199= | = |
| `nebulaOW__parkour-framework/test.opy` | 4097 | 3977= | 3988= | = |
| `nebulaOW__parkour-framework/test2.opy` | 18144 | 17708= | 17713= | = |
| `Equivocatorrr__Pick-Your-Boss-Battle/Pick Your Boss Battle.opy` | 3810 | 3797= | 3804= | = |
| `haysidney__OverwatchWorkshop/Lil Buddies.opy` | 593 | 591= | 591= | = |
| `Zomg15__utils/mathf.opy` | 0 | 0= | 0= | = |
| `Zomg15__utils/random.opy` | 0 | 0= | 0= | = |
| `Zomg15__utils/raycasts.opy` | 0 | 0= | 0= | = |
| `Zomg15__utils/screen.opy` | 0 | 0= | 0= | = |

100 programs that OverPy compiles. Same behaviour: W2 99/100, W3 89/100, migrated 89/100. W3 is smaller than OverPy's output on 54.
`=` is the same behaviour as W1, `!` a difference, `fail` does not compile.

<!-- /opy-diff-table -->

`bench/opy_errors.py` lists the diagnostics on the corpus, grouped and
counted. This is how the front end's gaps were found and ranked.

### Speed, memory, size and work

`python bench/opy_bench.py [--runs N] [--seconds S]` (Windows) measures
both compilers on every program both compile: the time to compile it (a
new process each run, as a user waits for it), the peak memory, the
elements of each output, and the simulated work each output does per
second in a 12-player game (`overrust cost --scenario full`). The
default optimisations include the two server-load passes on by default
(`living-players` and the conservative `loop-builtins`); the
`--experimental` ones are measured apart. On 2026-12-01, 92 programs,
OverPy 9.7.21 on Node 24.19.0, best of 3 runs, with the element counter
checked against the game (one element per second hero constant in an
action):

| Measure | OverPy | OverRust | OverRust / OverPy |
|---|---:|---:|---:|
| Compile time, all programs | 28.1 s | 5.33 s | 0.190 |
| Compile time per program (geometric mean of ratios) | | | 0.167 |
| Peak memory, the highest of any program | 298 MB | 48 MB | 0.162 |
| Peak memory per program (geometric mean of ratios) | | | 0.059 |
| Elements, all programs | 1,002,868 | 990,856 | 0.988 |
| Elements, with `--experimental all` | | 952,422 | 0.950 |
| Simulated actions per second | 1,649,876 | 1,657,301 | 1.005 |
| Values evaluated per second, in actions | 4,371,094 | 4,347,885 | 0.995 |
| Values evaluated per second, in conditions | 19,654,693 | 19,771,611 | 1.006 |

The last three rows were measured with the simulator's rule order before
2027-01-01, for both compilers' outputs, and are to be measured again
([erratum](qualification/errata-rule-order-work.md)); the other rows stand.
The simulated work is the simulator's, not the game's load. The details
are in the v0.9 qualification report
([qualification/v0.9.0.md](qualification/v0.9.0.md), "OverPy comparison,
regenerated"); v0.6's run ([qualification/v0.6.0.md](qualification/v0.6.0.md))
gave the same ratios within 6%.

## Migrating

`overrust migrate` passes the same differential test: the "Migrated"
column compiles the translated `.ovr` and compares it with OverPy's
output. Where the Workshop and OverRust spell a meaning differently, the
translation keeps the Workshop's meaning:

* `Add` of a string is written `x + ("a" as Any)`: OverRust's `+` joins
  strings, the Workshop's `Add` does not;
* a player variable read from a list of players is written
  `(list as Any).var`;
* the game's own strings stay game strings: `string("{0} - {1}", a, b)`;
* a disabled subroutine stays `#[disabled]`;
* a rule name longer than 128 characters is cut, and the full name is
  kept in the rule's documentation (warning W0703);
* a `switch` is a `match`, a switch in a case too.

The remaining differences on the corpus are the same as W3's, below.

### Known differences on the corpus

Every program that compiles but differs, and why:

* lootquest (`src/tests`): the source has `x *= 1` on a variable holding
  `False`. OverPy's optimiser deletes the action; OverRust keeps it, and
  the simulator makes `False * 1` the number 0, as the game showed on
  2026-11-29 (check I6: it shows `0`). Only text can tell the two apart,
  and OverRust keeps what the game does. The decompiler-test copy of
  lootquest has no such line and agrees.
* owware (two copies): a rule waits 20 s and then runs an empty
  `while true:`, a loop that never waits, so the server stops the game.
  OverPy deletes empty loops, and with it the rule; OverRust keeps the
  loop the source wrote, and warns that it never ends (W0601). The two
  behave the same for the first 20 s, so a comparison shorter than that
  does not see it; `bench/opy_diff.py` compares 60 s.
* owware (migrated, two copies): a player variable has the same name as a
  global, which OverRust does not allow, so the migration renames it
  (`IIIIllllIIlI_`). The game never shows a variable's name; the
  comparison sees it only in the chase actions, which name the variable.

Random programs (`bench/opy_fuzz.py`) found three more kinds of
difference, none in the corpus. All come from OverPy's constant folding:
it computes inexact arithmetic in 64 bits and writes the result cut to 15
digits (`2.13 % 0.3` becomes `0.029999999999999`), where OverRust leaves
it to the game; it folds a vector times 0 to the number 0; and it folds
any power of a negative number to 0 (check A17). It also writes `NaN`
into its output for some folds, which the game does not accept.

Every program that does not compile is refused with the reason:
Ladies from Hades (a constant removed from the game),
ZSM `main.opy` and `postCompileHook.opy` (`#!postCompileHook`),
`include.opy` (`__script__`), `example.opy` and `feature-showcase.opy`
(`Texture`), and the two translation tests.

W2 fails once: Ladies from Hades (the same removed constant, in OverPy's
output). `postCompileHook.opy`, whose hook lowercases OverPy's output
(`ongoing - each player`), used to fail too; check Q5 showed that the game
reads names in any case, and the Workshop reader now reads action, value
and event names in any case (keywords such as `Global` are still matched
exactly). The table is from the run before that change.

## Language server

The language server checks `.opy` files as you type, half-written code
included, with the diagnostics `overrust check` prints. A file with
`#!mainFile` is checked as part of its main file. In VS Code, the
OverRust extension does this when `overrust.overpy` is on (the default);
see [the extension's notes](../editors/vscode/README.md). Hover,
completion and rename are for OverRust files only.
