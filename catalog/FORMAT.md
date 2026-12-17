# Workshop catalog format (`*.def`)

The catalog is OverRust's single source of truth for every Workshop element
(actions, values, events, enum constants). It is plain UTF-8 text, line based,
parsed by `overrust-catalog` at startup (it is tiny; parsing takes microseconds).

The catalog records *facts about the game* (element names, argument order and
types). It is written by hand / from public documentation in our own format.

## Lexical rules

* `#` starts a comment to end of line.
* Blank lines are ignored.
* Tokens are separated by spaces. Quoted strings use `"..."` (no escapes needed;
  Workshop names never contain `"`).
* One declaration per line. A declaration may be continued on following lines
  that start with whitespace + `|`.

## Declarations

### Actions

```
action <ident> "<Workshop Name>" [tags] ( <params> )
```

### Values

```
value <ident> "<Workshop Name>" -> <Type> [tags] ( <params> )
```

A value with no parameters may omit the parentheses entirely:

```
value event_player "Event Player" -> Player
```

`<ident>` is snake_case and unique within its kind. It is the name OverRust
users write (`wait(1)`, `distance_between(a, b)`). Choose names that are short,
idiomatic and unambiguous; drop redundant words ("Value In Array" ->
`value_in_array` is fine; "Count Of" -> `count_of`).

### Params

```
<ident>: <Type> [= <default>]
```

Comma separated, in the exact positional order the Workshop text format uses.
`<default>` is written **exactly as Workshop text** (what the in-game editor
inserts by default), e.g. `= 0`, `= True`, `= Event Player`, `= Ignore Condition`,
`= Null`, `= Vector(0, 0, 0)`, `= Color(White)`. Defaults are optional but
strongly preferred: they come from the in-game editor's defaults.

### Types

| Type | Meaning |
|---|---|
| `Any` | anything |
| `Number`, `Bool`, `String`, `Vector` | scalars |
| `Player` | a single player |
| `Players` | a player or an array of players |
| `Team`, `Hero`, `Button`, `Color`, `Map`, `GameMode` | typed values produced by e.g. `Team(Team 1)`, `Hero(Ana)`, `Color(White)`, or computed values |
| `Array<T>` | array of T |
| `EntityId`, `TextId`, `DamageModId`, `HealModId`, `HealOverTimeId`, `DamageOverTimeId`, `HealthPoolId` | handles returned by `Last Created Entity` etc. Use `Any` if unsure, at the cost of the check. |
| `@EnumName` | a **bare enum literal** written directly in the argument (e.g. `Ignore Condition`, `Visible To and String`, `Left`). `EnumName` must be declared with `enum`. |
| `Var` | a variable reference written bare (e.g. `A` in `Set Global Variable(A, 1)`) |

### Tags (optional, in `[...]`, comma separated)

* `flow` – control-flow action handled specially by the compiler (If, While, Wait, Loop, Abort, Skip, For, Break, Continue, End, Else...)
* `ext` – requires a Workshop Extension (no entry uses it: extensions are
  attached to enum variants with a `# ext: <name>` comment above them)
* `variadic` – takes any number of arguments of its last parameter's type
  (`Array`)
* `literal` – every argument must be written as a literal, never replaced
  by a variable or another expression (`Workshop Setting ...`)
* `deprecated` – still accepted but superseded
* `ctx` – value whose meaning depends on the event context (Event Player, Attacker, Victim, Event Damage, ...)
* `const` – pure value with no side effects / no game state dependence (Add, Multiply, Vector, Up, ...). Used by the optimizer for constant folding. Mark only when certain.
* `pure` – depends on game state but has no side effects (most values). Default for values; may be omitted.
* `test` – not an element of the game: a value only `#[test]` functions may
  use, answered by the simulator (`testing.def` holds them all). No language
  table names it, and the game refuses text that holds one.

### Events

```
event <ident> "<Workshop Name>" [player]
```

`player` marks player events (which take team + player/slot/hero filters).

### Enums

```
enum <EnumName> {
  | <Variant> "<Workshop Name>"
  | ...
}
```

or one-line: `enum Name { A "A", B "B" }`. Variant idents are PascalCase.
Example: `enum WaitBehavior { IgnoreCondition "Ignore Condition", AbortWhenFalse "Abort When False", RestartWhenTrue "Restart When True" }`.

Constant enums wrapped by a value (Heroes, Maps, Colors, Buttons, Game Modes,
Teams) are declared as enums too; the wrapping value is declared as a value
with an `@Enum` parameter, e.g. `value hero "Hero" -> Hero [const] (hero: @Hero)`.
