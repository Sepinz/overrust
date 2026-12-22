# OverPy compatibility matrix

Every feature that OverPy's public documentation (its README, version 9.7)
describes, with OverRust's status and the conformance tests that check it.
The inventory in [overpy.md](overpy.md) explains the differences in more
detail; this page is the checklist.

* **Supported**: compiles, and the result has the same elements as
  OverPy's, or the same behaviour in every simulated world.
* **Partial**: compiles, with the difference stated.
* **Unsupported**: refused with an error that says why.

**Projects** is how many of the 19 corpus projects use the feature
(`python bench/opy_usage.py`; OverPy's own repository is left out, since
its tests use everything on purpose). It sets priorities, but a feature
documented by OverPy is in the matrix even when no project uses it.

**Snippets** are the conformance tests of `bench/opy_snippets.txt`, our
own programs, one construct each. `python bench/opy_snippets.py` compiles
each with OverPy and with OverRust and compares the two (elements, then
simulated behaviour); a snippet marked `!reject` must be refused, and one
marked `!differs` differs by design, as its row says. Without OverPy,
`cargo test --test overpy_snippets` checks that OverRust accepts or
refuses each one as marked, and that every snippet named here exists.
Last full run: 144 snippets (79 identical, 38 same behaviour, 24 refused as marked, 3 documented differences), no unexpected difference.

## General syntax

| Feature | Projects | Status | Notes | Snippets |
|---|---|---|---|---|
| `#` comments | all | Supported | | `comments and blank lines` |
| `/* */` comments | 8 | Supported | | `block comments` |
| Rules, indentation, lenient indentation | all | Supported | | `control flow if`; `events` |
| `@Event`, `@Team`, `@Hero`, `@Slot`, `@Condition` | 18 | Supported | | `events`; `conditions`; `event values` |
| `@Disabled`, `@Delimiter`, `@Name` | 11 | Supported | | `disabled rule`; `delimiter`; `subroutines` |
| `@SuppressWarnings` | 1 | Supported | Accepted; OverRust has its own warnings. | `new page and suppressed warnings` |
| `@NewPage` | 0 | Supported | As in OverPy: empty disabled rules before the rule start it on a new page (100 rules) of the editor's list. | `new page and suppressed warnings` |
| `def` subroutines | 15 | Supported | | `subroutines` |
| `globalvar` / `playervar` / `subroutine`, with indices | 16 | Supported | | `variable indices` |
| Initial values (`globalvar x = v`) | 7 | Supported | | `variable initial values` |
| Default names `A`–`DX` | all | Supported | | `arithmetic precedence` |
| Workshop functions by OverPy name, member forms | all | Supported | | `renamed workshop values`; `renamed workshop actions`; `players`; `player actions`; `game` |
| Default arguments (`wait()`) | all | Supported | | `waits` |
| Keyword arguments (`name=value`) | 8 | Supported | Including `hudHeader(text=...)`. | `named arguments`; `macro defaults and keywords` |

## Function syntax reference

| Feature | Projects | Status | Notes | Snippets |
|---|---|---|---|---|
| Operators, precedence, `and`/`or`/`not`, comparisons | all | Supported | | `arithmetic precedence`; `comparison and logic`; `chained comparison`; `not precedence`; `negative numbers`; `modulo float` |
| `x if c else y` | many | Supported | | `ternary nesting` |
| `in` / `not in` | many | Supported | | `in and not in` |
| Arrays: literals, `[i]`, `.last()`, `.slice`, `.concat`, `.index`, `.exclude`, `len` | all | Supported | | `arrays` |
| `.filter`, `.map`, `.all`, `.any`, `sorted`, comprehensions | many | Supported | | `lambdas and comprehensions`; `sort order` |
| `random.randint/uniform/choice/shuffle` | many | Supported | | `random values`; `arrays` |
| `abs`, `sqrt`, `floor`, `ceil`, `round`, `min`, `max`, trigonometry | many | Supported | | `math`; `renamed workshop values` |
| `vect`, `.x/.y/.z`, `Vector.UP` … | many | Supported | | `vectors` |
| `Hero.ANA`, `Map.X`, `Team.1`, `Button.X`, `Color.X`, `Gamemode.X` | all | Supported | | `constants`; `colors`; `rgba and colors` |
| `return`, `loop()`, `if c: return` / `loop()`, `ruleCondition` forms | 14 | Supported | One `Abort If` / `Loop If` action, as OverPy writes it. | `loops and abort`; `loop if`; `loop if and abort if forms` |
| `for x in range(...)`, player-variable loops | many | Supported | All three `range` forms. | `control flow for`; `for player var`; `range with one and two arguments` |
| `=`, `+=` … `**=`, `min=`, `max=`, `++`, `--` | all | Supported | | `compound assignment`; `min max assignment`; `min max player`; `compound assignment on arrays` |
| `.append`, `.remove`, `del a[i]`, at an index | many | Supported | | `array mutation`; `array mutation player`; `modify at index` |
| `goto label`, `goto loc+n` | 13 | Supported | | `goto`; `dynamic goto`; `goto with added and subtracted offsets` |
| `"...".format()`, string functions | 18 | Supported | | `string format`; `string functions`; `string compare` |
| `l"..."` (the game's strings) | 7 | Supported | | `localized string` |
| `evalOnce`, `isInLoS`, `rgb`, `getNumberOf...Ids` and the other renames | many | Supported | | `renamed workshop values` |

## Custom game settings

| Feature | Projects | Status | Notes | Snippets |
|---|---|---|---|---|
| `settings {...}` with macros, enums, f-strings, arithmetic | 12 | Supported | Line for line OverPy's output on all 57 corpus settings blocks (`bench/opy_settings_diff.py`). | `workshop settings`; also tests/overpy/settings.opy |
| `settings "file.json"` | some | Supported | | tests/overpy/settings.opy |
| `#!extension` | 9 | Supported | | tests `extensions_need_a_settings_block`, `settings_names_and_extensions` |

## Control flow and advanced constructs

| Feature | Projects | Status | Notes | Snippets |
|---|---|---|---|---|
| `if` / `elif` / `else`, `while`, `break`, `continue` | all | Supported | | `control flow if`; `control flow while`; `break continue` |
| `do:` … `while c` | 5 | Supported | | `do while` |
| `switch` / `case` / `default`, fall-through | 9 | Supported | | `switch`; `switch without default`; `switch with a nested break` |
| Dictionaries `{k: v, default: d}[x]` | 6 | Supported | | `dictionary with default` |
| Labels must be after the `goto`, in the same rule | — | Supported | Refused otherwise, as in OverPy. | `goto` |

## Strings

| Feature | Projects | Status | Notes | Snippets |
|---|---|---|---|---|
| Quotes and escapes `\n \t \r \" \' \\` | all | Supported | | `strings and escapes`; `hex unicode and control escapes` |
| `\xHH`, `\uHHHH`, `\z` | 3 | Supported | | `hex unicode and control escapes` |
| `\&name;` string entities | 0 | Partial | OverPy's list of names is not published. OverRust knows the names its documentation and public programs use (`black_square`, `fullwidth_space`, `zero_width_space`), each checked against OverPy's output; any other name is an error, as an unknown one is in OverPy. | `string entities`; `unknown string entity` |
| Multi-line literals | some | Supported | | `multiline strings and joined literals` |
| Joined literals `"a" "b"`; the first one's prefixes apply to all | 10 | Supported | A prefix on a later literal is an error (E0975), as in OverPy. | `multiline strings and joined literals`; `joined strings take the first prefix`; `prefix on a later joined string` |
| Strings over 128 characters or 3 fields, split | some | Supported | Split at a different point, same text. | `strings longer than one custom string` |
| `f"..."` | 6 | Supported | | `fstrings`; `define parameter in an f-string` |
| `w"..."` (fullwidth) | 1 | Supported | | `joined strings take the first prefix` |
| `b"..."` (big letters) | 1 | Supported | | `big-letter and plain string prefixes`; `big-letter prefix in a format string`; `big-letter prefix with nothing to enlarge` |
| `c"..."` (case-sensitive) | 2 | Supported | The look-alike letters OverPy writes. | `case-sensitive string prefix` |
| `p"..."` (plain) | 1 | Supported | | `big-letter and plain string prefixes` |
| `t"..."` (translated) | 1 | Partial | See Translations. | `translations` |
| `#!setupTags`, `<fg…>` and `<tx…>` tags | 3 | Supported | Only well-formed tags are rewritten, and short texture ids are written in full (`<tx2DD21>` is `<txC0000000002DD21>`), as OverPy does. | `texture tags`; `text tags as overpy reads them` |
| `Texture.NAME` | 0 | Unsupported | OverPy's table of texture ids is its own (E0949); write the `<tx…>` tag. | `texture enum` |

## Compiler options

| Feature | Projects | Status | Notes | Snippets |
|---|---|---|---|---|
| `#!include "file"`, `"../file"`, `"folder/"` | 11 | Supported | | tests `includes_splice_once_each`, `a_folder_includes_its_opy_files_by_name_and_a_prefix_ends_with_its_file` |
| `#!mainFile` | 11 | Supported | | test `the_current_folder_and_upper_case_names_include` |
| `#!suppressWarnings` | 4 | Supported | Accepted. | `output-only directives` |
| `#!allowMacroRedeclaration` | 1 | Supported | A `#!define` or `enum` given twice is an error without it (E0976), and the later one wins with it. A `macro` given twice is always an error, as in OverPy. | `define redeclaration`; `define redeclaration without the directive`; `macro redeclaration`; `enum redeclaration` |
| `#!debugElementCount`, `#!writeToOutputFile` | 2 | Partial | `#!debugElementCount`: the output starts with the program's elements and each rule's, largest first, and each rule, condition and action is followed by its elements, as OverPy writes them (comments the game ignores); the counts are OverRust's, of the optimised program. `#!writeToOutputFile` is ignored: it changes only where OverPy writes its output. | `output-only directives` |
| `#!disableOptimizations`, `#!optimizeForSize`, `#!optimizeStrict`, `#!enableOptimizations` | 7 | Partial | `#!disableOptimizations` and `#!enableOptimizations` decide whether an update at an array index is a Set or a Modify, as in OverPy (they differ at index -1). Otherwise ignored: the OverRust optimiser, which keeps behaviour exact, and `--goal` decide. | `output-only directives`; `scoped optimisation directives`; `optimize strict` |
| `#!replace0By…`, `#!replace1ByMatchRound`, `#!replaceTeam1ByControlScoringTeam` | 0 | Partial | Ignored: the values are kept. OverPy's replacements are correct only while their stated conditions hold, so they can change behaviour. | `replacement directives` (`!differs`) |

## Preprocessing

| Feature | Projects | Status | Notes | Snippets |
|---|---|---|---|---|
| `macro` constants and functions, defaults, keyword arguments | 7 | Supported | | `macro`; `macro defaults and keywords` |
| Member macros (`macro Player.f(...)` with `self`) | 2 | Supported | | `member macro on variable` |
| `#!define`, with parameters and `\` continuations | 12 | Supported | Textual, as in OverPy. | `define`; `define multi line`; `define parameter in an f-string`; `define with parameters used bare`; `define given too few arguments` |
| JavaScript macros (`__script__`) | 2 | Partial | Run with `--allow-scripts`, by Node.js 22.13 or later, with the arguments and helpers OverPy gives (`vect`, `Hero`, ...) and the result read where the macro is used; refused without it (E0970). OverPy runs them in its own interpreter, which refuses some scripts Node.js accepts (a `\n` in a string). | `script macro` |
| `enum`, auto-incremented members | 10 | Supported | | `enum` |
| `len(Enum)`, `Enum.toArray()` | 0 | Supported | | `enum length and values` |
| Extending a built-in enum (`enum Team:`) | 0 | Supported | Its own members stay. | `extending a built-in enum` |
| `#!postCompileHook` | 3 | Partial | Run over the output with `--allow-hooks`, by Node.js 22.13 or later; refused without it (E0973). The hook sees OverRust's output, which is not OverPy's text: a hook that edits particular text may find other text. | `post-compile hook` |
| `#!rulePrefix` | 1 | Supported | | `rule prefix` |
| `#!rulePrefixTemplate` | 1 | Supported | Evaluated when the program is compiled, with OverPy's variables (`$rule`, `$prefix`, `$file`, `$path`, each also `…Upper`, `…Lower`, `…Title`, and `$isDelimiter`) and the constant expressions OverPy evaluates there (E0980 otherwise). One per program (E0979). Without it, a rule without a name or a `@Delimiter` rule takes no prefix, as in OverPy. | `rule prefix template` |

## Built-in macros and functions

| Feature | Projects | Status | Notes | Snippets |
|---|---|---|---|---|
| `ruleCondition` | 14 | Supported | | `loop if and abort if forms` |
| `hudHeader`, `hudSubheader`, `hudSubtext` | 15 | Supported | Positional or keyword arguments. | `huds and messages`; `named arguments` |
| `HudPosition.ACTUALLY_LEFT` | 1 | Supported | `Left` with OverPy's padding after the subtext. | `actually-left HUDs` |
| `createCasedProgressBarIwt` | 0 | Partial | Written as OverPy writes it for a text with no lowercase letter; a lowercase letter needs the widths of its look-alike glyphs, which are not measured (E0977). | `cased uppercase progress bar text`; `cased lowercase progress bar text` (`!reject`) |
| `spacesForString`, `spacesForLength`, `strVisualLength` | 0 | Partial | Worked out when compiling from the font widths read in game, not OverPy's: the numbers and the padding characters differ (E0977 for a character not measured, E0984 for a non-literal). | `spaces for strings` (`!differs`); `visual string length` (`!differs`) |
| `compressed([...])` | 2 | Partial | Written as text in an encoding of OverRust's own, decoded at run time (the plain array with W0906 where it would not save elements or cannot be exact). Pending an in-game check of its characters. | `compressed arrays` (`!differs`, see below) |
| `compress`, `decompressNumbers`, `decompressVectors` | 0 | Partial | `decompressNumbers(compress(...))` and `decompressVectors(compress(...))` are `compressed(...)`; `compress` alone gives the plain array (W0906) and the decompressions give it back, so a value goes through the pair unchanged. | `string compression` (`!differs`) |
| `#!useVariableForCompressionAlphabet` | 0 | Partial | Ignored: OverRust's alphabet is fixed. | `compression alphabet in a variable` |
| `splitDictArray`, `tabular` | 0 | Supported | `tabular`'s compression flag writes plain arrays (W0906). | `split dict array`; `tabular` |
| 2d / 3d array assignment | 0 | Supported | | `nested array assignment` |
| `Math.PI`, `Math.E`, `Math.INFINITY`, `Math.FUCKTON_OF_NEWLINES` | some | Supported | | `math`; `helper newlines` |
| `getOppositeTeam`, `getEffectiveHero`, `getSign`, `lineIntersectsSphere` | 0 | Supported | (`player.getOppositeTeam()` fails in OverPy 9.7 itself.) | `helper getOppositeTeam as a member`; `helper getEffectiveHero`; `helper getSign`; `helper lineIntersectsSphere` |
| `print`, `timeToString`, `hsl`, `log`, `.reverse()`, `.unique()` | 1 | Supported | | `helper print`; `helper timeToString`; `helper hsl`; `helper log`; `arrays` |
| `debug`, `arrayToString`, `buttonToString` | 1 | Partial | Designed from the measured text rendering (render.ow, 2026-12-05), not from OverPy's chains; the same meaning, with the differences listed in [overpy.md](overpy.md#partial) (a mouse button's icon is bracketed, modifier keys keep the game's names, `debug` writes one line). Not yet run in game: `verify/debug.ow`. | `helper debug`; `helper arrayToString`; `helper buttonToString` |
| `chase`, `async`, `raycast`, `createWorkshopSetting`, real-player helpers | 7 | Supported | | `chase`; `chase player`; `raycast`; `workshop settings`; `helper real players` |

## Translations

| Feature | Projects | Status | Notes | Snippets |
|---|---|---|---|---|
| `#!translations`, `_()`, `t"..."`, `__()`, `___()`, `.po` files | 1 | Partial | Written in one language (W0915): the source's, or a `--translation FILE.po` table's; OverPy shows each player their own, as `--per-player-language` does (pending an in-game check; ko-KR sees English). `_` of a run-time value, `__()` and `___()` are refused. | `translations` |
| `#!translateWithPlayerVar`, `#!keepUnusedTranslations`, `#!disableTranslationSourceLines` | 0 | Partial | `#!translateWithPlayerVar` (a language held in a player variable) is refused (E0973); the other two change only OverPy's own output. | `translate with player variable` |

## Not compared

* **OverPy's own warnings** (`w_ow2_rule_condition_chase`,
  `w_wait_until`, …): OverRust reports its own diagnostics
  ([diagnostics.md](diagnostics.md)) and does not imitate OverPy's.
* **The language server**: OverRust has its own (`overrust lsp`), for
  `.opy` files as well.

## Known simulator limit

The `!differs` snippets for compression differ for a reason other than
OverRust: OverPy's decompression code builds its values from control
characters in strings, and OverRust's simulator does not reproduce the
result the game gives (it computes nonsense values for OverPy's output).
OverRust writes its own encoding of ASCII characters (see
[the qualification note](qualification/phase2-D4-compressed.md)), which
the simulator decodes, so its own output is not affected.
