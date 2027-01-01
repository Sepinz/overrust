# Tutorial: a mode in five steps

You will build a small team mode, Lightline: the host puts a beacon on the
map, a team that stands on it alone captures it, and a captured beacon
scores a point a second. Each step is a mode you can play, with tests that
run without the game. The whole of it is under 600 of the Workshop's 32,768
elements.

You need `overrust` ([Getting started](getting-started.md)) and no Rust: what
the page uses of the language it explains. The finished steps are in
[examples/tutorial](../examples/tutorial): `step1.ovr` to `step4.ovr`, and
`main.ovr` for the fifth. If something does not work, compare your file with
the step's.

`std::entity`, `std::ui` and `Stage` and `Clock`, which the tutorial uses,
are marked unstable: a later release may change their names.

## Step 1: a beacon on the ground

```text
overrust new lightline
cd lightline
```

Open `main.ovr`, keep its `settings` block, and replace everything below it
with this:

```rust
use std::entity::{Fx, Marker};
use std::round::Stage;
use std::zone::Circle;

const BEACON_RADIUS: Number = 5;

global stage: Stage;
global beacon: Circle;

rule "Place the beacon" {
    wait_until(is_button_held(host_player(), Button::Interact), 9999);
    beacon = Circle::at(host_player().position(), BEACON_RADIUS);
    let _ = Fx::at(Effect::Ring, || beacon.center, BEACON_RADIUS, Color::White);
    let _ = Marker::over(Icon::Flag, || beacon.center + vector(0, 3, 0), Color::White);
    stage.begin();
}
```

* `use` takes types from the standard library. A `Circle` is a place and a
  radius; a `Stage` says whether the match is in setup, being played or over.
* `global` declares a variable of the whole game. `const` names a number and
  costs no variable.
* A rule without `on` and without `when` runs once, when the match starts.
  This one waits for the host to press Interact, for at most 9999 seconds,
  the last argument of `wait_until`.
* `|| beacon.center` is a **closure**: not the value now, but how to get it.
  The game reads it again for as long as the ring exists, so the ring is
  always where `beacon` is.
* `let` names a value inside a rule, and `let _ =` drops it. `Fx::at` gives
  back a handle, by which a mode can remove the ring later. This one never
  does.
* A line that starts with `//` or `///` is a comment.

Putting the beacon where the host stands lets the mode run on any map, with
no coordinates to look up.

Now a test. `place` is a function of our own that does what the host does,
and `#[test(players: 2)]` marks a test with two players, one in each team. Add
both at the end of the file. From here on, new tests go at the end, and new
rules and functions above the first test.

```rust
/// Puts the beacon where the host stands, as the host does in the game.
fn place() {
    start_holding_button(host_player(), Button::Interact);
    wait(0.1);
    stop_holding_button(host_player(), Button::Interact);
}

#[test(players: 2)]
fn the_host_places_the_beacon() {
    teleport(host_player(), vector(10, 0, 0));
    wait(0.1);
    assert(stage.in_setup());
    place();
    assert(stage.is_playing());
    assert(beacon.contains(host_player()));
    assert_eq(entity_count(), 2, "a ring and an icon");
}
```

```text
$ overrust test
running 1 test
test the_host_places_the_beacon ... ok (1.23 s)
    rests on 2 assumed (entity.reevaluation, sched.wait-until)

test result: ok. 1 passed; 0 failed
```

`overrust check` looks for errors and warnings without running anything, and
prints nothing when there are none.

The line `rests on` under a test names what the simulator takes for granted:
things nobody has measured in the game yet ("assumed", "unknown"), or in
which it is known to differ ("contradicted", [fidelity.md](fidelity.md)). The
test passed; the line says what to look at in the game.

To play it, `overrust compile -o mode.txt`, copy the file's text, and paste
it in the Workshop with **Paste Rule Set**. In VS Code `Ctrl+Shift+B`
compiles and copies. Alone in the lobby you can place the beacon and, from
step 2 on, capture it; to see it contested, somebody of the other team has to
stand on it.

## Step 2: capturing it

Below `BEACON_RADIUS`, add two numbers and a type:

```rust
/// Progress a second, of 100.
const CAPTURE_RATE: Number = 20;
/// Seconds between two checks of the beacon.
const TICK: Number = 0.25;

enum Owner {
    Nobody,
    Team1,
    Team2,
}
```

An `enum` is one of a few names. In the game it is a number, and the
compiler refuses to compare it with anything else. A variable of this type
starts as the first name, `Nobody`.

Below `global beacon`, add the state of the capture, and the colour each
owner has:

```rust
global owner: Owner;
/// Who is capturing the beacon, and how far they are, 0 to 100.
global capturer: Owner;
global progress: Number;

fn color_of(who: Owner) -> Color {
    if who == Owner::Team1 {
        Color::Team1
    } else if who == Owner::Team2 {
        Color::Team2
    } else {
        Color::White
    }
}
```

In "Place the beacon", give the ring and the icon a colour that changes, by
replacing the two lines that make them:

```rust
    let _ = Fx::follow_live(Effect::Ring, || beacon.center, || BEACON_RADIUS, || color_of(owner));
    let _ = Marker::over_live(Icon::Flag, || beacon.center + vector(0, 3, 0), || color_of(owner));
```

A plain `Color::White` is fixed when the ring is made. `|| color_of(owner)`
is a closure, so the ring changes colour when `owner` does.

Then the capture itself, above the tests:

```rust
/// `team` stands on the beacon alone.
fn advance(team: Owner) {
    if owner == team {
        progress = 0;
    } else {
        if capturer != team {
            capturer = team;
            progress = 0;
        }
        progress += CAPTURE_RATE * TICK;
        if progress >= 100 {
            owner = team;
            progress = 0;
        }
    }
}

rule "Capture" when stage.is_playing() {
    let ones = beacon.holders(Team::Team1);
    let twos = beacon.holders(Team::Team2);
    if ones > 0 && twos == 0 {
        advance(Owner::Team1);
    } else if twos > 0 && ones == 0 {
        advance(Owner::Team2);
    }
    wait(TICK);
    loop_if_condition_is_true();
}
```

* `when` makes the rule wait until its condition is true. A rule runs once
  each time the condition becomes true, so it ends with
  `loop_if_condition_is_true()` to go round again.
* The `wait` before it matters: a loop without one is the usual way to crash
  a Workshop server.
* `beacon.holders(Team::Team1)` counts the living players of Team 1 on it.
* While nobody stands on the beacon, or both teams do, the progress stays as
  it is. It goes back to 0 when the owner stands on the beacon alone, and
  when the other team begins to capture.
* `advance` is an ordinary function. It costs no subroutine: the compiler
  puts its actions where it is called.

The tests. `players_in_slot(0, Team::Team2)` is the first player of Team 2,
and a test moves players with `teleport`:

```rust
#[test(players: 2, seconds: 20)]
fn a_team_alone_on_the_beacon_captures_it() {
    teleport(players_in_slot(0, Team::Team2), vector(50, 0, 0));
    place();
    wait(2);
    assert(owner == Owner::Nobody);
    assert(progress > 0);
    wait(4);
    assert(owner == Owner::Team1);
}

#[test(players: 2, seconds: 20)]
fn nothing_moves_while_both_teams_stand_on_it() {
    teleport(players_in_slot(0, Team::Team2), host_player().position());
    place();
    wait(3);
    assert_eq(progress, 0);
}
```

A test has 10 seconds unless it says otherwise; `seconds: 20` gives it more.

## Step 3: score, clock and winner

Another line with the other `use` lines:

```rust
use std::timer::Clock;
```

Two constants below `TICK`:

```rust
const WIN_SCORE: Number = 60;
const MATCH_TIME: Number = 300;
```

Three variables below `progress`:

```rust
global score1: Number;
global score2: Number;
global clock: Clock;
```

In "Place the beacon", add this line just above `stage.begin();`:

```rust
    clock.start(MATCH_TIME);
```

And the rules of the match, above the tests:

```rust
rule "Score" when stage.is_playing() && owner != Owner::Nobody {
    wait(1, WaitBehavior::AbortWhenFalse);
    if owner == Owner::Team1 {
        score1 += 1;
    } else {
        score2 += 1;
    }
    loop_if_condition_is_true();
}

rule "Target reached" when stage.is_playing() && (score1 >= WIN_SCORE || score2 >= WIN_SCORE) {
    finish_match();
}

rule "Time is up" when stage.is_playing() {
    wait(clock.remaining(), WaitBehavior::AbortWhenFalse);
    finish_match();
}

#[subroutine(global)]
fn finish_match() {
    stage.finish();
    clock.pause();
    if score1 > score2 {
        big_message(all_players(), "Team 1 wins!");
        declare_team_victory(Team::Team1);
    } else if score2 > score1 {
        big_message(all_players(), "Team 2 wins!");
        declare_team_victory(Team::Team2);
    } else {
        big_message(all_players(), "A draw!");
        declare_match_draw();
    }
}
```

* `WaitBehavior::AbortWhenFalse` stops the wait, and the rule, when the
  condition stops being true. That way a match won early does not end a
  second time when the clock runs out.
* The owner scores without standing on the beacon. The point goes to the team
  that holds it when the second is up.
* "Time is up" waits for the clock instead of asking it in its condition. A
  condition that reads a clock is checked all the time; a wait costs nothing
  until it ends.
* `#[subroutine(global)]` makes `finish_match` a Workshop subroutine: two
  rules call it, and its actions are in the mode once.

```rust
#[test(players: 2, seconds: 20)]
fn the_owner_scores_a_point_a_second() {
    place();
    teleport(host_player(), vector(50, 0, 0));
    owner = Owner::Team2;
    wait(5.1);
    assert_eq(score2, 5);
    assert_eq(score1, 0);
}

#[test(players: 2)]
fn the_first_to_the_target_wins() {
    place();
    score1 = WIN_SCORE;
    wait(0.1);
    assert(stage.is_finished());
    assert(clock.is_paused());
}

#[test(players: 2, seconds: 400)]
fn the_clock_ends_the_match() {
    place();
    teleport(host_player(), vector(50, 0, 0));
    wait(MATCH_TIME - 1);
    assert(stage.is_playing());
    wait(1.1);
    assert(stage.is_finished());
}
```

The last test plays five minutes in a moment. The two tests that end the
match also say `1 contradicted (ignored:declare_team_victory)`, or
`declare_match_draw`: the simulator has no victory screen, so that is one to
see in the game. Below the tests stands a line that `--fidelity strict` would
fail them; without that option they pass, and that is expected here.

## Step 4: what everyone sees

Add a `use` line:

```rust
use std::ui::{top, bar_at};
```

Below `color_of`, add the texts:

```rust
fn name_of(who: Owner) -> String {
    if who == Owner::Team1 {
        "Team 1"
    } else if who == Owner::Team2 {
        "Team 2"
    } else {
        "Nobody"
    }
}

fn headline() -> String {
    if stage.in_setup() {
        "Host: hold Interact to place the beacon"
    } else {
        format!("{} s", clock.seconds_left())
    }
}

rule "Texts" {
    let _ = top(|| headline());
    let _ = top(|| format!("Team 1: {}", score1), sort: 1, color: Color::Team1);
    let _ = top(|| format!("Team 2: {}", score2), sort: 2, color: Color::Team2);
}
```

And a bar over the beacon, in "Place the beacon", above `clock.start`:

```rust
    let _ = bar_at(
        || beacon.center + vector(0, 2, 0),
        || progress,
        || format!("Held by {}", name_of(owner)),
    );
```

* `format!("{} s", x)` makes a text with `x` in place of `{}`.
* `sort: 1` gives an argument by its name. The others keep their defaults.
* A function gives back its last line, when that has no `;` after it.

Every text is made once, and its closures keep it up to date. A loop that
makes a text again and again is the other usual mistake: the game
shows at most 128 texts, and new ones do not appear. The compiler warns about
it (W0605).

The test counts them:

```rust
#[test(players: 2)]
fn the_texts_are_made_once() {
    assert_eq(text_count(), 3);
    place();
    assert_eq(text_count(), 4, "three lines and the beacon's bar");
}
```

## Step 5: a line for each player

Last, each player sees how long they have stood on the beacon. Change two
`use` lines:

```rust
use std::entity::{Fx, Hud, Marker, Pool};

use std::ui::{top, left_for, bar_at};
```

A constant below `MATCH_TIME`, and three variables below `clock`:

```rust
/// A lobby has at most 12 players.
const LINES_MAX: Number = 12;

global lines: Pool<Hud> = Pool::empty();
global sweep: Bool;

player beacon_time: Number;
```

`player` declares a variable every player has for themselves. In a rule
`on each_player`, `beacon_time` is that player's own; elsewhere you say whose,
as in `p.beacon_time`. The new rules:

```rust
rule "On the beacon" on each_player
    when stage.is_playing() && event_player().is_alive() && beacon.contains(event_player()) {
    wait(1, WaitBehavior::AbortWhenFalse);
    beacon_time += 1;
    loop_if_condition_is_true();
}

rule "A line for each player" {
    loop {
        for p in all_players() {
            if !lines.holds(p) {
                lines.keep(
                    left_for(
                        || evaluate_once(p),
                        || format!("On the beacon: {} s", evaluate_once(p).beacon_time),
                    ),
                    p,
                    LINES_MAX,
                );
            }
        }
        wait(1);
    }
}

rule "Somebody left" on left {
    sweep = true;
}

rule "Remove the lines of those who left" when sweep {
    sweep = false;
    wait(1);
    lines.release_gone();
    loop_if_condition_is_true();
}
```

* `event_player()` is the player the rule runs for.
* "On the beacon" counts whole seconds: a player who steps off before a second
  is up loses that part, each time.
* `loop` repeats for ever, and `for p in all_players()` goes through the
  players one by one, with `p` as the one it is at.
* A `Pool` keeps texts or effects with the player each belongs to:
  `lines.keep(text, p, LINES_MAX)` keeps `text` as `p`'s.
* `evaluate_once(p)` fixes the player when the text is made. Without it the
  text would follow the loop's variable and not stay with its player. Neither
  `check` nor these tests notice that, so remember it for texts in loops.
* A player who leaves takes nothing along: their text stays and counts
  towards the 128. The last two rules remove it. The library does not do it
  behind your back, because in OverRust a library never adds a rule to your
  mode ([std::entity](std/entity.md) has the rules to copy).

There are more texts now, so replace the test of step 4, and add two:

```rust
#[test(players: 2)]
fn the_texts_are_made_once() {
    wait(1);
    assert_eq(text_count(), 5, "three for everyone, one for each player");
    place();
    assert_eq(text_count(), 6, "and the beacon's bar");
}

#[test(players: 2)]
fn time_on_the_beacon_counts_for_each_player() {
    let away = players_in_slot(0, Team::Team2);
    teleport(away, vector(50, 0, 0));
    place();
    wait(3.1);
    assert_eq(host_player().beacon_time, 3);
    assert_eq(away.beacon_time, 0);
}

#[test(players: 2, seconds: 20)]
fn a_line_goes_when_its_player_leaves() {
    create_dummy_bot(Hero::Ana, Team::Team2, 1, vector(50, 0, 0), vector(1, 0, 0));
    wait(2);
    assert_eq(lines.len(), 3);
    destroy_dummy_bot(Team::Team2, 1);
    wait(2.5);
    assert_eq(lines.len(), 2);
}
```

Most tests now say `contradicted (cond.sampled)` too. That is the condition of
"On the beacon": it reads where a player stands, which changes all the time,
and the simulator looks at it at other moments than the game does. In the
game a step on or off the beacon may be noticed a little later than here, and
a very short one not at all.

It is also the most expensive condition of the mode, and `overrust cost` lists
it first. A mode with many zones would look less often, as "Capture" does.

## Before you publish

```text
overrust check               # errors and warnings: there should be none
overrust test                # 9 passed
overrust stats               # elements and variables used
overrust cost                # see "busiest rules": what works hardest
overrust compile -o mode.txt
```

Then play it with other people: the simulator does not know your map, and
does not lag.

## From here to the full Lightline

[examples/flagship](../examples/flagship) is the mode this one was cut from,
in 830 lines without its tests. It adds:

| | Where |
|---|---|
| Three beacons, captured in order, one of them moving | `beacons.ovr`: the beacons are an array of a `struct` |
| Rounds, overtime and best of three | `main.ovr`, from `rule "Match setup"` on |
| A speed boost and an aura for those who capture | `main.ovr`: `grant_momentum` |
| A board of the best players | `hud.ovr` |
| Clean-up when players leave or a round ends | `glue.ovr` |

Good first changes to your own:

* **Overtime.** `Stage` has `overtime()` and `in_overtime()`. When the time is
  up and both teams stand on the beacon, play on until one of them leaves.
  [examples/koth-std](../examples/koth-std) has an overtime to look at.
* **A beacon that moves.** Set `beacon.center` every minute: the ring, the icon
  and the bar follow.
* **Files.** Move the texts to `hud.ovr` and write `mod hud;` in `main.ovr`.

More: [the language](language.md), [testing](testing.md), [the standard
library](std.md).
