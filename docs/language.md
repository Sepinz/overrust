# The OverRust language

OverRust source files use the `.ovr` extension. Syntax follows Rust where
that makes sense; semantics follow the Workshop, because that is what runs.

## Items

```rust
global score: Number = 0;            // a global variable
player kills: Number = 0;            // a player variable (one per player)
#[index(5)] global pinned: Number;   // pin to Workshop slot 5
const MAX: Number = 10;              // compile-time constant (no variable used)
enum Phase { Lobby, Playing, Ended } // numbered 0, 1, 2 (or `= n`)
enum State { Idle, Chasing { target: Player }, Cooldown(Number) }  // variants with data
fn half(x: Number) -> Number { x / 2 }   // inlined at each call
#[subroutine] fn spawn(p: Player, at: Vector) -> Number { ... }  // a Workshop subroutine
struct Zone { center: Vector, radius: Number }   // a value with fields
impl Zone { fn grow(&mut self, by: Number) { self.radius += by; } }
rule "Name" on event(filters) when cond { ... }
settings { ... }                     // raw Workshop settings, copied verbatim
mod util;                            // includes util.ovr next to this file
```

Items take only these attributes: `#[index(n)]` on variables,
`#[subroutine]` and `#[disabled]` on functions (also inside `impl`),
`#[test]` and `#[ignore]` on functions outside `impl`, `#[disabled]` on
rules, and `#[allow(...)]` on rules and functions. Any other attribute is
an error (E0114), so a misspelt one is not silently dropped.

`#[allow(W0605, W0608)]` on a rule or function silences those
static-analysis findings inside it, for code that does what the warning
describes on purpose (a mode that creates 200 texts to test the limit).
It takes analysis codes, `W06xx`, W0503, W0109, W0110, W0114, W0115, W0116, W0117,
W0512 and W0513 (E0117 otherwise). W0109, W0110 and W0115 are about a subroutine, so their
`allow` belongs on the subroutine: on a rule that calls it, it does nothing. See
[the diagnostics](diagnostics.md#static-analysis) for what each code
means and how sure it is.

`settings { ... }` is copied to the game as written, in the Workshop's own
format. Its section, game mode, map, hero and extension names are
checked before pasting (W0510), and a variant that needs a Workshop
extension the block does not enable is reported (W0511). Setting keys
and values are not checked yet.

Variable types are optional when the initialiser makes them clear.
Variables are created only for what you declare; initialisers run in
generated rules named `OverRust: initialize globals` and
`OverRust: initialize player variables`. Global variables start at 0 in the
Workshop, so zero initialisers for globals cost nothing. A list declared
without a value (`global xs: [Number];`) is an empty list, also as a field of
a struct. The game would take the 0 as its first element (`xs.push(5)` made
`[0, 5]`, in game, 2026-12-31), so it is set to `Empty Array` in those rules
where that could show; not where nothing tells the two apart, or where each
rule that uses it assigns it first. This is known from the type only: a
variable declared `Any` gets no such start, and a row that was never made is
no list either. Give the first a value (`= []`), and make a row before adding
to it (`rows[2] = []; rows[2].push(5);`). Player variables are set when the player joins (`Player Joined Match`, listed before any rule
of yours), so the player's own rules, `joined` ones included, see them set,
and a `joined` rule's writes stay. It runs once per join: for every player
present when the match starts, and for each player who joins later. A
player's variables also start at 0. Global rules make their first pass
before any player is in the match, so a player initialiser sees the
globals' initialised values, and a global rule that reads players at once
finds none (in game, 2026-12-07). A global rule that waits for a player and
writes their variables at once can come before the player's start, which then
replaces what it wrote: `wait_until(all_players().len() > 0, 99);
all_players().xs.push(5);` loses the 5 in the simulator (the order within that
tick is not read in game). This holds for every start of a player variable,
`= []` and that of a list declared without a value alike. Write from a player
rule, or wait first (`wait(0.1);`). OverPy input keeps OverPy's own rule, on
`Ongoing - Each Player`.

## Types

`Number`, `Bool`, `String`, `Vector`, `Player`, `Team`, `Hero`, `Button`,
`Color`, `Map`, `GameMode`, the Workshop handle types, user enums, user
structs, and arrays `Array<T>` (written `[T]` in messages). `Any` opts
out of checking.

The handle types are `EntityId` (`last_created_entity()`), `TextId`
(`last_text_id()`), `DamageModId`, `HealModId`, `DamageOverTimeId`
(also written `DotId`), `HealOverTimeId` (`HotId`) and `HealthPoolId`
(`last_created_health_pool()`). Each is its own type: a text id cannot
be passed where an entity is destroyed, nor compared with one, and no
handle is a number. `null` fits any of them. A global initialised to a
number is a `Number` (`global pool = 0;`), so it cannot hold a handle:
write `global pool: HealthPoolId;` (`null` until set). A cast is not
checked: `x as Any` opts out, and `3 as EntityId` is accepted too.
Messages name `DotId` and `HotId` by their long names.

`Option<T>` is a `T` or nothing: `Some(p)` is the value `p` and `None` is
Null, so it costs nothing at run time. An option is not what it holds:
passing one where a `Player` is expected, or comparing it with one, is an
error. Take the value with `if let`, `let .. else`, `match`, `?` or
`unwrap_or`:

```rust
player target: Option<Player> = None;

if let Some(t) = target { damage(t, event_player(), 10); } else { }
let Some(t) = target else { return; };   // the else must leave
target.is_some();  target.is_none();  target.unwrap_or(event_player());
target = Some(closest_player_to(position_of(event_player()), Team::Team2));

match target {                           // a statement or a value
    Some(t) => kill(t, null),
    None => {}
}
let n = if let Some(t) = target { health(t) } else { 0 };
let t = target?;   // in a rule: stops it when there is no value
```

`?` takes the value an option holds. When it holds nothing, a rule stops
there (`Abort`), and a function or subroutine declared `-> Option<T>`
returns `None`; in any other function it is an error (E0496). It cannot
be used where nothing can stop first: a condition the game evaluates
again (a `while`, a rule's condition, an `else if` after the first
test), an argument the game keeps re-evaluating (HUD text and other
live arguments) or a closure. An `if` condition is taken before the
`If`, so `if t? == host_player()` stops the rule when there is no value.
In `a && b?`, `a || b?` and one arm of a value `if` or `match`, the `?`
is tested only when Rust would reach it. In an inlined function, `?` inside a loop is E0461,
as `return` is. A `match` on an option takes the arms `Some(name)`,
`None` and `_`, one pattern each; as a value it needs both cases or `_`
(E0489). `match` and `if let`, as statements or values, copy the option
first where a statement can, so the name keeps what it held; in a
condition, a closure or an argument the game keeps evaluating they read
it where it is. Either may give a
struct or enum value (see Structs), but not in a condition or a closure (E0335).

`if let` and `let .. else` copy the value first (one action), so the
name keeps it whatever the body does to the option. `Some(x)` of a
value that is Null is `None` (`Some(event_player())` where there is no
event player). Arrays of options are refused, whether written as a type
or as a literal such as `[Some(p), None]`, until the game's handling of
Null elements is measured; so is an option given to an array function that
takes any value (`players.with(p)`, `.without`, `.contains`,
`.index_of`). An array typed `[Any]` takes whatever it is given, Null
included: keep players in a `[Player]`. `unwrap_or` reads the option before it
evaluates its default. The `else` of `let .. else` must leave by
`return`, `break` or `continue`,
directly or in every branch of an `if .. else` (a `match` whose arms all
return is not seen to leave, E0492). Only
`Option<Player>` is admitted for now (E0490): Null is equal to 0 and to
False in the game, so `Option<Number>`, `Option<Bool>` and enums could
not tell a held 0 from `None`; the other types wait on the in-game
check of which of their values read as Null (`verify/nulls.ow`).
Whether a stored player who has left the game reads as Null is not yet
measured (rows U2 and U14 of that check): do not rely on `Some(p)`
turning into `None` when `p` leaves. A catalog value that returns a
player keeps the type `Player` even where it can be Null
(`closest_player_to` with nobody near): wrap it in `Some(..)` to test
it with `if let`.

## Rules

```rust
rule "Heal on kill" on final_blow(team: All, player: All) when kills > 2 && is_alive(event_player()) {
    heal(event_player(), null, 50);
}
```

* With no `on`, a rule is `Ongoing - Global`.
* Event names: `ongoing`, `each_player`, `died`/`death`,
  `final_blow`, `elimination`, `dealt_damage`, `took_damage`, `dealt_healing`,
  `received_healing`, `joined`, `left`, `dealt_knockback`,
  `received_knockback`, or the full catalog names.
* Filters: `team: All | Team1 | Team2` and `player: All | slot0..slot11 |
  Hero::Ana`.
* Top-level `&&` in `when` splits into separate Workshop conditions.
* `#[disabled]` emits the rule disabled.

In a player rule, a bare player variable means the event player's:
`kills += 1` is `Event Player.kills += 1`. Another player's variable is
`p.kills`.

A variable of several players is written the same way: with `gs` an array
of players, `gs.kills += 1` adds one to each player's own. Reading it needs
a cast, `(gs as Any).kills`, and gives the first player's value. In an
assignment that reads the variable it writes, where the value is worked out
matters:

```rust
gs.kills = (gs as Any).kills + 5;       // may differ from player to player

let v = (gs as Any).kills + 5;          // once, before the assignment
gs.kills = v;                           // the same for all of them
```

With the first player at 400 and the others at 100 and 200, the first form
gives the first player 405 and the others 410 (read in game). That fits its
value being worked out again for each player, after the write to the one
before. The second gives all three 405 (seen in game too). A function gives
one value, so `gs.kills = f(..)` gives all of them the same, as the second
form does, also when the result is random; `gs.kills = random_integer(1, 6)`
written directly may differ from player to player, and so may a call inside
the closure of an array method (`gs.kills = xs.map(|x| f(x))[0]`): keep that
in a `let`. This goes by the types: what the source calls `Player` is taken
for one player. A group is refused there (E0313 and others), but an `Any` is
not, and the cast `as Player` makes a `Player` of anything. That is for a value
you know to be one player. Where the program itself puts several players there,
as in `(all_players() as Player).kills = f(..)`, an assignment that is right
for one player only is warned about (W0116), also where its value reads
something of that player (`p.kills = p.slot()`); where nothing in the program shows
it, your word is taken.

One element of a row, `gs.rows[i][j] = 5`, cannot be written on several
players at once (E0550): it goes through a copy of the row, and they would all
get the first player's. Write it in a loop, `for p in gs { p.rows[i][j] = 5; }`.

## Expansion with `#[each]`

`#[each(name: a | b | ..)]` on a `rule`, a `global` or `player` variable,
a `fn` or a `const` writes one copy per alternative, so paired rules and
counters are written once:

```rust
#[each(team: Team1 | Team2)]
global score_{team}: Number = 0;

#[each(team: Team1 | Team2)]
rule "{team} scores" on final_blow(team: team, player: All) {
    score_{team} += 1;
}
```

This is the same as writing `score_Team1`, `score_Team2` and two rules
by hand. It happens before anything else reads the program, so the copies
are ordinary items: they can call each other and be called from code
that is not expanded (`score_Team1` is a variable like any other).

* **Parameters.** In a copy, the name `team` (as an expression) is
  replaced by the alternative, and `{team}` in an identifier or a rule's
  title by its text. Nothing may share a parameter's name, which would
  silently win inside the copies: a local variable, a function parameter,
  a name a pattern binds (`State::Cooling(t)`, `Some(t)`, `Chasing { n }`),
  or a `global`, `player`, `const`, `fn`, `enum` or `struct` of the same
  file (E0346). Nor may a local have the name an alternative starts with
  (`let Team1 = ..` under `team: Team1 | Team2`), which would capture it
  (E0346), but only when the item uses that parameter.
* **Alternatives** are constants: numbers, strings, `true`/`false`, names
  and paths (`Team::Team1`, `Hero::Ana`, a `const`), and arithmetic on
  those. A call, an index or a field is E0344.
* **Several parameters** make every combination:
  `#[each(team: Team1 | Team2, slot: 0 | 1)]` makes four copies, the
  first parameter changing slowest (`Team1/0`, `Team1/1`, `Team2/0`,
  `Team2/1`). Stacked attributes mean the same
  (`#[each(team: ..)] #[each(slot: ..)]`); a parameter named twice,
  in one attribute or two, is E0346. One item makes at most 64 copies
  (E0345), and a parameter needs an alternative (E0341).
* **Names.** A name is never made up for you, so every copy's name is
  predictable:
  * A variable, function or constant writes the placeholder in its
    name: `score_{team}`, `grid_{a}_{b}`. The placeholder follows `_` (or
    another placeholder), and is only read from the attribute to the end
    of its item, so `Zone_{radius}` anywhere else is still a struct
    literal. Inside an `#[each]` item, though, `Zone_{radius}` is a
    placeholder: write a space (`Zone_ {radius}`) for a struct literal. A placeholder with no `#[each]` shows as E0343 when the file
    has a syntax error (put a space before a `{` that starts a struct
    literal). It
    stands for the alternative's text: a name's spelling, the last
    segment of a path (`Team::Team1` gives `Team1`), a whole number, or a
    string of letters, digits and `_`; anything else (`0.5`) is E0346. A
    name with no placeholder would be made twice (E0342), as would two
    copies that came out alike (`1 | 1`), or two `#[each]` items.
    Other duplicate names are E0303 as usual.
  * References use the same placeholder: `score_{team}` in an expanded
    rule is the copy's own counter, and `score_Team1` names one directly.
  * A rule's title with `{team}` has it replaced (`{{` and `}}` write
    braces). A title without one gets the alternatives appended:
    `"Check"` under `#[each(team: Team1 | Team2, slot: 0 | 1)]` is
    `"Check [Team1, 0]"`, `"Check [Team1, 1]"`, and so on, and an
    unnamed rule's `file.ovr:12` becomes `file.ovr:12 [Team1]`. A rule
    title is limited to 128 characters, after the expansion.
  * A `{name}` that is not a parameter is E0340; one outside an
    `#[each]` item is E0343.
* **Where it applies.** `#[each]` expands the item it is on. Nothing
  else changes: `#[disabled]`, `#[subroutine]` and `#[index]` repeat on
  every copy (an `#[index(3)]` on a variable that makes two is E0305).
  Other items (`enum`, `struct`, `impl`, `mod`) do not take it, nor
  does a method in an `impl` (E0346); `{team}` is not replaced inside a
  string.
* **Diagnostics** point at the text as written, and a note says which
  copy: `in the copy made with team = Team1`. When every copy has the
  same error, it is shown once, for the first copy. Debug information and
  the Workshop text use the expanded names (`score_Team1`, `Team1 scores`).

## Statements

A `///` comment before a statement becomes the Workshop comment of its
first action, and `#[disabled]` writes its actions disabled (the game
skips them), as the Workshop editor does:

```rust
/// Reset the round
round = 1;
#[disabled]
small_message(all_players(), "debug");
```

`#[disabled]` takes statements that compile to plain actions, not `let`
or blocks (E0113). An empty `#[subroutine] fn` is declared with no rule:
calling it does nothing and costs no rule.

```rust
let x = 5;                 // locals: constants need no variable at all
x += 1;  arr[i] = v;       // = += -= *= /= %= **=
grid[i][j] = v;            // through a copy of the row (3 actions)
arr.push(v); arr.remove(v); arr.remove_at(i);
if c { } else if d { } else { }
while c { }   loop { if d { break; } continue; }
for i in 0..10 { }   for i in 0..=10 step 2 { }   for p in all_players() { }
for global i in 0..10 { }  for p.j in 0..10 { }   // count in a declared variable
match round { 1 => a(), 2 | 3 => b(), _ => stop() }
return;                    // ends the rule (Abort); in a `fn` or `#[subroutine]`, returns
wait(1);                   // and every other Workshop action
```

The compiler warns (W0601) about a loop that can run forever without
waiting; a loop with a known number of iterations is fine.

The bounds and `step` of a `for` range are read again before each
iteration, as the Workshop's `For` does: `for i in 0..count` sees a
`count` the body changes. Copy the bound into a `let` first to fix it.

`for x in arr` runs over the array as it was when the loop started, as
Rust's does: writes to `arr` in the body, pushes, and calls of functions
that change it do not change which elements the loop visits, nor do
other rules that change a global or player array while the body waits.
When the array may change, the compiler loops over a copy; otherwise it
reads the array itself.

`for i in` declares a new local. `for global i in` counts in the declared
global `i`, and `for p.j in` in player `p`'s variable `j` (the Workshop's
`For Global Variable` and `For Player Variable`). Other rules see the
counter, and it keeps its last value after the loop.

## Expressions

* Arithmetic `+ - * / % **`, comparisons, `&& || !`, `if c { a } else { b }`
  (an expression).
* `match` is an expression too, and needs a `_` arm (E0489):
  `let speed = match round { 1 => 5, 2 | 3 => 8, _ => 10 };`. It compiles
  to nested `If-Then-Else`. A scrutinee that is not a plain variable is
  stored in a temporary first, so it is computed once, except in an
  argument the game keeps evaluating (see
  [below](#arguments-that-keep-evaluating)): there a temporary would
  freeze it, so it is read again in each arm's test. Only a random
  scrutinee is still stored there (and W0114 says it will not update).
* A `match` on an enum or a `Bool` needs no `_` when its arms name every
  case: `match phase { Phase::Lobby => 1, Phase::Playing | Phase::Ended => 2 }`.
  The last arm is then taken without a test of its own, so a value that
  is none of the variants (a number given `as Phase`) takes it. E0489
  names the cases left out.
* A function, inline or `#[subroutine]`, may end with a `match` whose
  arms are each one expression: its value is the result, as with
  `if .. else`. (Not yet for a function returning a struct: end that one
  with `if .. else` instead.)
* A `match` statement that names some cases of an enum, a `Bool` or an
  option and has no `_` arm warns (W0111), naming the cases left out:
  nothing happens for them, which is often a forgotten case. Write the
  arms, or `_ => {}` to say that ignoring them is meant. Numbers, strings
  and catalog enums have no finite set of cases and do not warn.
* Calls use snake_case catalog names: `small_message(event_player(), "hi")`.
  Named arguments are allowed in any order: `wait(time: 1)`. Omitted
  arguments take the Workshop defaults.
* Methods: `p.position()`, `arr.len()`, `arr.contains(x)`,
  `players.filter(|p| p.is_alive())`, `.map`, `.sorted`, `.all`, `.any`,
  `.first()`, `.last()`, `.random()` and more. `x.method()` falls back to the
  catalog function `method(x)` or `method_of(x)`.
* `arr.find(|x| ..)` gives the first element that matches,
  `arr.min_by(|x| key)` and `arr.max_by(|x| key)` the element with the
  least or greatest key (`First Of` or `Last Of` of `Filtered Array` or
  `Sorted Array`). When the array is empty or nothing matches they give
  what `first()` of an empty array gives (0). Of several elements with
  the same least or greatest key, which one is given depends on how the
  game orders ties, which is not checked. On an array of structs in a
  rule or `while` condition, or inside a closure, nothing can be stored,
  so the selection is evaluated again for each field read: store the
  result in a `let` where the cost matters.
* `arr.sum()` adds up an array of numbers, `arr.sum_by(|x| expr)` the
  number the closure gives for each element (`|x, i|` also gives the
  index; an array of structs reads fields, `zones.sum_by(|z| z.radius)`).
  An empty array, or an empty selection, gives 0. The Workshop has no
  element for it, so a sum is a loop that adds the elements one at a time
  into a temporary, in index order: the result of a sum of non-integers
  does not depend on the game's evaluation order, and is the 32-bit sum a
  `for` loop would give. The closure body is a statement of that loop, so
  it may use array functions of its own (`xs.sum_by(|x| ys.filter(|y| y <
  x).len())`) without nesting them. A loop cannot run in a rule or
  `while` condition, an `else if`, a closure of an array function, or an
  argument the game keeps evaluating (a HUD text, an effect): there `sum`
  is E0537, and the value goes in a `let` first. `sum()` of an array of
  structs is E0335 (name the field with `sum_by`). A function you name
  `sum` still wins over the method on a plain array. A sum of a literal
  array of numbers is folded (`[4, 5, 6].sum()` is 15). The elements must
  be numbers: where their type is `Any` (an `[Any]` parameter) it
  compiles unchecked. Costs:
  [phase2-A4-sum](qualification/phase2-A4-sum.md).
* Closures `|e, i|` bind the Current Array Element and Index. A function
  can take a closure too (see [Closure parameters](#closure-parameters)).
* Enum paths: `Hero::Ana`, `Color::Red`, `WaitBehavior::AbortWhenFalse`.
  Bare variant names work where a literal is expected.
* Strings: `"text"`, `"a" + b + "c"`, `format!("{} has {kills} kills", p)`.
  Escapes: `\n \t \r \\ \" \0`, and `\u{2764}` for any Unicode character.
* `custom_string("{0} of {1}", a, b)` is the game's own Custom String,
  with the game's rules: the text is written in place, `{0}` to `{2}`
  show the arguments, and every other brace is text (`{{0}}` shows the
  value in braces; `{}` stays `{}`). Each argument is shown at least
  once (E0435) and each `{n}` has its argument (E0433). `format!` is
  usually simpler.
* `tr!("Hello, {}!", p)` is `format!` with the text translated:
  `--translation fr.po` writes the program with the translations of a
  gettext file (`msgid` the text, `msgstr` its translation, which shows
  the same arguments, in any order: `{1} … {0}`). Without a table, or
  for a text the table lacks (W0436), the text is written as it is.
  With `--per-player-language` and one or more `--translation` tables,
  each player sees the table of their own text language: the text is a
  choice made where it is shown, from the viewer's game strings
  (`String Length(String("Defeat")) == 6` is en-US; the lengths of all 15
  languages were measured in game, row 2j). Write `tr!` in the HUD or
  in-world text itself: a text stored in a variable first, or shown in
  a message, is chosen where the game evaluates it, which is not yet
  measured with players of different languages. ko-KR writes the game's
  strings in English, so its players see the `en` table, never a `ko`
  one; es-ES and es-MX, and zh-CN and zh-TW, take one table each
  (W0438). Not yet checked in game with several languages in one lobby
  (`verify/translations.ow`).
* `element_count!()` is the element count of the compiled program (a
  number), handy for on-screen diagnostics.
  Long strings and strings with more than 3 arguments are split into nested
  `Custom String`s automatically.
* Vectors: `vector(1, 2, 3)`, `.x/.y/.z`, constant arithmetic is folded,
  and `vector(0, 1, 0)` becomes `Up`.
* Casts: `e as T` type-checks `e` as `T` and does nothing at run time (the
  Workshop is untyped): `[] as Number`, `x as Any`. A Bool cast to Number
  still holds False or True: it reads as 0 or 1 in arithmetic but a False
  orders below every number (`false as Number < 0` is true in the game,
  F1q, 2026-12-12).
* `rows.index_of(row)` on an array of arrays gives the position of the
  first equal row, or -1. The game's own `Index Of Array Value` would look
  for the row's first element in the rows laid end to end (R4, 2026-12-12),
  so each row is asked with `Array Contains`; the needle must not be the
  element of an enclosing closure or a draw in a condition (E0549). This
  holds whenever the needle is an array, whatever the array's static type
  (`[Any]` included); a number needle on an array of arrays is a type error.
  An `Any` needle in a `[Any]` gets W0439: if both are arrays at run time
  the game's search is flat; type them to get the row search. It binds tighter than
  `*` and looser than unary `-`.
* Raw identifiers: `r#loop()` calls the Workshop's `Loop` action, whose
  name is a keyword (likewise `r#break()`, `r#continue()`).

## Functions

Plain `fn`s are inlined. A function whose body is a single expression can
be used anywhere, including conditions and closures. An inlined function
cannot call itself (E0459): make it a `#[subroutine]`. An early `return`
(one before the end) wraps the inlined body in a `While` that runs once
and leaves it with `Break`. That costs three actions, so a `return` in the
function's own loop is an error (E0461): `Break` leaves only the
innermost loop. `#[subroutine]` functions become Workshop subroutines
(next section). Their parameters, result and locals live in player
variables if every caller is a player rule (or the initial value of a
player variable), otherwise in globals.
`#[subroutine(player)]` or `#[subroutine(global)]` sets that explicitly.
A global rule has no player to keep them on, so one that runs a
`#[subroutine(player)]` with a value to keep, directly or through another
subroutine, is an error (E0504). A local that compiles to no variable, such
as one read once, is no value to keep; `compile --no-opt` makes one of it.
What the subroutine itself reads of the event is 0 when a global rule runs
it: `event_player()`, `victim()`, a `player` variable by its bare name. What
it writes to such a variable is lost. This is what the simulator does; it was
not read in game. The compiler warns of it (W0115). A subroutine that serves
both kinds of rule tests for a player first, and then gets no warning (nor
does one with `#[allow(W0115)]`):

```rust
#[subroutine]
fn cheer() {
    if entity_exists(event_player()) {
        heal(event_player(), null, 10);
    }
    rounds += 1;
}
```

A `left` rule runs a copy that keeps them in globals, whatever is set: a
player who has left has no player variables (W0112, W0113). So do the
initial value of a global variable and a test, which have no player.

## Closure parameters

An inlined function can take a closure, so a loop or a test is written
once and the caller says what it asks of each element:

```rust
fn count_where(arr: [Number], pred: fn(Number) -> Bool) -> Number {
    arr.filter(pred).len()
}

let big = count_where(scores, |s| s > limit);
```

* **The type** is `fn(A, B) -> R`, as in Rust: the parameter types the
  function will call the closure with, and what it gives. `fn(Player)`
  gives nothing (call it as a statement). `Any` stands for any type
  (`fn(Any) -> Bool`), and the closure then sees the type it is called
  with. A closure type can only be a parameter's type: not a variable,
  field, array or result (E0532).
* **The call** passes a closure literal, `|x| expr` (or `|x| { expr }`),
  or the name of one of the enclosing function's own closure parameters
  (`fn count(arr, p: fn(Number) -> Bool) -> Number { count_where(arr, p) }`).
  A named function is not passed; write `|x| f(x)`. A closure that is
  the wrong shape, or whose body gives another type than the declared
  result, is E0530. Its body is one expression: a closure with
  statements is not supported.
* **Inside the function** the parameter is called, `pred(x)`, or handed
  to an array method (`arr.filter(pred)`, `.any`, `.map`, ...) or to
  another function's closure parameter. It is not a value (E0531): it
  cannot be stored, returned, compared or put in an array.
* **Nothing is stored at run time.** A function with a closure parameter
  is always inlined, so it cannot be a `#[subroutine]` or recurse
  (E0534), and a closure literal anywhere else is E0532. Used as an
  array method's closure it is the same closure the method takes, with the
  same limits (at most two parameters, the element of an outer closure
  is out of reach: E0406).
* **Evaluation.** `pred(x)` evaluates `x` once, where the call is, and
  then the closure's body, as often as `pred` is called and only when
  its call is reached: a closure never called runs nothing, one called
  twice runs twice. The function's own arguments are evaluated at its
  call, as for any function. When the closure's body may run
  statements (it calls a function that has some), the arguments the
  function reads after calling it are taken before.
* **Capture.** A closure reads the locals of the code that passes it
  (and `self`), as they are where it is called. It cannot change them:
  its body is an expression, and `push`, `remove`, `remove_at` or a
  `&mut self` method on a captured local is E0533. It may call functions
  that change globals. A closure given to a `&mut self` method
  (`c.run(|x| x + c.n)`) may not read anything of the struct it is called
  on, by name, field path, `self`, or through an inlined function it
  calls (a call of a `#[subroutine]` in such a closure is refused too,
  as its reads are not followed; `start_rule(sub, ..)` is accepted, as
  the rule is queued and reads nothing on the closure's behalf): the
  method has changed it before the
  closure runs (E0533). Any field counts, also one the method does not
  change, and a player variable is judged as a variable, so reading
  another player's copy of it is refused too (kept conservative). Read
  the value into a `let` first.
* **Limits.** A closure's body is lowered again at each call of it, so
  closures that call closures multiply: one call that expands over 256
  closure bodies is E0534. A random argument is drawn once, where the
  closure is called, even if the closure reads it inside an array closure.
  A braced body is the whole body: `|x| { x } + 1` is E0109 (Rust would
  read `{ x } + 1`).
* **Names do not meet.** The function sees none of the closure's names
  and the closure none of the function's, so a caller's `i` and the
  function's own `i` are different variables, and a closure parameter
  may be named like a function local.

`std::array` has `count_where`, `any_where`, `all_where` and `sum_by`. The
method `arr.sum_by(|x| ..)` is built in and needs no import; where
`std::array::sum_by` (or a function of your own with that name) is in
scope, the function wins over the method, as for every method.

## Generics

A function can take type parameters, and the call says which types they
are by what it passes:

```rust
fn largest<T>(a: T, b: T) -> T { if a > b { a } else { b } }
fn first_of<T>(xs: [T]) -> T { xs[0] }

let n = largest(3, 9);              // T is Number
let p = first_of(players);          // T is Player
let m = largest::<Number>(3, 9);    // or write it (turbofish)
```

* **Monomorphised.** A generic function is inlined like any `fn`, with its
  type parameters bound to the types of that call: the body is lowered as
  if `T` were written `Number` there. Nothing of the generic is left at
  run time, and a program with no generics compiles as before.
* **Inference.** Each parameter takes the type of the first argument that
  names it (`a: T`, `xs: [T]`, `o: Option<T>`); a later argument of
  another type is the usual mismatch (E0313). A parameter no argument
  gives is E0540: write it with `::<..>`. An argument of type `Any`
  (`[]`, a cast) gives none and makes the parameter `Any`. The wrong
  number of type arguments is E0538.
* **Inside.** The function sees its own type parameters, not its
  caller's, and a type error in the body says which instantiation it
  was lowered with (`in the instantiation with T = Vector`). A generic
  function calls others, generic or not, with its types.
* **Not supported.** A generic `#[subroutine]` (E0544: one shared copy
  cannot have a copy per type), and a closure type that names a type
  parameter (`g: fn(T) -> Bool`, E0544; write the types or `Any`).
  Generic enums (`enum E<T>`) and const parameters (`<const N: Number>`)
  do not parse.

## Traits

A trait names methods that several types provide, so one function can be
written for all of them:

```rust
trait Scored {
    fn score(self) -> Number;                       // required
    fn double(self) -> Number { self.score() * 2 }  // provided
    fn none() -> Number { 0 }                       // an associated function
}

impl Scored for Zone { fn score(self) -> Number { self.radius } }
impl Scored for Number { fn score(self) -> Number { self } }

fn best<T: Scored>(a: T, b: T) -> T { if a.score() > b.score() { a } else { b } }
fn total<T: Scored + Weighted>(x: T) -> Number { x.score() + T::none() }

let z = best(zone_a, zone_b);   // T is Zone
let n = best(3, 9);             // T is Number
```

* **Static.** A method call on a `T` is the call of the method of the type
  `T` is in that instantiation, found when the function is lowered:
  nothing is looked up at run time and no element is added. There is no
  `dyn Trait` (E0545), and `impl Trait` as a parameter's type is E0546:
  write the type parameter, `fn f<T: Trait>(x: T)`.
* **Bounds.** `T: A + B` is checked at the call: every type argument must
  implement each trait (E0541, with the `impl` that would fix it). A type
  of `Any` has no impl to pick (E0540). The bound states what the caller must provide;
  the body is checked with the types it is given, as a template would, so
  it can call a method of `T` that the bound does not list if the type has
  it.
* **Impls.** `impl Trait for Type { .. }` gives every required method,
  none the trait lacks, and the same shape (the same `self` and number of
  parameters): E0543 otherwise. A provided method the impl does not write
  is the trait's, lowered for that type, with `Self` the type; one the
  impl writes replaces it. A type implements a trait once (E0543), and an
  unknown trait is E0542. `T::none()` calls an associated function of
  the type `T` stands for.
* **Not here.** Associated types and constants, `where` clauses, traits
  with type parameters, `#[subroutine]` methods in a trait (E0544), and
  a trait method returning a different type per implementer (every type
  of its own is written in each impl).

## Methods on built-in types

An `impl` block takes a struct, but also an enum or any built-in type
(`Number`, `Bool`, `String`, `Vector`, `Player`, `Team`, `Hero`, ...):

```rust
impl Vector {
    fn flat(self) -> Self { vector(self.x, 0, self.z) }
    fn len2(&self) -> Number { self.x * self.x + self.z * self.z }
    fn origin() -> Self { vector(0, 0, 0) }
}
impl Player { fn is_boss(self) -> Bool { health(self) > 500 } }

let d = position_of(p).flat().len2();
let c = event_player().is_boss();
let o = Vector::origin();
```

The method is an inlined function with `Self` the type. A user method is
looked up before the Workshop's own function of that name, and `p.f()`
and `Player::f(p)` are the same call. `&self` is `self` (a value is not
a place); `&mut self` needs a struct (E0544), as does `#[subroutine]`,
and the names of the compiler's array and option methods (`push`,
`sum`, `find`, `is_some`, ...) are taken (E0544). `impl Any` is E0544.
The receiver's type decides: where it is not known from the expression
(`Any`) the call is E0444.

## Generic structs

A struct can take type parameters; each use names the types, and the
compiler makes a struct of its own for each:

```rust
struct Pool<T> { items: [T], cap: Number }

impl<T> Pool<T> {
    fn new(cap: Number) -> Self { Pool { items: [], cap } }
    fn full(&self) -> Bool { self.items.len() >= self.cap }
    fn add(&mut self, x: T) { if !self.full() { self.items.push(x); } }
}

global ps: Pool<Player> = Pool::<Player>::new(8);   // ps_items, ps_cap
let q: Pool<Number> = Pool::new(3);                 // from the let's type
ps.add(event_player());
```

* **Specialised per use.** `Pool<Player>` and `Pool<Number>` are two
  structs, stored like any struct (one variable per field, `ps_items`,
  `ps_cap`); a program that never names a generic struct is unchanged.
  Methods are lowered for the instance they are called on, with `T` and
  `Self` bound to it.
* **Where types come from.** In a type, write them: `Pool<Number>`,
  `Pair<A, B>`. In a call of an associated function they come from the
  path (`Pool::<Number>::new(3)`), from an argument (`Wrapper::of(x)`
  with `of(v: T)`), or from the type the result is expected to have (a
  `let` with a type, a typed parameter or field). A struct literal takes
  them, in this order, from the type it is expected to have; from its
  fields' values when the source says what they are (a local, a global, a
  literal, a function's result, or a list by its first local, parameter or
  function result); from the `impl` it is written in; and from a list of
  literals of one type (`[1, 2]`, not `[1, "a"]`) or another generic
  literal in a field. `[]`, the result of a Workshop call and that of a
  generic function say nothing. When no source gives them it is E0540, with the
  fix. A method's own receiver gives them to the method.
  Inside the `impl`, `Self::f(..)` and `Self { .. }` are the same
  instance.
* **`impl<T> Pool<T>`** names the struct's parameters once each, in
  order, and declares no others (E0539 otherwise: `impl Pool { .. }`
  and `impl Pool<Number> { .. }`, an `impl` for one instance, are not
  supported). A method may have type parameters of its own
  (`fn map_with<U>(self, o: U) -> Pair<T, U>`). A trait is implemented
  for the struct for every type argument (`impl<T: Scored> Scored for
  Wrapper<T>`).
* **Bounds** on a struct (`struct Box1<T: Scored>`) are checked where an
  instance is named (E0541). The number of type arguments is E0539.
* **Not supported.** `#[subroutine]` methods (E0544), closure types
  naming a type parameter (E0544), and a struct value that is an array
  of a generic struct with an array field (an array of structs cannot
  hold arrays, E0335, as for any struct).

## Subroutines

```rust
#[subroutine]
fn nearest_enemy(p: Player, range: Number) -> Player {
    let found = players_within_radius(position_of(p), range, opposite_team_of(team_of(p)))
        .sorted(|e| distance_between(position_of(p), position_of(e)))
        .first();
    found
}

rule "Mark" on each_player(team: All, player: All) {
    let e = nearest_enemy(event_player(), 20);
    ...
}
```

A subroutine is one copy of its code that every caller runs (a Workshop
`Call Subroutine`), where an inlined function is copied into each caller.
Use one for code that is long or called from many places.

* **Parameters and the result** are variables of the subroutine
  (`nearest_enemy_p`, `nearest_enemy_ret`, shown in `stats`). The caller
  sets the parameters, calls, and reads the result. Arguments are
  evaluated left to right, and anything read before a later call, or
  before a later `&mut self` method, in the same expression keeps the
  value it had then. The defaults of the parameters a call leaves out
  run after the arguments it gives, in parameter order, and change no
  value taken before them; every call (inlined function, method,
  subroutine) does the same. A parameter the body never
  uses costs nothing; one that every call passes the same number or
  boolean is that constant inside.
* `return v;` stores `v` and ends the subroutine (`Abort`, which returns
  to the caller: check Q3); a final expression is the result. A
  subroutine with a result must end with one (E0462).
* **Where calls go.** A call is an action, so it cannot be in a `when`
  condition, a closure or a `while` condition (E0457), or in the
  sometimes-evaluated part of an expression: the right side of `&&` and
  `||`, or an arm of an `if`/`match` expression (E0466). Call it in a
  statement first: `let near = nearest_enemy(p, 20); if near != null && ...`.
  `start_rule` and `call_subroutine` take only subroutines without
  parameters or result (E0465).
* **Recursion** works, including `n * fact(n - 1)`. A call that can
  re-enter its own subroutine saves the values the caller reads after
  it (parameters, locals, `for` counters, struct fields) on a stack
  variable, `_stack`, and restores them after the call. That costs one
  action before the call and one per value plus one after it, and one
  variable per scope that uses it. Calls that cannot re-enter, and
  recursion with nothing needed after the call (a tail call), pay
  nothing. An array live across such a call is an error (E0464): use it
  before the call, pass it as an argument, or keep it in a global or
  player variable. The stack holds 1,000 values: depth times values
  saved per call. The check follows control flow, so a read after a
  `return` that always follows the call does not count. A recursive
  subroutine that waits mixes the saved values of runs that overlap
  (W0110): two rules, one each-player rule on the global stack, or a call
  beside a `start_rule`. All recursion of one scope shares its stack. The
  game nests at least 1,001 calls (check C6, 2026-12-01), and the patch
  notes of 2020-02-25 give a limit of 1,024.
* **Waits.** A subroutine that waits holds up its caller. Its parameters
  and locals are variables of the subroutine, not of each call: if a
  second run of it starts during the wait, what the first reads after the
  wait is the second's (W0109). Whether two runs share them is two
  separate questions.

  *Different players.* A `#[subroutine(player)]` has one set of
  parameters and locals for each player, and a `#[subroutine(global)]` one
  set for the whole game. Without the word it is per player if only player
  rules run it, and global otherwise. With one global set even a single
  each-player rule clashes, as it runs for every player at once:

  ```rust
  #[subroutine(global)]           // W0109; (player) keeps the players apart
  fn mark() {
      let who = event_player();
      wait(1);
      small_message(who, "marked");   // the last player to call it
  }
  rule "Mark" on each_player(team: All, player: All) { mark(); }
  ```

  *The same player, or the game, twice at once.* A set for each player
  does not keep two rules of one player apart, and two global rules have
  one set between them:

  ```rust
  #[subroutine(player)]
  fn pay(amount: Number) {        // W0109: a death during the wait of
      wait(1);                    // "Kill" makes it pay 5, twice
      event_player().coins += amount;
  }
  rule "Kill" on elimination(team: All, player: All) { pay(20); }
  rule "Death" on died(team: All, player: All) { pay(5); }
  ```

  Finish with the value before the first wait, or make the callers take turns:
  call it from one rule only, without `start_rule`.
  One rule never overlaps itself for one player: while it waits it is not
  started again. An inlined function (no `#[subroutine]`) has locals of
  its own in each rule that calls it. `start_rule` runs a subroutine
  beside the rule that starts it, so a call of it can overlap that run. The
  started run takes its turn at the subroutine's place in the list of rules:
  in the same tick if that is after the rule that started it, else in the
  next (read in game for global rules).

  What the game goes on evaluating counts as read during the wait: a
  `wait_until` condition, and the arguments that the re-evaluation option of
  an action before the wait names. Many actions go on reading their
  arguments: chases, texts, effects, facing, throttle, acceleration, forced
  position, scaling, damage and healing modification, voice-line changes.
  The option `None` (`false` where it is a `Bool`) reads nothing again.

  W0109 has limits. If one of those goes on reading a local after the
  subroutine has ended, a later run changes what it reads, and nothing
  warns; nor if a helper subroutine starts a chase and ends while its caller
  waits. Give it a variable of your own, or `None`. A chase stopped, or a
  text destroyed, before the wait still warns, though nothing goes wrong.
  That `start_rule` keeps
  one run for each player, and that the run goes on when its player leaves
  the starting rule's filter, is assumed, not measured. That a team move
  ends a rule's run before it starts the rule again was seen once in game
  (check E13: one host, one move). `when` conditions and flags are not
  followed: put `#[allow(W0109)]` (W0110 for recursion) on a subroutine
  whose callers take turns by them.

* **Names.** A `#[subroutine] fn` of the program's own is named as
  written, which must be a Workshop name (ASCII letters, digits or `_`,
  E0302). A method's subroutine is named `Struct_method`, a package
  function's `package_function`, and a function `--goal size` makes a
  subroutine after the function, with only ASCII letters, digits and `_`
  (`café` is `caf`; a name left empty or led by a digit or by an `_` it
  did not have is led by `f`: `ß` is `f`, `é1x` is `f_1x`). Where such a
  name is one another subroutine has, it is numbered, `S_m_2`, `S_m_3`,
  ..., in declaration order; a name you wrote keeps it.

How the calls are compiled, and what is verified in the game, is in
[the v0.3 design note](design/v0.3-calling-convention-and-structs.md).

## Structs

```rust
struct Zone {
    center: Vector,
    radius: Number,
    owner: Team,
}

impl Zone {
    fn new(center: Vector) -> Self {
        Zone { center, radius: 5, owner: Team::AllTeams }
    }
    fn contains(&self, p: Player) -> Bool {
        distance_between(position_of(p), self.center) <= self.radius
    }
    fn grow(&mut self, by: Number) {
        self.radius += by;
    }
}

global zones: Array<Zone> = [];

rule "Zones" {
    zones.push(Zone::new(vector(0, 0, 0)));
    zones[0].grow(2);
    for z in zones {
        ...
    }
}
```

A struct is a value made of named fields, which may be numbers, vectors,
players, arrays, other structs, and any other type.

* **Storage.** A struct variable is one Workshop variable per field
  (`zone_center`, `zone_radius`, ...; nested fields are flattened), and
  an array of structs is one array per field. Reading or writing a field
  costs what a plain variable costs; the price is variables: each field
  counts towards the 128 per scope. A `let` of a struct is a local per
  field, and a field that is a constant and never written needs none.
* **Field variables' names.** A field's Workshop variable is named after
  its path, with only ASCII letters, digits and `_` (`box.größe` is
  `box_gre`). Where two fields' paths give one name (`v.a_b` and `v_a.b`;
  `größe` and `grße`), the field declared first keeps it and the next
  ones are numbered, `v_a_b_2`, `v_a_b_3`, ... in declaration order, so
  declaring a struct variable earlier can renumber another's; only the
  names the Inspector shows change. A number never takes a name you
  wrote. A field whose name would be one you gave a variable or anything
  else (`v.a_b` and `global v_a_b`) is refused (E0303): your names are
  never renamed.
* **Values.** `Zone { center: c, radius: 5, owner: t }` (every field,
  E0331), `Zone { radius: 9, ..other }` (the rest from `other`), field
  shorthand `Zone { center, radius, owner }`. Assignment copies, so
  changing a copy never changes the original. `==` and `!=` compare every
  field; `<` and the other orderings are errors (E0338).
* **Chosen values.** An `if` / `else`, a `match` and an `if let` can give
  a struct (or an enum, payloads included) to a variable, a field, an
  element of an array of structs or a `let`:
  `p = match k { 0 => P { a: 1, b: 2 }, _ => P { a: 3, b: 4 } };`.
  Each arm's fields are stored in source order and only the arm taken
  runs; an arm may read the variable it is stored in (`p = match k {
  0 => P { a: p.b, b: p.a }, .. }` swaps the fields). The arms must be
  the same struct. A `match` or an `if let` that gives a struct or an
  enum is refused in a loop's condition and in a closure (E0335): store
  it in a `let` first. A function returning a struct still cannot end
  with a `match` (E0462).
* **Methods** are inlined functions in an `impl` block. `&self` reads the
  value, `self` takes a copy, `&mut self` changes the variable it is
  called on (`zones[i].grow(1)` changes the array). `Self` names the
  struct, and a function without a receiver is called as `Zone::new(...)`.
  A `#[subroutine]` method takes `self` or `&self` only (E0337).
* **Arrays of structs**: `push`, `remove_at`, `len`, indexing,
  `zones[i].radius = 3`, `zones[i] = z`, and `for z in zones`, and these
  methods:
  * `filter(|z| ..)`, `sort_by(|z| ..)`, `shuffled()` and
    `slice(start, count)` give an array of structs;
  * `first()`, `last()`, `random()`, `find(|z| ..)`, `min_by(|z| ..)`
    and `max_by(|z| ..)` give one element (every field 0 when there is
    none);
  * `sum_by(|z| ..)` adds up a number for each element (0 when there is
    none); see `sum_by` above;
  * `any(|z| ..)`, `all(|z| ..)`, `contains(z)`, `index_of(z)` (-1 if
    absent) and `map(|z| ..)` to a value that is not a struct.

  A closure may take the index as a second parameter (`|z, i|`). Its
  element cannot be read inside a nested closure (E0406), as for plain
  arrays. `random()` and `shuffled()` are refused in a rule condition or
  a closure (E0335): store the result in a `let` first. `sorted()`
  without a key, comparing arrays of structs, and `map` to a struct are
  errors (E0335).

  Each method runs over the array of indices, so a closure reads a
  field as `Value In Array(field, Current Array Element)`. A method of a
  selection (`zones.filter(..).sort_by(..)`) works on the selection's
  indices and does not rebuild it.
* A struct is never one Workshop value, so it cannot be passed to an
  action, shown in a message, or used as an `Any` (E0333): use its
  fields. A struct cannot contain itself (E0334), and `#[index]` cannot
  place a struct variable (E0336).
* **Packed structs (opt-in).** `#[packed]` on a struct keeps each
  `global`, `player` and `let` variable of that type in one array
  variable instead of one variable per field:

  ```
  #[packed]
  struct Zone { x: Number, y: Number, r: Number }
  global z: Zone = Zone { x: 1, y: 0, r: 3 };
  ```

  compiles to `Global.z = Array(1, 0, 3)` at start. A field read is
  `Global.z[2]` (a `Value In Array`) and a field write
  `Global.z[2] = ...` (a `Set Variable At Index`). Assigning a whole
  struct is one action (`Global.w = Global.z`). `==` still compares field
  by field, because comparing two arrays is not checked in game.

  Every packed variable is written whole before anything else, with
  zeros, and `Empty Array` for a list, where it is declared without a
  value, so field writes are always within the array. A rule that reads
  one before the initialisation rule has run reads `Value In Array` of 0, which is
  not yet checked in game (arrays R6).

  It saves Workshop variables (one per struct variable) and costs
  elements (each field access is an indexed read or write). The server
  cost of indexed reads and writes is not measured yet. Arrays of
  structs, parameters and results keep one variable per field. A packed
  local is an array, so one live across a recursive call is refused
  (E0464). `--experimental packed-structs` packs every struct `global`
  and `player` variable (not locals), as if each struct were `#[packed]`.

`#[test]` functions are tests: no build emits them, and `overrust test`
runs them in the simulator. In them, `assert(condition)` and
`assert_eq(a, b)` (each with an optional message) end the test when they
fail. `#[test(players: 2, seed: 7, seconds: 30, events: 20)]` sets up the
test's world, and `#[ignore]` skips a test unless it is asked for. See
[testing.md](testing.md).

## Enums with payloads

A variant of an enum may carry data, so a state machine holds what each
state needs:

```rust
enum State {
    Idle,
    Chasing { target: Player },
    Cooldown(Number),
}

global state: State;
player mood: State = State::Idle;

state = State::Chasing { target: event_player };   // or State::Cooldown(5), State::Idle
match state {                                       // a statement or a value
    State::Idle => start_chase(),
    State::Chasing { target } => { small_message(target, "run"); }
    State::Cooldown(t) => { wait(t); state = State::Idle; }
}
if let State::Cooldown(t) = state { cooling = t; } else { cooling = 0; }
let busy = state != State::Idle;                    // a variant that carries nothing
```

* **Storage.** An enum with payloads is stored like a struct (see
  [Structs](#structs)), as a *tag* (the variant's number: 0, 1, 2, or `= n`)
  and *slots* that the variants' fields share. A field takes a slot of its
  own type that no other field of its variant has taken, so the enum above
  is three Workshop variables (`state_tag`, `state_s0` for the player,
  `state_s1` for the number), not one per field. It can be a `global`,
  a `player` variable, a local, a field of a struct (or of another enum's
  variant), a parameter or result of a function or `#[subroutine]`, and an
  element of an array (struct-of-arrays, as for a struct). `impl State {
  .. }` adds methods. An enum whose variants carry nothing is still one
  number; programs that use no payload compile as before.
* **Building a value.** `State::Idle`, `State::Cooldown(3)`,
  `State::Chasing { target: p }`. Fields are evaluated in the order
  written. Assigning a variant writes its tag and its own fields only;
  the slots it does not use keep what they held, which nothing reads
  (a packed variable is written whole, with zeros in them).
* **Taking one apart.** The patterns are `State::Idle`,
  `State::Cooldown(t)`, `State::Chasing { target }` (shorthand),
  `State::Chasing { target: who }`, with `_` for a field not wanted and
  `..` (`State::Chasing { .. }`) for fields left out. The names are copies
  taken when the arm starts, as in Rust (an arm that assigns the enum
  does not change them), and one the arm never reads warns (W0108) like
  any unused variable: write `target: _` or `..`. Arms joined with `|`
  cannot bind names. `match`
  needs no `_` when its arms name every variant, and a value `match` needs
  every variant or `_` (E0489); a statement that leaves variants out warns
  (W0111).
* **Comparing.** `==` and `!=` work against a variant that carries
  nothing (`state == State::Idle`), which tests the tag. Comparing two
  values, or against a variant with fields, is refused (E0498), as is `==`, `!=`, `contains` or `index_of` on a struct or array that holds such an enum: two values
  with the same tag can carry different fields, so `match` on them.
* **Not yet.** A variant cannot hold the enum itself (E0497); a field
  of a variant cannot be an array of structs (E0335); the fields of a
  variant are not read as `state.target` (E0420), only through a pattern;
  and, as for structs, a function ending with a `match` or an `if let`
  that produces an enum value is refused (E0462): end it with
  `if .. else`. A `match` or an `if let` as a value may produce an enum
  (`e = match k { 0 => State::Idle, _ => State::Cooldown(k) }`), but
  not in a condition or a closure (E0335). A `let` does
  not take a pattern (`let State::X(a) = s;`): use `if let` or `match`.
  A variable with
  no initialiser holds the first variant's tag (0) and zeros.

## Evaluation order

Expressions are evaluated as in Rust: operands and arguments left to
right, each once, and the right side of `&&` and `||`, the branches of
`if` and the arms of `match` only when they are taken. In `g + bump()`,
where `bump` changes `g`, the left side is the value from before the call.

An assignment evaluates its value first and its place after it, also for
compound assignment (`a[i] += f()` calls `f`, then reads `i`) and nested
indices (`grid[i][j] = v` evaluates `v`, then `i`, then `j`, each once). A
method on an array, such as `grid[i].push(v)`, evaluates the array and
its index first, then the argument. An argument of a function is
evaluated at the call, before the function's own statements.

A Workshop expression is evaluated all at once, when the action holding
it runs, so the compiler keeps this order itself:

* When a later operand calls a function with statements, an earlier
  operand those statements could change is stored in a temporary first.
* When the right side of `&&`/`||` or a branch of `if`/`match` calls a
  function that changes anything outside its own locals, or whose
  statements loop or branch, the value is computed by an `If` action, so
  the call runs only when it is taken. Only straight-line statements that
  write the branch's own locals run whether it is taken or not.
* An expression function that reads a parameter twice gets a random
  argument in a temporary, so it is drawn once. Conditions and closures
  cannot hold temporaries, so there it is an error (E0460).
* An expression function whose body calls a function with statements
  gets its arguments in temporaries, so they are the values from the call.
  A closure's element (`x` in `|x| ...`) cannot be passed to such a
  function: inside it, it would be the element of the function's own
  closure (E0406).

None of this costs anything in an expression whose operands make no such
calls. Arguments of actions the game keeps re-evaluating (HUD text,
effects, `chase_*`, the condition of `wait_until`; see
[below](#arguments-that-keep-evaluating)) stay live reads, as they must:
none of the temporaries above is made there.

## Locals and variable slots

The Workshop has no local variables, so every runtime `let` occupies a
Workshop variable. The allocator keeps that cheap:

* Locals whose lifetimes do not overlap share a slot.
* Locals not live across a `wait()` or subroutine call are *ephemeral*.
  Because actions between waits run atomically, ephemeral locals of all
  rules share one small pool (`_tmp0`, `_tmp1`, ...).
* Only locals live across a wait need slots of their own.

`overrust stats` shows how many slots are used.

## How rules run

* A rule starts when its event fires and its `when` conditions are true.
  An `Ongoing` rule then runs once; it runs again only after its
  conditions have turned false and true again. A rule that should keep
  going loops itself: `loop { ...; wait(1); }`.
* In a player event, the rule runs once for each player it concerns, and
  bare player variables are that player's.
* Actions between two waits run together in one server tick, and no other
  rule runs in between. A `wait()` (or a subroutine call) is where other
  rules get their turn, so a value read before a wait may have changed
  after it.
* `wait(1, WaitBehavior::AbortWhenFalse)` ends the rule if its conditions
  stop being true during the wait; `RestartWhenTrue` also starts it again
  when they come back.
* `return;` in a rule ends it (the Workshop's `Abort`). In a
  `#[subroutine]` it returns to the caller, which carries on: the game
  ends only the subroutine (check Q3). `return v;` also stores the
  result.

## Arguments that keep evaluating

`create_hud_text`, `create_effect`, `create_in_world_text`, `chase_*`,
`start_*` and every action with a `reevaluation` argument read their
arguments again on later ticks, and `wait_until` its condition:
`create_hud_text(header: format!("{}", score))` shows the score as it
changes. Which arguments, the action's re-evaluation option says
(`HudReevaluation::VisibleTo` leaves the texts out); an action without one
re-evaluates all its values. [The reference](reference/actions.md) marks
these actions. The compiler keeps such an argument an expression that
reads the current values:

* No part of it is moved into a temporary variable: not an operand, not a
  `match` scrutinee (each arm's test reads it again), not the option of an
  `if let` or `match`.
* A function called in it whose body can be written as one expression,
  and that runs no action (no call with side effects, no `?`, no
  subroutine), is inlined as one: `let`s of values, early returns written
  `if c { return a; }`, and a final value, `if`/`else`, `match` or
  `if let` whose arms are values, become nested `If-Then-Else`. Its
  parameters and `let`s are read where the body reads them
  (substituted). So
  `fn owner_name(o: Owner) -> String { return match o { .. }; }` in
  `create_in_world_text(all_players(), owner_name(owner), ..)` follows
  `owner`.
* Substitution is bounded: a parameter or `let` whose value is not a
  plain read (a variable, a constant, or a value such as
  `event_player()` with no arguments) and that the body reads more than
  once is computed once into a variable instead, and so is a random one.
  A `match` or `if let` on it counts as more than one read; a struct
  counts the reads of each field. So `owner_name(owner)` stays live, but
  `owner_name(owner + 1)`, `clamp(clamp(x))` or a chain of `let`s that
  each read the one before twice are computed once and do not update
  (W0114): substituting them would repeat the computation each time it is
  read, on every tick, for every player who sees it. Write the value into
  a variable that a rule keeps up to date instead.
* A value that needs actions before the action (a `#[subroutine]`, a
  function with a loop, a `let mut` or other statements, a call with side
  effects, a `?`) is computed by those actions, once, when the action
  runs, and the argument reads what they computed: it will not update.
  W0114 says so, naming the argument. A variable the program declares is
  still read live, whatever wrote it first: only the compiler's own
  variables freeze a value. Compute such a value into a variable that a
  rule keeps up to date, or write it as an expression. An argument in
  `evaluate_once(..)`, one the re-evaluation option leaves out, and
  `#[allow(W0114)]` on the rule or function, give no warning. Nor does
  an action that has no re-evaluation option, other than `wait_until`:
  that any of these (`create_projectile`, `start_camera`,
  `start_heal_over_time`, ...) goes on evaluating an argument is not
  established.

## Modules and packages

`mod util;` loads `util.ovr` from the same folder. The files of one
package share one namespace: write `RADIUS`, not `util::RADIUS` (that is
an error with the fix), and no `use`: that is for packages (E0510).

Packages, a program's dependencies and the standard library, each have
their own namespace. Their `pub` items are reached by path or imported
with `use`:

```rust
use std::timer::Cooldown;
use kit::{start_round, Mode as KitMode};

rule "r" {
    start_round(30);
    let x = std::math::clamp(score, 0, 10);
}
```

`pub` marks what other packages may use; inside its own package an item
is always visible. `use kit::*;` brings in every `pub` item of `kit`. If
two packages brought in so have the same name, using that name is an error
(E0551) until `use kit::name;` or `kit::name` says which is meant; a package
wins over the standard library, so what `std` gains later does not change
your program. A local variable hides an item of the same name, and
an item hides a package of the same name in paths: with a `struct s`,
`s::new()` is the struct's (E0510 if the struct has no `new`); give the
package another name in `overrust.toml` to reach it. See
[packages.md](packages.md) for dependencies, versions and the lockfile,
and [std.md](std.md) for the standard library.

## Workshop limits

The compiler checks these limits the game enforces:

* 128 global and 128 player variables, counting the slots locals need
  (E0306, E0500);
* 128 subroutines (E0309);
* 32,768 elements (E0501); the count matched the editor's on every
  calibration paste;
* 1,000 elements in an array literal (E0414).

The game's limit on one rule's size, as its Script Diagnostics measures it
(under 98 KB; a paste over it is refused with "CUSTOM GAME SETTINGS TOO
LARGE"), is estimated, not checked: a rule's size is not its text but
about 30 bytes per number literal, 37 per global variable read, 31 per player variable read, 34 per bare variable name, 16 per value call, 23 per enum literal, 10 per action and 1 per character of a string (fitted to 22 in-game readings within 2%). W0503 warns when
the estimate, 5% over, reaches the limit. A rule made mostly of a kind
with few readings (global or player variable reads, comments, subroutine
calls) can be up to 15% over the estimate, so a rule the compiler does not warn
of may still be refused.

`overrust stats` shows how close a program is, and `overrust cost` where
its elements and its server time go.

## Existing Workshop code

* `overrust decompile game.ow` turns Workshop text copied from the game
  (or written by OverPy, OSTW or WrightKit) into OverRust that compiles
  back to the same actions.
* `overrust compile main.opy` builds an OverPy project as it is;
  `overrust migrate main.opy` translates it (see [overpy.md](overpy.md)).
* Every Workshop action can be called by its name, including the flow
  actions `skip`, `abort_if`, `loop_if`, `end` and the others, so
  decompiled code stays exact. A rule containing a `skip` keeps its
  actions exactly as written: the optimiser never adds, removes or moves
  one, as that would change where the skip lands.

## Reference

[reference/](reference/) lists every action, value, constant and event
with its parameters, types and the game's defaults. It is generated from
the compiler's catalog, so it lists exactly what compiles.
