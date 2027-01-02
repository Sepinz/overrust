# Diagnostics

Every diagnostic has a stable code. Codes are never reused; a retired
code stays listed as retired. `…` stands for a name or value filled in.
`overrust --explain CODE` prints a code's entry and note from this page.

## Lexer

| Code | Message |
|---|---|
| E0001 | unterminated block comment |
| E0002 | unterminated string literal |

## Parser

| Code | Message |
|---|---|
| E0100 | expected <token>, found <token>. `=` in a `when`, `if` or `while` condition is reported at each `=` with the help "to compare, write `==`", read as `==`, and parsing goes on |
| E0101 | expected identifier, found … |
| E0102 | expected an item, found … |
| E0103 | unclosed `settings` block |
| E0104 | nesting too deep |
| E0105 | comparison operators cannot be chained |
| E0106 | invalid number literal |
| E0107 | unknown escape sequence |
| E0108 | `if` expression requires an `else` branch |
| E0109 | expected expression, found …; or an operator after the braces of a closure body (`|x| { x } + 1`), which is the whole body |
| E0110 | too many syntax errors; stopped reporting after … |
| E0118 | an input limit: a string of over 65,536 characters, an array literal of over 10,000 elements, a call with over 10,000 arguments, or a name of over 1,024 bytes. What is over the limit is dropped. |
| E0119 | too many errors; stopped reporting after 1000 |
| E0111 | expected a loop variable: `i`, `global i` or `player.i` |
| E0112 | an attribute a statement cannot take: a statement takes only `#[disabled]` |
| E0115 | expected `fn` in `impl`, found …: an `impl` block holds only functions; or `self` not the first parameter of a method |
| E0116 | parameter `…` is declared twice |

## Declarations and rules

| Code | Message |
|---|---|
| E0301 | unknown type `…` |
| E0302 | … name `…` is not a valid Workshop name: ASCII letters, digits or `_`, at most 32 of them. Of OverRust source, and of the variables and subroutines Workshop text and OverPy name, which are written as given (also by `stats` and `cost` of Workshop text as written) |
| E0303 | `…` is defined more than once. Also a struct field whose Workshop variable would take a name you gave something else (`` `v.a_b` and `v_a_b` would share a Workshop variable's name ``; of a name you gave something other than a variable of its kind, `` `v.a_b` would be stored in a Workshop variable named `v_a_b`, the name of your constant `v_a_b` ``), or a variable or field holding an enum with data, whose variant and data take variables named after it (`` `st` and `st_tag` would share ... ``). Also a method that an `impl` writes or a trait provides when the type already has one of that name, from an inherent `impl` or another trait, in whatever order: the note says which |
| E0304 | `#[index(n)]` requires an integer 0..=127 |
| E0305 | variable index … is pinned twice |
| E0306 | too many … variables (the Workshop allows …) |
| E0307 | enum discriminants must be number literals |
| E0308 | duplicate variant `…` |
| E0309 | too many subroutines (the Workshop allows …) |
| E0310 | (retired in 0.3: subroutines take parameters and return values) |
| E0311 | constant depends on itself |
| E0312 | constant value must be computable at compile time |
| E0313 | mismatched types: expected `…`, found `…`; also for the receiver of a method call, or the `self` argument of `Type::method(x)`, of the wrong type (`r.f()` is checked as `f(r)` is) |
| E0320 | unknown event `…`, with the nearest event or short name |
| E0321 | use `#[subroutine] fn name() { ... }` to declare a subroutine |
| E0322 | event `…` takes no filters |
| E0323 | unknown event filter `…` |
| E0324 | invalid team filter |
| E0325 | invalid player filter |
| E0326 | rule name is longer than … characters; or a test name too long for its `test: …` rule |
| E0327 | expected `Bool`, found `…` |
| E0330 | cannot find struct `…` (in a struct literal or an `impl`) |
| E0331 | missing field `…` in `…`: a struct literal gives every field, or takes the rest from `..base` |
| E0332 | field `…` is declared twice, or given twice in a literal |
| E0333 | a `…` cannot be used as a single value here: a struct is one Workshop variable per field, so it cannot be an action's argument, a message, an `Any` or an operand |
| E0334 | struct `…` contains itself, or a generic struct whose instances need instances of itself with other type arguments past 32 levels (`struct L<T> { b: L<L<T>> }`) |
| E0335 | an operation structs do not support: an array method an array of structs lacks (`sorted()` without a key, `sum()` without a field, `map` to a struct), `random()`/`shuffled()` of one where no temporary can hold the choice; comparing arrays of structs; a struct- or enum-valued `match` or `if let` in a condition or a closure |
| E0336 | `#[index]` cannot place a struct variable |
| E0337 | `&mut self` where it cannot work: on a `#[subroutine]` method, or a method called on a value that is not a variable |
| E0338 | structs cannot be compared with `<`, `<=`, `>`, `>=` |
| E0340 | `#[each]` has no parameter `…`: a `{name}` in a rule's title or an identifier names one the attribute does not declare |
| E0341 | `#[each]` parameter `…` has no alternatives |
| E0342 | `…` is made by two copies of an `#[each]` item, or by two `#[each]` items |
| E0343 | a `{name}` placeholder outside an `#[each]` item |
| E0344 | an `#[each]` alternative must be a constant |
| E0345 | `#[each]` would make … copies; the most is 64 |
| E0346 | a malformed `#[each]`: on an item it does not apply to, a parameter given twice, a local named like a parameter, an alternative that cannot be part of a name, or an unclosed `{` in a rule's title |

## Expressions, calls and statements

| Code | Message |
|---|---|
| E0401 | cannot index into a value of type `…` |
| E0402 | array index must be a `Number`, found `…` |
| E0403 | closures can only be passed to array methods (no longer reported: a closure used as a value is E0532, and one given to a function that takes no closure is E0532 too) |
| E0404 | ranges can only be used in `for` loops |
| E0405 | branches have incompatible types `…` and `…` |
| E0406 | `…` belongs to an outer closure and cannot be used here; or a closure's element passed to a function whose own closure would read it as its element |
| E0407 | player variable `…` used without a player |
| E0408 | `…` is not a value |
| E0409 | `…` takes arguments |
| E0410 | cannot find `…` in this scope |
| E0411 | paths must have the form `Enum::Variant` |
| E0412 | no variant `…` in enum `…`: the nearest variant, or the list of variants when the enum is small; for a variant an earlier release had (`Statistic::MeleeFinalBlows`), that it was removed and why |
| E0413 | unknown enum `…`; or `m::x` for an item of `mod m` (items of every file share one namespace: write `x`) |
| E0414 | arrays are limited to 1000 elements in the Workshop |
| E0415 | cannot negate a value of type `…` |
| E0416 | cannot compare `…` with `…` |
| E0417 | `…` requires numbers, found `…` and `…` |
| E0418 | cannot apply `…` to `…` and `…` |
| E0419 | player variable `…` accessed on a value of type `…` |
| E0420 | no field `…` on type `…` |
| E0421 | unknown macro `…!` |
| E0422 | `element_count!` takes no arguments |
| E0430 | `format!` (or `tr!`) requires a format string |
| E0431 | the first argument of `format!` (or `tr!`) must be a string literal |
| E0432 | unclosed `{` in format string |
| E0433 | format string uses argument … (counting from 1), but only … given. Once per string; also a `custom_string` text that shows `{n}` without its argument |
| E0434 | unmatched `}` in format string |
| E0435 | argument never used in format string, or never shown by a `custom_string` text |
| E0440 | only named functions can be called |
| E0441 | `…` is a variable, not a function |
| E0442 | `…` is not a function |
| E0443 | cannot find function `…` |
| E0444 | no method `…` on type `…`; also `push`, `remove` and `remove_at` on a value that is not an array |
| E0445 | `…` is an action and does not produce a value |
| E0446 | action `…` cannot be used in a condition |
| E0447 | `…` has no parameter named `…` |
| E0448 | `…` takes … argument… |
| E0449 | parameter `…` given more than once |
| E0450 | missing argument `…` for `…` |
| E0451 | a catalog function's argument of the wrong type, and so a method call's receiver, which is its first argument (`r.max()` with `r: Array<Number>` is refused as `max(r, 0)` is); argument must be a constant of a literal type (e.g. `WaitBehavior::IgnoreCondition`), written as one: a constant passed through `as Any` is refused, since the Workshop would receive a wrapped value, and so is one chosen by an `if`, a `match` or a variable, since the game has no value of these types; also a `let` of such a constant that is not one constant (one constant is bound by name, never stored); and the first argument of `custom_string`, which the game takes only as a text written in place (`format!` builds a text from values). Also such a constant used as a value: an `Any` argument, a variable, an array, a comparison, an `if` or `match` value, `format!`, `as Any` or a user function (`small_message(p, HudLocation::Left)`, `w = [Icon::ArrowDown]`); its text would not read back |
| E0452 | array closures take at most two parameters: `\|element, index\|` |
| E0453 | argument `…` of `…` must be a variable name |
| E0454 | `…` is not a subroutine |
| E0455 | local `…` is stored in a … variable here; use the … form of `…` |
| E0456 | `…` is not a … variable |
| E0457 | a subroutine call where no action can run (a `when` condition, a closure, a `while` condition), or the value of a subroutine that returns none |
| E0458 | (retired in 0.3: subroutines take arguments) |
| E0459 | recursive call to `…` |
| E0460 | `…` contains statements and cannot be used in a condition or closure; or it reads a parameter more than once and is given a random value there, which would be drawn each time |
| E0461 | `return` or `?` inside a loop of an inlined function: the Workshop's `Break` leaves only the innermost loop. An early `return` or `?` elsewhere in a function is supported. |
| E0462 | `…` must end with a value of type `…` |
| E0463 | `.…()` takes exactly one argument |
| E0464 | the array `…` is live across a call that re-enters its subroutine (recursion, direct or through others) and would be overwritten: array values are not saved on the stack |
| E0465 | `start_rule` or `call_subroutine` on a subroutine that takes arguments or returns a value |
| E0466 | a subroutine call in a part of an expression the Workshop evaluates only sometimes: the right side of `&&`/`\|\|`, an arm of an `if` or `match` expression |
| E0470 | invalid assignment target |
| E0471 | `let` requires an initial value |
| E0472 | `…` outside of a loop |
| E0473 | a `return` with a value in a rule, a subroutine, or a function without a return type |
| E0474 | `let` or an assignment is not allowed here; or `assert`/`assert_eq`, or a value only tests have (`shown_string` and its kin), outside a `#[test]` function and the functions tests call, or in Workshop text given as a program (a `compile --test` build) |
| E0475 | cannot assign to `…` (also `&self`, loop elements and parameters bound to constants, which are read-only); or `assert`/`assert_eq` used as a value |
| E0476 | cannot assign to constant `…`; or `--test NAME` names a test the program does not have; or a test does not fit on the mode as `compile` gives it (more variables or subroutines of its own than the mode leaves, or an initial value only the test uses that calls a subroutine) |
| E0477 | `…` is not a player variable; or a `#[test]` function that takes parameters, returns a value or is a `#[subroutine]`, or that a rule or function of the mode calls |
| E0478 | nested index assignment the compiler cannot write. `a[i][j] = v` and `a[i][j] += v`, and `a[i].f[j] = v` for an array field, are written through a copy of the row and are not errors. Also a wrong `#[test(...)]` setting (unknown, given twice, negative or fractional, `seconds: 0`, more than 24 `players`) or a misplaced `#[ignore]` |
| E0479 | cannot apply compound assignment to `…` with `…` |
| E0480 | range bounds must be numbers |
| E0481 | `step` is only valid with ranges |
| E0482 | cannot iterate over a value of type `…` |
| E0484 | `for global …` needs a declared global variable |
| E0485 | `for p.…` needs a declared player variable |
| E0486 | only a range can be counted in a variable: `for global i in a..b` |
| E0487 | `skip`/`skip_if` in a loop that uses `continue` (compiling `continue` moves the statements a skip counts) |
| E0483 | pattern of type `…` cannot match `…`; in a `match` on an option, a pattern other than `Some(name)` or `None`, or an arm with more than one pattern |
| E0488 | a `match` expression on a random value in a condition or closure, where it cannot be stored first: each arm would draw its own value |
| E0489 | a `match` used as a value has no `_` arm, and its arms do not name every variant of its enum or both `true` and `false`, or, on an option, both `Some(..)` and `None`; the help lists the cases left out |
| E0490 | `Option<…>` cannot hold this type: numbers, booleans, enums and `Any` (Null is equal to 0 and False in the game), arrays, structs and options; other types, arrays of options (as a type or a literal) and an option given to an array function that takes any value (`with`, `without`, `contains`, `index_of`) wait on the in-game Null readings |
| E0491 | `if let Some(..)`, `let Some(..)`, `?`, `is_some`, `is_none` or `unwrap_or` needs an `Option`; or `unwrap_or` of a value that changes each time it is read |
| E0492 | the `else` of `let Some(..) = .. else` can finish (it must `return`, `break` or `continue`) |
| E0493 | `if let`, `let .. else`, `match`, `?` or a method of an option whose type is not known (`let x = None;`): declare it |
| E0494 | a projectile's explosion sound (`create_projectile`, `create_homing_projectile`) that the game refuses there: only `Explosion Sound`, `Ring Explosion Sound`, `Buff Explosion Sound` and the hero sounds of the Explosion Sounds extension are taken (in-game sitting, 2026-12-06). Checked for a constant written in the program, in OverRust and OverPy alike; not for one held in a variable, nor for a sound OverPy fills in by default. |
| E0495 | a hero statistic (`Healing Received`, `Shots Fired`, the scoped and critical ones, ..) given to `player_stat`, which the game refuses there: read it with `player_hero_stat` (in-game sitting, 2026-12-06). Checked for a constant written in the program, in OverRust and OverPy alike; not for one held in a variable. |
| E0496 | `?` where it cannot leave: in a condition the game evaluates again (a `while` condition, a rule condition, an `else if` condition), an argument the game keeps re-evaluating (HUD text and other live arguments) or a closure, or in a function or subroutine that does not return an `Option` (`?` returns `None` from it) |
| E0497 | an enum with payloads contains itself: a variant holds a value of the enum, directly or through a struct or another enum; it is stored as a tag and the fields of its variants, so it has no finite size |
| E0498 | `==` or `!=` between two values of an enum with payloads, or against a variant that has fields, or `==`, `!=`, `contains` or `index_of` on a struct or array whose type holds such an enum (the slots a variant does not use hold old values): only a variant that carries nothing can be compared (`state == State::Idle`, which tests the tag); two values with the same tag can carry different fields, so `match` on them |
| E0499 | a variant of an enum with payloads used wrongly: written without its fields (`State::Cooldown` as a value or a pattern, `State::Idle(3)`), with the wrong number or kind of fields (tuple fields written as named, or the reverse), a pattern that leaves fields out without `..`, binds something other than a name or `_`, or joins variants that bind names with `|` |

## Closure parameters

A function parameter of type `fn(A, B) -> R` takes a closure (phase II B4;
see [language.md](language.md#closure-parameters)).

| Code | Message |
|---|---|
| E0530 | the closure and the type it is given as disagree: a closure with another number of parameters than the type has, one whose body gives another type than the declared result, something that is not a closure (a number, or a function by name), or a function that calls its closure with the wrong number or types of arguments, or uses the result of a closure that gives no value |
| E0531 | a closure parameter used as a value: stored in a `let`, returned, compared, added, or put in an array. It can only be called, `f(x)`, or passed to an array method or to another function's closure parameter |
| E0532 | a runtime closure: a closure literal that is stored in a variable or an array, returned, or otherwise not an argument of a function that takes a closure or of an array method; or a closure type (`fn(Number) -> Bool`) anywhere but as a parameter type of an inlined function (a variable, a field, a result) |
| E0533 | a closure that changes a variable it captures: its body calls `push`, `remove`, `remove_at` or a `&mut self` method on a local (or a struct or array in one) of the code that passes it. A closure only reads the caller's locals. Also a closure given to a `&mut self` method that reads the variable the method is called on: the method has changed it before the closure runs |
| E0534 | a function with a closure parameter that cannot be inlined: it is a `#[subroutine]` (a method too), or it calls itself; or one call expands over 256 closure bodies (a closure's body is lowered at each call of it, so closures that call closures multiply) |
| E0535 | an array operation with a closure (`filter`, `map`, `sort_by`, `any`, `all`, `find`, `min_by`, `max_by` and the Workshop's `Filtered Array`, `Mapped Array`, `Sorted Array`, `Is True For Any/All`) inside the closure of another, which the compiler cannot move out. The game refuses a paste with one ("Cannot nest more than 1 level for some of the values in this script"), so the compiler computes an inner one that does not read the outer element into a temporary global before the statement, and refuses what it cannot: an inner operation that reads the outer element or index in its array argument, or that draws a random value; and a place with no action before it, or one evaluated again and again: a rule condition, a `while` condition, `wait_until`, the range of a `for` loop, the arguments of a HUD, effect or other action that keeps re-evaluating them, and a rule that skips by counting actions. Compute the inner value in a `let` before the statement. See [phase2-nesting](qualification/phase2-nesting.md) |
| E0536 | a `Vector` or a `String` where a `Number` goes, or a bare `Number` literal (such as `(2 + 0) as Any` folds to) where a `String` goes (the pairs of types the game refused on import, 2026-12-09 and 2026-12-10; a `Number` in a `String` place, 2026-12-10: "Encountered a value of an incompatible type after 'Global._hoist71,'"; a probe the same day imported `2 + 0`, `Update Every Frame(2)`, a variable and `Custom String("{0}", 2)` there, so only a literal is moved), or a bare `Number` literal, `true`, `false` or a text where a `Vector` goes, a `Vector` where a `Bool` goes, or `null` where a `Number` goes (refused 2026-12-31: `Distance Between(0, ..)`, the same with `True` and with a text, `Not(Vector(0, 0, 1))`, `Vector(Null, False, 6)`; a parameter, `let` or `const` typed `Any` brings one there), which the compiler cannot assign to a variable first. The game checks the declared type of a value against the type its place takes when it imports, and refuses ("Encountered a value of an incompatible type after 'Value('", seen 2026-12-09) a mode that puts a `Vector` where a `Number` goes, as `abs(vector(..) as Number)` does; a variable has no declared type, so the compiler assigns the value to one in the action before. It cannot where no action can come before: a rule condition, a `while` condition, `wait_until`, the range of a `for` loop, the arguments of a HUD, effect or other action that keeps evaluating them, a part of a closure that reads `Current Array Element`, and a rule that skips by counting actions. Assign the value to a `let` in a statement before. A part that reads `Local Player` is never moved into a variable (the game accepts a local value only in a visual or HUD action), so it is E0548 where a nest or a type fix would have to move it. A player is accepted where a vector goes, as the Workshop's own defaults do |
| E0537 | `sum` or `sum_by` where a loop cannot run: the Workshop has no element that adds up an array, so the sum is a loop that adds into a temporary, and a loop is a statement. Refused in a rule condition, a `while` condition, an `else if` condition, the closure of an array function, and an argument the game keeps evaluating (a HUD text, an effect), where the loop would run once and leave the value stale. Compute it in a `let` before the statement. See [phase2-A4-sum](qualification/phase2-A4-sum.md) |
| E0538 | the wrong number of type arguments for a function (a Workshop function takes none, `abs::<Number>(x)`): `f::<A, B>(..)` where `f` has one type parameter, or `f::<A>(..)` where it has none. Type arguments are inferred from the arguments, so they are usually not written. See [phase2-F-generics](qualification/phase2-F-generics.md) |
| E0539 | a generic struct named with the wrong number of type arguments (`Pool`, `Pool<A, B>` for `Pool<T>`), a type argument list on a struct that has no type parameters, or an `impl` of a generic struct that does not name its parameters once each (`impl<T> Pool<T>`; `impl Pool { .. }` and `impl Pool<Number> { .. }` are refused) |
| E0540 | a type parameter that nothing gives a type: no argument has it, no `::<..>` writes it, and the type the result is expected to have does not say (`let z = zero();` for `fn zero<T>() -> T`); write it, `zero::<Number>()`. The same for the type arguments of a generic struct (`let p = Pool::new(3);`, `Pool { items: [], cap: 1 }`): give the `let` a type, or write `Pool::<Number>::new(3)`. An argument of type `Any` makes the parameter `Any`, which is E0540 too when the parameter has a trait bound (`cannot pick an impl of `Measured` for `Any``) |
| E0541 | a trait bound that the type does not satisfy: `fn best<T: Scored>(a: T, ..)` called with a type that has no `impl Scored for ..`. The help gives the `impl` that would fix it. A type of `Any` is E0540 (no impl can be picked for it) |
| E0542 | a trait that is not declared, in a bound (`T: Scored`) or after `impl` |
| E0543 | an `impl Trait for Type` that does not fit its trait: a required method left out, a method the trait does not have, a method with another `self` or number of parameters than the trait gives it, or the same trait implemented twice for a type |
| E0544 | a generic or trait form that is not supported: a generic `#[subroutine]` (or a `#[subroutine]` method of a generic struct) (a subroutine is one copy of the code, a generic function one per type), a closure type that names a type parameter (`fn f<T>(g: fn(T) -> Bool)`), a type parameter declared twice, a `#[subroutine]` method in a trait or in an `impl` of a built-in type or enum, `&mut self` in an `impl` of a built-in type (a value is not a place), a method named like one the compiler gives arrays and options (`push`, `sum`, `find`, `is_some`, ...), `impl Any`, or `impl<T>` on a type with no type parameters |
| E0545 | `dyn Trait`: there is no run-time dispatch (a value is never stored with its type); write a type parameter, `fn f<T: Trait>(x: T)` |
| E0546 | `impl Trait` as the type of a parameter; write a type parameter, `fn f<T: Trait>(x: T)` |
| E0547 | type arguments on a method call (`x.f::<T>()`, not supported), or written twice in one path (`Pool::<A>::new::<B>()`) |

## Program limits and modules

| Code | Message |
|---|---|
| E0500 | out of … variables: locals need … slots but only … of … are free |
| E0501 | the program uses … elements, over the Workshop limit of …; or it inlines over 100000 function calls |
| W0502 | the chosen `--goal` went over the element limit, so the program was optimised for size instead, without sharing repeated code in subroutines: only `--goal size` does that, and can come out smaller still |
| W0503 | a rule is near or over the game's size limit of 98 KB per rule (the game refuses it with "CUSTOM GAME SETTINGS TOO LARGE"): its estimated size as Script Diagnostics measures it, fitted to in-game readings and provisional |
| E0502 | only one `settings` block is allowed |
| E0503 | cannot load module `…`: … |
| E0505 | internal error: `…` runs in a `left` rule and keeps a value on the player who left. The compiler checks its own output for this; please report it. |
| E0506 | subroutine `…` is defined by more than one rule, both enabled. The game refuses such a text at import ("Multiple rules define the same subroutine", seen 2026-12-17). Reported at the second rule's head, the first as a secondary label. Checked for Workshop text as read and as compiled, OverPy (`def f():` written twice) and, as a check of its own output, OverRust. A disabled rule and then the enabled one import, and a call runs the enabled one (seen 2026-12-21): nothing is reported. Any other form with a disabled rule is W0513 |
| E0507 | Workshop setting "…" is written at more than one place: one setting (the same kind, category and name, whatever its default, range or sort order) at two places. The game refuses such a text at import ("Each Workshop Setting may only be referenced once and must have a unique Name (ignoring case and spacing)", seen 2026-12-17). Read the setting at one place into a global variable and read the variable elsewhere. Checked on what the game is given: Workshop text as read and as compiled, OverPy and OverRust as compiled, so a setting written once in a function that is inlined into two rules is refused at the second. Both places enabled, or an action and then a disabled action of the same rule (refused with the same words, seen 2026-12-21); any other form with a disabled rule, action or condition is W0513. In Workshop text the whole action is underlined |
| W0513 | E0506 or E0507 where a place involved is disabled, in a form the game was never seen with: a subroutine defined again by a disabled rule, or a setting written again with a disabled rule or condition, with the disabled action first, or with a disabled action after a condition or in another rule. The game may refuse the text or take it. The two forms seen on 2026-12-21 are not warnings: a subroutine's disabled rule before its enabled one imports, and a setting in an action and then in a disabled action of the same rule is refused (E0507). Reported once, as written. `#[allow(W0513)]` on the rule silences it |
| W0512 | two different Workshop settings are named "…", or settings "…" and "…" have the same name, ignoring case and spacing. The game's message on refusing a text (2026-12-17) says names must be unique ignoring case and spacing, but five settings of different kinds all named "p1" imported on 2026-12-05 (an earlier build), and settings of one kind named alike but for case or spacing were never tried: the game may refuse the text. Reported once, as written. `#[allow(W0512)]` on the rule silences it |
| E0510 | no package named `…`: a path or `use` names a package the package's manifest does not list. The note names the packages that do depend on it. Also `` `s` here is the struct `s`, not the package `s` ``: an item of the package's own named as a package hides the package in paths, and the path names nothing of the item |
| E0511 | the standard library has no module `…`; the help suggests the nearest or lists them. |
| E0512 | `…` is private to `…`: only `pub` items can be used from outside their package. `use kit::*` leaves private items out: naming one is then the error of an unknown name, with a note that it is private. |
| E0513 | `…` has no item `…`; the help suggests the nearest `pub` item. |
| E0514 | `…` is imported twice, or imported and also defined in this package: an import never hides a package's own item. Import it under another name with `as`. |
| E0515 | a package has no modules inside it (`use kit::sub::x;`), or a `use` path names only the package. In an expression, `kit::sub::x` is E0513. |
| E0516 | `settings` in a dependency: lobby settings belong to the mode. |
| E0517 | `#[index]` in a dependency: a library may not pin variable slots. |
| E0518 | cannot load package `…`: its entry file is missing or unreadable. |
| E0519 | the project's packages are not ready (editor only): the language server reads `overrust.lock` and the package cache and never fetches; run `overrust fetch`. |
| E0520 | cannot write this program in a text language (`--workshop-language`): the language table has no name for an element (the copy showed only its operator form), a team or slot is not in it, a `settings` block holds a setting, value or list name the language's settings table lacks, or a decimal where that language's copies drop the decimal point, or the language gives the element the same name as another one that takes the same arguments (tr-TR `Hız` is both Speed Of and Velocity Of), so the text could not be read back as written; a Balanced Overwatch mode named like its base mode (de-DE `Eskorte`) reads back as the base mode, which the game holds it as, so it is refused and the base mode is written instead. The output would mix languages, or say something else, and the game would refuse it or misread it. A `settings` block is translated into the words the game's own copies write, except that a percentage is written `n%` in every language (the only form the game imports) and a mode or hero switch written `On` or `Off` takes the language's `On`/`Off` word, but only where a paste with that word has imported (fr-FR, it-IT, ko-KR, pl-PL, ru-RU); in the other languages such a switch is E0520 (the switch word is not proven to import). A switch written `Enabled` or `Disabled` is translated as copied, and the game refuses it on import wherever that word differs from its `Off`/`On` (English included). |
| E0114 | an unknown attribute on an item. A variable takes `#[index(n)]`; a function `#[subroutine]`, `#[disabled]`, `#[test]`, `#[ignore]` and `#[allow]` (a method only the first two and `#[allow]`); a rule `#[disabled]` and `#[allow]`. |
| E0117 | `#[allow]` without codes, or with a code that is not a static-analysis code (`W06xx`), W0503, W0109, W0110, W0114, W0115, W0116, W0117, W0512 or W0513: `#[allow(W0605, W0608)]` |
| E0113 | `#[disabled]` on a `let`, or on a statement that compiles to a block (`if`, loops): the Workshop disables single actions |
| E0504 | `…` is not allowed in a global rule: a value of a player event (`event_player`, `victim`, `event_damage`, ...) in an `Ongoing - Global` rule. The game refuses to paste it (seen for `Event Player`). Reported at the value. Also `…` keeps its values on the event player, and the global rule `…` runs it: a `#[subroutine(player)]` whose parameters, result or locals would read 0 there, reported at the function. Write `#[subroutine]`, or run it from player rules only. It is judged on the program as compiled, where a local read once may have no variable; with `--no-opt` more locals have one, so a program that compiles may be refused with it. `simulate`, `explain`, `debug`, `trace` and `compare` then give a warning and go on; the other commands give the error. |
| E0548 | a part that reads `Local Player` where the compiler would have to move it into a temporary global, to fix a nest (E0535) or a type the game refuses (E0536). The game accepts a local value only inside a visual or HUD action ("Local values may only be used in visual or HUD actions", seen 2026-12-10), never in a variable, so the compiler leaves it where it is written and refuses the statement. Compute the part that reads `local_player()` outside the nested or mistyped place, or write it directly in the HUD or visual action |
| E0549 | `index_of` on an array of arrays whose needle is the element or index of an enclosing closure, or a value drawn at that place (a `random_*` in a condition): each row is asked in a closure of its own, which would name its own element, or draw again for each row. Search with a `for` loop, or give the needle a name outside the closure |
| E0550 | `players.rows[i][j] = v` on several players, with `rows` an array of arrays (or `players.bags[i].items[j] = v`). The Workshop sets one level only, so the row is copied, changed and stored back; read from several players it is the first one's row, and all of them would get it. Write it for each player: `for p in players { p.rows[i][j] = v; }`. Where it only may be several players it is W0116 |
| E0551 | `…` may be `a::…` or `b::…`: `use a::*` and `use b::*` both bring in an item of that name, and the program uses it. Name the one meant: `use a::name;`, or `a::name` where it is used. An item of the program's own and one imported by its name win over both, and a package wins over the standard library. |
| E0552 | a struct or enum holds more than 4,096 values, counting those of the structs in it (`struct A { x: B, y: B }` doubles those of `B`). Each is a Workshop variable of its own where it is stored, and there are 128: keep an index into an array instead. |
| W0510 | an unknown name in `settings`: a section, game mode, map, hero or extension the game does not know. Names are compared without case; the help suggests the nearest. Setting keys and values are not checked. |
| W0511 | an effect, sound or other variant that needs a Workshop extension the `settings` block does not enable (`settings { extensions { Beam Effects } }`). Once per extension. |
| W0508 | `…` has no value in an `on …` rule: an event value used in a player event that does not set it (`attacker` in `on each_player`, `healer` in `on died`). It reads as 0, false or null; the note names the events where it has a value. |

## Workshop text (parser and decompiler)

| Code | Message |
|---|---|
| E0700 | Workshop text that cannot be read (the message says why) |
| W0700 | a disabled condition is dropped |
| W0701 | a loop without `End` (closed by the end of the rule) |
| W0702 | variable or subroutine `…` is not declared; given slot … |
| W0703 | decompiler: something it could not keep exactly (the message says what) |
| W0704 | (retired: the decompiler now keeps action comments as `///` comments) |
| W0706 | an `End` with no block open, which the game writes into its own exports: dropped, assumed to do nothing (in-game check) |
| W0707 | a constant without its value (`White`, `Interact`), as older exports wrote it: read as `Color(White)`, `Button(Interact)` |
| W0705 | an `Else` or `Else If` with no `If` open (OverPy writes one for a stray `elif`): assumed to jump to its `End`, so nothing up to that `End` is kept (in-game check) |
| W0708 | Workshop text in another text language: its `settings` block is kept as written, because a name or value in it is not in the language's settings table, or it holds a number and the language's copies drop the decimal point (or are not known to keep it). The warning names the first such line. |
| W0709 | Workshop text in another text language: an event filter, or a game string in `String("…")`, the language table does not have, kept as written |
| W0710 | Workshop text that fits two of the text languages offered equally (the same keywords and event names, and as many of the text's names known): read as the first |

## OverPy front end

Reported when compiling `.opy` files (see [overpy.md](overpy.md)).

| Code | Message |
|---|---|
| E0900 | OverPy text that cannot be read (bad character, escape, unknown `\&name;` string entity, or indentation) |
| E0901 | OverPy syntax error (the message says what was expected) |
| E0910 | a define expands into itself, or the defines expand into too much text (more than 2,000,000 expansions: a define that uses the one below it more than once grows exponentially) |
| E0911 | a define given the wrong number of arguments |
| E0912 | `#!include` without a quoted file name |
| E0913 | a define with parameters used without arguments (OverPy drops the statement) |
| E0914 | an included file or the `#!mainFile` cannot be read |
| E0915 | a malformed `#!define` |
| E0920 | a variable or subroutine index outside 0 to 127 |
| E0921 | more than 128 variables or subroutines |
| E0922 | a rule name that is not a string |
| E0923 | unknown rule event |
| E0924 | `@Team` other than 1, 2 or all |
| E0925 | `@Slot` other than 0 to 11 |
| E0926 | unknown hero in `@Hero` |
| E0927 | a `for` loop not over `range(...)`, or `range` with the wrong arguments |
| E0928 | not a global (or player) variable |
| E0929 | an assignment to something that is not a variable, or an unsupported one |
| E0930 | `del` of something other than `array[index]` |
| E0931 | `goto` of something other than a label or `loc + n` |
| E0932 | two `default`s in a `switch` |
| E0933 | `goto` a label that does not follow in the rule |
| E0940 | a lambda, setting type or dictionary where none can be |
| E0941 | expected a constant of an enum |
| E0942 | unknown name, or a subroutine used as a value |
| E0943 | a lambda parameter of an outer lambda |
| E0944 | unknown member |
| E0945 | unknown enum member, or one that refers to itself |
| E0946 | unsupported operator |
| E0947 | a format string with a bad field (one a define makes several lines, too), or too few arguments |
| E0948 | a `b"..."` (big letters) string with no character that can be enlarged (OverPy refuses it too) |
| E0949 | `Texture.NAME`: OverPy writes a `<TX...>` tag from its own id table, which OverRust does not have; write the tag in a string with `#!setupTags` |
| E0950 | a macro given the wrong number of arguments |
| E0951 | macros nested too deeply |
| E0952 | a block macro used as a value |
| E0953 | an expression whose value is unused |
| E0954 | unknown function or member function |
| E0955 | wrong arguments to an OverPy built-in (`debug`, `arrayToString` and `buttonToString` take one value) |
| E0956 | `range` outside a `for` loop |
| E0957 | an action or subroutine used as a value (also `debug(...)`, which shows a HUD text) |
| E0958 | a lambda without a parameter |
| E0959 | unknown workshop setting type |
| E0960 | an argument that must be a variable |
| E0970 | `__script__` without `--allow-scripts` (it runs JavaScript while compiling), or with it but not as the whole body of a `#!define` (OverPy runs it only there) |
| E0971 | (retired in Phase II D2: `debug`, `arrayToString` and `buttonToString` compile, built from the measured text rendering; `print` already did) |
| E0972 | a workshop setting's default is not a literal (OverPy refuses it too) |
| E0973 | a directive or construct that changes what the program does and that OverRust cannot honour: `#!postCompileHook` without `--allow-hooks` (it runs JavaScript on the output), `#!translateWithPlayerVar` (a language per player), a translated string (`_("...")`, `t"..."`) without `#!translations` (OverPy refuses it too), `_` of a value that is not a string literal or a macro that is one (translated at run time) |
| E0974 | a lobby settings value OverRust cannot work out when compiling, a value of the wrong kind, a second `settings` block, or a settings file that cannot be read |
| E0975 | a string prefix on a later string of joined literals (`"a" w"b"`): prefixes go on the first one and apply to all, as in OverPy |
| E0976 | a `#!define` or `enum` declared twice without `#!allowMacroRedeclaration`, or a `macro` declared twice (OverPy refuses both) |
| E0977 | a character with no measured width in `strVisualLength`, `spacesForString` or `spacesForLength` (the table has the 368 characters read in game on 2026-12-11; nothing is guessed), or a lowercase letter in `createCasedProgressBarIwt`, which OverPy lays out with look-alike glyphs whose widths are not measured. The message names the character |
| E0978 | `#!translations` lists no language |
| E0979 | a second `#!rulePrefixTemplate` (OverPy refuses it too) |
| E0980 | a `#!rulePrefixTemplate` that does not give a rule name: not one expression, a value that is not a constant string, or a `$name` that is not a template variable |
| E0981 | a `__script__` macro's script cannot be read or fails: it throws, does not end within the time limit, does not end with a string, or Node.js cannot be run |
| E0982 | a second `#!postCompileHook` (OverPy refuses it), or one without a file name |
| E0983 | the post-compile hook cannot be read or fails: the compilation writes no output |
| E0984 | an argument of `strVisualLength`, `spacesForString`, `spacesForLength` or `createCasedProgressBarIwt` that is not a literal (OverPy refuses it too: the result is worked out when compiling), a text with a newline in the first three, a count of texts outside 2 to 6 or not whole, a length that is NaN or infinite, or a padding of more than 2,000 characters |
| W0901 | extensions without a `settings` block: they are not written (OverPy leaves them out too) |
| W0902 | no longer reported (lobby settings are translated since 0.6) |
| W0903 | unknown or misplaced annotation |
| W0904 | `else if` (OverPy drops the condition), or unreachable code after `break` |
| W0905 | an empty block or a `switch` without cases |
| W0906 | a feature written in a simpler form: `compressed` (or `decompress...(compress(...))`) when it cannot be compressed or would not save elements (the message says why), `compress` alone, `tabular` compression |
| W0907 | a file included again: it is not included twice |
| W0908 | `elif` / `else` without an `if` before it: the block never runs |
| W0909 | a `break` nested in an `if` inside a `switch`: OverPy writes `Else`, which leaves only that `if` |
| W0910 | a value of another event (`attacker`, `eventDamage`, ...) in an Ongoing, Joined or Left rule: it has no value there (OverPy refuses it) |
| W0911 | an unknown directive (OverPy refuses it): ignored |
| W0912 | a lobby setting, value, map, hero or extension OverRust's table of OverPy settings lacks: written as given |
| W0913 | a value before `not` with no operator between them: ignored, as OverPy ignores it |
| W0914 | a HUD with no text (each text null or `""`): left out, as OverPy leaves it out |
| W0915 | `#!translations` without `--per-player-language`: the translated strings are written in one language, the first listed or the `--translation` table's when `#!translations` lists it; OverPy shows each player their own language |
| W0916 | `#!translations` with `--per-player-language`: a table whose language it does not list is not used, or a language it lists has no table (its players see the first language listed) |

## Warnings

| Code | Message |
|---|---|
| W0101 | retired in v0.4: W0601 and W0602 replace it |
| W0102 | unused value: a call's result is dropped and the call has no effect. A call of a function or method that runs an action, writes a variable or loops (`s.hit()` that changes `s` and returns the new count) is not reported; one that only computes its result is, however many `let`s and `return`s it takes |
| W0103 | expression statement has no effect |
| W0104 | unreachable match arms after `_` |
| W0105 | empty match |
| W0106 | a subroutine called from player and global rules keeps a local across a wait in a global variable, shared by every player running it |
| W0107 | a `for` range with a step of 0 never ends |
| W0108 | unused variable: a `let` that is never read. Name it `_x` to silence it. |
| W0109 | a subroutine reads a parameter or a local after a wait, and another run of it can start during the wait (another rule, a `start_rule`, or the same rule for another player): that run overwrites it |
| W0110 | a recursive subroutine that waits and saves values on the stack can be in two runs at once, or beside other such recursion on that stack: their saved values mix |
| W0111 | a `match` statement names some cases of an enum, a `Bool` or an option and has no `_` arm: nothing happens for the cases it leaves out; the message lists them (`State::Idle`, `None`) |
| W0112 | a local of a `left` rule, or of a subroutine one runs, is read again later: after a wait, or by a text, an effect or a chase that goes on reading it. It is a global variable, shared by the players who leave meanwhile |
| W0113 | a `left` rule uses a player variable of the player who left: it reads 0, and a write to it is lost |
| W0114 | the `…` argument of `…` uses a value computed once, when the action runs: it will not update. An argument the game keeps evaluating (a HUD or in-world text, an effect, an icon, a chase, a `start_*` action with a re-evaluation option, the condition of `wait_until`) reads a variable of the compiler's that actions before its action set: a `#[subroutine]`'s result, a function with a loop, a `let mut`, a call with side effects or a `?`, or a random value or a costly one (not a plain read) that a helper reads more than once and so computes once. A function whose body can be written as one expression (`let`s of values, `if c { return a; }`, a final `if`/`else`, `match` or `if let` of values) and runs no action is inlined as one and stays live, with no warning (docs/language.md, Arguments that keep evaluating). Compute the value into a variable that a rule keeps up to date, or write it as an expression. Not reported for an argument in `evaluate_once(..)`, one the action's re-evaluation option leaves out (`HudReevaluation::VisibleTo` for a header), or under `#[allow(W0114)]` on the rule or function |
| W0115 | `…` reads or writes something of the event player, or reads another value of a player event (`victim()`, `event_damage()`), and the global rule `…` runs it: a subroutine that a global rule runs has no event player, so it reads 0 there and a write is lost. Test for a player first (`if entity_exists(event_player()) { .. }`), pass the player in, or run it from player rules only. `#[allow(W0115)]` on the subroutine silences it |
| W0116 | an assignment that is right for one player only is made on what may be several. Either an element of a row (`x.rows[i][j] = v`) is written on an `x` typed `Any`: several players would all get the first one's row (E0550 where it is several for sure). For one player, say so: `let p: Player = x;` or `(x as Player).rows[i][j] = v`. Or the target is declared `Player` and the program gives it several players, through an `Any` or a cast (`all_players() as Player`): `p.x = p.x + 1` then adds to each player's own, a function's result may differ from player to player, and a row is the first one's for all. So is a value that reads something of the player or the variable written (`p.k = p.slot() + 1`, `p.k = n - p.k`): it is read of the whole group, and again after each write. Not warned about: a random value written directly (`p.k = random_integer(1, 6)`), which is drawn for each player, and a target declared `Any` or `[Player]`, where the game's own rule holds (docs/language.md). Write it for each: `for p in players { .. }`. `#[allow(W0116)]` on the rule or function silences it |
| W0117 | a list literal holds values of several types (`[1, "x"]`, `[host_player(), all_players()]`), and nothing says that is meant. It is taken for `[Any]`, so nothing checks that what is read from it is of the type its place needs. Where it is meant, say so: `let xs: [Any] = [..]`, `[..] as [Any]`, or give it where `Any` is expected; else keep the values in a struct. Where the list's type is written and an element does not fit it (`let xs: [Number] = [1, "x"]`), that is E0313. `#[allow(W0117)]` on the rule or function silences it |
| W0119 | too many warnings; stopped reporting after 1000 |
| W0436 | `--translation`: the table has no translation of a `tr!` text (or of an OverPy translated string): written untranslated |
| W0437 | `--translation`: the table's translation of a text shows other arguments (`{}`, `{n}`, `{name}`) than the text: written untranslated |
| W0438 | `--per-player-language`: what the run-time choice of a table cannot do as the tables say, said once per program: a ko-KR table is never chosen (ko-KR writes the game's strings in English, so nothing measured tells its players from en-US players; they see the `en` table, else the text as written), and a table is shown to players of a language it does not name that the test cannot tell from its own (ko-KR with `en`, es-MX with `es_ES`, zh-TW with `zh_CN`) |
| W0439 | `index_of` of an `Any` in an array of `Any`: if both are arrays when the program runs, the game searches the rows laid end to end for the first element of the needle, not for an equal row. Type them (`[[Number]]` and `[Number]`) and each row is compared whole |

## Static analysis

The analysis looks at the program the game will run (after optimisation)
and says how sure it is of each finding. `compile`, `check` and the
editor show the proven and possible ones; `overrust analyze` shows them
all with the evidence, and the summary of the heaviest stretches of work
between waits. In JSON each one has a `"confidence"`.

| Confidence | Meaning | Shown by |
|---|---|---|
| proven | happens on every run that reaches the code, under the Workshop semantics OverRust models | everywhere, as a warning |
| simulated | happened in a simulated game | `analyze --simulate` |
| possible | happens on some runs, depending on the game | everywhere, as a warning |
| heuristic | a pattern that is often a problem in practice, not a fact about this program | `analyze --all`; the editor as a faint hint |

`#[allow(W0605)]` on a rule or function silences codes inside it; on a
rule it takes W0503 too, on the subroutine itself W0109, W0110 and W0115 (on a
rule that runs it, they do nothing), and on a rule or function W0114, W0116 and W0117 (E0117 if a code is not one of these). `analyze --deny possible` exits 1 when a
finding is possible or surer, for CI.

A finding in a function is shown once, at the function's line. A label
at each rule's call says which rules it was found in. When one function
calls another, the label is on the call in the rule's own body. The first
five calls are labelled and the rest counted. A call in another file is
named in a note. In JSON the labels are the diagnostic's `"related"`
places.

| Code | Problem | Confidence |
|---|---|---|
| W0601 | a loop can run forever without waiting: the server closes the instance | proven when a wait-free cycle has no exit, or its only exit is tested at its head on values nothing in it changes (once the body runs, it runs forever); possible when such an exit is tested further in, so the loop may end on its first pass, or a call or `Wait Until` in it may wait; heuristic when the exit depends on what the loop changes. `Loop If Condition Is False` and `Abort If Condition Is True` count the rule's conditions as true when the rule has none, or when nothing in it can wait or change them; never inside a subroutine, whose conditions are its caller's |
| W0602 | more work between two waits than the budget (2,000 work units: an action is 1, a value 0.25, a loop counted by its trip count, a loop over players once per player; `--tick-budget`). Two costs are not counted, so the figure can be too low: the values a `For` itself reads each turn, and what a `Filtered Array` does for each element. `Skip`, `Break`, `Continue`, `Abort` and `Loop` are followed to where they go; a `Skip` count known only when the rule runs may land on any later action, and the heaviest case counts. A rule that can go round without waiting is reported as W0601 instead. Where the work has no bound and no W0601 is reported in the rule or a subroutine it calls (a `For` whose start, stop or step is not a constant, or with a step of 0 and the start before the stop; a loop whose only wait is a `Wait Until`, which may pass at once), the listing says `unbounded`, and W0602 measures one turn of each such loop: it warns "at least N units" if that is over the budget | heuristic |
| W0603 | subroutines call each other in a cycle with no wait on it | proven when every path round it calls. Conditional recursion is not reported statically: `analyze --simulate` finds it when a scenario recurses too deep (W0653) |
| W0604 | a rule's actions fire its own event, directly or through other rules | possible |
| W0605 | texts, effects, icons, modifications, health pools or assists created repeatedly and never destroyed | proven when it runs on every pass of a loop that never ends, with no destroy of that kind anywhere and a constant duration; possible in a rule that runs more than once; heuristic when a condition the loop changes guards it (`if !made { ...; made = true; }`) |
| W0606 | more than 128 texts created by what runs once at the start | proven when every run creates them (a loop that can be left early counts one); possible when the program destroys texts, or adds up branches of which only one runs |
| W0607 | an array that only grows | proven when it is appended on every pass of a loop that never ends; possible in a rule that runs repeatedly; heuristic when a condition in the rule reads the array (`if log.len() < 10`) or the loop guards the append |
| W0608 | a variable written before a wait and read after it, which another rule (or another player's run) can change meanwhile | heuristic |
| W0609 | a rule whose conditions can never all hold | proven. A variable that `#[test]` code writes (directly or through a function it calls) may hold any value, so a rule waiting for a value only a test sets is not reported |
| W0610 | an event value naming the other player (`attacker()` in a damage or death rule, `healer()`, `victim()`, `healee()`) read after a wait: that player may have left | heuristic |
| W0611 | a wait in a damage or healing event rule: events arriving meanwhile are dropped | possible |
| W0612 | `Start Rule(…, Restart Rule)` on a subroutine that waits, from a place that repeats: the server has been reported to crash after about 465 such restarts | proven when it runs on every pass of a loop that never ends; possible in a loop that can end, or on some passes of one; heuristic when only the rule's own conditions or events repeat it, a condition the loop changes guards it (`if !started { ...; started = true; }`), or the loop is a retry that changes what decides whether it goes round again (`x = 1; Loop If Condition Is True` with `x == 0` among the conditions). A subroutine with no wait, and `Do Nothing`, are not reported |
| W0613 | more than 400 rule conditions checked from the first tick | heuristic |
| W0614 | a `For` loop whose variable a chase action names: the game does not run it | possible |
| W0615 | `Ray Cast Hit Position`, `Ray Cast Hit Normal`, `Ray Cast Hit Player` or `Nearest Walkable Position` in a condition of an `Ongoing - Global` or `Ongoing - Each Player` rule, which the game evaluates again as its inputs change | possible when the value's arguments read positions or other values of the world (they change every few ticks while players move); heuristic when they read only constants and variables. Event rules (whose conditions are checked when their event comes) and the same values in actions are not reported |
| W0616 | a HUD text, in-world text, progress bar, effect, beam or icon destroyed and created again within 0.1 s (6 ticks), in a loop | proven when a loop that never ends does both on every pass and remakes it at least once a second; possible when it does so on some passes; heuristic when the loop can end (a `Loop If Condition Is True` retry), a condition the loop changes guards it, or it remakes it less often than once a second (or after a wait of unknown length) |
| W0650 | a simulated tick hit the action limit (a loop that does not wait) | simulated |
| W0651 | more than 128 texts at once, or entities that kept growing, in a simulated game | simulated |
| W0652 | an array past 1,000 elements in a simulated game | simulated |
| W0653 | calls nested deeper than the simulator allows (10,000). The game allows at most 1,024 (patch notes of 2020-02-25; check C6 ran 1,001), so recursion between those depths runs in the simulator without a warning but not in the game | simulated |
| W0654 | more than 20 heavy actions in one tick by one run of one rule (its subroutine calls included), in a simulated game | simulated |

The limits behind W0606, W0651 and W0652 (128 texts, 1,000 array
elements) are community figures; `verify/limits.ow` measures them in
game. W0602's budget is not a measured server limit: it marks a stretch
worth a look, and `overrust cost` shows where the work goes.

The v0.9 server-stability lints (W0612's proven and possible levels,
W0615, W0616, W0654) report crash causes that load readings do not show,
from community reports: the restart crash (OverPy's
`w_start_rule_crash`), ray casts that Dan Reed (Blizzard) calls "very
expensive", and the workshop.codes crash guide's "more than about 20
heavy actions in one rule within one tick". W0654 counts as heavy the
actions that make the server create or remove something it keeps and
sends to every player: creating and destroying HUD, in-world and
progress bar texts, effects, beam effects and icons (`Destroy All ...`
too), and creating and destroying dummy bots, which Dan Reed calls "very
costly". Damage, healing, teleports, statuses and variable writes are
not counted: a round reset routinely does dozens of them in one tick
without a reported crash. W0654 counts per run of a rule (each player's
run of a player rule separately), so the help (a `wait(0.016)` every 20
or so) applies to the rule it names. The language server shows W0612,
W0615 and W0616 like every analysis code; W0654 needs simulated games
(`overrust analyze --simulate`).

## Notes on selected codes

* **E0340**: `#[each(team: Team1 | Team2)]` makes one copy of a rule,
  variable, function or constant per alternative (see "Expansion with
  `#[each]`" in docs/language.md). A `{name}` in a rule's title or an
  identifier must name one of the attribute's parameters; the help lists
  the ones it has. An error inside a copy is shown at the source, with a
  note naming the alternatives of the copy it was found in; when several
  copies have the same error, the first is shown.
* **E0341**: a parameter of `#[each]` needs at least one alternative,
  written `name: a | b`.
* **E0342**: two copies of an `#[each]` item would have the same name.
  Either the item's name holds no `{param}` (`global score` under
  `#[each(team: ..)]`), or the alternatives repeat (`1 | 1`), or two
  `#[each]` items make the same name. Write the parameters in the name,
  as in `score_{team}`.
* **E0343**: a `{name}` placeholder in an identifier (`score_{team}`) on
  an item that has no `#[each]`. Put the attribute on the item, or write
  the name out.
* **E0344**: an `#[each]` alternative is a literal, a name, a path
  (`Team::Team1`) or arithmetic on those, never a call, an index or a
  field.
* **E0345**: one `#[each]` item makes at most 64 copies, the product of
  its parameters' alternatives.
* **E0346**: the `#[each]` is malformed. It is on an item it does not
  apply to (only `rule`, `global`, `player`, `fn` and `const` take it),
  a parameter is given twice, a local variable or function parameter in
  the item has a parameter's name (the parameter would replace it), a
  declared item of the file has it, a local has the name an alternative
  starts with (it would capture it), an
  alternative cannot be written in an identifier (use a name, a path, a
  whole number or a string of letters, digits and `_`), or a `{` in a
  rule's title is never closed (`{{` writes a brace).
* **E0104**: expressions, blocks and operator chains nest at most 256 deep.
* **E0110**: after 50 syntax errors in a file the rest are suppressed;
  fix the first ones and recompile.
* **E0464**: a call that re-enters its own subroutine saves the scalar
  values read after it on a stack (Phase II A3), so `n * fact(n - 1)`
  compiles. Arrays are not saved: an array local or parameter read after
  such a call is this error. Outside loops the check follows control flow: a read after
  a `return` that always follows the call (or an `if` with an `else`, or
  a `match` with a `_` arm, that returns in every arm), or in another
  arm of the `if`/`match` the call is in, does not count. A
  `#[disabled] return` does not run, so it does not count. Inside a loop
  every read in the loop counts. See [the design note](design/v0.3-calling-convention-and-structs.md#recursion).
* **W0109**: a subroutine's parameters and locals (a `let`, a `for`
  counter, a struct's fields) are variables of the subroutine: one set for
  the game, or one for each player. Two runs that overlap across a wait
  share a set. The game check C5 (`verify/calls.ow`) shows it for a
  parameter; a local is the same kind of variable. The warning names every
  value read after a wait it was kept across, or during one, and the runs
  that overlap. In short:
  * *different players*, on one global set: `#[subroutine(global)]` run by
    one each-player rule is enough, as the rule runs for every player at
    once. `#[subroutine(player)]` is the way out.
  * *the same player, or two global rules*: two rules that can both be in
    it, or a call beside a `start_rule` of it. A set for each player does
    not help. Finish with the value before the first wait, or make the callers
    take turns: one rule only (a global one for one global set), without
    `start_rule`.
  * *read during the wait*: the condition of `wait_until`, and what an
    action before the wait has the game go on evaluating. Many actions go
    on reading their arguments: chases, texts, effects and icons, the
    objective description, facing, throttle, acceleration, forced
    position, player and barrier scaling, damage and healing modification,
    assists, health pools, voice-line changes. The re-evaluation option
    decides which arguments: none with `None`, or with `false` where the
    option is a `Bool`. `evaluate_once(..)` keeps its value in a text, an
    effect or an icon made with `create_..`; in `create_projectile_effect`,
    `set_objective_description` and the other actions that is not known, so
    it does not silence the warning there.
  * *not reported, by the value*: one written again after the wait before
    it is read, unless the game goes on reading it; one that every call
    sets to the same constant (or, per player, to `event_player()`); and
    one last read before the wait, unless the game goes on reading it.
  * *not reported, by the runs*: one rule for one player, which is not
    started again while it waits (check T13); rules whose team, slot or
    hero filters exclude each other, for a set per player
    (`sched.filter-ends-instance` in [fidelity.md](fidelity.md)); disabled
    rules; and subroutines nothing runs. No other rule runs between two
    actions without a wait (`sched.no-interleaving`).
  * *a team move* starts a rule for any team once more, and the run before
    it stops, so the two do not overlap (check E13, 2026-12-22). That rests
    on one host and one move that could be read, with a hero picked again
    some time before it.
  * *limit, `start_rule`*: it is taken to keep one run for each event
    player, as its description in the game suggests, and that run to go on
    when its player leaves the starting rule's filter. Neither is measured.
    So even a rule for one slot can overlap a run it started: another
    player takes the slot while the first run waits.
  * *limit, stopped in time*: a chase that is stopped, or a text that is
    destroyed, before the wait is still reported, though nothing reads the
    local any more.
  * *limit, after the end*: an action that goes on reading a local after
    the subroutine has ended (any of those above) is not reported, though a
    later run changes what it reads. That holds for a helper too: a
    subroutine that starts a chase and ends, while the one that called it
    waits, is silent. Start the chase in the subroutine that waits, or give
    it a variable of your own. Nor is an argument of an action without a
    re-evaluation option (`start_camera`, `start_forcing_throttle`):
    whether those go on evaluating is not established.
  * *limit, turns*: `when` conditions and flags are not followed. Callers
    that take turns by them carry `#[allow(W0109)]` on the subroutine; on a
    rule that calls it, it does nothing.
  * A subroutine run by both player and global rules gets W0106 instead,
    and one of `left` rules W0112. Recursion that never waits is not a wait
    here.

  ```rust
  #[subroutine(global)]
  fn blink() { let p = event_player(); wait(1); kill(p); }     // W0109
  rule "All" on each_player(team: All, player: All) { blink(); }

  #[subroutine(player)]
  fn heal_late(n: Number) { wait(1); heal(event_player(), null, n); }  // W0109
  rule "Kill" on elimination(team: All, player: All) { heal_late(50); }
  rule "Death" on died(team: All, player: All) { heal_late(10); }
  ```
* **W0110**: a recursive subroutine saves values on one stack per scope
  (one global stack, or one per player). If it waits and two runs of it
  overlap, their pushes and pops interleave and each restores the other's
  values. All recursion of one scope shares its stack, so two different
  subroutines mix too. The runs are counted as for W0109, and the warning
  names them:
  * *on the global stack* any two runs overlap. One each-player rule is
    enough, directly, through another subroutine or by `start_rule`.
    `#[subroutine(player)]` gives each player a stack, unless a global
    or a `left` rule runs it: those have no player to keep one on.
  * *on a player's stack* two rules one player can be in, or a call beside
    a `start_rule`.
  * *not reported*: several calls in turn by one global rule, or by one
    rule on a stack per player; disabled rules, rules whose filters exclude
    each other on a stack per player, and recursion that never waits.

  Call it (all the recursion the help names) from one rule only, without
  `start_rule` anywhere on the way: a global rule if the stack is global.
  The help leaves this out where the rules are of both kinds, or a `left`
  rule is one. Or wait before or after the recursion, not inside it. Callers
  that take turns by a flag are not followed: put `#[allow(W0110)]` on the
  recursive subroutine, or on any of those that call each other (on a rule
  that calls it, it does nothing). It silences that recursion only, not
  another on the same stack; it covers both stacks where the recursion uses
  both, and the copy `left` rules run. W0109 can be
  said of the same subroutine: it is about its variables, and its ways out
  are others.
* **E0497**, **E0498**, **E0499**: enums with payloads (Phase II B3).
  An enum with payloads is stored as a tag and slots its variants'
  fields share (see [language.md](language.md#enums-with-payloads)).
  E0497 refuses a variant holding the enum itself: store an index into an
  array instead. E0498 refuses `==` between two values, and any comparison of a struct or array that holds one (`contains`, `index_of`, struct `==`): the tag says
  which variant it is, not what it holds, so compare with a variant that
  carries nothing, or `match`. E0499 covers the shape of a variant where
  it is built or matched: `State::Cooldown(3)` and
  `State::Chasing { target: p }` give every field, a pattern names every
  field or ends with `..`, and each field is bound to a name or `_`.
  Other mistakes use the codes of structs: E0412 (no such variant),
  E0420 (no such field, also reading `state.target`: read it with
  `match` or `if let`), E0331 (a field missing), E0332 (given twice),
  E0335 (an array of structs as a field, or an `if let` or `match` that
  would produce an enum value in a condition or a closure), E0462.
* **W0111**: a `match` statement with no `_` that does not name every
  variant of its enum (or `true` and `false`, or `Some` and `None`)
  does nothing for the others, which is often a forgotten case. Add the
  arms, or `_ => {}` when ignoring them is meant. Numbers, strings and
  catalog enums have no finite set of cases and are not checked. A
  `match` used as a value is E0489 instead.
* **W0112**, **W0113**: in a `left` rule the player who left has no player
  variables any more. Every read gives 0 and every write is lost, in the
  rule itself and after a wait (in game, 2026-12-13, facts pastes P8 and
  P9, a dummy bot). The compiler therefore keeps the locals, loop counters
  and temporaries of such a rule in global variables. A subroutine it runs
  that other rules run too is compiled twice: the `left` rule runs a copy
  (`name_left`) that keeps its parameters, result and locals in global
  variables, and the other rules keep their player's own. The copy costs
  its elements and one of the 128 subroutines. A local that is read again
  later is shared by the players who leave meanwhile (W0112): do the work
  before the wait, or let a global rule wait. What the rule needs to know
  about the leaver must be in a global variable already (W0113), such as
  an array of players and one of their values. W0113 also follows the
  leaver through a local, an inlined function or a subroutine; a player
  read back from a declared global variable or an array is not followed.
  A subroutine that keeps nothing in variables is not copied, and an error
  that only the copy has says so. A copy (`name_global`) is made in the
  same way for the initial value of a global variable and, in a test
  build, for the test. A program near a limit can therefore get E0309 (128
  subroutines), E0500 (variables) or E0455 (a chase of a local) from a
  copy alone.
* **W0115**: a subroutine has no event of its own, so what it reads of one
  is that of the rule that runs it. A global rule has none. In the simulator
  `event_player()` and the other event values are then 0 (null, false), so is
  a `player` variable read by its bare name, and a write to one is lost. This
  was not read in game. Written in the global rule itself such a value is
  E0504. The warning comes once for each subroutine, at the first use, and
  names what is used and the enabled global rules that run the subroutine, by
  a call, with `start_rule` or through others. The program is judged as the
  default build has it, so a program that compiles gets the same warnings at
  every goal and with `--no-opt`, and a use that build removes gives none, as
  of a local set to `event_player()` that nothing reads. A
  function that `--goal size` makes a subroutine counts as part of those that
  call it. Disabled rules and actions do not count. A subroutine that has E0504 for values kept on the
  player gets only that.
  * One subroutine may serve global and player rules, if it asks for a player
    first: `if entity_exists(event_player()) { .. }`, or
    `if event_player() == null { return; }` before the use. `!= null`, `!`,
    `&&`, `||`, `else` and `while` work too, and so does a test of
    `attacker()`, `victim()`, `healer()` or `healee()`: a global rule has none
    of them.
  * A local that is only ever set to `event_player()` can be tested instead:
    `let p = event_player(); if p == null { return; }`. Test it before any
    wait or call of a subroutine: the local is a global variable, which a run
    for a player sets too.
  * A test of another form may still get the warning, such as
    `is_alive(event_player())` or `event_player() == host_player()`. So does
    a test that a called subroutine makes of its parameter, and every test in
    a subroutine that uses `skip`, `skip_if` or a block written
    action by action (`r#if(..)`), which may jump past it.
  * A parameter of a `#[subroutine(player)]` is kept on the event player
    (E0504), so to pass the player in, write `#[subroutine]` as well.
  * Where the 0 is meant, `#[allow(W0115)]` on the subroutine silences this;
    other subroutines, those it runs too, are still told of.
  * Workshop text and OverPy given as a program are not checked.

  ```rust
  #[subroutine]
  fn cheer() { heal(event_player(), null, 10); }   // W0115
  rule "round" { wait(60); cheer(); }
  ```

* **E0118**: the limits are far past what a mode can use (the Workshop
  holds 32,768 elements). They keep pathological input from taking
  minutes or gigabytes.
* **E0119**, **W0119**: at most 1,000 distinct errors and 1,000 distinct
  warnings are reported; an error is never hidden by warnings. A line
  longer than 160 characters is shown as a window around the problem.
* **E0500**: locals that stay live across `wait()` need their own Workshop
  variable. Shorten their lifetimes or move them into fewer rules. The
  error points at the rule or subroutine that holds the most, and its
  notes say how many variables the declarations take, how many the
  shared pool takes, and, for the three bodies that hold the most, which
  locals they keep. A local marked `(shown)` is read by an action that
  keeps re-evaluating (HUD text, effects), so it keeps its variable for
  the whole rule.
* **E0501**: the element count uses the cost model in
  `crates/overrust-workshop/src/count.rs`, which matched the editor's count on every calibration paste.
  `overrust stats` lists the heaviest rules.
* **W0503**: the game refuses a rule of 98 KB or more by its own measure
  (Script Diagnostics, "size of largest rule"; on import the game says
  "CUSTOM GAME SETTINGS TOO LARGE", and Script Diagnostics repeats it with
  no figure). That measure is not the rule's text: the outline probe's
  largest rule is 29 KB of text and measured 72 KB. `overrust stats`
  lists the largest rules by this estimate (`--json`: every rule).
  `crates/overrust-workshop/src/rule_size.rs` estimates it per kind:
  about 30 bytes per number literal, 37 per global variable read, 31 per player variable read, 34 per bare variable name, 16 per value call, 23 per enum literal, 10 per action and 1 per character of a string. The estimate is fitted to 22 in-game readings (2026-12-12)
  and is within 2% of each. It warns when 1.05 times the estimate reaches
  98 KB, from an estimate of about 93 KB, so `promo-o9`'s rule, which loaded
  at 95 KB, is flagged as near the limit. It is provisional: no reading
  isolates a bare variable name, global reads rest on large rules and on
  probes the game refused. Leaving one reading out of the fit predicts it
  within 0.979 to 1.023, but a rule made mostly of a kind with few readings
  can be up to 15% over the estimate (leaving out disabled actions, 0.845;
  the large pastes C and D, 0.91): global variable reads, player variable
  reads, comments and bare names rest on one reading or on mixed pastes, so
  W0503 can miss a rule of about 2,500 global reads or 2,150 `Call
  Subroutine` until the `k2` readings arrive. A rule that is not flagged may
  still be refused. If the game's own figure for a rule is known,
  `#[allow(W0503)]` on the rule silences the warning for it (as in
  `verify/promo-o9.ovr`, 95 KB). Split the rule into several, or into
  subroutines. The readings and the
  probes that would settle the model are in `verify/rulesize/` and
  `docs/design/phase3-work-packages.md` (question 9).
* **E0506**, **E0507**, **W0512**, **W0513**: seen in game on 2026-12-17 (game 2.26.0.1 -
  156318.1): a paste with one subroutine defined in two rules, and one
  with one Workshop setting written at six places, were refused at import
  with the words quoted above; `check` passed both. Fidelity ledger:
  `import.subroutine-unique`, `import.setting-unique`. What is checked is
  what the game is given: Workshop text is checked as read (a text the
  optimiser would mend is still refused, since that text is what was
  written) and as compiled; OverRust source is checked as compiled, so
  the optimiser's merging of two reads in one rule into one temporary is
  taken, and `compile --no-opt` of the same source can be refused. A
  build that is only looked at and never given out is not checked: a
  test's build (`overrust test`, `compile --test`), `explain`'s
  unoptimised and pass-off baselines, the editor's unoptimised costs, and
  `simulate`, `debug`, `trace` and the debug adapter with `--no-opt`. Both
  measured pastes were all enabled code. Two forms with disabled code were
  tried on 2026-12-21 (the same build): a subroutine defined by a disabled
  rule and then by an enabled one imported, and a call ran the enabled
  rule only, so nothing is reported; a setting read by an action and again
  by a disabled action of the same rule was refused, so it is E0507. Every
  other repeat with a disabled rule, action or condition was never tried,
  so it is W0513, a warning (ledger `import.unique-disabled`). OverPy
  projects define a subroutine a second
  time with `@Disabled` (156 of the 1,972 corpus files do), which OverPy
  compiles. Only the repeat of one setting is measured, so only it is an
  error. The
  name rule rests on the game's message alone, and the locale probe of
  2026-12-05 (an earlier game build) imported five settings of different
  kinds all named "p1" in one category (`verify/locale/4-values.ow`):
  either the rule is newer than that build or it does not reach across
  kinds. Two settings named alike are therefore W0512, a warning (ledger
  `import.setting-name-unique`), compared with every other setting's name
  whatever its category and kind, spacing being any white space.
* **W0601**: a Workshop loop that iterates many times without waiting
  can trip the server's instruction limit and crash the lobby. A loop
  whose trip count is known (a `for` over constant bounds) is not
  reported; its work counts towards W0602 instead.

## Fixes

A diagnostic can carry fixes: edits of the source that remove its cause.
They are data and never part of the text above: a diagnostic renders the
same with or without one. `overrust check --fix` (or `compile --fix`)
writes them back to the files of the program's own folder and reports what
is left; the language server offers them as quick fixes.

A fix is certain when it is the only sensible reading of the problem, and a
guess when it is the nearest of several. `--fix` applies the certain ones;
`--fix-guesses` applies the guesses too. The editor offers both and marks
only a certain first fix as preferred.

Certain: E0100 for `=` in a condition (writes `==`), and E0100 for a missing
`;` when what follows plainly begins something new: a statement keyword
(`let`, `if`, `while`, `for`, `loop`, `break`, `continue`, `return`,
`match`), `}` or the end of the file, or, on a line of its own, a name or a
literal. Otherwise the `;` is a guess: `let a = 1 2;` is missing an operator
as likely as a `;`, and a line that starts with `else`, `,` or `=>` continues
the statement before it. Guesses, where the help line says "did you mean":
E0301 (a type), E0320 (an event), E0410 (a name), E0420 (a field) and E0443
(a function); the fix replaces the misspelt name with the suggestion. Other
"did you mean" suggestions (a variant written `Enum::Variant`, settings
names) have no fix yet; the editor still offers the ones it can read from
the message.

A fix is applied whole or not at all: one whose edits overlap each other, or
an edit of an earlier fix, is left out. `--fix` computes the fixed text of
every file first, writes each to a temporary file beside it, and only when
all are written renames them over the originals (keeping their permissions);
if a write fails no file is changed. It then compiles again, up to four
times, since one fix can uncover the next problem.
