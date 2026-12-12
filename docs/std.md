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

What one call of each function costs (elements, variables, texts, entities)
is in [std-costs.md](std-costs.md).

| Module | What it is for |
|---|---|
| [`std::array`](#stdmod-array) | Questions about an array that take a closure: how many elements pass a test, whether any or all do, and a sum of a key. Each function is inlined and the closure is substituted where the function calls it, so nothing is stored at run time, and a closure may read the caller's variables. The array may hold numbers, players, vectors or any other single value (not structs). |
| [`std::hud`](#stdmod-hud) | HUDs that keep themselves up to date. Each is created once, and the game re-evaluates it when what it shows changes, so no rule has to update it. Create them in a rule that runs once (`rule "HUD" { ... }`). |
| [`std::math`](#stdmod-math) | Arithmetic the Workshop has no single value for. Every function is inlined, and folds to a number when its arguments are constants. |
| [`std::players`](#stdmod-players) | Questions about players a mode asks often. Each is one Workshop value, inlined where it is asked. |
| [`std::round`](#stdmod-round) | A round-based mode's state: which phase it is in, which round, and since when. Store it in a global you declare; the rules stay yours. |
| [`std::timer`](#stdmod-timer) | Timers that cost nothing while they run. |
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
* `fn sum_by(arr, key: fn(Any) -> Number) -> Number`: The sum of `key` over the elements of `arr` (0 for an empty array).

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
* `fn match_time()`: The match clock, in whole seconds, at the top right.

<a id="stdmod-math"></a>
## `std::math`

Arithmetic the Workshop has no single value for. Every function is
inlined, and folds to a number when its arguments are constants.

* `fn clamp(x: Number, lo: Number, hi: Number) -> Number`: `x` kept between `lo` and `hi`.
* `fn lerp(a: Number, b: Number, t: Number) -> Number`: The value `t` of the way from `a` to `b` (`t` = 0 is `a`, 1 is `b`).
* `fn inverse_lerp(a: Number, b: Number, x: Number) -> Number`: How far `x` is from `a` towards `b`: 0 at `a`, 1 at `b`.
* `fn remap(x: Number, a: Number, b: Number, c: Number, d: Number) -> Number`: `x` moved from the range `a`..`b` to the range `c`..`d`.
* `fn approach(x: Number, target: Number, amount: Number) -> Number`: `x` moved towards `target` by at most `amount`, never past it.
* `fn wrap(x: Number, n: Number) -> Number`: `x` wrapped into `0`..`n`, also when it is negative (the Workshop's `Modulo` keeps the sign of `x`).
* `fn sign(x: Number) -> Number`: -1, 0 or 1, as `x` is negative, zero or positive.
* `fn snap(x: Number, amount: Number) -> Number`: `x` rounded to the nearest multiple of `amount`.
* `fn percent(part: Number, whole: Number) -> Number`: `part` as a whole-number percentage of `whole` (0 when `whole` is 0).
* `fn between(x: Number, lo: Number, hi: Number) -> Bool`: Whether `x` lies between `lo` and `hi`, both included.

<a id="stdmod-players"></a>
## `std::players`

Questions about players a mode asks often. Each is one Workshop value,
inlined where it is asked.

* `fn living_enemies(p: Player) -> Array<Player>`: The living players of the team `p` is not on.
* `fn living_allies(p: Player) -> Array<Player>`: The living players on `p`'s team, `p` left out.
* `fn nearest_enemy(p: Player) -> Player`: The living enemy nearest to `p`, or `null` when there is none.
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
* `struct Round`: The phase, the round number (1 for the first) and when the phase began.
* `Round::fn new() -> Self`: Round 1, in setup from now.
* `Round::fn begin(&mut self)`: Starts play.
* `Round::fn end(&mut self)`: Ends the round.
* `Round::fn next(&mut self)`: The next round, in setup.
* `Round::fn number(&self) -> Number`: The round number.
* `Round::fn phase_time(&self) -> Number`: Seconds since the current phase began.
* `Round::fn in_setup(&self) -> Bool`: Whether the round is in setup.
* `Round::fn is_playing(&self) -> Bool`: Whether the round is being played.
* `Round::fn is_over(&self) -> Bool`: Whether the round has ended.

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
* `Countdown::fn extend(&mut self, seconds: Number)`: Adds `seconds` to a running countdown (subtracts, if negative).
* `Countdown::fn show(&self, label: String)`: Shows `label` and the whole seconds left to everyone, at the top of the screen, for as long as the match lasts. It reads the countdown itself, so it follows every `start`, `stop` and `extend`, and the match clock does the counting: no rule runs each second.
* `struct Cooldown`: An ability cooldown: ready, or cooling down until a moment.
* `Cooldown::fn ready() -> Self`: A cooldown that is ready now.
* `Cooldown::fn start(&mut self, seconds: Number)`: Uses it: ready again `seconds` from now.
* `Cooldown::fn reset(&mut self)`: Makes it ready now.
* `Cooldown::fn is_ready(&self) -> Bool`: Whether it is ready.
* `Cooldown::fn remaining(&self) -> Number`: Seconds until it is ready; 0 when it is.
* `Cooldown::fn fraction(&self, seconds: Number) -> Number`: How much of the cooldown is left as a fraction of `seconds` (1 just used, 0 ready): for a progress bar.
* `Cooldown::fn show_bar(&self, label: String, seconds: Number)`: A progress bar on the left of the event player's screen, full when the cooldown is ready and refilling over `seconds` after it is used. For a player cooldown: call it once per player, on the variable itself, from an `on each_player` rule (`rule "Bars" on each_player { dash.show_bar("Dash", 6); }`).
* `struct Stopwatch`: A stopwatch: the time since it was started.
* `Stopwatch::fn started() -> Self`: A stopwatch started now.
* `Stopwatch::fn restart(&mut self)`: Starts it again from 0.
* `Stopwatch::fn elapsed(&self) -> Number`: Seconds since it was started.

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
* `fn rotate_y(v: Vector, degrees: Number) -> Vector`: `v` turned by `degrees` around the vertical axis.
* `fn on_circle(center: Vector, radius: Number, degrees: Number) -> Vector`: The point on a circle of `radius` around `center`, at `degrees` around it: for rings of spawn points or effects.

<a id="stdmod-zone"></a>
## `std::zone`

Areas on the map: circles and boxes, and who is inside them.

```
use std::zone::Circle;
global point: Circle = Circle::at(vector(0, 0, 0), 8);
rule "Contest" when point.held_by_one() { ... }
```

* `struct Circle`: A circle on the ground: who stands within `radius` of `center`.
* `Circle::fn at(center: Vector, radius: Number) -> Self`: The circle of `radius` around `center`.
* `Circle::fn contains(&self, p: Player) -> Bool`: Whether `p` is inside.
* `Circle::fn players(&self, team: Team) -> Array<Player>`: The living players of `team` inside.
* `Circle::fn holders(&self, team: Team) -> Number`: How many living players of `team` are inside.
* `Circle::fn held_by_one(&self) -> Bool`: Whether exactly one team has living players inside.
* `Circle::fn show(&self, color: Color)`: Draws it for everyone, in `color`; the ring follows the circle.
* `struct Box`: A box with opposite corners `lo` and `hi`.
* `Box::fn between(a: Vector, b: Vector) -> Self`: The box between two corners, in any order.
* `Box::fn contains(&self, p: Player) -> Bool`: Whether `p` stands inside.
* `Box::fn players(&self, team: Team) -> Array<Player>`: The living players of `team` inside.
