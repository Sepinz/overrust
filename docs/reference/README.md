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

Commands that measure (`stats`, `cost`) take Workshop text as written:
the figures are those of the text the game will count when it is pasted,
with nothing optimised or dropped (`mode        as written`). `--optimise`
measures the text `overrust compile` would write from it instead (`mode
after optimisation`); OverRust and OverPy source is always compiled and
its output measured (`mode        compiled`). `overrust help stats` has
the details.

To regenerate after a catalog change:
`BLESS=1 cargo test -p overrust-compiler --test reference`.
