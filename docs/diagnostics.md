# Diagnostics

Every diagnostic has a stable code. Codes are never reused; a retired
code stays listed as retired. `…` stands for a name or value filled in.

## Lexer

| Code | Message |
|---|---|
| E0001 | unterminated block comment |
| E0002 | unterminated string literal |

## Parser

| Code | Message |
|---|---|
| E0100 | expected <token>, found <token> |
| E0101 | expected identifier, found … |
| E0102 | expected an item, found … |
| E0103 | unclosed `settings` block |
| E0104 | nesting too deep |
| E0105 | comparison operators cannot be chained |
| E0106 | invalid number literal |
| E0107 | unknown escape sequence |
| E0108 | `if` expression requires an `else` branch |
| E0109 | expected expression, found … |
| E0110 | too many syntax errors; stopped reporting after … |
| E0111 | expected a loop variable: `i`, `global i` or `player.i` |

## Declarations and rules

| Code | Message |
|---|---|
| E0301 | unknown type `…` |
| E0302 | … name `…` is not a valid Workshop name |
| E0303 | `…` is defined more than once |
| E0304 | `#[index(n)]` requires an integer 0..=127 |
| E0305 | variable index … is pinned twice |
| E0306 | too many … variables (the Workshop allows …) |
| E0307 | enum discriminants must be number literals |
| E0308 | duplicate variant `…` |
| E0309 | too many subroutines (the Workshop allows …) |
| E0310 | subroutines cannot take parameters or return values yet |
| E0311 | constant depends on itself |
| E0312 | constant value must be computable at compile time |
| E0313 | mismatched types: expected `…`, found `…` |
| E0320 | unknown event `…` |
| E0321 | use `#[subroutine] fn name() { ... }` to declare a subroutine |
| E0322 | event `…` takes no filters |
| E0323 | unknown event filter `…` |
| E0324 | invalid team filter |
| E0325 | invalid player filter |
| E0326 | rule name is longer than … characters |
| E0327 | expected `Bool`, found `…` |

## Expressions, calls and statements

| Code | Message |
|---|---|
| E0401 | cannot index into a value of type `…` |
| E0402 | array index must be a `Number`, found `…` |
| E0403 | closures can only be passed to array methods |
| E0404 | ranges can only be used in `for` loops |
| E0405 | branches have incompatible types `…` and `…` |
| E0406 | `…` belongs to an outer closure and cannot be used here |
| E0407 | player variable `…` used without a player |
| E0408 | `…` is not a value |
| E0409 | `…` takes arguments |
| E0410 | cannot find `…` in this scope |
| E0411 | paths must have the form `Enum::Variant` |
| E0412 | no variant `…` in enum `…` |
| E0413 | unknown enum `…` |
| E0414 | arrays are limited to 1000 elements in the Workshop |
| E0415 | cannot negate a value of type `…` |
| E0416 | cannot compare `…` with `…` |
| E0417 | `…` requires numbers, found `…` and `…` |
| E0418 | cannot apply `…` to `…` and `…` |
| E0419 | player variable `…` accessed on a value of type `…` |
| E0420 | no field `…` on type `…` |
| E0421 | unknown macro `…!` |
| E0422 | `element_count!` takes no arguments |
| E0430 | `format!` requires a format string |
| E0431 | the first argument of `format!` must be a string literal |
| E0432 | unclosed `{` in format string |
| E0433 | format string references argument …, but only … were given |
| E0434 | unmatched `}` in format string |
| E0435 | argument never used in format string |
| E0440 | only named functions can be called |
| E0441 | `…` is a variable, not a function |
| E0442 | `…` is not a function |
| E0443 | cannot find function `…` |
| E0444 | no method `…` on type `…` |
| E0445 | `…` is an action and does not produce a value |
| E0446 | action `…` cannot be used in a condition |
| E0447 | `…` has no parameter named `…` |
| E0448 | `…` takes … argument… |
| E0449 | parameter `…` given more than once |
| E0450 | missing argument `…` for `…` |
| E0451 | argument must be a constant of a literal type (e.g. `WaitBehavior::IgnoreCondition`) |
| E0452 | array closures take at most two parameters: `\|element, index\|` |
| E0453 | argument `…` of `…` must be a variable name |
| E0454 | `…` is not a subroutine |
| E0455 | local `…` is stored in a … variable here; use the … form of `…` |
| E0456 | `…` is not a … variable |
| E0457 | subroutine calls are statements and produce no value |
| E0458 | subroutines take no arguments |
| E0459 | recursive call to `…` |
| E0460 | `…` contains statements and cannot be used in a condition or closure |
| E0461 | early `return` is not supported in inlined functions |
| E0462 | `…` must end with a value of type `…` |
| E0463 | `.…()` takes exactly one argument |
| E0470 | invalid assignment target |
| E0471 | `let` requires an initial value |
| E0472 | `…` outside of a loop |
| E0473 | rules and subroutines cannot return a value |
| E0474 | `let` is not allowed here |
| E0475 | cannot assign to `…` |
| E0476 | cannot assign to constant `…` |
| E0477 | `…` is not a player variable |
| E0478 | nested index assignment is not supported by the Workshop |
| E0479 | cannot apply compound assignment to `…` with `…` |
| E0480 | range bounds must be numbers |
| E0481 | `step` is only valid with ranges |
| E0482 | cannot iterate over a value of type `…` |
| E0484 | `for global …` needs a declared global variable |
| E0485 | `for p.…` needs a declared player variable |
| E0486 | only a range can be counted in a variable: `for global i in a..b` |
| E0483 | pattern of type `…` cannot match `…` |

## Program limits and modules

| Code | Message |
|---|---|
| E0500 | out of … variables: locals need … slots but only … of … are free |
| E0501 | the program uses … elements, over the Workshop limit of … |
| E0502 | only one `settings` block is allowed |
| E0503 | cannot load module `…`: … |

## Workshop text (parser and decompiler)

| Code | Message |
|---|---|
| E0700 | Workshop text that cannot be read (the message says why) |
| W0700 | a disabled condition is dropped |
| W0701 | a loop without `End` (closed by the end of the rule) |
| W0702 | variable or subroutine `…` is not declared; given slot … |
| W0703 | decompiler: something it could not keep exactly (the message says what) |
| W0704 | decompiler: action comments are left out |

## Warnings

| Code | Message |
|---|---|
| W0101 | loop body never waits |
| W0102 | unused value |
| W0103 | expression statement has no effect |
| W0104 | unreachable match arms after `_` |
| W0105 | empty match |

## Notes on selected codes

* **E0104**: expressions, blocks and operator chains nest at most 256 deep.
* **E0110**: after 50 syntax errors in a file the rest are suppressed;
  fix the first ones and recompile.
* **E0500**: locals that stay live across `wait()` need their own Workshop
  variable. Shorten their lifetimes or move them into fewer rules.
* **E0501**: the element count uses the cost model in
  `crates/overrust-workshop/src/count.rs` (not yet calibrated in game).
  `overrust stats` lists the heaviest rules.
* **W0101**: a Workshop loop that iterates many times without waiting
  can trip the server's instruction limit and crash the lobby.
