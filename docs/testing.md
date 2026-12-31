# Testing a mode

`overrust test` runs the `#[test]` functions of a program in the
simulator, so the rules of a mode can be checked on every change without
opening the game.

```rust
global round: Number = 0;

rule "score eliminations" on elimination {
    modify_player_score(event_player(), 1);
    if score_of(event_player()) >= 3 {
        round += 1;
    }
}

#[test(players: 2)]
fn three_eliminations_end_a_round() {
    let a = players_in_slot(0, Team::Team1);
    let b = players_in_slot(0, Team::Team2);
    for i in 0..3 {
        kill(b, a);
        wait(0.1);
        resurrect(b);
    }
    assert_eq(score_of(a), 3);
    assert_eq(round, 1, "three eliminations end a round");
}
```

```text
$ overrust test main.ovr
running 1 test
test three_eliminations_end_a_round ... ok (1.34 s)

test result: ok. 1 passed; 0 failed
```

A failing test names the line of its check and lists the last actions
the program took on the game (up to eight), each with its time and
source line. With `>= 4` in the rule:

```text
test three_eliminations_end_a_round ... FAILED
    main.ovr:20: three eliminations end a round (0 != 1)
    last actions on the game:
       1.01 s  Modify Player Score(Player 0, 1)  [main.ovr:4]
       1.10 s  Resurrect(Player 1)  [main.ovr:17]
       1.10 s  Kill(Player 1, Player 0)  [main.ovr:15]
       1.12 s  Modify Player Score(Player 0, 1)  [main.ovr:4]
       ...
```

The exit status is 1 if any test fails, so a CI job can run it as it is.

## Writing tests

A test is a function with `#[test]`, with no parameters and no return
value. Its body is ordinary OverRust: it can set variables, call the
mode's functions and subroutines, use actions and `wait`. `return` ends
it early and it still passes.

| Check | Fails when |
|---|---|
| `assert(condition)` | the condition is false |
| `assert(condition, "message")` | the same, with the message in the report |
| `assert_eq(a, b)` | `a != b`; the report shows both values (`x + 1 == 6 (5 != 6)`) |
| `assert_eq(a, b, "message")` | the same, with the message |

A failed check ends the test. Without a message, the report shows the
check's own source text. `assert` and `assert_eq` can be used in a test
and in the functions a test calls; anywhere else they are errors.

Tests are left out of every other build: `compile`, `stats` and the rest
never emit them, and they cost the mode no elements. Their errors are
still errors of every build: `check`, `compile` and the language server
report a type error or an unknown name inside a test as they would
anywhere else. A build without a test is the same, byte for byte, as if
the program had no tests: what only a test uses, such as a package of test
helpers with its rules and variables, is in that test's build alone. A
rule or function of the mode cannot call a test (E0477); one test can call
another. The tests of a package are that package's own: they are not read
when a program uses it.

Only `#[test]` functions are left out this way. An ordinary function that
only tests call, or a `use` that only they need, is part of the program: if
it names a package, that package's rules and the variables they use are in
the mode. Name the package by its path inside the test itself
(`kit::twice(2)`) to keep it out.

A test calls a copy of each `#[subroutine]` it runs (`name_test`), with
its parameters, result and locals in global variables of its own; the
mode's rules of the test build still run `name` itself, compiled exactly as
`overrust compile` compiles it. So what the test passes changes nothing in
the mode (a parameter every rule passes the same literal stays that
literal there), and the test shares no variable with the mode's calls.
Calling a subroutine from a test therefore covers what it computes, not
that several players can be in it at once. To cover that, let the test
cause the event whose rule runs it (`kill`, `damage`, ...) and check the
result. The copies take subroutines and variables of the test build only.

A test's build is the mode exactly as `overrust compile` gives it, then
the test's own rules: its rule, its copies of subroutines, and the rules of
packages only tests use (helpers the mode never reads). The mode is compiled
on its own first and left as it is; nothing the test adds is seen while it
is compiled. The test's rules share with the mode only the variables the
source declares, by name. Everything else they need (the copies'
parameters and locals, the test's locals, the variables of a helper
package the mode does not use) takes variables the mode leaves free, and
subroutine numbers after the mode's. A helper's initial values are set by a
rule of the test's that runs first, not in the mode's rules. A test that
needs more variables or subroutines than the mode leaves fails before it
runs, saying how many it needs and how many are left (E0476). Its
elements do not count against the Workshop's limit: a test's build is only
simulated, never pasted into the game, so a mode near 32,768 elements can
still be tested. Only declared variables are shared by name: the names the
compiler makes (`_tmp0`, `_hoist0`, a subroutine's parameters) never are.

So a test checks two things differently. What it calls (a function, or
its copy of a subroutine) is compiled into the test's own rules, without
the passes that work over the whole mode (moving code out of loops,
outlining, constant tables): it checks what that code computes, not the
optimised form the mode ships. What it watches the mode do (a rule that
runs on an event the test causes, a variable the mode sets) is the
shipped code itself.

`overrust test` still compares the mode's rules in each test's build with
what `overrust compile` gives, the names the compiler makes apart. Should
they ever differ, the test is not run and fails, naming the rule: a test
never passes against a mode that is not the one shipped.

The debugger (`overrust debug --test`) runs a test's build compiled as a
whole, with its debug information, not put together this way, and says so
when it starts: the mode's rules there may differ from what ships.

### Settings

A test can set up its own world:

```rust
#[test(players: 6, seed: 42, seconds: 60)]
fn a_full_lobby() { ... }
```

| Setting | Meaning | Default |
|---|---|---|
| `players: N` | players present at the start, 0 to 24, in alternating teams (Team 1 slot 0, Team 2 slot 0, Team 1 slot 1, ...) | 4 |
| `seed: N` | the seed of `random_integer`, `random_real` and the other random values | fixed |
| `seconds: N` | fail the test if it has not ended after `N` seconds of game time | 10, or `--seconds` |
| `events: N` | also fire random game events (damage, deaths, ...) about `N` times per player per minute, for tests that must hold up under noise | 0 |

Settings are checked like the rest of the program (E0478): an unknown
name, a negative or fractional number or too many players is an error in
every build.

`#[ignore]` under `#[test]` skips a test. It still compiles and is checked;
it runs when it is asked for by its exact name (`--filter name`) or with
`--ignored`.

## The test world

The world a test runs in is built so that a test gets the same result on
every run and sees exactly what its own actions cause:

* Nothing happens unless an action makes it happen. Players do not move,
  take damage, die or score on their own (unless `events:` is set).
* The global rules' first pass runs before anyone is present: there it
  sees no player, no host and a player count of 0 (measured in game,
  `s1-init-order`, 2026-12-07). The players present at the start join
  later: the host 60 ticks (0.96 s) after that pass, each further player
  one tick after the one before, each firing `Player Joined Match`; only
  a real join fires it (not the random events of `events:`). In the game
  the host joined 49 to 84 ticks after the pass, varying from run to run
  (`evidence/join-tick-2026-12-07`), so the 60 is a stand-in
  (`sched.join-tick`): `--fidelity strict` runs every test with players
  again with the host joining 49 and 84 ticks after the pass, the
  earliest and latest measured. The spread is not modelled either: in the
  game lobby AI joined over the 21 to 26 ticks after the host, here one
  tick apart. A dummy bot is present as soon as it is made; one made in
  a starting player's slot before that player joins leaves the match when
  they join, and the player takes the slot, in any slot of either team
  (`sched.join-slot`, `sched.join-slot-other`). The bot fires `Player
  Left Match`; there `Hero Of` and `Slot Of` of `Event Player` read 0
  and `Team Of` reads `All Teams` (`sched.join-slot-left`). All of that
  is measured, for a bot that gave way; the simulator reads any player
  who has left the same way. A bot that gave way stays for the tick the
  player joins and leaves at the start of the next (`sched.join-slot-tick`,
  JF); only a `Player Left Match` rule with no filter sees its leave
  (`sched.join-slot-left`, JF). A bot a `Destroy Dummy Bot` removes fires it
  too, in `simulate --scenario bots` as in `test` (`sched.destroy-left`:
  an unfiltered rule measured, T8; a filtered one assumed).
  A player's `Player Joined Match` rules run before its `Ongoing - Each Player`
  rules, wherever they are in the list, at the start and for a dummy bot
  (measured in game, row 2j D4 and D9, 2026-12-07).
* `damage(victim, damager, amount)` lowers health and fires `Player Took
  Damage` for the victim and `Player Dealt Damage` for the damager, with
  `Attacker`, `Victim` and `Event Damage` set. `Event Damage` is what was
  dealt: never more than the health that was left.
* `heal(healee, healer, amount)` fires `Player Received Healing` and
  `Player Dealt Healing` with `Healer`, `Healee` and `Event Healing`, only
  for health actually healed (none at full health). For 2 to 3 seconds
  after damage from the other team a heal gives only part of its amount:
  70%, or 85% to Reinhardt (Ana, Soldier: 76 and Reinhardt were read in
  game; the simulator takes 2.5 seconds, and 70% for every other hero). To
  hurt a player in a test without this, use `damage(p, null, amount)`.
  `set_healing_received` changes what a heal gives; `set_healing_dealt`
  does not.
* Damage and healing with no source (`null`) change health but fire no
  event, as in the game.
* `kill(player, killer)`, or damage that leaves no health, fires `Player
  Died` (with `Attacker` the killer, or the player itself when the killer
  is `null`) and, when the killer is another
  player, `Player Dealt Final Blow` and `Player Earned Elimination` for
  the killer. `resurrect` and `respawn` restore the player. Otherwise a
  dead player respawns after 10.1 seconds, as in Skirmish (other modes were
  not read), or sooner after `set_respawn_max_time`: 2 seconds less than the
  maximum, and at least 2, a rule that fits the maximums read (1, 3 and 6). A
  test runs for 10 seconds unless it says otherwise, so one that waits for a
  respawn needs `#[test(seconds: 15)]` or more.
* `create_dummy_bot` adds a player, which fires `Player Joined Match` and
  runs the mode's player rules; `destroy_dummy_bot` and
  `destroy_all_dummy_bots` remove it, firing `Player Left Match`. Counts
  such as `number_of_players()` follow.
* `text_count()` is the number of HUD, in-world and progress bar texts
  that exist, and `entity_count()` the effects, beam effects and icons:
  each create action adds one, its destroy action (given the id from
  `last_text_id()` or `last_created_entity()`) or the destroy-all action
  removes them. `damage_modification_count()` and
  `healing_modification_count()` count the modifications started and not
  stopped. What the game counts is checked by `verify/limits.ow` (L2,
  L3); texts made for a player who leaves stay (L6). At most 128 texts
  exist, as in the game: a create action beyond them makes nothing and
  leaves `last_text_id()` as it was (L1, 2026-12-01; warnings W0606 and
  W0651 point at it).
* `start_holding_button` and `stop_holding_button` hold and release a
  button for `is_button_held`. `press_button` does not make
  `is_button_held` true (in the game it does not start an
  `is_button_held` rule, T9).
* The score actions follow the mode: Skirmish ignores them in the game
  (T14), while the simulator always applies them.
* `start_forcing_player_to_be_hero` sets `hero_of`;
  `set_player_score`, `modify_player_score`, `set_team_score` and
  `modify_team_score` set `score_of` and `team_score`.
* `host_player()` is the first player who is not a bot, and nobody is in a
  spawn room. The host is that player in `simulate`, `cost`, `compare` and
  the optimiser's profile too, and nobody before the players join. Only bots
  leave a simulated match, so who the host is after the host leaves is not
  modelled.
* An event an action causes reaches the rules in the next tick: it never
  interrupts the rule that acted. Several events of one kind for one
  player (one `kill` of three players credits the killer three final
  blows) reach the rules in the same tick, in order, so a rule that does not
  wait runs for each, one run after the other. Where several rules take them,
  each runs for all of them before the next rule does (not checked in game).
  A rule still running for a player does not start again for a new event of
  that player; the event is dropped.
* A player who has left runs no more rules but `Player Left Match`, and
  is no longer a bot or counted.

Values the world does not model (line of sight, facing, ultimate charge,
...) answer the simulator's usual stand-in values; a test should not
rely on them.

### What a text or effect shows

A test can read what a living text, effect, beam or icon shows now. These
values exist only in tests: the game has no such value, so a mode's rule
or function that uses one is an error (E0474), and a test build that
holds one (`overrust compile --test NAME`) cannot be pasted into the game,
and OverRust refuses it as Workshop text input too (E0474).

| Value | Gives |
|---|---|
| `shown_string(id, viewer)` | the text's strings as `viewer` sees them, joined by new lines (a HUD text's header, subheader and text; an in-world text's; a progress bar's label), leaving out null and empty ones |
| `shown_to(id, player)` | whether `player` sees it (its `visible_to` holds them) |
| `shown_color(id, viewer)` | its colour as `viewer` sees it: an effect's, icon's or beam's, a progress bar's bar, a HUD or in-world text's first shown line |
| `shown_sort_order(id)` | a HUD text's or HUD progress bar's sort order |
| `shown_value(id)` | a progress bar's value |
| `shown_position(id)` | where an in-world text, in-world bar, effect or icon stands; a beam's start |
| `shown_radius(id)` | an effect's radius |

`id` is what `last_text_id()` or `last_created_entity()` gave, or a
`std::entity` handle's `raw()` (a pool's `raw_at(i)` and `raw_of(player)`
for the handles it keeps). An id that names nothing alive gives null, and
`shown_to` false; so do `shown_string` and `shown_color` for a viewer who
does not see it. A query asks for something the entity does not have (a
HUD text's radius) gives null.

Each part is read the way the game keeps it. A part the creation's
re-evaluation option names (`Visible To and String`: the viewers and the
strings) is evaluated again when the test asks, in the context the rule
that made it had (its event player, its event's values), with each
`Evaluate Once` inside it kept from the creation and `Local Player` the
viewer asked about. Any other part is what the creation evaluated. So a
test sees a text follow a variable, or not:

```rust
global score: Number;
global line: Any;

rule "HUD" {
    create_hud_text(all_players(), format!("Score {}", score), sort_order: 3,
        reevaluation: HudReevaluation::VisibleToAndString);
    line = last_text_id();
}

#[test(players: 2)]
fn the_line_follows_the_score() {
    let p = players_in_slot(0, Team::Team1);
    assert_eq(shown_string(line, p), "Score 0");
    score = 7;
    assert_eq(shown_string(line, p), "Score 7");
    assert_eq(shown_sort_order(line), 3);
}
```

With `HudReevaluation::VisibleTo` the second check fails (`Score 0 !=
Score 7`): the string is the creation's. The answer is what the entity
shows from this tick's re-evaluation on: a test that sets a variable and
asks at once sees the new value. A test that reads these values rests on
`entity.shown` (assumed): when the game re-evaluates, how it treats a
viewer's `Local Player` and what it shows to whom are the simulator's
reading of the Workshop's names, not measured (`docs/fidelity.md`). The
simulator keeps what entities show only for a test that asks, so no other
run pays for it.

### What a test rests on

A run records each behaviour it relied on that is not measured in game:
a value the world does not model, an action it ignores (such as
`set_status`), an `==` or `<` between two numbers that differ by less
than 0.1% (the game's `==` has a tolerance of unmeasured size; the
simulator holds numbers within 1/65536 equal, absolute, inside the
bounds checks A16 and X9 set), a
player event on the world's random schedule, and so on. A passing or
failing test lists them, most doubtful first:

```text
test frozen_players_cannot_score ... ok (2.10 s)
    rests on 1 contradicted (ignored:set_status); 1 unknown (oracle:ultimate_charge_percent)
```

*Contradicted* means the game is known to behave otherwise, *unknown*
that there is no basis for the simulator's choice, *assumed* a
reasonable choice not checked in game. `docs/fidelity.md` lists every
one. `--fidelity strict` fails a test that passes only by relying on
something contradicted or unknown, so such a test cannot pass by
accident in CI. Where the doubt is the schedule, strict mode runs the
test again under the alternatives: all rules in list order, and player
rules before global rules, when it relied on their order
(`sched.order-mixed`; the default, from Q2, resumes the waits that end
first, then runs global rules, then player rules; a reading of 2026-12-31 had
a player rule run a tick later than that), conditions that read
sampled values re-checked only every 4 ticks when it relied on when
they see a change (`cond.sampled`, `cond.volatile`; the game saw about a
quarter of the rises of `Position Of`). A test with players in its world
is always run again twice, with the host joining at the earliest and at
the latest delay measured in game (49 and 84 ticks after the first
pass), whether or not it recorded `sched.join-tick`: that reliance
catches only a variable shared across the join window, while a run can
depend on the join tick in other ways (a time stamped by a join rule, a
player's timers against a global rule's). A verdict that changes fails
the test with the alternative named (which delay); a verdict that holds
settles that reliance. So strict takes about three times as long for a
test with players, even when nothing in it depends on the join tick.

A rule started because a random value in its conditions was drawn again
(`cond.random`) is never settled, so strict fails such a test: beside a
global nothing writes the game started such a rule 0 times, and no
alternative does that.

### What the game has confirmed

The test world's choices come from the game where it has been checked.
`verify/events.ow` checks the rest in game: each of its rows states what
the simulator predicts, and the simulator passes every row of it
(`conformance.rs`). Until it has been run, the rows marked *awaits the
game* are the simulator's best reading of the game, not a verified fact.

| Behaviour | Status |
|---|---|
| An event does not interrupt the rule whose action caused it | verified in game (A1, 2026-11-28) |
| Damage and healing with no source fire no event | verified in game (A1, 2026-11-28) |
| Event values are seen by subroutines the event rule calls | verified in game (A10, 2026-11-29) |
| A reused bot slot starts with its variables at 0 | verified in game (P1, 2026-11-28) |
| `Is Dead(p)` is `Not(Is Alive(p))` | verified in game (A9, 2026-11-29) |
| Damage and healing fire both events with their values; `Event Healing` is what was healed (T1 to T3) | verified in game (2026-12-01) |
| `Player Died`, final blow and elimination credit (T4, T6) | verified in game (2026-12-01) |
| `kill(p, null)`: `Attacker` is not null, no credit (T5) | seen in game (2026-12-01); the simulator uses the victim, which the next run checks |
| Joining and leaving (T7, T8) | verified in game (2026-12-01) |
| Holding buttons, forced heroes (T10, T11) | verified in game (2026-12-01) |
| `press_button` does not start an `is_button_held` rule (T9) | seen in game (2026-12-01); the simulator now agrees |
| Score actions (T14) | ignored by the game in Skirmish (2026-12-01); `events.ow` now runs in Team Deathmatch |
| An event reaches the rules one tick later (T12) | verified in game (0.02 s, 2026-12-01) |
| A rule busy with a wait does not start again for a second event (T13) | verified in game (2026-12-01) |
| Overkill damage reports the health left (T15) | verified in game (2026-12-01) |
| Healing at full health fires no event (T16) | verified in game (2026-12-01) |
| A heal gives less for 2 to 3 seconds after damage from the other team | verified in game for three heroes (2026-12-31); the exact end and other heroes are not |
| `set_player_health(p, 0)` leaves the player alive at 1 | verified in game (2026-12-31) |
| Two events of one kind in one tick run a rule with no wait twice (T17), both in the next tick | verified in game (2026-12-01, 2026-12-31) |
| Movement, abilities, line of sight, objectives, hero stats | not simulated: test these in game |

## How a test runs

Each test is compiled on its own, with the whole program, through the
same pipeline and the same options as `compile` (`--no-opt`, `--goal`,
`--experimental` and so on). It becomes one more rule, last in the
output:

```text
rule("test: three_eliminations_end_a_round")
{
	event
	{
		Ongoing - Global;
	}

	actions
	{
		Wait Until(Number Of Players(All Teams) >= 2, 5);
		Wait(0.016, Ignore Condition);
		...
		Log To Inspector(Custom String("[test] passed"));
	}
}
```

The test first waits until its `players` have joined, then one tick
more, so their own join rules have run. The global rules' first pass
runs before any player is present, and the players join about a second
later, over several ticks (both verified in game, 2026-12-07). The test
world seats the host 60 ticks (0.96 s) after the first pass and each
further player one tick later, so with the default four players a test
starts 64 ticks (1.02 s) in. The wait gives up
after 5 seconds, so a build pasted into a lobby with fewer players still
runs its test. A test with `players: 0` waits the one tick only.

A failed check logs `[test] failed: ` and its message to the Inspector and
aborts the rule. The Workshop text is read back and run in the test world,
and the result is read from those Inspector logs. Because the result is in
the build itself, a test can also be run in the game: `overrust compile
main.ovr --test three_eliminations_end_a_round` writes that build, and
after pasting it the Inspector shows `[test] passed` or the failure.

A test ends when its rule does. A test that has not ended in time fails,
and so does one that runs too many actions in one tick, which would crash
a server.

## Options

| Option | |
|---|---|
| `--filter TEXT` | Run only the tests whose names contain `TEXT`; an error (exit status 2) if none does, so a misspelt filter fails a CI job. |
| `--exact` | With `--filter`: run only the test named exactly `TEXT` (`--filter add --exact` does not run `add_more`); an error (exit status 2) if no test has that name, and without `--filter`. The editor's Run test lens and Test Explorer use it. |
| `--seconds N` | Time limit of the tests that set none (default 10). |
| `--seed N` | Run every test with random seed `N`, its own `seed:` included. |
| `--ignored` | Run the `#[ignore]` tests too. |
| `--fidelity strict` | Fail a passing test that relies on behaviour the simulator does not know (see *What a test rests on*); `--fidelity report`, the default, only lists it. |
| `--junit FILE` | Also write a JUnit XML report to `FILE`. |
| `--message-format json` | Print one JSON object per test, then a summary. |

The build options of `compile` apply to every test.

## Reports for CI

`--message-format json` prints one line per test and a summary line:

```json
{"type":"test","name":"adds","result":"passed","seconds":1.152}
{"type":"test","name":"wrong","result":"failed","message":"one is not two","file":"main.ovr","line":13,"location":"main.ovr:13","trace":["1.02 s  Small Message(...)  [main.ovr:12]"]}
{"type":"test","name":"slow","result":"ignored"}
{"type":"summary","passed":1,"failed":1,"ignored":1,"filtered":0}
```

`result` is `passed`, `failed` or `ignored`. A failure has its `message`
and, when the failing check is known, its `file`, `line` and `location`;
`trace` holds the last actions on the game. A failure with no location
(the time limit, a crash) has only `message` and `trace`.

A test that relied on behaviour not measured in game also has
`assumptions`, most doubtful first:

```json
{"type":"test","name":"differs","result":"passed","seconds":1.040,"assumptions":[{"id":"num.eq-tolerance","evidence":"unknown","count":1,"first_tick":64,"summary":"..."}]}
```

`evidence` is `contradicted`, `unknown` or `assumed`; `count` is how
often the run relied on it and `first_tick` when it first did.

`--junit report.xml` writes the same results in the JUnit XML format most
CI systems read: one `testcase` per test, with `failure` or `skipped`.

```yaml
- run: overrust test main.ovr --junit test-results.xml
```
