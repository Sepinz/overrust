# Testing a mode

`overrust test` runs the `#[test]` functions of a program in the
simulator, so the rules of a mode can be checked on every change without
opening the game.

```rust
global round: Number = 0;
global kills: Number = 0;

rule "count kills" on player_died {
    kills += 1;
    if kills >= 2 {
        round += 1;
        kills = 0;
    }
}

#[test]
fn two_deaths_end_a_round() {
    kill(all_players(Team::Team1));
    wait(0.1);
    assert_eq(round, 1, "two deaths end a round");
    assert_eq(kills, 0);
}
```

```text
$ overrust test main.ovr
running 1 test
test two_deaths_end_a_round ... ok (0.13 s)

test result: ok. 1 passed; 0 failed
```

A failing test names the line of its assert:

```text
test one_death_does_not ... FAILED
    main.ovr:24: round == 1
```

The exit status is 1 if any test fails, so a CI job can run it as it is.

## Writing tests

A test is a function with `#[test]`, with no parameters and no return
value. Its body is ordinary OverRust: it can set variables, call the
mode's functions and subroutines, use actions (`kill`, `damage`, `heal`,
`teleport`, ...) and `wait`. `return` ends it early and it still passes.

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
never emit them, and they cost the mode no elements. `check` does not look
inside them either; `test` reports their errors.

## How a test runs

Each test is compiled on its own, with the whole program, through the
same pipeline and the same options as `compile` (`--no-opt`, `--goal`,
`--experimental` and so on). It becomes one more rule, last in the
output:

```text
rule("test: two_deaths_end_a_round")
{
	event
	{
		Ongoing - Global;
	}

	actions
	{
		...
		Log To Inspector(Custom String("[test] passed"));
	}
}
```

A failed check logs `[test] failed: ` and its message to the Inspector and
aborts the rule. The Workshop text is read back and run in the simulator,
and the test's result is read from those Inspector logs. Because the
result is in the build itself, a test can also be run in the game:
`overrust compile main.ovr --test two_deaths_end_a_round` writes that
build, and after pasting it the Inspector shows `[test] passed` or the
failure.

The simulated world is the one `simulate` uses (two players in each team),
with one difference: nothing happens in it unless an action makes it
happen. Players do not die, deal damage or score on their own, so a test
gets the same result on every run. Deaths that actions cause still fire
`Player Died` rules, as in the game.

A test ends when its rule does. A test that has not ended after 10
seconds of game time fails (`--seconds N` changes the limit), and so does
one that runs too many actions in one tick, which would crash a server.

## Options

| Option | |
|---|---|
| `--filter TEXT` | Run only the tests whose names contain `TEXT`. |
| `--seconds N` | Fail a test that has not ended after `N` seconds (default 10). |

The build options of `compile` apply to every test.

## Not covered yet

The test world has no scripted player input yet: a test cannot yet make a
player press a button, pick a hero, join or leave, deal a final blow or
earn an elimination. Values the simulator does not model (a button being
held, line of sight) return its usual stand-in values. These are the next
steps, with a JSON report for CI.
