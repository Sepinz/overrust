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

The OverPy front end is OverRust's own code. It is written from OverPy's
documentation and from the Workshop code that OverPy produces. No OverPy
source is read, copied or ported.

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

**Supported** means the result matches OverPy's output in behaviour, as
checked by the differential tests below. **Partial** means it compiles,
with the difference stated. **Unsupported** means it is reported as an
error, with the reason.

### Supported

* Rules and their annotations:
  * `@Event`, `@Team`, `@Slot`, `@Hero` (including `@Hero all`);
  * `@Condition`, `@Disabled`, `@Name`;
  * `@SuppressWarnings`, `@Delimiter` (accepted).
* Subroutines: `def name():`, plus `subroutine` declarations.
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
    `Skip If`;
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
  other members.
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
    `[p] name`, until the next `#!rulePrefix`.
* A `def` without `@Name` is named `Subroutine name`, as OverPy names it.
* `\` line continuations, including with spaces after the `\`.
* OverPy's lenient indentation:
  * a block is every following line indented more than its header, so
    lines inside one block need not line up;
  * a header with nothing indented under it is an empty block (warning
    W0905).

### Partial

| Feature | What OverRust does |
|---|---|
| `else if c:` | OverPy 9.7 compiles this as `else:` and drops `c`. OverRust does the same, so the program behaves the same, and warns (W0904): you probably meant `elif`. |
| `compressed([...])` | Written as the plain array: the same values, but more elements (warning W0906). |
| `settings {...}` / `settings "file.json"` | Accepted, but not translated: the output has no lobby settings block (warning W0902). Paste the settings in the game. |
| `#!extension` | Accepted, but not written to the output (warning W0901). |
| `#!optimizeForSize`, `#!optimizeStrict`, `#!disableOptimizations`, … | Ignored: the OverRust optimiser and `--goal` replace them. |
| `b"..."`, `c"..."` string prefixes | Written as plain strings (warning). |
| `t"..."` (translations) | Written as plain strings (warning). |
| `elif` / `else` with no `if` before it | OverPy writes a bare `Else If` / `Else` there, which the game jumps over. OverRust leaves the block out, since it never runs, and warns (W0908). Whether the game jumps over it is an in-game check (`verify/`). |
| Element totals | Usually lower than OverPy's (see the table below). Some programs come out larger, mostly through extra string fields; this is being worked on. |

### Unsupported (reported as an error)

| Feature | Why |
|---|---|
| `__script__("file.js")` | It runs JavaScript during compilation. OverRust does not run scripts (E0970). To work around it, generate the output once with OverPy and include it. |
| Two `else:` blocks after one `if` | This form comes from decompiled code that jumps into the middle of a block. OverRust's IR has no such form. |
| Two operands without an operator between them (`a\` + newline + `not b`) | OverPy silently drops an operand. OverRust reports the missing operator. |
| `#!translations`, multi-language strings | Not yet supported. |
| `Gamemode.__removed_from_ow2__` and the other `__removed_from_ow2__` constants | OverPy writes `Game Mode(  removed from ow2  )`, which is not a Workshop constant. |
| Names made by `__script__` | They exist only when the script runs (see `__script__`). |

## Differential testing

`bench/opy_corpus.py` fetches a corpus of public OverPy projects into
`bench/competitors/opy-corpus`. These are real, published programs, each
under its own licence, and they are used only for testing (they are not
committed). `bench/opy_diff.py` then builds every main file in three
ways:

| | Program |
|---|---|
| W1 | OverPy's own output |
| W2 | W1 through the OverRust optimiser |
| W3 | the `.opy` compiled by OverRust's front end |

`overrust compare` runs W1 against W2 and W1 against W3 in every
simulated world (duel, skirmish, full, brawl). It reports the first
difference in what the programs do: effects, HUDs, variables, the
messages they send. The table below is the latest run; the
counted-element columns come from the game's counting rules.

<!-- opy-diff-table -->

| Program | OverPy | W2 | W3 | Migrated |
|---|---:|---:|---:|:---:|
| `Overwatch-1-Classic__ow1_classic/src/dev_main.opy` | 22281 | 22040= | 22603= | = |
| `Overwatch-1-Classic__ow1_classic/src/ow1c_main.opy` | 20620 | 20392= | 20961= | = |
| `LeSqueed__FSJQS-6v6/src/main.opy` | 10827 | 10450= | 10560= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/dev_lobby.opy` | 0 | 0= | 0= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/dev_main.opy` | 13787 | 13570= | 13878= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/dev_workshop.opy` | 13787 | 13570= | 13878= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/main.opy` | 13355 | 13143= | 13460= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/main_lobby.opy` | 0 | 0= | 0= | = |
| `Overwatch-1-Emulator__ow1-emulator/src/main_workshop.opy` | 13355 | 13143= | 13460= | = |
| `Overwatch-1-Emulator__ow1-emulator/archive/references/doom_sumo_ow1_2.0.opy` | 5068 | 4924= | fail | fail |
| `Overwatch-1-Emulator__ow1-emulator/archive/references/role_lock.opy` | 987 | 866= | 866= | = |
| `Overwatch-1-Emulator__ow1-emulator/archive/references/scrimtime.opy` | 8904 | 8510= | 8535= | = |
| `Overwatch-1-Emulator__ow1-emulator/archive/references/txcxx.opy` | 17009 | 16701= | 16782= | = |
| `6v6-Adjustments__6v6-adjustments/references/doom_sumo_ow1_2.0.opy` | 5068 | 4924= | fail | fail |
| `6v6-Adjustments__6v6-adjustments/references/role_lock.opy` | 987 | 866= | 866= | = |
| `6v6-Adjustments__6v6-adjustments/references/scrimtime.opy` | 8904 | 8510= | 8535= | = |
| `6v6-Adjustments__6v6-adjustments/src/dev_main.opy` | 6873 | 6684= | 7025= | = |
| `bkan0n__workshop-skills/skills/overpy/examples/project/main.opy` | 6 | 6= | 6= | = |
| `bkan0n__workshop-skills/examples/overpy/project/main.opy` | 6 | 6= | 6= | = |
| `WallerTrevor__zombies/Zombies collection/PvE 3.0 OSTW all maps/tools/build/count-optimized.opy` | 23055 | 22749= | 23769! | ! |
| `WallerTrevor__zombies/Zombies collection/PvE 3.0 OSTW all maps/tools/build/count-plain.opy` | 24129 | 23555= | 23769= | = |
| `WallerTrevor__zombies/Zombies collection/PvE 3.0 OSTW all maps/tools/build/decompiled.opy` | 24129 | 23555= | 23769= | = |
| `WallerTrevor__zombies/Zombies collection/PvE 3.0 OSTW all maps/tools/build/optimized.opy` | 23055 | 22749= | 23769! | ! |
| `anyingiit__ow-ahehn/main.opy` | 1467 | 1464= | 1465= | = |
| `anyingiit__ow-ahehn/test.opy` | 8 | 8= | 9= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/main.opy` | 29603 | 29508= | fail | fail |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/Attack On Objective (MCB1F).opy` | 2040 | 1991= | 2023= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/GLITCH IN THE SYSTEM V1.6.7(HHHPHB).opy` | 9130 | 8960= | 8925! | ! |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/Heat Street PvE Talents (KFVAY).opy` | 29038 | 28567= | 28579= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/Jazzy's New Abilities.opy` | 32720 | 32134= | 30953= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/Ladies from Hades (WZSM07).opy` | 31711 | fail | fail | fail |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/Lordy's ZSM (KT6ZY)/2026-10-30 Lordy's ZSM (KT6ZY).opy` | 31135 | fail | 30307! | ! |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/ZSM Chaos (A3YV07)/2026-10-30 ZSM Chaos (A3YV07).opy` | 31414 | 31013= | 31018= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/ZSMM (786TW)/2026-10-30 ZSMM (786TW).opy` | 32264 | 31795= | 31759= | = |
| `sanykey__Overwatch-Zombie-Survival-Missions-Reforged/workshop-snapshots/ZSMM-remixed (QZD5F)/2026-10-30 ZSMM-remixed (QZD5F).opy` | 32260 | 31626= | 31584= | = |
| `ballhallaa__ballkour/src/blizzard-world-winter.opy` | 11644 | 10404= | 10464= | = |
| `ballhallaa__ballkour/src/paraíso.opy` | 11271 | 10099= | 10261= | = |
| `ballhallaa__ballkour/src/watchpoint-gibraltar.opy` | 11177 | 9949= | 9979= | = |

38 programs that OverPy compiles. Same behaviour: W2 36/38, W3 30/38, migrated 30/38. W3 is smaller than OverPy's output on 20.
`=` is the same behaviour as W1, `!` a difference, `fail` does not compile.

<!-- /opy-diff-table -->

`bench/opy_errors.py` lists the diagnostics on the corpus, grouped and
counted. This is how the front end's gaps were found and ranked.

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
  kept in the rule's documentation (warning W0703).

The remaining differences on the corpus are the same as W3's, below.

### Known differences on the corpus

* PvE 3.0 (optimized builds): one HUD text differs; under investigation.
* GLITCH IN THE SYSTEM: OverPy's optimiser writes `Null` for an empty
  string in a HUD; OverRust keeps `""`, until an in-game check shows the
  two look the same.
* Lordy's ZSM: OverPy's output has a bare `Else If` that OverRust's own
  Workshop reader refuses, so the comparison cannot run.

## Language server

The language server checks `.opy` files as you type, half-written code
included, with the diagnostics `overrust check` prints. A file with
`#!mainFile` is checked as part of its main file. In VS Code, the
OverRust extension does this when `overrust.overpy` is on (the default);
see [the extension's notes](../editors/vscode/README.md). Hover,
completion and rename are for OverRust files only.
