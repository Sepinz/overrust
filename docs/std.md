# The standard library

`std` is built into the compiler: it works offline and in the browser, and
always matches the compiler reading it. A module is loaded only when a
program names it, and like any package it costs only what the program
reaches: functions are inlined, and std declares **no variables and no
rules**. The program declares its state with std's types; std gives the
logic.

```rust
use std::timer::Cooldown;
use std::math::clamp;

player dash: Cooldown = Cooldown::ready();

rule "Dash" on each_player when is_button_held(event_player(), Button::Ability1) && dash.is_ready() {
    dash.start(6);
}
```

Each module has tests that run in the simulator
(`crates/overrust-compiler/std/tests`). This page is generated from the
sources by `bench/std_doc.py`.

What one call of each function costs (elements, variables, strings, and
slots of the game's text and entity pools) is in [std-costs.md](std-costs.md).

| Module | What it is for |
|---|---|
| [`std::array`](#stdmod-array) | Questions about an array that take a closure: how many elements pass a test, whether any or all do, and a sum of a key. Each function is inlined and the closure is substituted where the function calls it, so nothing is stored at run time, and a closure may read the caller's variables. The array may hold numbers, players, vectors or any other single value (not structs). |
| [`std::entity`](#stdmod-entity) | **Unstable.** Typed handles for what the game caps (effects, beams, icons, texts), shape helpers that create and adopt in one call, pools that destroy by owner, budget checks read from the game's own counts, and a server-load throttle. The API is provisional (RFC 0001) and may change in any release; see docs/std/entity.md, which also lists the rules a mode writes for it. |
| [`std::hud`](#stdmod-hud) | HUDs that keep themselves up to date. Each is created once, and the game re-evaluates it when what it shows changes, so no rule has to update it. Create them in a rule that runs once (`rule "HUD" { ... }`). |
| [`std::math`](#stdmod-math) | Arithmetic the Workshop has no single value for. Every function is inlined, and folds to a number when its arguments are constants. |
| [`std::modifiers`](#stdmod-modifiers) | **Unstable.** Several effects on one setting of a player: a speed boost and a slow, a damage bonus and a penalty. The game keeps one number for each setting, so the last `set_move_speed` wins, and an effect that ends by setting 100 also ends every other. This module keeps each effect's share apart and works out the number to set. |
| [`std::players`](#stdmod-players) | Questions about players a mode asks often. Each is one Workshop value, inlined where it is asked. |
| [`std::round`](#stdmod-round) | A round-based mode's state: which phase it is in, which round, and since when. Store it in a global you declare; the rules stay yours. |
| [`std::stats`](#stdmod-stats) | **Unstable.** What a mode counts about its players. The game keeps counts of its own, which cost no variable: `number_of_eliminations`, `number_of_final_blows`, `number_of_deaths` and `player_stat`. This module holds what it does not keep. A scoreboard over any count is `std::ui`'s `board_row` and `ranked`. |
| [`std::timer`](#stdmod-timer) | Timers that cost nothing while they run. |
| [`std::ui`](#stdmod-ui) | **Unstable.** HUD lines, panels, progress bars, in-world labels and scoreboard rows, one short call each, every call creating through `std::entity`'s checked creation. The API is provisional (RFC 0002) and may change in any release; see docs/std/ui.md, which also lists the rules a mode writes for it. |
| [`std::vec`](#stdmod-vec) | Vectors on the map: flat distances, directions on the ground, simple shapes. All inlined. |
| [`std::zone`](#stdmod-zone) | Areas on the map: circles and boxes, and who is inside them. |

<a id="stdmod-array"></a>
## `std::array`

Questions about an array that take a closure: how many elements pass a
test, whether any or all do, and a sum of a key. Each function is
inlined and the closure is substituted where the function calls it, so
nothing is stored at run time, and a closure may read the caller's
variables. The array may hold numbers, players, vectors or any other
single value (not structs).

* `fn count_where(arr, pred: fn(Any) -> Bool) -> Number`: How many elements of `arr` satisfy `pred`.
* `fn any_where(arr, pred: fn(Any) -> Bool) -> Bool`: Whether `pred` holds for at least one element of `arr`.
* `fn all_where(arr, pred: fn(Any) -> Bool) -> Bool`: Whether `pred` holds for every element of `arr` (true for an empty array).
* `fn sum_by(arr, key: fn(Any) -> Number) -> Number`: The sum of `key` over the elements of `arr` (0 for an empty array). The game's arrays hold at most 1,000 elements, so that is the most it adds.

<a id="stdmod-entity"></a>
## `std::entity`

**Unstable.** Typed handles for what the game caps (effects, beams,
icons, texts), shape helpers that create and adopt in one call, pools
that destroy by owner, budget checks read from the game's own counts,
and a server-load throttle. The API is provisional (RFC 0001) and may change
in any release; see docs/std/entity.md, which also lists the rules a
mode writes for it.

Like all of std, this module declares no variables and no rules: the
mode declares every handle and pool with these types, and writes the
short glue rules (cleanup on death, on leave, on reset) that call these
functions. Nothing here runs unless a rule of the mode calls it.

```
use std::entity::{Fx, Pool, Handle};
global trails: Pool<Fx> = Pool::empty();
rule "entity: cleanup on died" on died(team: All, player: All) {
    trails.release(event_player());
}
```

* `const ENTITY_CAP: Number = 128`: The game's cap on effects, beams and icons together: one pool of 128 (measured, pools.ow E2a, 2026-12-12). Texts are a separate pool of 128.
* `const TEXT_CAP: Number = 128`: The game's cap on texts: 128 HUD and in-world texts together (measured, L1); that progress bar texts count in the same 128 is derived, not measured.
* `trait Handle`: What every handle can do.
* `Handle::fn none() -> Self`: A handle that names nothing.
* `Handle::fn destroy(&mut self)`: Destroys what it names and forgets it (it is none afterwards). A none handle issues no destroy (the game would ignore one).
* `Handle::fn is_none(&self) -> Bool`: Whether it names nothing: never set, destroyed through the library, or made by a creation the game refused (an effect, beam or icon adopted at the cap, or a text handle's `create` that made no text). It assumes no live id equals Null, which is not measured (RFC 0001 question 3).
* `Handle::fn raw(&self) -> Any`: The bare id. For `Pool`, `Group` and `discard` only: a copy of it is stale after any destroy, and whether the game can give a destroyed id to a new entity is not measured (RFC 0001 question 3).
* `Handle::fn destroy_id(id: Any)`: Destroys a bare id of this kind. For `Pool`, `Group` and `discard` only.
* `struct Fx`: An effect or a beam. Both are destroyed with Destroy Effect: for a beam that is assumed, not measured (verify/lib C22; paste P3 D4).
* `struct Marker`: An icon.
* `struct Hud`: A HUD text.
* `struct WorldText`: An in-world text.
* `struct HudBar`: A progress bar HUD text.
* `struct WorldBar`: A progress bar in-world text.
* `Fx::fn adopt() -> Self`: The effect or beam the last create action made. None when the game refused it at the cap (Last Created Entity reads Null, pools.ow E3c). Call it straight after the creating action, with no wait between: it takes whatever was created last.
* `Fx::fn effect(visible_to: fn() -> Any, kind: Any, color: Color, position: fn() -> Any, radius: fn() -> Number, reevaluation: Any) -> Self`: Creates an effect and adopts it in one call, so no wrong kind and no wait can come between. Its arguments are in the catalog's order. `visible_to`, `position` and `radius` are closures, so the game re-reads the mode's own variables live. `kind` is an `Effect` and `reevaluation` an `EffectReevaluation`; both are typed `Any` because catalog options cannot be parameter types yet (E0301), and the creating action checks the constant's option type (E0451).
* `Fx::fn follow(kind: Any, target: fn() -> Any, radius: Number, color: Color) -> Self`: An effect for everyone that follows `target` (a player or a position), re-read. `radius` is a plain value: a constant stays a constant, anything else is frozen at the call into a variable of its own. `kind` is an `Effect` (typed `Any`).
* `Fx::fn at(kind: Any, position: fn() -> Vector, radius: Number, color: Color) -> Self`: An effect for everyone that stays where it is made (nothing is re-read). `kind` is an `Effect` (typed `Any`).
* `Fx::fn beam(kind: Any, start: fn() -> Any, end: fn() -> Any, color: Color) -> Self`: A beam for everyone from `start` to `end`, both re-read. `kind` is a `BeamEffect` (typed `Any`).
* `Fx::fn follow_live(kind: Any, target: fn() -> Any, radius: fn() -> Number, color: fn() -> Color) -> Self`: `follow` with a radius and a colour that are read again too: a ring that takes its owner's colour (`|| owner_color(owner)`). Each costs server work when what it reads changes; a constant costs none.
* `Fx::fn beam_live(kind: Any, start: fn() -> Any, end: fn() -> Any, color: fn() -> Color) -> Self`: `beam` with a colour that is read again too.
* `Marker::fn adopt() -> Self`: The icon the last create action made; none when refused at the cap. Call it straight after `create_icon`, with no wait between.
* `Marker::fn exists(&self) -> Bool`: The game's `Entity Exists` of the id. It informs in one measured case only: an icon the game removed when its maker left reads False (E5d), as does one destroyed (facts paste P3). Use `is_none()` for whether the handle names something.
* `Marker::fn over(icon: Any, target: fn() -> Any, color: Color) -> Self`: An icon for everyone over `target` (a player or a position), shown off screen too, its position re-read. `icon` is an `Icon` (typed `Any`: E0301).
* `Marker::fn over_live(icon: Any, target: fn() -> Any, color: fn() -> Color) -> Self`: `over` with a colour that is read again too: an icon that takes its owner's colour.
* `Hud::fn create(make: fn()) -> Self`: Runs `make`, one action that creates a HUD text, and names the text it made; none when the game refused it. See `checked_text`, which does the work: there is no `adopt()` for texts, because at the text cap the game keeps the previous Last Text ID (L1), which names another, live text.
* `WorldText::fn create(make: fn()) -> Self`: Runs `make`, one action that creates an in-world text, and names the text it made; none when the game refused it (see `checked_text`).
* `HudBar::fn create(make: fn()) -> Self`: Runs `make`, one action that creates a progress bar HUD text, and names the text it made; none when the game refused it (see `checked_text`).
* `WorldBar::fn create(make: fn()) -> Self`: Runs `make`, one action that creates a progress bar in-world text, and names the text it made; none when the game refused it (see `checked_text`).
* `struct Pool<H>`: Handles of one kind with the player each belongs to, so they can be destroyed by owner. Two variables where the mode declares it (the ids and the owners); the kind is the type parameter.
* `Pool::fn empty() -> Self`: A pool with nothing in it.
* `Pool::fn len(&self) -> Number`: How many handles it keeps.
* `Pool::fn holds(&self, owner: Player) -> Bool`: Whether it keeps a handle for `owner`.
* `Pool::fn raw_at(&self, i: Number) -> Any`: The bare id of the `i`th handle kept (0 first), null past the end. For tests, which read what it shows (`shown_string` and the rest); stale after any destroy, like `raw`.
* `Pool::fn raw_of(&self, owner: Player) -> Any`: The bare id of the first handle kept for `owner`, null if none. For tests, as `raw_at`.
* `Pool::fn keep(&mut self, h: H, owner: Player, max: Number)`: Keeps `h` for `owner` if it names something and fewer than `max` are kept; destroys it at once if the pool is full. A none handle (a creation the game refused) is neither kept nor destroyed. `max` is read at each call, not stored: every call site of one pool should pass the same limit. An `owner` of `null` is kept (appending Null to an array adds an element, measured, v09 A27) and never swept by `release_gone`.
* `Pool::fn release(&mut self, owner: Player)`: Destroys and forgets every handle `owner` has.
* `Pool::fn release_gone(&mut self)`: Destroys and forgets the handles of players who are no longer in the game. Run it from a global rule (glue rule E2), not a `left` rule. An entry may name an entity the game itself removed on the leave (E5d): destroying that id is safe only if a destroy of a dead id is harmless (RFC 0001 question 5) and the id was not given to a new entity meanwhile (question 3); neither is measured.
* `Pool::fn recycle_oldest(&mut self)`: Destroys and forgets the oldest handle, to make room. That the slot is free again in the same tick is measured for effects (E3a, E3b), assumed for beams, icons and texts.
* `Pool::fn clear(&mut self)`: Destroys and forgets them all, in one tick.
* `struct Group<H>`: Handles of one kind that belong to no player: the rings, icons and labels of a map, made together and cleared together. One variable where the mode declares it. For handles a player's death or leaving should destroy, use a `Pool`.
* `Group::fn empty() -> Self`: A group with nothing in it.
* `Group::fn len(&self) -> Number`: How many handles it keeps.
* `Group::fn raw_at(&self, i: Number) -> Any`: The bare id of the `i`th handle kept (0 first), null past the end. For tests, as `Pool`'s.
* `Group::fn add(&mut self, h: H)`: Keeps `h` if it names something. There is no limit of its own: ask `entities_fit` or `texts_fit` before making a set.
* `Group::fn clear(&mut self)`: Destroys and forgets them all, in one tick.
* `fn discard<H: Handle>(h: H) -> H`: Destroys what `h` names and returns a none handle, for a handle that is not a variable of this rule (another player's, which cannot take a `&mut` method): `p.aura = discard(p.aura);`. A none `h` issues no destroy.
* `fn entities_free(reserve: Number) -> Number`: Free slots in the effect, beam and icon pool, less `reserve`.
* `fn entities_fit(n: Number, reserve: Number) -> Bool`: Whether `n` more effects, beams or icons fit, keeping `reserve` free.
* `fn texts_free(reserve: Number) -> Number`: Free slots in the text pool, less `reserve`: one argument, given explicitly (`texts_free(0)` for none kept back). This and `texts_fit` are std's only text-budget checks; other modules (`std::ui`) use them rather than defining their own.
* `fn texts_fit(n: Number, reserve: Number) -> Bool`: Whether `n` more texts fit, keeping `reserve` free: two arguments, both explicit (`texts_fit(3, 0)`).
* `fn checked_text(make: fn()) -> TextId`: Runs `make`, which must be one action that creates one text, and returns the id of the text it made, or null when it made none. The text handles' `create` calls it; it is public so that other code that adopts texts can use it too. At the text cap `make` runs and the game refuses the text (L1); a mode that would try again and again asks `texts_fit` first. It reads `Text Count` before, and calls the creation a success only if the count is one higher after: the count is measured (pools.ow E1, L1, L2), and the test does not compare ids, so it rests nothing on whether ids are reused (not measured). Never `Last Text ID` alone: at the text cap the game keeps the previous one (L1), another feature's live text. It assumes that no other rule creates or destroys a text between the count read and the check. That is derived, not measured: rules do not interleave without a wait (`sched.order-mixed`, derived), and the event of an action such as `Damage` runs a tick later (T12). So `make` must not wait, and must not contain an action that could run another rule at once: Create or Destroy Dummy Bot, Kill, Damage, Heal, Start Rule or a subroutine call. It must not create more than one text either: two would read as a failure, and neither would be named. The compiler enforces this (E0530): what `make` lowers to, its arguments and the functions they call included, may be one text-creating action, `if`s and variable assignments, and nothing else.
* `const CALM: Number = 0`: A throttle level: calm.
* `const BUSY: Number = 1`: A throttle level: busy.
* `const OVERLOADED: Number = 2`: A throttle level: overloaded.
* `struct Throttle`: The server-load guard: `CALM`, `BUSY` or `OVERLOADED`, with `gap` of hysteresis so the level does not flicker at a threshold. One variable where the mode declares it. What a mode does at each level is its own rule.
* `Throttle::fn calm() -> Self`: Calm.
* `Throttle::fn update(&mut self, busy: Number, over: Number, gap: Number)`: Reads `Server Load Average` once and moves the level (`observe`). Call it from one global loop (glue rule E4). The thresholds are the mode's: no value is measured to be right. Nothing checks that `busy < over` or that `gap >= 0`.
* `Throttle::fn observe(&mut self, reading: Number, busy: Number, over: Number, gap: Number)`: Moves the level for a load of `reading`: `OVERLOADED` from `over` up, `CALM` below `busy - gap`, `BUSY` from `busy` up when calm, and back to `BUSY` below `over - gap` when overloaded.
* `Throttle::fn level(&self) -> Number`: `CALM` (0), `BUSY` (1) or `OVERLOADED` (2).
* `Throttle::fn is_calm(&self) -> Bool`: Whether it is calm.
* `Throttle::fn allows(&self, up_to: Number) -> Bool`: Whether the level is at most `up_to`: work that may run while the server is `CALM` only gates on `allows(CALM)`, work that stops only when overloaded on `allows(BUSY)`.

<a id="stdmod-hud"></a>
## `std::hud`

HUDs that keep themselves up to date. Each is created once, and the
game re-evaluates it when what it shows changes, so no rule has to
update it. Create them in a rule that runs once (`rule "HUD" { ... }`).

These take no values on purpose. A function's arguments are worked out
once, when it is called, so a HUD built from an argument would show
that first value for ever (and the compiler would spend a variable to
keep it). For a HUD of your own state, use the `show` methods on the
state's type (`Countdown::show`, `Cooldown::show_bar`), which read the
variable itself, or write `create_hud_text` in your rule.

* `fn team_scores()`: The two teams' scores at the top of the screen, for everyone: `3 - 1`.
* `fn players_alive()`: Each team's living players, at the top of the screen: `4 v 2`.
* `fn match_time()`: A clock in whole seconds at the top right: the time since the game (the lobby's instance) began (`total_time_elapsed`), not since the match or a round began.

<a id="stdmod-math"></a>
## `std::math`

Arithmetic the Workshop has no single value for. Every function is
inlined, and folds to a number when its arguments are constants.

* `fn clamp(x: Number, lo: Number, hi: Number) -> Number`: `x` kept between `lo` and `hi`.
* `fn lerp(a: Number, b: Number, t: Number) -> Number`: The value `t` of the way from `a` to `b` (`t` = 0 is `a`, 1 is `b`).
* `fn inverse_lerp(a: Number, b: Number, x: Number) -> Number`: How far `x` is from `a` towards `b`: 0 at `a`, 1 at `b`. It divides by `b - a` without checking it: `a` must differ from `b`.
* `fn remap(x: Number, a: Number, b: Number, c: Number, d: Number) -> Number`: `x` moved from the range `a`..`b` to the range `c`..`d`. It divides by `b - a` without checking it: `a` must differ from `b`.
* `fn approach(x: Number, target: Number, amount: Number) -> Number`: `x` moved towards `target` by at most `amount`, never past it.
* `fn wrap(x: Number, n: Number) -> Number`: `x` wrapped into `0`..`n`, also when it is negative (the Workshop's `Modulo` keeps the sign of `x`).
* `fn sign(x: Number) -> Number`: -1, 0 or 1, as `x` is negative, zero or positive.
* `fn snap(x: Number, amount: Number) -> Number`: `x` rounded to the nearest multiple of `amount`, which must not be 0 (it is not checked).
* `fn percent(part: Number, whole: Number) -> Number`: `part` as a whole-number percentage of `whole` (0 when `whole` is 0).
* `fn between(x: Number, lo: Number, hi: Number) -> Bool`: Whether `x` lies between `lo` and `hi`, both included.

<a id="stdmod-modifiers"></a>
## `std::modifiers`

**Unstable.** Several effects on one setting of a player: a speed boost
and a slow, a damage bonus and a penalty. The game keeps one number for
each setting, so the last `set_move_speed` wins, and an effect that ends
by setting 100 also ends every other. This module keeps each effect's
share apart and works out the number to set.

Like all of std, it declares no variables and no rules, and it sets
nothing itself: the mode does.

* `struct Stack`: The effects on one setting, in percent, each under a number of its own from 0: give them names with `const`. They multiply: 150 and 50 make 75. One variable, usually of a player, for each setting. Declared with no initial value nothing is in effect. After each change, set the game's setting to `percent()`. For an effect that ends by itself, keep the time beside it; one that is renewed then lasts longer and does not count twice: Damage dealt and damage received are two settings, so they take two stacks, and the game multiplies the two itself: 200 dealt against 200 received is four times the damage. For healing, `set_healing_received` changes what the `heal` action gives and `set_healing_dealt` does not; what either does to a weapon's healing has not been read in the game.
* `Stack::fn new() -> Self`: Nothing in effect.
* `Stack::fn set(&mut self, effect: Number, percent: Number)`: Puts an effect at `percent` (less than 0 counts as 0), in place of what the same effect had before. The effects are numbered from 0 with no large gaps: the list is as long as the highest number used.
* `Stack::fn clear(&mut self, effect: Number)`: Ends one effect; the others stay.
* `Stack::fn clear_all(&mut self)`: Ends them all.
* `Stack::fn of(&self, effect: Number) -> Number`: The percent of one effect; 100 when it is not in effect.
* `Stack::fn percent(&self) -> Number`: All effects multiplied, in percent; 100 when there are none. It runs over the list, so use it in actions, where something changed, not in a condition.

<a id="stdmod-players"></a>
## `std::players`

Questions about players a mode asks often. Each is one Workshop value,
inlined where it is asked.

* `fn living_enemies(p: Player) -> Array<Player>`: The living players of the team `p` is not on.
* `fn living_allies(p: Player) -> Array<Player>`: The living players on `p`'s team, `p` left out.
* `fn nearest_enemy(p: Player) -> Player`: The living enemy nearest to `p`, or `null` when there is none. The game's `Closest Player To` counts dead players too (verified in game, G6), so this sorts the living enemies by distance and takes the first: 5 elements more than `Closest Player To` (see std-costs). Which of two enemies at the same distance it gives is not specified.
* `fn enemies_near(p: Player, radius: Number) -> Array<Player>`: Living enemies of `p` within `radius` of it.
* `fn allies_near(p: Player, radius: Number) -> Array<Player>`: Living allies of `p` within `radius` of it, `p` left out.
* `fn last_alive(p: Player) -> Bool`: Whether `p` is the only living player of its team.
* `fn team_wiped(team: Team) -> Bool`: Whether every player of `team` is dead (and the team has players).
* `fn random_living(team: Team) -> Player`: A random living player of `team`, or `null`.
* `fn health_percent(p: Player) -> Number`: `p`'s health as a whole-number percentage of its maximum.

<a id="stdmod-round"></a>
## `std::round`

A round-based mode's state: which phase it is in, which round, and
since when. Store it in a global you declare; the rules stay yours.

```
use std::round::Round;
global round: Round = Round::new();
rule "Start" when round.in_setup() && round.phase_time() >= 10 { round.begin(); }
```

* `enum Phase`: Setup (before play), playing, or over.
* `struct Round`: The phase, the round number (1 for the first) and when the phase began. Make one with [`Round::new`]: a `Round` given no initial value is round 0, in setup since time 0; `begin` and `end` change its phase and when it began, and `next` makes it round 1.
* `Round::fn new() -> Self`: Round 1, in setup from now.
* `Round::fn begin(&mut self)`: Starts play.
* `Round::fn end(&mut self)`: Ends the round.
* `Round::fn next(&mut self)`: The next round, in setup.
* `Round::fn number(&self) -> Number`: The round number.
* `Round::fn phase_time(&self) -> Number`: Seconds since the current phase began.
* `Round::fn in_setup(&self) -> Bool`: Whether the round is in setup.
* `Round::fn is_playing(&self) -> Bool`: Whether the round is being played.
* `Round::fn is_over(&self) -> Bool`: Whether the round has ended.
* `struct Stage`: Which stage a match is in, for a mode with overtime or an end after several rounds: setup, playing (regulation, then maybe overtime), over, and finished. One variable, and [`Stage::is_playing`] is one comparison for regulation and overtime together, so a condition checked every tick may read it. Declared with no initial value it is in setup. It keeps no round number and no clock: a mode that counts rounds declares a number of its own, and pays for it only then. A mode that wants both and has no overtime uses [`Round`]. **Unstable**: its names may change until modes outside this project have used it.
* `Stage::fn setup() -> Self`: In setup, as a stage given no initial value is.
* `Stage::fn begin(&mut self)`: Starts play, or goes back to regulation from overtime. It does so from any stage: a rule that waited meanwhile asks `in_overtime()` first, or it starts a match again that was won while it waited.
* `Stage::fn overtime(&mut self)`: Goes into overtime, which still counts as playing.
* `Stage::fn end(&mut self)`: Ends the round.
* `Stage::fn finish(&mut self)`: Ends the match: over, with no next round to come. A mode of one round calls this and never `end`, after which `is_finished` stays false.
* `Stage::fn next(&mut self)`: Back to setup, for the next round.
* `Stage::fn in_setup(&self) -> Bool`: Whether it is in setup.
* `Stage::fn is_playing(&self) -> Bool`: Whether it is being played, in regulation or in overtime.
* `Stage::fn in_regulation(&self) -> Bool`: Whether it is being played and not in overtime.
* `Stage::fn in_overtime(&self) -> Bool`: Whether it is in overtime.
* `Stage::fn is_over(&self) -> Bool`: Whether the round has ended (true once the match has, too).
* `Stage::fn is_finished(&self) -> Bool`: Whether the match has ended.

<a id="stdmod-stats"></a>
## `std::stats`

**Unstable.** What a mode counts about its players. The game keeps
counts of its own, which cost no variable: `number_of_eliminations`,
`number_of_final_blows`, `number_of_deaths` and `player_stat`. This
module holds what it does not keep. A scoreboard over any count is
`std::ui`'s `board_row` and `ranked`.

Like all of std, it declares no variables and no rules: the mode does.

* `struct Streak`: How often in a row something happened, and the most it ever was: final blows without dying, rounds won, jumps landed. Two variables, usually of a player. Declared with no initial value both are 0.
* `Streak::fn new() -> Self`: No streak, and none before.
* `Streak::fn extend(&mut self)`: One more.
* `Streak::fn end(&mut self)`: Ends the streak; the best stays. Read `len` before it to say how long it was.
* `Streak::fn len(&self) -> Number`: How long the streak is now.
* `Streak::fn best(&self) -> Number`: The longest streak so far, this one included.

<a id="stdmod-timer"></a>
## `std::timer`

Timers that cost nothing while they run.

A timer stores the moment it ends, not the time left, so no rule has
to count it down: `remaining()` is worked out when it is read. Declare
the variable yourself, where you need it:

```
use std::timer::Cooldown;
player dash: Cooldown = Cooldown::ready();
rule "Dash" on each_player when is_button_held(event_player(), Button::Ability1) && dash.is_ready() {
    dash.start(6);
}
```

A condition that reads one (`dash.is_ready()`) reads the match clock,
which changes every tick, so the game checks it every tick: cheap, but
not free. Read it after something else that rules a player out first.

* `struct Countdown`: A countdown: running until its end, then done.
* `Countdown::fn done() -> Self`: A countdown that has already ended.
* `Countdown::fn of(seconds: Number) -> Self`: A countdown that ends `seconds` from now.
* `Countdown::fn start(&mut self, seconds: Number)`: Starts it again: it ends `seconds` from now.
* `Countdown::fn stop(&mut self)`: Ends it now.
* `Countdown::fn remaining(&self) -> Number`: Seconds until it ends; 0 once it has.
* `Countdown::fn seconds_left(&self) -> Number`: Whole seconds until it ends, rounded up, for showing: 3, 2, 1, 0. A thousandth of a second (under a tick) is dropped first: the clock is a float, so a countdown started for 1 second can read a hair over 1, which would round up to 2.
* `Countdown::fn is_running(&self) -> Bool`: Whether it is still running.
* `Countdown::fn is_done(&self) -> Bool`: Whether it has ended.
* `Countdown::fn extend(&mut self, seconds: Number)`: Adds `seconds` to a running countdown (subtracts, if negative). It moves the end whether or not the countdown is running, so on one that has ended it starts it again if the new end lies ahead.
* `Countdown::fn show(&self, label: String)`: Shows `label` and the whole seconds left to everyone, at the top of the screen, for as long as the match lasts. It reads the countdown itself, so it follows every `start`, `stop` and `extend`, and the match clock does the counting: no rule runs each second.
* `struct Clock`: A countdown that can pause: for a hill, a payload or a round clock that stands still in overtime or while a fight is on. One variable, like a [`Countdown`]; use that where nothing pauses, its tests are cheaper. Declared with no initial value it has ended. **Unstable**: its names may change until modes outside this project have used it. To act when it ends, wait on it in the actions, so the game does not check the clock every tick, and look again after the wait, because the clock may have been given more time meanwhile: Start the clock before play begins, as here: one never started has ended. A pause ends the wait and `resume` begins it again, but `stop`, or a `start` with less time, does not wake it: it still waits as long as it meant to.
* `Clock::fn held(seconds: Number) -> Self`: A clock paused with `seconds` left (0 or less: one that has ended). `resume` starts it.
* `Clock::fn start(&mut self, seconds: Number)`: Starts it again: it ends `seconds` from now, whether or not it was paused.
* `Clock::fn stop(&mut self)`: Ends it now.
* `Clock::fn pause(&mut self)`: Stops the time where it is. Nothing happens to a clock that is paused or has ended.
* `Clock::fn resume(&mut self)`: Goes on from where it was paused. Nothing happens to a clock that is not paused.
* `Clock::fn remaining(&self) -> Number`: Seconds left, running or paused; 0 once it has ended.
* `Clock::fn seconds_left(&self) -> Number`: Whole seconds left, rounded up, for showing, as [`Countdown::seconds_left`]; it stands still while paused.
* `Clock::fn is_paused(&self) -> Bool`: Whether it is paused with time left.
* `Clock::fn is_running(&self) -> Bool`: Whether the time is going down: not paused, not ended.
* `Clock::fn is_done(&self) -> Bool`: Whether it has ended (a paused clock has not).
* `struct Cooldown`: An ability cooldown: ready, or cooling down until a moment.
* `Cooldown::fn ready() -> Self`: A cooldown that is ready now.
* `Cooldown::fn start(&mut self, seconds: Number)`: Uses it: ready again `seconds` from now.
* `Cooldown::fn reset(&mut self)`: Makes it ready now.
* `Cooldown::fn is_ready(&self) -> Bool`: Whether it is ready.
* `Cooldown::fn remaining(&self) -> Number`: Seconds until it is ready; 0 when it is.
* `Cooldown::fn fraction(&self, seconds: Number) -> Number`: How much of the cooldown is left as a fraction of `seconds` (1 just used, 0 ready): for a progress bar. It is more than 1 when the cooldown was used for longer than `seconds`, and `seconds` must not be 0 (it is not checked).
* `Cooldown::fn show_bar(&self, label: String, seconds: Number)`: A progress bar on the left of the event player's screen, full when the cooldown is ready and refilling over `seconds` after it is used. For a player cooldown: call it once per player, on the variable itself, from an `on each_player` rule (`rule "Bars" on each_player { dash.show_bar("Dash", 6); }`).
* `struct Stopwatch`: A stopwatch: the time since it was started.
* `Stopwatch::fn started() -> Self`: A stopwatch started now.
* `Stopwatch::fn restart(&mut self)`: Starts it again from 0.
* `Stopwatch::fn elapsed(&self) -> Number`: Seconds since it was started.

<a id="stdmod-ui"></a>
## `std::ui`

**Unstable.** HUD lines, panels, progress bars, in-world labels and
scoreboard rows, one short call each, every call creating through
`std::entity`'s checked creation. The API is provisional (RFC 0002) and
may change in any release; see docs/std/ui.md, which also lists the
rules a mode writes for it.

What the game re-reads (who sees a text, what it says, a bar's value, a
label's position) is a closure (`|| score`), so the text reads the
mode's own variable and costs no variable; a plain value would be
frozen at creation in a variable of its own. Sort order, colour and
scale are plain values with defaults, given by name, and read once: no
function re-evaluates them. Each function returns the text's handle (a
`std::entity` type), none when no text was made. The text budget is
`std::entity`'s `texts_free` and `texts_fit`. Like all of std, this
module declares no variables and no rules.

```
global score: Number;
rule "HUD" {
    let _ = std::ui::top(|| format!("Score: {}", score), color: Color::Yellow);
}
```

* `fn top(text: fn() -> Any, sort: Number = 0, color: Color = Color::White) -> Hud`: A line at the top, in the header font, for everyone.
* `fn top_for(to: fn() -> Any, text: fn() -> Any, sort: Number = 0, color: Color = Color::White) -> Hud`: A line at the top for `to`. `to` is re-evaluated; that the game then shows the text to players who join later is assumed, not measured.
* `fn left(text: fn() -> Any, sort: Number = 0, color: Color = Color::White) -> Hud`: A line on the left, in the subheader font, for everyone.
* `fn left_for(to: fn() -> Any, text: fn() -> Any, sort: Number = 0, color: Color = Color::White) -> Hud`: A line on the left for `to`.
* `fn right(text: fn() -> Any, sort: Number = 0, color: Color = Color::White) -> Hud`: A line on the right, in the body font, for everyone.
* `fn right_for(to: fn() -> Any, text: fn() -> Any, sort: Number = 0, color: Color = Color::White) -> Hud`: A line on the right for `to`.
* `fn panel_left(title: fn() -> Any, line1: fn() -> Any, line2: fn() -> Any, sort: Number = 0, color: Color = Color::White) -> Hud`: A panel on the left for everyone: a title and two lines in one text (one slot), in the header, subheader and body fonts; `color` is the title's.
* `fn panel_left_for(to: fn() -> Any, title: fn() -> Any, line1: fn() -> Any, line2: fn() -> Any, sort: Number = 0, color: Color = Color::White) -> Hud`: A panel on the left for `to`.
* `fn bar_top(value: fn() -> Number, label: fn() -> Any, sort: Number = 0, color: Color = Color::White) -> HudBar`: A progress bar at the top for everyone: `value` from 0 to 100, with `label` beside it.
* `fn bar_at(at: fn() -> Vector, value: fn() -> Number, label: fn() -> Any, color: Color = Color::White) -> WorldBar`: An objective bar in the world over `at`, for everyone, not hidden by walls: `value` from 0 to 100, with `label`.
* `fn label_at(at: fn() -> Vector, text: fn() -> Any, scale: Number = 1.5, color: Color = Color::White) -> WorldText`: A label in the world over `at`, for everyone, hidden by walls.
* `fn score_row(rank: Number, key: fn(Player) -> Number, color: Color = Color::White, base: Number = 10) -> Hud`: Row `rank` (0 first; a constant, written out per row: in a loop every row would read the last rank) of a scoreboard on the right, for everyone: the player with that rank by `key`, highest first, and the key, in sort order `base + rank`. One text per row. Each row sorts the lobby twice whenever it is re-evaluated, and reads every player's key: for more than one row, `board_row` over an array sorted once does less.
* `fn ranked(key: fn(Player) -> Number) -> Array<Player>`: The players by `key`, highest first: what `board_row` shows. A rule of the mode sorts them into an array as often as the board should follow; docs/std/ui.md has the example.
* `fn board_row(rank: Number, board: fn() -> Array<Player>, key: fn(Player) -> Number, color: Color = Color::White, base: Number = 10) -> Hud`: Row `rank` (0 first; a constant, written out per row, as for `score_row`) of a scoreboard on the right, for everyone: the player at that place of `board`, an array the mode keeps sorted (see `ranked`), and that player's key, in sort order `base + rank`. The key shown is always the present one; the order is as old as the last sort. A player who has left keeps the row until then in the simulator; in the game that is not measured. A row past the end of `board` has no player: it reads `3. 0 0` in the simulator, as `score_row`'s does.

<a id="stdmod-vec"></a>
## `std::vec`

Vectors on the map: flat distances, directions on the ground, simple
shapes. All inlined.

* `fn flat(v: Vector) -> Vector`: `v` on the ground plane (its height set to 0).
* `fn flat_distance(a: Vector, b: Vector) -> Number`: The distance from `a` to `b` ignoring height.
* `fn flat_direction(a: Vector, b: Vector) -> Vector`: The direction from `a` to `b` along the ground (no up or down).
* `fn midpoint(a: Vector, b: Vector) -> Vector`: The point halfway between `a` and `b`.
* `fn within(p: Vector, center: Vector, radius: Number) -> Bool`: Whether `p` is within `radius` of `center`.
* `fn in_box(p: Vector, lo: Vector, hi: Vector) -> Bool`: Whether `p` is inside the box with opposite corners `lo` and `hi` (`lo` the smaller on every axis).
* `fn rotate_y(v: Vector, degrees: Number) -> Vector`: `v` turned by `degrees` around the vertical axis. Positive degrees turn +x towards -z: `rotate_y(vector(1, 0, 0), 90)` is (0, 0, -1), the opposite way round from [`on_circle`].
* `fn on_circle(center: Vector, radius: Number, degrees: Number) -> Vector`: The point on a circle of `radius` around `center`, at `degrees` around it: for rings of spawn points or effects. 0 degrees is +x from `center` and 90 is +z, the opposite way round from [`rotate_y`].

<a id="stdmod-zone"></a>
## `std::zone`

Areas on the map: circles and boxes, and who is inside them.

```
use std::zone::Circle;
global point: Circle = Circle::at(vector(0, 0, 0), 8);
rule "Contest" when point.held_by_one() { ... }
```

* `struct Circle`: An area around `center`: who is within `radius` of it. The distance is measured in three dimensions (`distance_between`), so it is a sphere, not a column: a player who jumps, or stands on a floor above or below, counts by their straight-line distance to `center`.
* `Circle::fn at(center: Vector, radius: Number) -> Self`: The circle of `radius` around `center`.
* `Circle::fn contains(&self, p: Player) -> Bool`: Whether `p` is inside.
* `Circle::fn players(&self, team: Team) -> Array<Player>`: The living players of `team` inside.
* `Circle::fn holders(&self, team: Team) -> Number`: How many living players of `team` are inside.
* `Circle::fn held_by_one(&self) -> Bool`: Whether exactly one team has living players inside.
* `Circle::fn show(&self, color: Color)`: Draws it for everyone, in `color`; the ring follows the circle.
* `struct Spot`: A circle that keeps its centre only: one variable where a `Circle` takes two. The radius is given at each question, best as a `const`, which costs no variable. For zones of one size, above all several of them in an array, and zones that move. In a struct kept in an array, put it first: `any` and `all` over the first field alone cost least. **Unstable**: its names may change until modes outside this project have used it.
* `Spot::fn at(center: Vector) -> Self`: The spot around `center`.
* `Spot::fn move_to(&mut self, center: Vector)`: Puts it around `center`.
* `Spot::fn contains(&self, p: Player, radius: Number) -> Bool`: Whether `p` is within `radius` of it, in three dimensions, as for a `Circle`.
* `Spot::fn players(&self, team: Team, radius: Number) -> Array<Player>`: The living players of `team` within `radius`.
* `Spot::fn holders(&self, team: Team, radius: Number) -> Number`: How many living players of `team` are within `radius`.
* `Spot::fn held_by_one(&self, radius: Number) -> Bool`: Whether exactly one team has living players within `radius`.
* `struct Box`: A box with opposite corners `lo` and `hi`.
* `Box::fn between(a: Vector, b: Vector) -> Self`: The box between two corners, in any order.
* `Box::fn contains(&self, p: Player) -> Bool`: Whether `p` stands inside.
* `Box::fn players(&self, team: Team) -> Array<Player>`: The living players of `team` inside.
