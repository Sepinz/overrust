# `std::entity` (unstable)

> **Unstable.** The API is provisional ([RFC 0001](../rfcs/0001-entity.md))
> and carries no stability promise: names, arguments and the glue rules
> below may change in any release until the library has been qualified
> independently and reviewed by outside developers.

`std::entity` gives a mode typed handles for what the game caps (effects,
beams, icons and the four kinds of text), pools that remember who owns
each handle so they can be destroyed by owner, and budget checks read from
the game's own counts.

Like all of std it declares **no variables and no rules**
([library-architecture.md](../design/library-architecture.md), option (a)).
The mode declares every handle and pool with the library's types, and
writes the short **glue rules** below, each of which calls library
functions at the right moment. Nothing in the library runs unless a rule of
the mode calls it, so its state, its order and its cost are all in the
mode's own source and in its `overrust stats`.

The complete, tested example is [`examples/entity`](../../examples/entity/main.ovr);
a file to copy is [`entity-template.ovr`](entity-template.ovr).

## Handles

| Type | Kind | Destroyed with |
|---|---|---|
| `Fx` | effect or beam | `Destroy Effect` |
| `Marker` | icon | `Destroy Icon` |
| `Hud` | HUD text | `Destroy HUD Text` |
| `WorldText` | in-world text | `Destroy In-World Text` |
| `HudBar` | progress bar HUD text | `Destroy Progress Bar HUD Text` |
| `WorldBar` | progress bar in-world text | `Destroy Progress Bar In-World Text` |

A handle is a struct of one field: one variable where the mode declares
it. A handle never set is none (Null). Create with the catalog, then adopt
what it made:

```rust
create_icon(visible_to: all_players(), position: hill_pos + vector(0, 3, 0), icon: Icon::Flag);
hill_flag = Marker::adopt();
```

`destroy()` destroys and sets the handle to none; `is_none()` says whether
it names nothing. Every handle type implements the `Handle` trait
(`destroy`, `is_none`, `raw`, `destroy_id`); import `Handle` to call them.

**`adopt()` takes whatever was created last.** The kind is asserted by the
author, not checked: `Marker::adopt()` after `create_effect` compiles, and
so does a `wait` between the creation and the adoption, during which another
rule may create an entity that the handle then names. Call `adopt()` on
the line after the creating action of its own kind.

**`exists()` is not "alive".** `Fx::exists()` and `Marker::exists()` are the
game's `Entity Exists`, which reads True for an effect a second after it
was destroyed (nulls U14). For an icon or a beam after a destroy it is not
measured. Use `is_none()`.

## Pools

A `Pool<H>` keeps handles of one kind with their owners, up to a limit the
mode passes on each `keep`, so one feature cannot use up the shared 128. It
costs two variables where the mode declares it (`global trails: Pool<Fx> =
Pool::empty();`).

| Function | What it does |
|---|---|
| `pool.keep(h, owner, max)` | keeps `h` for `owner`; if `max` are already kept, destroys `h` at once; if `h` is none (the game refused the creation), does nothing |
| `pool.release(owner)` | destroys and forgets `owner`'s handles |
| `pool.release_gone()` | destroys and forgets the handles of players no longer in the game (`Entity Exists` of the owner is False) |
| `pool.recycle_oldest()` | destroys and forgets the oldest, to make room in the same tick |
| `pool.clear()` | destroys and forgets them all, in one tick |
| `pool.len()` | how many it keeps |

One pool holds one kind. An owner of `null` is kept as Null and is
released only by `clear()`; whether the game appends a Null to an array is
not measured, so pass a player.

## Budgets

`entities_free(reserve)`, `entities_fit(n, reserve)`, `texts_free(reserve)`
and `texts_fit(n, reserve)` read the game's `Entity Count` and `Text Count`
against `ENTITY_CAP` and `TEXT_CAP` (128 each). They read the game's
counts, not a counter of the library's, because the 128 is shared by
everything the mode and any library create. Effects, beams and icons share
one 128 (measured, pools.ow E2a); texts are a separate 128 (E2b), counted
per text, not per viewer (E1a, E1c). `reserve` keeps slots free for the
mode's own fixed entities; pass `0` for none.

## Rules you write

These are the glue rules. Each is numbered so the docs, the tests and a
future diagnostic can name it, and each appears verbatim in
[`examples/entity`](../../examples/entity/main.ovr) and in
[`entity-template.ovr`](entity-template.ovr); a test
(`crates/overrust-cli/tests/std_entity.rs`) fails if they differ. Rename
`aura`, `trails` and `reset_requested` to your own variables, and add a
line per handle or pool you declare.

**E1, on death.** A death destroys nothing in the game (measured, E5b), so
the mode decides what goes. Leave out what should outlive the death (a
death marker, say).

```rust
// E1: death destroys nothing in the game, so the mode decides what goes.
rule "entity: cleanup on died" on died(team: All, player: All) {
    aura.destroy();
    trails.release(event_player());
}
```

**E2, on leave.** A `left` rule is a player rule: the compiler keeps a
loop's counters in the event player's own variables, and whether a `left`
rule can still use the leaver's variables is not measured (in-game
question 8). So the `left` rule only raises a flag, and a global rule
sweeps every pool with `release_gone()`, whose counters are then global.

```rust
// E2: the `left` rule only raises a flag, and a global rule sweeps the
// pool, so the sweep's loop counters are global variables, not the
// leaver's own (whether a `left` rule can use the leaver's variables is
// not measured).
global sweep: Bool;

rule "entity: cleanup on left" on left(team: All, player: All) {
    sweep = true;
}

rule "entity: sweep the pool" when sweep {
    sweep = false;
    // A tick later the leaver no longer exists (facts paste F5e).
    wait(0.016);
    trails.release_gone();
    // Another leave during the wait raised the flag again: sweep again.
    loop_if_condition_is_true();
}
```

**E3, on reset.** Nothing is destroyed when a round restarts unless the
mode does it. Another player's handle cannot take a `&mut` method (E0337),
so it is dropped by value and reset.

```rust
// E3: a reset destroys what the round made: the pool, and every player's
// handles (another player's handle is dropped by value, then reset).
rule "entity: reset" when reset_requested {
    reset_requested = false;
    trails.clear();
    for p in all_players() {
        drop(p.aura);
        p.aura = Fx::none();
    }
}
```

**Not offered: a leaver's own per-player handles.** RFC 0001's E2b
destroys the leaver's `player` handles in a `left` rule. It is left out
until in-game question 8 says a `left` rule can read the leaver's
variables. What the game itself removes on a leave is only partly
measured (E5d: two of a leaving bot's three entities went, and only the
icon is identified); that a leaver's own effects go too is a derived
reading, not a measurement. An entity that must not outlive its owner
belongs in a pool, which E2 sweeps.

## What it costs

Every function is inlined. The cost of each call (elements, variables,
texts, entities) is in [std-costs.md](../std-costs.md#stdentity), generated
and checked in CI like the rest of std. The glue rules as the example
writes them: E1 48 elements, E2 2 + 49, E3 38 (`overrust stats
examples/entity/main.ovr`). `release` and `release_gone` loop over the
pool and use shared temporaries: a few variables that other rules reuse.

A handle costs nothing while it exists; the game's work is in
re-evaluation, which the creating action's options choose.

## Limits and failure behaviour

| Situation | What happens | What the library does |
|---|---|---|
| The entity pool is full | the game creates nothing and Last Created Entity reads Null (E3c) | `adopt()` gives none; `keep` neither keeps nor destroys it; `entities_fit` lets the mode check first |
| The text pool is full | the game creates nothing and **keeps the previous Last Text ID** (L1, game 2.25.1) | a bare `Hud::adopt()` would name another text and its `destroy()` would remove it: check `texts_fit(1, 0)` before creating |
| A pool is at its `max` | | `keep` destroys the new entity at once |
| Room is needed now | a freed slot is reusable in the same tick (E3a, E3b) | `recycle_oldest()`, then create |
| A none handle is destroyed | the destroy of Null is issued | whether the game minds is not measured (in-game question 5) |
| A player dies | nothing is destroyed (E5b) | E1 |
| A player leaves | see "Not offered" above | E2 |
| The round resets | nothing, unless the mode does it | E3 |
| A stored id after a destroy | whether a new entity can get a destroyed id is not measured (in-game question 3) | `destroy`, `release`, `release_gone`, `recycle_oldest` and `clear` forget the id as they destroy it. `drop` does not reset the variable: reset it yourself |
| Many creations or destroys in one tick | W0654 warns over 20 heavy actions in one tick of one rule | `clear()` on a large pool destroys them all in one tick; pacing is the mode's |

## Diagnostics

None is added. RFC 0001 proposes two lints, and neither is built:

- **A missing glue rule** (a `Pool` with no `died` or `left` rule that
  releases it). Not reliable: a mode may correctly keep entities through a
  death (a death marker), release through a function or a subroutine the
  check would have to follow, or never let a pool's owners die or leave
  (global effects owned by nobody). A warning would fire on correct
  programs.
- **`adopt()` after a creating action of another kind, or after a wait.**
  Not reliable either: the creating action can be in a called function or
  subroutine (Last Created Entity carries across calls, outline paste G8c,
  G9), and a wait is harmless when no other rule creates meanwhile, which
  the compiler cannot know.

The cost table and the example's test are the checks instead.

## Not yet available

Listed in RFC 0001, "What needs language or compiler work":

- The option arguments of the catalog's creating actions (`Effect`,
  `BeamEffect`, `Icon`, reevaluation options) cannot be a function's
  parameter types (E0301), so a helper would type them `Any` and nothing
  would check them.
- `Option<EntityId>` (E0490): handles use none (Null) instead.
- Default argument values: the budget functions take `reserve` explicitly,
  because default parameter values are not documented in the language
  reference yet.
- Loops in a `left` rule use the leaver's variables: hence E2's flag.
