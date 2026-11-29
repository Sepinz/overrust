# Reference

Everything OverRust can call or name, generated from the compiler's
catalog of Workshop elements, so it lists exactly what compiles:

| | |
|---|---|
| [actions.md](actions.md) | Actions: statements such as `small_message(...)` |
| [values.md](values.md) | Values: expressions such as `distance_between(a, b)` |
| [constants.md](constants.md) | Constants: `Hero::Ana`, `HudLocation::Right`, ... |
| [events.md](events.md) | Rule events and their short names |

Each entry gives the OverRust name, its parameters and types, the
Workshop name the game shows, and the defaults the game inserts for
arguments you leave out. The syntax itself (rules, `if`, loops,
`format!`, methods) is in [the language guide](../language.md).

To regenerate after a catalog change:
`BLESS=1 cargo test -p overrust-compiler --test reference`.
