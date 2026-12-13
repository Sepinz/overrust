# `std::entity` (unstable)

> **Unstable.** The API is provisional ([RFC 0001](../rfcs/0001-entity.md))
> and carries no stability promise: names, arguments and the glue rules
> below may change in any release until the library has been qualified
> independently and reviewed by outside developers.

`std::entity` gives a mode typed handles for what the game caps (effects,
beams, icons and the four kinds of text), shape helpers that create and
adopt in one call, pools that remember who owns each handle so they can be
destroyed by owner, budget checks read from the game's own counts, and a
server-load throttle.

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
it. A handle never set is none (Null). Create an effect, a beam or an icon
with the catalog, then adopt what it made:

```rust
create_icon(visible_to: all_players(), position: hill_pos + vector(0, 3, 0), icon: Icon::Flag);
hill_flag = Marker::adopt();
```

A text is created through its handle type's `create`, which takes the
creating action as a closure:

```rust
banner = Hud::create(|| create_hud_text(visible_to: all_players(), header: "Hill"));
```

There is no `adopt()` for texts. At the text cap the game creates nothing
and **keeps the previous Last Text ID** (measured, L1), which names another
feature's live text: a handle that adopted it would destroy that text
later, or a pool would keep it. `create` runs the action only while the
text pool has room (`Text Count` below `TEXT_CAP`), and names the new text
only if `Text Count` rose by exactly one; otherwise the handle is none. It
compares counts, never ids, so it does not depend on whether the game
reuses ids (not measured). The closure must be one action that creates
one text and nothing else: no wait, and no action that can run another
rule at once (Create or Destroy Dummy Bot, Kill, Damage, Heal, Start Rule,
a subroutine call), because the check assumes no other rule creates or
destroys a text between the count read and the check. That rests on rules
not interleaving without a wait (`sched.order-mixed`, **derived**) and on
an action's event running a tick later (T12); it is not measured as such.
`checked_text(make)` is the same check returning the bare id, for code
outside the handle types. It costs 23 elements and two shared temporaries
more than a create followed by a bare `Last Text ID`.

`destroy()` destroys and sets the handle to none, and issues no destroy
for a handle that is already none (whether the game minds a destroy of
Null is not measured, RFC 0001 question 5); `is_none()` says whether it
names nothing. Every handle type implements the `Handle` trait (`none`,
`destroy`, `is_none`, `raw`, `destroy_id`), which is what lets one `Pool`
and one `discard` serve every kind. `discard(h)` destroys a handle given
by value and returns none, for another player's handle, which cannot take
a `&mut` method: `p.aura = discard(p.aura);`.

**`adopt()` takes whatever was created last.** The kind is asserted by the
author, not checked: `Marker::adopt()` after `create_effect` compiles, and
so does a `wait` between the creation and the adoption, during which another
rule may create an entity that the handle then names. Call `adopt()` on
the line after the creating action of its own kind.

## Shape helpers

For the shapes modes repeat, a helper creates the entity and adopts it in
one call, so no wrong kind and no wait can come between:

| Function | What it makes |
|---|---|
| `Fx::effect(to, kind, color, position, radius, reevaluation)` | any effect; `to`, `position` and `radius` are closures |
| `Fx::follow(kind, at, radius, color)` | an effect for everyone that follows `at` (a player or a position); position and radius re-read |
| `Fx::at(kind, position, radius, color)` | an effect for everyone that stays where it is made (nothing re-read) |
| `Fx::beam(kind, from, to, color)` | a beam for everyone; both ends re-read |
| `Marker::over(icon, at, color)` | an icon for everyone, shown off screen; position re-read |

Every argument the game re-reads is a **closure** (`|| event_player()`,
`|| hill_pos`). An inlined function evaluates a plain argument once, at the
call, and in a creating action the compiler then keeps that value in a
variable of its own: the effect would follow the value of the moment it
was made, and cost a variable for ever. A closure is substituted where the
function uses it, so the effect reads the mode's own variable live.

```rust
aura = Fx::follow(Effect::GoodAura, || event_player(), 1, Color::SkyBlue);
hill_flag = Marker::over(Icon::Flag, || hill_pos + vector(0, 3, 0), Color::White);
```

`kind`, `icon` and `reevaluation` are typed `Any`: a catalog option type
(`Effect`, `BeamEffect`, `Icon`, `EffectReevaluation`) cannot be a
parameter's type yet (E0301). Pass the option constant; the compiler
refuses anything else where the catalog wants a constant, and a constant
of another option type (a `BeamEffect` in `Fx::follow`, an `Effect` in
`Marker::over`, an `IconReevaluation` in `Fx::effect`), with E0451, as it
does for a typed argument. The error points at the creating action inside
std, not at the call. `color`, and `radius` of `follow` and `at`, are plain values:
pass constants, because a variable or an expression there costs a
variable per call site (the cost table measures them as variables, below).

A closure that returns a player held in a local from `players_in_slot`
is refused where the catalog wants a position (its type is "Player or
[Player]"); `|| event_player()` and `|| host_player()` are accepted.

At the entity cap the helpers give none, as `adopt()` does.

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
| `pool.holds(owner)` | whether it keeps a handle for `owner` |

One pool holds one kind. In the simulator an owner of `null` is kept as
Null, never released by `release_gone()`; but whether the game appends a
Null to an array at all is not measured (if it did not, the ids and the
owners would no longer line up), so pass a player.

## Budgets

`entities_free(reserve)`, `entities_fit(n, reserve)`, `texts_free(reserve)`
and `texts_fit(n, reserve)` read the game's `Entity Count` and `Text Count`
against `ENTITY_CAP` and `TEXT_CAP` (128 each). They read the game's
counts, not a counter of the library's, because the 128 is shared by
everything the mode and any library create. Effects, beams and icons share
one 128 (measured, pools.ow E2a); texts are a separate 128 (E2b), counted
per text, not per viewer (E1a, E1c). `reserve` keeps slots free for the
mode's own fixed entities; pass `0` for none.

## The server-load throttle

A `Throttle` is one variable: a level, 0 calm, 1 busy, 2 overloaded.
`update(busy, over, gap)` reads `Server Load Average` once and moves the
level with `gap` of hysteresis, so it does not flicker at a threshold;
`observe(reading, busy, over, gap)` does the same for a load the mode gives
(`update` calls it). Rules gate optional work on `load.allows(priority)`
(0 only when calm, 1 unless overloaded, 2 always) or read `load.level()`.
What the mode does at each level is its own rule:

```rust
rule "Slow motion when overloaded" when load.level() == 2 {
    set_slow_motion(70);
    wait_until(load.level() < 2, 99999);
    set_slow_motion(100);
}
```

**No threshold is measured.** The 180 and 240 in the examples are
placeholders; what `Server Load Average` reads in a busy lobby is RFC 0001
in-game question 8. The simulator's server load is a stand-in, so the
throttle's tests drive `observe` with chosen loads.

## Rules you write

These are the glue rules. Each is numbered so the docs, the tests and a
future diagnostic can name it, and each appears verbatim in
[`examples/entity`](../../examples/entity/main.ovr) and in
[`entity-template.ovr`](entity-template.ovr); a test
(`crates/overrust-cli/tests/std_entity.rs`) fails if they differ. Rename
`auras`, `trails`, `reset_requested` and `load` to your own variables, and
add a line per pool you declare.

**E1, on death.** A death destroys nothing in the game (measured, E5b), so
the mode decides what goes. Leave out what should outlive the death (a
death marker, say).

```rust
// E1: death destroys nothing in the game, so the mode decides what goes.
rule "entity: cleanup on died" on died(team: All, player: All) {
    auras.release(event_player());
    trails.release(event_player());
}
```

**E2, on leave.** A `left` rule is a player rule: the compiler keeps a
loop's counters in the event player's own variables, and whether a `left`
rule can still use the leaver's variables is not measured (RFC 0001
in-game question 1, the work packages' question 8). So the `left` rule only raises a flag, and a global rule
sweeps every pool with `release_gone()`, whose counters are then global.

The sweep waits one second because that is when the leaver's absence was
measured: `Entity Exists` of a bot read False one second after it left
(facts paste F5e). A tick after the leave it is not measured; had the sweep
run then and found the leaver still there, it would skip the leaver's
entries, and nothing would sweep them until the next leave. A retry loop
instead of the wait would need to know when to stop, and the sweep cannot
tell whether the leaver had entries at all; any bound would be a wait of
an unmeasured length too. A human player's leave is not measured at all.
Another leave during the wait raises the flag again, and the rule sweeps
once more a second later, so every leaver gets its full second.

```rust
// E2: the `left` rule only raises a flag, and a global rule sweeps the
// pools, so the sweep's loop counters are global variables, not the
// leaver's own (whether a `left` rule can use the leaver's variables is
// not measured).
global sweep: Bool;

rule "entity: cleanup on left" on left(team: All, player: All) {
    sweep = true;
}

rule "entity: sweep the pools" when sweep {
    sweep = false;
    // A bot no longer existed one second after it left (facts paste F5e);
    // sooner is not measured, so the sweep waits that second.
    wait(1);
    auras.release_gone();
    trails.release_gone();
    // Another leave during the wait raised the flag again: sweep again,
    // a second later.
    loop_if_condition_is_true();
}
```

**E3, on reset.** Nothing is destroyed when a round restarts unless the
mode does it. The example keeps everything a player owns in pools, so the
reset is one `clear()` per pool, and the "Aura" rule, whose condition is
`!auras.holds(event_player())`, makes each living player's aura again.
A mode that keeps a per-player handle resets it from E3 too:
`p.aura = discard(p.aura)` for each player `p` (another player's handle
cannot take a `&mut` method, E0337).

```rust
// E3: a reset destroys what the round made, pool by pool.
rule "entity: reset" when reset_requested {
    reset_requested = false;
    auras.clear();
    trails.clear();
}
```

**Not offered: a leaver's own per-player handles.** RFC 0001's E2b
destroys the leaver's `player` handles in a `left` rule. It is left out
until RFC 0001 in-game question 1 says a `left` rule can read the leaver's
variables. What the game itself removes on a leave is only partly
measured (E5d: two of a leaving bot's three entities went, and only the
icon is identified); that a leaver's own effects go too is a derived
reading, not a measurement. An entity that must not outlive its owner
belongs in a pool, which E2 sweeps: that is why the example keeps each
player's aura in the `auras` pool, not in a `player` variable.

**E4, the throttle.** One global loop reads the load twice a second.

```rust
// E4: one global loop moves the throttle. The thresholds (180 and 240,
// with a gap of 20) are placeholders, not measured values: choose your own.
rule "entity: load" {
    loop {
        load.update(180, 240, 20);
        wait(0.5);
    }
}
```

## What it costs

Every function is inlined. The cost of each call (elements, variables,
texts, entities) is in [std-costs.md](../std-costs.md#stdentity), generated
and checked in CI like the rest of std. The glue rules as the example
writes them: E1 48 elements, E2 2 + 49, E3 38, E4 53 (`overrust stats
examples/entity/main.ovr`). `release` and `release_gone` loop over the
pool and use shared temporaries: a few variables that other rules reuse.

The table measures every argument as a variable. With constants, as the
example writes them, the shape helpers cost less and no variable:
`Fx::follow(Effect::GoodAura, || event_player(), 1, Color::SkyBlue)` 6
elements, `Marker::over(Icon::Flag, || spot + vector(0, 3, 0),
Color::White)` 14, `Fx::effect(..)` with constant options 7 (each as an
assignment to a handle, measured with `overrust stats` against the same
program without the call). `load.update(180, 240, 20)` is 50 elements and
two temporaries.

A handle costs nothing while it exists; the game's work is in
re-evaluation, which the creating action's options choose.

## Limits and failure behaviour

| Situation | What happens | What the library does |
|---|---|---|
| The entity pool is full | the game creates nothing and Last Created Entity reads Null (E3c) | `adopt()` gives none; `keep` neither keeps nor destroys it; `entities_fit` lets the mode check first |
| The text pool is full | the game creates nothing and **keeps the previous Last Text ID** (L1, game 2.25.1) | the text handles' `create` does not run the action and gives none; no handle adopts a bare Last Text ID |
| A pool is at its `max` | | `keep` destroys the new entity at once |
| Room is needed now | a freed slot is reusable in the same tick (E3a, E3b) | `recycle_oldest()`, then create |
| A none handle is destroyed | | `destroy()` and `discard` issue no destroy for it (whether the game minds a destroy of Null is not measured, RFC 0001 in-game question 5) |
| A player dies | nothing is destroyed (E5b) | E1 |
| A player leaves | see "Not offered" above | E2 |
| The round resets | nothing, unless the mode does it | E3 |
| A stored id after a destroy | whether a new entity can get a destroyed id is not measured (RFC 0001 in-game question 3) | `destroy`, `release`, `release_gone`, `recycle_oldest` and `clear` forget the id as they destroy it, and `discard` returns none to store in its place |
| Load is high | | the throttle's level; the mode's rules act on it (E4 and its own rules) |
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
  parameter types (E0301), so the helpers type them `Any`; the creating
  action checks the constant's option type when the helper is inlined,
  and names the line inside std.
- `Option<EntityId>` (E0490): handles use none (Null) instead.
- Default argument values: the budget functions take `reserve` explicitly,
  because default parameter values are not documented in the language
  reference yet.
- Loops in a `left` rule use the leaver's variables: hence E2's flag.
