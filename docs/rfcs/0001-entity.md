# RFC 0001: `entity`, typed handles, pools, cleanup and the server-load throttle

- **Status: Implemented as the unstable module `std::entity`, provisional
  API** ([docs](../std/entity.md); merged to `phase3/main` on 2026-12-13,
  `641bd4f8`). Qualified independently in the simulator only: the in-game
  questions below are open, and no outside developer has reviewed it yet.
  The owner chose library architecture (a), explicit glue rules, on
  2026-12-13 ([design note](../design/library-architecture.md), D0.2).
  This RFC is written under option (a), the note's recommendation, and
  says in each section what would change under option (b).
- Opened 2026-12-12, branch `phase3/rfcs` (from `5831ed0`). Milestone M2,
  [phase3.md](../design/phase3.md) D1 Wave A.
- Companion: [RFC 0002 `ui`](0002-ui.md), which uses this RFC's text
  handles.
- Sketch: [sketches/entity/lib.ovr](sketches/entity/lib.ovr), used by
  [sketches/demo/main.ovr](sketches/demo/main.ovr). Every example below
  is in the demo and passes `overrust check` on this branch's compiler
  (`cd docs/rfcs/sketches/demo && overrust check`); the sketch is not a
  library (no simulator test, no in-game sheet). Anything the current
  compiler refuses is marked **needs a language feature**.
- Revised again 2026-12-13 on `phase3/rfcs-2` after Session 2's evidence
  review (`phase3-sim/lib-verify-design.md`, section 0): Last Text ID at
  the text cap is measured; id reuse, `exists()` after a destroy and
  which entities a leaving bot took are not; `keep` no longer destroys
  Null.
- Revised 2026-12-13 after an independent review (leave cleanup and
  question 8, the adopt hazard, what is and is not measured about texts
  at the cap and about a leaving bot, the demo's own cleanup).

## Glossary

- **Glue rule**: a short rule the mode's author writes (copies from the
  library's docs) that calls one library function at the right moment,
  for example on a death. Under option (a) a library has no rules of its
  own, so glue is how it reacts to events.
- **Option (a) / (b)**: the two designs of the
  [library design note](../design/library-architecture.md): (a) the mode
  writes every rule, (b) the compiler generates library rules ("hooks")
  for the mode's variables.
- **Inlined**: an OverRust function is copied into every place that calls
  it, so its cost is paid at each call site; a `#[subroutine]` is not.
- **Slot**: one of the 128 places the game has for entities (effects,
  beams, icons), or one of the separate 128 for texts.
- **E0301, W0608, ...**: OverRust's diagnostics, E for errors (the program
  is refused) and W for warnings; each is listed in
  [diagnostics.md](../diagnostics.md).
- **Principle 3**: the roadmap's rule that each library ships with
  simulator tests, an in-game sheet, a cost table checked in CI, docs with
  examples, and a mode that uses it ([phase3.md](../design/phase3.md)).
- **Question 8**: the open in-game question whether a `left` rule can
  still read the leaving player's variables
  ([phase3-work-packages.md](../design/phase3-work-packages.md)).

## Summary

`entity` gives a mode typed handles for what the game caps (effects,
beams, icons and the four kinds of text), a pool that remembers who owns
each handle so it can be destroyed by owner, budget checks read from the
game's own counts, and a server-load throttle. It declares no variables
and no rules: the mode declares every handle and pool with the library's
types, and writes short, numbered glue rules (death, leave, reset, load)
that call library functions.

## Motivation

**What modes build by hand.** In the survey of 18 licensed OverPy projects
(about 14 lineages, [real-world-usage.md](../research/phase3/real-world-usage.md)),
15 keep entity handles in variables and 11 keep them in arrays; their
entity code runs to 250–550 lines (upper bound). `create_effect`,
`last_created_entity` and `play_effect` appear in 15 projects,
`destroy_effect` in 14, beams in 10, icons in 8. Server load is read in 11
projects, and five share one 17-line guard that drops the game into slow
motion when the load is high. std has nothing for any of this
([std-and-packages.md](../research/phase3/std-and-packages.md), section 1).

**What the koth port hit.** F4 of the
[friction log](../research/phase3/koth-port-friction.md): koth destroys
and re-creates its ring and flag icon when the hill moves, so it needs the
handle and its own reevaluation option; `Circle::show` returns nothing and
fixes the option, so the port kept the hand-written `create_effect` and
saved nothing. The port keeps the handles in `global hill_effect: Any`
and `global hill_icon: Any`, untyped, so nothing stops it destroying the
icon with `destroy_effect`.

**What the game does (measured 2026-12-12, game 2.26.0.0,** the sitting's
pools paste, rows E1–E5; durable evidence
`sitting-2026-12-12/NOTES.md`, section 3):

| Fact | Row | What it means for `entity` |
|---|---|---|
| Effects, icons and beams share **one** pool of 128 slots | E2a | one budget for all three kinds, whoever creates them: the mode, `ui`'s bars do not count here, but every effect does |
| Texts are a **separate** pool of 128 | E2b | `entity`'s budget never counts texts; `ui` owns the text budget |
| A freed slot is reusable **in the same tick** | E3a, E3b | "destroy the oldest, create the new one" works in one tick. **Whether the new entity can get the destroyed one's id is not measured**: E3a/b compared the new id with Null, not with the destroyed id (in-game question 3) |
| Creating at the entity cap sets Last Created Entity to **Null** | E3c (and N4–N6: 129 id changes in 200 creations, one of them to Null) | a handle adopted at the cap is none; the library must test for it |
| Creating at the **text** cap **keeps the previous Last Text ID** | limits check L1, 2026-12-01, game 2.25.1: 128 id changes in 200 creations; one run, the simulator models it | a text handle adopted at the cap names **another text**, and its `destroy()` removes that text. Text creation must check the count first: the `ui` functions do (RFC 0002) |
| After `Destroy Effect`, `Entity Exists` of the effect still reads **True** a second later | nulls U14, 2026-12-09 | `exists()` does not mean "alive"; `is_none()` (set by `destroy()`) is the handle's own answer. For icons and beams after a destroy it is unmeasured |
| A dummy bot's **death** and **respawn** destroy nothing | E5b, E5c | cleanup on death is the mode's choice, not the game's |
| When a dummy bot **leaves**, two of its three entities went, and only the icon is identified. The count was +3 while it was in and +1 after the leave: **two** slots freed (measured). `Entity Exists` read 1, 0, 1 (its own effect, its icon, a global effect made for it); the icon's 0 is measured, but the effect's 1 carries no information, since a destroyed effect also reads True (U14). Two readings fit: (a) its own effect and its icon went, the global one stayed; (b) its icon and the global one went, its own stayed | E5d | **derived**: (a) is the simpler reading and is what `phase3/sim-evidence` encodes; (b) was not excluded then. **Measured 2026-12-13** (facts paste P4, a dummy bot): (a). The leaver's own effect, icon, beam and texts go, those of global rules stay |
| Last Created Entity and Last Text ID carry across subroutine calls (three levels) | outline paste, G8c and G9 | a creating `#[subroutine]` can return its handle through `last_created_entity()` in the caller |

The simulator's `entity.cap` row (one shared 128) is now confirmed; its
model of a leaving bot (all three entities kept) is not (the icon goes,
and the count says one more went).
Before this sitting, phase3.md D0.4 and the design note called the shared
pool untested; that is answered.

## Guide-level explanation

### Handles

A handle is a struct of one field, so it costs one variable where the
mode declares it, like the raw id it replaces, and it names its kind:

| Type | Kind | Destroyed with |
|---|---|---|
| `Fx` | effect or beam | `Destroy Effect` |
| `Marker` | icon | `Destroy Icon` |
| `Hud` | HUD text | `Destroy HUD Text` |
| `WorldText` | in-world text | `Destroy In-World Text` |
| `HudBar` | progress bar HUD text | `Destroy Progress Bar HUD Text` |
| `WorldBar` | progress bar in-world text | `Destroy Progress Bar In-World Text` |

An undeclared handle is none (Null), as is one adopted at the cap.

Create with the catalog (every argument by name, with the game's
defaults), then adopt what it made:

```rust
use entity::{Fx, Marker, Handle};

global hill_pos: Vector;
global hill_ring: Fx;
global hill_flag: Marker;

fn place_hill(at: Vector) {
    hill_ring.destroy();
    hill_flag.destroy();
    hill_pos = at;
    create_effect(
        visible_to: all_players(),
        type: Effect::Ring,
        color: Color::White,
        position: hill_pos,
        radius: HILL_RADIUS,
        reevaluation: EffectReevaluation::VisibleToPositionRadiusAndColor,
    );
    hill_ring = Fx::adopt();
    hill_flag = Marker::over(Icon::Flag, || hill_pos + vector(0, 3, 0), Color::White);
}
```

`destroy()` destroys and sets the handle to none, so calling it twice, or
on a handle never set, issues a destroy of Null (whether the game minds a
destroy of Null or of a dead id is in-game question 5, below).

**At the text cap, `adopt()` is wrong, not none.** A refused entity sets
Last Created Entity to Null, so `Fx::adopt()` at the cap gives none. A
refused **text** leaves Last Text ID at the previous text (measured, L1),
so `Hud::adopt()` at the text cap names someone else's text, and a later
`destroy()` removes it. Create texts through `ui` (each function checks
the count first and returns none when full), or guard a catalog call by
hand (abridged, so not in the demo; the full form was probed: 22 elements,
against 13 unguarded):

```rust
h = Hud::none();
if ui::texts_fit(1) {
    create_hud_text(..);
    h = Hud::adopt();
}
```

*As implemented* (std::entity, after the 2026-12-13 review): the text
handles have no `adopt()`. `Hud::create(|| create_hud_text(..))` runs the
action and names the new text only if `Text Count` rose by one (until
2026-12-26 it also ran it only below 128), so neither the cap nor id reuse can hand it
another text; see docs/std/entity.md, "Handles".

**The adopt hazard.** The handle's kind is *asserted* by the author, not
checked. `adopt()` reads whatever `Last Created Entity` (or `Last Text
ID`) holds when it runs. All of these compile with no diagnostic (checked
on this branch):

- `Marker::adopt()` straight after `create_effect` (an effect typed as an
  icon, later destroyed with `Destroy Icon`);
- `Fx::adopt()` straight after `create_hud_text` (Last Created Entity is
  not the text: it is whatever entity was created before);
- `create_effect(..)`, then `wait(1)`, then `Fx::adopt()`: during the
  wait another rule may create an entity, and the handle then names that
  one, so this rule's later `destroy()` removes another rule's effect.

Proposed **lint**: `X::adopt()` must follow a creating action of the
matching kind in the same rule, with no `wait` and no subroutine call in
between; otherwise a warning naming the action it would adopt.

**The alternative that removes the hazard**: create and adopt in one call,
so no wrong kind and no wait can come between. The sketch has one,
`Fx::effect(to, kind, color, position, radius, reevaluation)`:

```rust
global spark: Fx;

rule "Spark (create and adopt in one call)" when is_button_held(host_player(), Button::PrimaryFire) {
    spark.destroy();
    spark = Fx::effect(
        || all_players(),
        Effect::Sparkles,
        Color::Yellow,
        || hill_pos,
        || 2,
        EffectReevaluation::VisibleToPositionAndRadius,
    );
}
```

Fairly compared:

| | Catalog call + `adopt()` | `Fx::effect(..)` and the like |
|---|---|---|
| Wrong kind, wait in between | possible, silent (lint proposed) | impossible |
| Arguments | the catalog's names and defaults; plain values | every re-read argument must be written as a closure (`\|\| 2`), and `kind` and `reevaluation` are untyped `Any` (E0301) |
| Defaults | all of the game's | none for closures (E0450 at the call) |
| Library surface | one `adopt()` per handle type | one function per creating action (seven), to keep in step with the catalog |
| Cost | 7 elements | 7 elements (measured, the same effect and options) |

The draft offers both; which one the docs lead with is a design partner
question. The `ui` functions of RFC 0002 are all of the second kind.

### Shape helpers and live arguments

For the shapes modes repeat (an effect that follows a player, a beam
between two things, an icon over something), `entity` has helpers. Every
argument the game keeps re-reading is a **closure**: `|| event_player()`,
`|| hill_pos`. That is not style. An inlined function evaluates a plain
argument once, at the call; in a creating action the compiler then keeps
that value in a variable of its own, so the effect would follow the
value of the moment it was made, and cost a variable for ever. A closure
is substituted where the function uses it, so the effect reads the
mode's own variable, live, at no cost. (That holds when the closure
reads a global or player variable; a closure over a rule's `let` keeps the
local in a variable of its own, checked.) Checked: `Fx::at` with a plain
`position: Vector` cost 9 elements and **1 global variable**; with
`position: fn() -> Vector` it costs 7 and none.

```rust
player aura: Fx;
player tether: Fx;

rule "Aura" on each_player(team: All, player: All) when event_player().is_alive() && aura.is_none() {
    aura = Fx::follow(Effect::GoodAura, || event_player(), 1, Color::SkyBlue);
    // Created at the cap, it is none and the condition stays true: try
    // again in a second (an Ongoing rule does not restart on its own).
    wait(1);
    loop_if_condition_is_true();
}

rule "Tether" on each_player(team: All, player: All) when event_player().is_alive() && tether.is_none() {
    tether = Fx::beam(BeamEffect::GoodBeam, || event_player(), || hill_pos, Color::Yellow);
    wait(1);
    loop_if_condition_is_true();
}
```

### Pools

A `Pool<H>` keeps handles of one kind with their owners (Null for none),
up to a limit the mode gives, so a feature cannot eat the shared 128:

```rust
use entity::{Fx, Pool, entities_free};

const TRAIL_MAX: Number = 48;
const ENTITY_RESERVE: Number = 16;
global trails: Pool<Fx> = Pool::empty();

// The pool is shared on purpose; W0608 is about values a rule expects to keep.
#[allow(W0608)]
rule "Trail" on each_player(team: All, player: All) when event_player().is_alive() && load.allows(0) {
    if entities_free(ENTITY_RESERVE) > 0 {
        create_effect(
            visible_to: all_players(),
            type: Effect::Sphere,
            color: Color::Red,
            position: event_player().position(),
            radius: 0.5,
            reevaluation: EffectReevaluation::None,
        );
        trails.keep(Fx::adopt(), event_player(), TRAIL_MAX);
    }
    wait(0.5);
    loop_if_condition_is_true();
}
```

`keep` stores the handle if it names something and the pool is under
its limit; otherwise it destroys it at once, so a handle never leaks
from a full pool.

### The rules you write (glue)

Under option (a) the library has no rules. A mode that uses handles
writes some of these, each calling library functions. They are numbered
so the library's docs, tests and a future lint can name them.

```rust
// E1: death destroys nothing in the game, so the mode decides what goes.
// After "Kill removes the victim's tether" (below) the tether is already
// none, so this destroys Null: harmless (in-game question 5).
rule "entity: cleanup on died" on died(team: All, player: All) {
    aura.destroy();
    tether.destroy();
    trails.release(event_player());
}

// E2: in a `left` rule the leaver's player variables read 0 and writes to
// them are lost. This rule only raises a flag, and a global rule sweeps
// the pool once the leaver is known to be gone.
global sweep: Bool;

rule "entity: cleanup on left" on left(team: All, player: All) {
    sweep = true;
}

rule "entity: sweep the pool" when sweep {
    sweep = false;
    // Whether the leaver still exists during its own `left` tick is
    // in-game question 2, and a tick later is not measured either: one
    // second later it did not (facts paste F5e), so wait that second.
    wait(1);
    trails.release_gone();
    // Another leave during the wait set the flag again: sweep again.
    loop_if_condition_is_true();
}

// E2b: WITHDRAWN 2026-12-13. The leaver's handles read 0 here (in-game
// question 1), so this destroys nothing: keep such handles in pools.
rule "entity: leaver's handles" on left(team: All, player: All) {
    aura.destroy();
    tether.destroy();
}

// E3: a reset destroys what the round made: the pool and every player's
// handles (another player's handle is dropped by value, then reset).
rule "Round reset" when is_button_held(host_player(), Button::Ultimate) {
    trails.clear();
    for p in all_players() {
        drop(p.aura);
        p.aura = Fx::none();
        drop(p.tether);
        p.tether = Fx::none();
    }
}

// E4: the throttle's one loop.
rule "entity: load" {
    loop {
        load.update(180, 240, 20);
        wait(0.5);
    }
}
```

E2 uses `release_gone`, which destroys the entries of every owner that no
longer exists (`Entity Exists` of a player who has left is False: facts
paste F5e, 2026-12-12, read one second after the bot left; sooner is not
measured, hence E2's one-second wait). The function reads no player variable of the
leaver, **but where it runs matters**: written directly in the `left`
rule (the first draft of this RFC), it compiles to a loop whose counters
are the event player's own variables (`For Player Variable(Event Player,
_tmp1, ..)`, `Event Player._tmp0`), so it depends on question 8 as much
as reading `aura` does. Run from a global rule, as above, its counters
are globals (checked in the compiled demo). Making player-event rules
such as `left` use global temporaries was a compiler work item (below),
built on 2026-12-13 after question 8 came back no.

A per-player handle (`player aura: Fx`, E2b) can be destroyed on leave
only if question 8 came back yes. It came back no (2026-12-13): an
entity that must not outlive its owner belongs in a pool.

Another player's handle (a victim's) cannot take a `&mut` method (E0337:
`&mut self` needs a variable of this rule), so it is dropped by value and
reset:

```rust
rule "Kill removes the victim's tether" on final_blow(team: All, player: All) {
    drop(victim().tether);
    victim().tether = Fx::none();
}
```

### The server-load throttle

```rust
use entity::Throttle;
global load: Throttle = Throttle::calm();

rule "Slow motion when overloaded" when load.level() == 2 {
    set_slow_motion(70);
    wait_until(load.level() < 2, 99999);
    set_slow_motion(100);
}
```

`update(busy, over, gap)` reads `Server Load Average` once and moves a
level: 0 calm, 1 busy, 2 overloaded, with `gap` of hysteresis so the
level does not flicker at a threshold. Rules gate optional work on
`load.allows(priority)` in their conditions (a variable read, checked
only when the level changes). What the mode does at each level (slow
motion, fewer effects, longer waits) is its own rule: the five projects
that share the guard do different things there.

## Reference-level design

### Types

```rust
pub const ENTITY_CAP: Number = 128;   // effects, beams and icons together

pub trait Handle {
    fn destroy(&mut self);            // destroy, then none
    fn is_none(&self) -> Bool;        // never set, destroyed, or adopted at the cap
    fn raw(&self) -> Any;             // the bare id, for a pool
    fn destroy_id(id: Any);           // destroy a bare id of this kind
}

pub struct Fx { id: EntityId }        // effect or beam
pub struct Marker { id: EntityId }    // icon
pub struct Hud { id: TextId }
pub struct WorldText { id: TextId }
pub struct HudBar { id: TextId }
pub struct WorldBar { id: TextId }

pub struct Pool<H> { ids: Array<Any>, owners: Array<Player> }
pub struct Throttle { level: Number }
```

`Fx` and `Marker` also have `exists()` (`Entity Exists`), which is **not
"alive"**: a destroyed effect reads True (nulls U14). To know whether a
handle still holds something, use `is_none()`: `destroy()` sets the handle
to none, so a handle the mode destroyed through the library is none, and
one the game removed (an icon on a leave) is the only case `exists()`
detects (False, E5d). There is no such value for texts. `exists()` may be
dropped from the library if partners do not need that one case. Every handle has `none()` and `adopt()`
(`Last Created Entity` or `Last Text ID`).

`Pool<H>` keeps bare ids, not an `Array<H>`: a struct cannot hold an array
of structs (E0335), so the kind lives in the type parameter and the trait's
`destroy_id` destroys an id of that kind. One pool holds one kind; an
icon and the effect beside it are two pools, or two handles.

### Functions

| Function | What it does |
|---|---|
| `Fx::effect(to, kind, color, position, radius, reevaluation) -> Fx` | create and adopt in one call (the alternative to `adopt()`); `to`, `position`, `radius` are closures |
| `Fx::follow(kind, at: fn() -> Any, radius, color) -> Fx` | effect for everyone, position and radius re-read |
| `Fx::at(kind, position: fn() -> Vector, radius, color) -> Fx` | effect for everyone, read once (`None`) |
| `Fx::beam(kind, from: fn() -> Any, to: fn() -> Any, color) -> Fx` | beam for everyone, both ends re-read |
| `Marker::over(icon, at: fn() -> Any, color) -> Marker` | icon for everyone, shown off screen, position re-read |
| `X::adopt()`, `X::none()`, `x.destroy()`, `x.is_none()`, `x.exists()` | as above; `exists()` is `Entity Exists`, not "alive" (U14) |
| `drop(h)` | destroy a handle given by value (another player's) |
| `pool.keep(h, owner, max)` | keep; destroy at once if the pool is full; do nothing if `h` is none (no destroy of Null) |
| `pool.release(owner)` | destroy and forget `owner`'s |
| `pool.release_gone()` | destroy and forget those of players no longer in the game |
| `pool.recycle_oldest()` | destroy the oldest, to make room in the same tick (E3a) |
| `pool.clear()`, `pool.len()` | |
| `entities_free(reserve = 0)`, `entities_fit(n, reserve = 0)` | `128 − reserve − Entity Count`, and whether `n` more fit |
| `Throttle::calm()`, `t.update(busy, over, gap)`, `t.level()`, `t.is_calm()`, `t.allows(priority)` | |

`kind` and `icon` are typed `Any`: a catalog option enum (`Effect`,
`BeamEffect`, `Icon`, `HudLocation`, `EffectReevaluation`) cannot be a
parameter's type today (E0301, "unknown type"). They are passed as
constants and substituted, so they cost nothing, but nothing checks that
a `BeamEffect` is not passed where an `Effect` belongs. **Needs a language
feature** to be typed (catalog enums as parameter types).

### State the mode declares

Everything. One variable per handle (global or player), two per pool
(ids, owners), one per throttle. Under option (a) a library that needs no
variables of its own has nothing for `overrust tree` to report: the
sketch's demo shows `entity 0 elements, 0 rules, 0 global and 0 player
variables`, and the mode's 16 globals and 6 player variables are its own.

### Budgets

Budgets read the game's counts (`Entity Count`, `Text Count`) rather than
a counter of the library's: the 128 is shared by everything the mode and
every library create, so the only count that is right is the game's.
This removes one reason the design note gave for library-owned state
("one owner of the count is safer than many"): the game is that owner.
A pool's own limit (`max`) is a constant the mode passes, so it costs no
variable. The reserve keeps slots for the mode's own fixed entities (a
hill ring, flags).

## Resource accounting

Measured on the sketch as `docs/std-costs.md` measures std: a probe
program with one call against the same program without it, default
options, receivers and arguments in variables. Unlike std-costs, a call
that gives a value is measured as a whole assignment (`f = Fx::adopt()`),
not as an operand. **Variables** are slots the call adds; the pool's are
shared temporaries other rules reuse, not new state. **Text slots** and
**entity slots** are the two pools, counted apart (std-costs today
counts both as "Entities"; the library's table should split them).

| Operation | Elements | Variables | Text slots | Entity slots |
|---|---:|---:|---:|---:|
| `f = Fx::none()` / `Fx::adopt()` | 1 | 0 | 0 | 0 |
| `create_effect(...)` + `Fx::adopt()` (catalog, by name) | 7 | 0 | 0 | 1 |
| `Fx::effect(..)`, the same effect | 7 | 0 | 0 | 1 |
| `Fx::follow(.., \|\| event_player(), ..)` | 6 | 0 | 0 | 1 |
| `Fx::at(.., \|\| v, ..)` (closure) | 7 | 0 | 0 | 1 |
| `Fx::at` with a plain `Vector` parameter (rejected design) | 9 | **1** | 0 | 1 |
| `Fx::beam(.., \|\| event_player(), \|\| v, ..)` | 6 | 0 | 0 | 1 |
| `Marker::over(.., \|\| v + vector(0, 3, 0), ..)` | 14 | 0 | 0 | 1 |
| `x.destroy()` (any kind) | 3 | 0 | −1 or 0 | −1 or 0 |
| `x.is_none()` / `x.exists()` | 5 / 3 | 0 | 0 | 0 |
| `drop(victim().h)` and reset | 4 | 0 | | |
| `pool.keep(Fx::adopt(), who, 48)` (guarded: no destroy of Null) | 22 | 1 (shared) | 0 | 0 |
| `pool.release(who)` | 37 | 3 (shared) | | −n |
| `pool.release_gone()` | 42 | 2 (shared) | | −n |
| `pool.recycle_oldest()` | 14 | 0 | | −1 |
| `pool.clear()` | 13 | 0 | | −n |
| `pool.len()` / `entities_free(16)` | 3 / 4 | 0 | 0 | 0 |
| `t.update(180, 240, 20)` | 47 | 1 (shared) | 0 | 0 |
| `t.allows(1)` | 6 | 0 | 0 | 0 |

The pool's figures count the shared temporaries a probe adds; `update`'s
was 0 in the probe only because the probe's baseline already had one. The
whole demo (both libraries, 18 rules) is 758 elements (667 before the
`ui` functions checked the text count, below and in RFC 0002), 20 global and 10
player variables; of the globals, 3 are shared temporaries and 1 a hoisted
temporary, and the 4 player ones are shared temporaries. The glue rules
as the demo writes them: E1 52 elements, E2 2 + 49 (the flag and the
sweep), E2b 9, E3 44, E4 53.

**Server work.** A handle costs nothing while it exists; the game's work
is in re-evaluation. `follow`, `beam` and `over` choose the reevaluation
that re-reads position (and radius), which is what moving things need
and no more; `at` re-reads nothing. A condition on `aura.is_none()` reads
a variable, and *in the cost model* (`overrust cost`'s default
on-change-strict model) it is checked only when that variable changes;
that model is supported by the v0.9 load sitting but is still a model, as
is `overrust cost`'s timing of re-evaluation (the simulator's
`entity.reevaluation` assumption). `load.allows(n)` likewise.
`release` and `release_gone` loop over the pool (Filtered/Index work
per entry) and run on deaths and leaves, not per tick. The throttle reads
`Server Load Average` twice a second in one rule.

**Heavy actions.** Creating or destroying an entity is one of the actions
W0654 counts ("more than 20 heavy actions in one tick by one run of one
rule"). `clear()` on a pool of 48 destroys 48 in one tick. Whether
`clear` should pace itself (a `wait(0.016)` every 20) is a partner
question, below.

**Rule size.** All of `entity` is inlined (closure parameters forbid
`#[subroutine]`, E0534, and generic functions cannot be subroutines,
E0544). The game's limit is about 98 KB per rule as Script Diagnostics
measures it (2026-12-12: the outline paste's largest rule was 72 KB
against an estimate of 29 KB, 2.5×; the debug paste reached 82 KB, 84%
of the limit). `entity`'s calls are small (at most 47 elements), so a rule
reaches the limit through many calls, not one: a setup rule placing
dozens of markers is the case to watch. W0503 (on `phase3/rule-size`, not
yet merged here) will warn about it.

## Limits and failure behaviour

| Situation | What happens | What the library does |
|---|---|---|
| The entity pool is full | the game creates nothing and sets Last Created Entity to Null (E3c) | `adopt()` gives none; `keep` neither stores nor destroys it; `is_none()` is how the mode notices. `entities_fit(n)` lets it check first |
| The text pool is full | the game creates nothing and **keeps the previous Last Text ID** (L1) | a bare `Hud::adopt()` would name another text. The `ui` functions check `Text Count < 128` first and return none; a hand-written catalog call must do the same (`if ui::texts_fit(1) { ..; h = Hud::adopt(); }`, 22 elements against 13 unguarded) |
| A pool is at its own `max` | | `keep` destroys the new entity at once (it used a slot for less than a tick) |
| Room is needed now | a slot freed is reusable in the same tick (E3a) | `recycle_oldest()` then create |
| A Null handle | | `destroy()` on none issued the destroy of Null in this draft (harmless, in-game question 5; the built library issues none) and stays none. The demo does this: a final blow drops the victim's tether, then E1 destroys it again. `keep` does **not** (it skips a none handle, at no extra cost: 22 elements against 23) |
| A player dies | nothing is destroyed (E5b) | E1, if the mode wants it |
| A player respawns | nothing is destroyed or re-run (E5c) | the `is_none()` conditions in the examples re-create only what E1 destroyed |
| A player leaves | what its own rules made goes, what global rules made stays (facts paste P4, a dummy bot) | E2 sweep with `release_gone()`; not E2b (question 8: no); a handle may be dead already, and its destroy is harmless (question 5) |
| The round resets | nothing, unless the mode does it | E3: `clear()` per pool, and `drop` + reset for every player's handles |
| A stored id after destroy | **unknown** whether a new entity can take a destroyed one's id (in-game question 3) | `destroy()` and the pool's `release`/`clear`/`recycle_oldest` drop the id as they destroy, so the library itself keeps no stale id. What is exposed: a copy the mode keeps elsewhere, a `drop(victim().h)` without the reset, and an id the **game** removed (a leaver's icon), which stays in its handle or pool: if ids are reused, that handle's later `destroy()` could remove a new entity. Until question 3 is answered the docs say: reset a handle when you drop it, and treat E2b's destroys as relying on no reuse |
| Many creations in one tick | W0654 at more than 20 | pacing is the mode's (question for partners) |
| Load is high | | the throttle's level; the mode's rules act on it |
| Adopted at the cap (an aura) | the handle is none | the demo's Aura rule retries every second (`wait(1); loop_if_condition_is_true();`); without that, an Ongoing rule whose condition stays true never runs again |
| `adopt()` of the wrong kind, or after a wait | compiles silently; names another entity | the lint proposed above; `Fx::effect` avoids it |

Re-evaluation and server load: see Resource accounting. The library
never picks "re-evaluate everything" options; a mode that needs another
option uses the catalog call and `adopt()`.

## Under option (b), hooks

If the owner chose hooks (a library rule over a type the mode registers,
which no compiler accepts today; **needs a language feature**):

- E1 and E2 would move into the library, for example a method marked to
  run on `died` for every player variable of type `Fx`, and on `left` for
  every global `Pool`. The mode would write only E3 (a reset is the mode's
  own event) and E4's reaction (slow motion is a choice, not a rule the
  library can know).
- The functions and costs would be the same: a hook calls the same
  `destroy`/`release_gone` the glue calls, so the hooks would add one
  generated rule per registered variable and event (an aura and a tether
  are two `died` rules, or one if the compiler merges them).
- A mode could no longer keep an aura through death without opting out,
  so hooks would need an opt-out per variable: the death rule (E1) is the
  one where modes differ (some keep auras on corpses, some remove them).
- What hooks would not fix: the leave case still depends on question 8
  (a hook on `left` reads the leaver's variables exactly as E2b does, and
  its loop counters would be the leaver's too unless the compiler gives
  `left` rules global temporaries).

Under (a), the design note's proposed lint covers the forgettable part:
a mode that declares a `Pool` and has no `died` or `left` rule calling
`release`/`release_gone` on it gets a warning.

## Alternatives considered

1. **Raw `EntityId`/`TextId` only** (the language's typed handles, no
   library type). Free, and the language already refuses a text id where
   an entity is destroyed; but `EntityId` does not tell an icon from an
   effect, and there is no pool, owner or budget. The structs cost the
   same one variable.
2. **One `Handle` type with a kind field.** Two variables per handle
   (id and kind) and a branch at every destroy; rejected for cost.
3. **A pool that owns its storage** (a package with its own globals, or
   option (c)). It would fix pool sizes for every mode, against 128
   variable slots the mode also spends, and gives no advantage now that
   the budget reads the game's counts.
4. **Value parameters for positions** (`Fx::at(kind, position: Vector,
   ..)`). Measured: a variable per call site and a frozen position. A
   closure over a global or player variable costs nothing and stays live.
5. **`Option<Fx>` for "maybe none".** `Option` admits only `Player`
   (E0490 for `Option<EntityId>`); `is_none()` on a Null id is the same at
   run time. G2 may make `Option<EntityId>` possible; `Fx` would then not
   need `none()`.
6. **A per-player registry of handles instead of `release_gone`.**
   Needed only if both question 8 is no *and* `Entity Exists` of a leaver
   turns out unreliable; held in reserve.
7. **Create-and-adopt functions only** (`Fx::effect` and one per creating
   action) and no `adopt()`. Removes the adopt hazard; costs the catalog's
   defaults and typed options, and every re-read argument becomes a
   closure. Presented beside `adopt()` above; partners decide.

## Unresolved questions

The in-game questions are listed together at the end of this RFC.

Design:

1. Names: `Fx`, `Marker` and the text names avoid the catalog's `Effect`
   and `Icon` (a struct named `Effect` compiles beside `Effect::Ring`,
   checked, but reads badly).
2. Does `entity` own the text handle types (as drafted, so one `Handle`
   trait and one `Pool` cover both pools) or does `ui`?
3. Should `keep` return whether it kept? Calling a value-returning
   function as a statement warns W0102 ("unused value") although this one
   has effects; returning nothing avoids that warning in every use.
4. W0608 warns "possible" on a shared pool read in a looping per-player
   rule. `#[allow(W0608)]` on the rule silences it (the demo's Trail rule
   does); should the library's docs tell authors to write it, or should
   pools be marked shared once, where they are declared?
5. Catalog + `adopt()`, or create-and-adopt functions (`Fx::effect`), or
   both? Which do the docs lead with?

## Principle 3 checklist

| Item | Status |
|---|---|
| Simulator tests | written on `phase3/lib-entity` as `std::entity` (unstable): `crates/overrust-compiler/std/tests/entity.ovr` (one or more per function) and `crates/overrust-cli/tests/std_entity.rs` (E1–E4 in the example mode). Originally planned: one test per function, and one per glue rule E1–E4 using exactly the snippet the docs show (design note's added item); the simulator's leave model must first learn what E5d settles (in-game question 4) |
| In-game sheet | not written (so Principle 3 is not met yet; docs/std/entity.md says so). Rows: the in-game questions below; a pool filled to 128 across three kinds through the library; `recycle_oldest` at the cap; `release_gone` after a bot leaves |
| Per-function cost table, checked in CI | `docs/std-costs.md`, section `std::entity` (generated, checked in CI), with separate Texts and Entities columns: the slots a call creates. A destroy shows 0 there; it frees one slot at run time, which the table does not count. The figures above are from the sketch by hand |
| Documentation with examples | `docs/std/entity.md` ("Rules you write": E1–E4; E2b is not offered until in-game question 1); this RFC's guide section; the library page gets "Rules you write" (E1–E4) |
| A mode that uses it | E1 flagship (phase3.md); the koth port's ring and flag (F4) are the first use |
| Every glue rule in the example mode and in a simulator test | E1–E4 in `examples/entity` and `docs/std/entity-template.ovr`, kept identical to the docs by a test, and simulated; E2b is left out |

## What needs language or compiler work

| Need | Today | Proposed |
|---|---|---|
| Catalog option enums as parameter types (`Effect`, `Icon`, `HudLocation`, reevaluation options) | E0301; the sketch uses `Any` | a G item: accept them as types |
| `Option<EntityId>` / `Option<TextId>` | E0490 | G2, if partners want it; not needed |
| A value parameter used in a re-evaluated argument is frozen and takes a variable, silently | no diagnostic | a warning naming the parameter and suggesting a closure |
| An argument the chosen reevaluation never re-reads (`None`) still gets its own variable | measured on `Fx::at` | a compiler improvement: such an argument may be a temporary |
| Missing glue rule | silent | the design note's lint |
| W0608 on shared pools | "possible" warning; `#[allow(W0608)]` on the rule silences it | nothing needed; perhaps a way to mark a pool shared where it is declared |
| Rules on player events (`left` above all) keep loop counters and temporaries in the event player's variables | `release_gone` in a `left` rule uses `Event Player._tmp0..2` | **built** (2026-12-13): the leaver's variables read 0 in a `left` rule and writes to them are lost (facts pastes P8, P9), so a `left` rule and the subroutines it runs keep theirs in global variables; W0112 and W0113 warn of what remains. Other player rules are unchanged |
| `adopt()` after a creating action of another kind, or after a wait or a call | compiles silently | a lint: adopt must follow a creating action of the matching kind with no wait or call between |
| Default values for closure parameters | accepted at the declaration, E0450 at the call that leaves them out | would let `Fx::effect` take the catalog's defaults |
| Default parameter values (`reserve: Number = 0`) | accepted and working, **not documented** in `docs/language.md` | document and test them before a library relies on them |
| Field privacy: handles and pools are opaque only by convention | `Fx { id: x }`, `pool.ids.push(..)` and `pool.owners.push(..)` compile from user code with no diagnostic, though the fields are not `pub` (qualification finding 1) | a language item: enforce field privacy outside the declaring module (struct literals, field reads and writes); until then the docs' limits table says "by convention" |
| W0108 "unused variable" for a handle that is only destroyed | `let h = Fx { id: x }; h.destroy();` warns W0108 for `h`, yet `Destroy Effect` is emitted (qualification finding 6) | a compiler fix: a `&mut self` method call is a use; not fixed on the library branch |

## Design partner questions

1. Do you keep effects on a player when they die (auras on corpses,
   death markers), or remove everything? Should E1 be one call
   (`release` everything of the dying player) or per handle as drafted?
2. Is "create with the catalog, then `adopt()`" clear enough, or do you
   want a helper per shape? Which shapes do you make most?
3. Would you rather pass a plain value and accept a variable per call
   (simpler to read), or write `|| x` (live, and free when `x` is a
   global or player variable)? Do you understand
   why the closure is there from the docs alone?
4. Pools: do you pool by owner, by kind or by feature? Is one kind per
   pool a problem (an icon with its ring)?
5. What does your server-load guard do when it trips: slow motion, fewer
   effects, longer waits, something else? Which load value and
   thresholds do you use, and did you measure them?
6. Is a `clear()` that destroys more than 20 in one tick a problem you
   have seen (a crash or a stall on reset)? Should the library pace it?
7. Names: `Fx`, `Marker`, `Hud`, `WorldText`, `HudBar`, `WorldBar`?
8. The glue rules (E1, E2 as a flag plus a sweep, E2b, E3, E4): would
   you forget one? Would a compiler warning for a missing one be enough,
   or do you want the library to add them (option (b))?
9. **The adopt hazard.** `adopt()` takes whatever the game created last.
   After a `wait`, that can be another rule's entity, and your later
   `destroy()` removes theirs. Have you had this bug in your own modes?
   Would you rather lose the catalog's named defaults and use
   create-and-adopt functions (`Fx::effect(..)`), or keep `adopt()` with a
   compiler warning for the risky cases?

## In-game questions (for the next sitting's sheet)

1. **Answered 2026-12-13** (game 2.26.0.0, dummy bots): **no**. They read 0, by `Event Player`
   or a stored reference, and writes are lost (facts pastes P4 V6, P8 and
   P9, each with a read-back control). E2b is withdrawn.
   **Question 8** of the work packages: in a `left` rule, can the
   leaver's player variables be read, and destroyed through? Decides E2b
   and whether any per-player handle can be cleaned on leave.
2. During the `left` rule itself, is `Entity Exists(Event Player)`
   already False, and is the event player equal to a stored reference to
   that player? (The E2 sweep waits a tick to be safe.)
3. **Id reuse**: after `Destroy Effect` (and `Destroy Icon`), can the
   next creation get the destroyed id? Compare the new id with the stored
   one (ids read as numbers, nulls U3), at the cap and below it. Decides
   whether a stale handle can ever name a new entity.
4. **Answered 2026-12-13** (game 2.26.0.0, dummy bots): reading (a). What the leaver's own rules
   made goes, what a global rule made stays (facts paste P4). Not yet with
   a human player.
   **E5d, the leaving bot**: which two entities went? Separate readings
   (a) and (b) by counts alone, without `Entity Exists` (which reads True
   for a destroyed effect): leave with only the bot's own effect, then
   with only a global one made for it. Repeat with a human player.
   `entities_free` relies on `Entity Count`.
5. **Answered 2026-12-13** (game 2.26.0.0, dummy bots): **harmless**, each a no-op (facts paste
   P3), but a literal `Null` in any of the four text destroys fails the
   import, so the compiler drops such an action. The question: is
   `Destroy Effect`/`Destroy Icon` of **Null**, of an **already
   destroyed** id, and of an icon the game removed on leave harmless? What
   does `Destroy Effect` do to an icon id?
6. **Answered 2026-12-13** (game 2.26.0.0, dummy bots): **yes**, after a wait Last Created Entity
   names the other rule's creation (facts paste P6 A1).
   (If worth a row) **adopt across a wait**: create in one rule, wait,
   create in another, then adopt in the first: does it take the second
   rule's entity, as the Workshop's documentation implies? Worth probing
   only if partners keep `adopt()`.
7. **Answered 2026-12-13** (game 2.26.0.0, dummy bots): a **number**, the vector counting as 0
   (facts paste num-a). The question, **vector ± number**: the facts paste read `v + True` and `v - True`
   as a number (F1j/F1k, low confidence on the control). The sketch never
   adds a number to a vector (`hill_pos + vector(0, 3, 0)`), and the
   library's docs must say why until a clean repeat settles it.
8. **Throttle thresholds**: what `Server Load Average` reads in a busy
   lobby. 180/240 in the examples are placeholders, not measurements.
9. **Answered 2026-12-13** (game 2.26.0.0, dummy bots): False after `Destroy Icon`, True after
   destroying a beam, as for an effect (facts paste P3).
   **`Entity Exists` after `Destroy Icon`** and after destroying a beam
   (U14 measured effects only), if `exists()` stays in the API.
10. Repeat **L1 on 2.26** with a direct row: at the text cap, does Last
    Text ID keep the previous id (measured once, on 2.25.1)?
