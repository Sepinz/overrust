# Changelog

All notable changes to OverRust. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/); before 1.0, a minor
version may change the language.

**Simulated work in the entries up to 1.0.0-rc.9** was counted with a rule
order the game does not use. Those figures are kept as written and are to be
measured again; elements, compile times and memory stand
([erratum](docs/qualification/errata-rule-order-work.md)).

## [Unreleased]

### Added

* W0116 also warns where the source says `Player` and the program puts several
  players there, through an `Any` or a cast (`all_players() as Player`), and an
  assignment to it is right for one player only. `p.x = p.x + 1` then added to
  each player's own number, and a row written at an index was the first
  player's for all, without a word. What is compiled does not change.
  The same where the value reads something of that player
  (`p.x = p.slot() + 1`), which is then one player's for all.
* W0117: a list literal of several types, `[1, "x"]`, where nothing says it is
  meant. What is read from it fitted everywhere, so a group of players could
  stand for one player without a word. Write `[Any]` where it is meant.
* `#[allow(W0116)]` and `#[allow(W0117)]`.

### Changed

* **A name that two `use package::*;` lines bring in** is an error where the
  program uses it (E0551); the first line was meant without a word, so a later
  version of a package could change what a program does. Name the one you mean:
  `use package::name;`. A package now wins over the standard library, whichever
  line is first.
* **An element that does not fit the written type of its list** is an error
  (E0313), also when the elements differ: `let xs: [Number] = [1, "x"]` was
  accepted, `["x", "y"]` was not.
* `--goal size` compiles programs of much repeated code faster again: the worst
  shape measured takes 30 to 47% fewer cycles than in rc.10, and fewer than in
  rc.9. Ordinary programs take 1 to 2% more at that goal. The output is the
  same.
* `std::zone::Spot` is marked unstable, like `Stage` and `Clock`: its names may
  change until modes outside this project have used it. It works as before.
* A program over the element limit at the default or speed goal says that the
  size it was made at leaves out what only `--goal size` does, and the error
  (E0501) names that goal. The warning used to claim it was used.

### Fixed

* `overrust remove` of the last dependency deleted a lockfile that a newer
  OverRust had written. It now stops and changes nothing, as the other commands
  do.
* An optimised build refused a loop condition read from a list literal
  (`while xs[1] as Bool`, E0536) that `--no-opt` accepts.
* Exit codes: a file that cannot be read, or no package where one is needed, is
  2 in every command; it was 1 in `fmt`, `trace`, `debug`, `fetch`, `update`,
  `tree` and `remove`. getting-started.md now lists the codes.
* The help left out `test --fidelity`, `simulate --limit`,
  `check --tick-budget`, and `--test NAME` of `check`, `stats`, `simulate`,
  `cost` and `explain`.
* A translation file that is not UTF-8 says so with its line.
* A source file that is not UTF-8 says so with its line, modules too, and
  `trace` and `debug` begin that message with `error`.
* Some sources made the compiler run for minutes or without end: structs that
  double their fields at each of 25 levels (now E0552, past 4,096 values), and
  thousands of nested type arguments or nested blocks in OverPy input (E0104).
* An enum field given a value with an error no longer says "internal error"
  besides.
* Two messages about a damaged lockfile named a command that does not exist;
  they say `overrust fetch`.

## [1.0.0-rc.10] - 2027-01-01

Programs that were wrong in the game, most of them without a warning, or that
it refused to import, are fixed or refused; the simulator runs rules, heals and compares as
the game was read to do; packages keep the versions they are locked to; and the
library has more parts for a mode's clock, stages, scoreboard and effects. It
has everything of 1.0.0-rc.9. How it was checked:
[docs/qualification/v1.0.0-rc.10.md](docs/qualification/v1.0.0-rc.10.md).

**Compile and paste a mode again** if it does one of these:

* adds to a list that was declared without a value (`global xs: [Number];`):
  the list begins with an extra 0;
* uses `std::ui::score_row` with a key that reads the player more than once:
  the number can be another player's (rc.9 warned: W0114);
* calls a `&self` method on a struct made in the same expression, and the
  method changes what the struct was made from.

Two more need a change in the source: an element of a row written on several
players at once gave all of them the first one's row, and is refused now
(E0550); and a constant typed `Any` could make a mode the game refuses to
import, which compiles to a form it takes or is refused (E0536).

**What can stop working:**

* **Private items of a package are private.** `use kit::*` brought them in too.
  Most programs that used one stop compiling, with a message. **Where the name
  also means something else, it now means that, without a message.**
* `use zone::two;` for a file loaded by `mod zone;` is an error (E0510) also in
  a program without packages. Remove the line.
* E0550 and E0536, as above. W0116 warns where the target may be several
  players, so `analyze --deny` and a CI check that allows no warnings can fail.
* **A test can fail** that relied on the old simulator: a result of another
  rule may come one tick later; a dead player respawns after 10.1 seconds and
  not 2; an array is not equal to a number; a heal gives less just after
  damage. So can `overrust test --fidelity strict`.
* **`overrust.lock` gets version 2 where a package is pinned to a tag that is
  no version** (`--tag beta`). OverRust up to 1.0.0-rc.9 refuses that file.
  Other lockfiles stay as they are. A lockfile that cannot be read is an error
  and is no longer written anew.
* **Work figures of `overrust cost` cannot be compared with those of an older
  version.** The simulator runs rules in another order and counts
  `If-Then-Else` in full. Measure both outputs with one version.

Of the 48 OverPy programs measured, in all:

| Elements | rc.9 | rc.10 | |
|---|---|---|---|
| default goal | 576,804 | 576,493 | -0.05% |
| `--goal speed` | 577,534 | 577,259 | -0.05% |
| `--goal size` | 553,752 | 553,276 | -0.09% |

**What it costs:** compile time is level in all over those programs. At
`--goal size`, generated programs of thousands of statements of a few kinds take
up to 1.7 times rc.9's time (2,000 statements 372 to 620 ms, 8,000 statements
2.7 to 3.8 s).

The libraries marked unstable can change before 1.0. The figures in an entry
compare with the build before that change, not with rc.9.

### Added

* **`std::timer::Clock`** (unstable): a countdown that can pause and go on, in
  one variable, for a hill or a round clock that stands still in overtime.
* **`std::round::Stage`** (unstable): setup, regulation, overtime, over and
  finished, in one variable. `is_playing()` is one comparison for regulation
  and overtime together. `examples/koth-std` uses both and needs 4 global
  variables and 6 conditions fewer, for 13 elements more.
* **`std::ui::board_row`** and **`ranked`** (unstable): scoreboard rows over
  one array that the mode sorts, where each `score_row` sorts the lobby for
  itself. Three rows in a copy of `examples/flagship` took 34 elements less
  and 18% fewer reevaluations a second.
* **A tutorial**, [docs/tutorial.md](docs/tutorial.md): a small team mode built
  in five steps, each a program in `examples/tutorial` with its tests.
* **`Fx::follow_live`, `Fx::beam_live`, `Marker::over_live`** in `std::entity`
  (unstable): effects, beams and icons whose colour is a closure the game reads
  again, such as a ring in its owner's colour.
* **`std::zone::Spot`** (unstable): a circle that stores its centre only and
  takes the radius, best a `const`, at each question; it can move.
* **`std::entity::Group`** (unstable): handles that belong to no player, added
  one by one and cleared together, in one variable where a `Pool` takes two.
  Five groups in place of pools took 66 elements and 5 global variables less
  in a copy of `examples/flagship`.
* **`std::stats::Streak`** (unstable): how often in a row something happened, and
  the best so far. It costs what the same two variables cost written by hand.
* **`std::modifiers::Stack`** (unstable): several effects on one setting of a
  player, such as a boost and a slow on the move speed. Each ends without ending
  the others, and one renewed does not count twice. One variable for each
  setting; the mode sets the number it gives.
* **One element of an array field can be assigned in an array of structs**
  (`bags[i].items[j] = v`) and in a packed struct (`#[packed]`,
  `--experimental packed-structs`): both were refused (E0478). It is written
  through a copy of the field.

### Changed

* **Every text made through `std::ui` or a text handle's `create` is smaller**:
  `std::entity::checked_text` no longer asks for room before it creates; that
  `Text Count` rose by one already tells whether the text was made.
  `examples/flagship` goes from 3,013 to 2,930 elements and 526 to 468
  actions. W0605 now calls a library text made forever in a loop proven.
* **`any`, `all` and `map` on an array of structs run over the first field's
  array where the closure reads that field only**, not over a list of indices
  made first. With `Spot` in place of `Circle`, a copy of `examples/flagship` takes
  32 elements and 1 global variable less and 29% less condition work a second
  (26,395 to 18,702, 12 players, simulator).

* **An expression that repeats in a larger one is computed once more often.** A
  move out of one expression made copies of it, and the next move did not see
  that they were equal. 16 of the 238 programs in this repository are 1 to 36
  elements smaller at the default goal, none is larger; a few use one more
  global variable slot or more.
  In deep nests the text is a fraction of what it was, but it still grows: from
  about 25 levels it doubles every four, because at most eight temporary
  variables are used, and a program over the game's limit is refused (E0501)
  even where a smaller form exists.

### Fixed

* **The simulator treats values of unlike kinds as the game does.** Read in
  the game (2026-12-31): an array is not equal to a number (`[5, 6] == 5` was
  true here) and counts as true only if its first element does; `true` equals
  a player, hero, team, text or vector that counts as true; and a player, team or
  vector used as a number is 0. Read on 2027-01-01: beside a number, a position
  or player counts as 0 in `distance_between` and `vector_towards`, so
  `vector_towards` from 5 to a position is the number -5; and `teleport` to a
  number goes to (0, 0, 0). Tests, `simulate` and the
  debugger could differ from the game before. What a mode does is unchanged;
  default and speed output can differ slightly, because those choices use a
  simulated run.
* **The simulator runs the rules of a tick in the game's order.** Read in the
  game (2027-01-01): in each tick the player rules run first and then the
  global rules, each in list order, and a wait that ends, a condition that
  became true and a subroutine begun by `start_rule` all take their turn at
  their rule's place. So a player rule sees what a global rule wrote one tick
  later, and so does a global rule listed before the one that wrote. The
  simulator resumed waits first, then ran global rules, then player rules, and
  ran a started subroutine too early. A test that reads a result in the same tick
  may need one more tick. `--fidelity strict` no longer tries other orders. Not
  read in the game, and marked so in `docs/fidelity.md`: the order of players
  among themselves, a subroutine begun by a player's rule, and whether
  `RestartWhenTrue` restarts a waiting rule of a player event. The check of
  2026-12-09 that seemed to answer the last one, and the order of rules, had
  run before any player was there; the simulator still does not restart such a
  rule, and strict now fails a test that relies on it.
* **The simulator heals as the game does.** Read in the game (2026-12-31):
  `set_healing_dealt` does not change what the `heal` action gives, only
  `set_healing_received` does; for a while after damage from the other team
  a `heal` gives 70% of its amount (85% to Reinhardt); and
  `set_player_health(p, 0)` leaves the player alive at 1. When the reduction
  ends (2 to 3 seconds after the damage; the simulator takes 2.5) and what it
  is for other heroes was not read, and a run that rests on it says so. What
  a mode does is unchanged; default and speed output can differ slightly.
* **In a test, a dead player respawns when the game's does.** After 10.1
  seconds, read in Skirmish (2026-12-31; other modes were not read), where
  tests and the debugger took 2. `set_respawn_max_time` makes it 2 seconds
  less than the maximum, and at least 2, a rule that fits the maximums read
  (1, 3 and 6). A test that waits for a respawn may need more than the
  default 10 seconds, `#[test(seconds: 15)]`, or it can call `respawn(p)`.
  `simulate`, `cost` and `compare` keep 2 seconds in their made-up lobbies.
* **`overrust test --goal size` names the place that ran.** Where the
  compiler shares statements between places, a failed test's line and last
  actions were told of the first place, even in a rule that never ran.
* **An `overrust.lock` that cannot be read is an error.** It counted as
  missing, so it was written anew and versions could move without a word.
* **Adding a package no longer moves another one whose tag moved.** With a
  good `overrust.lock`, `overrust add` took the new commit of every version
  tag that had moved upstream. Each package now keeps its locked commit while
  its version stays, or a note names the old and the new one; delete
  `overrust.lock` to follow the tags.
* **A package at a tag that is no version stays where it is.** With `--tag
  beta` or `--tag v1.0.0-rc.1` every build asked upstream, so a moved tag
  changed the code without a word and the project never built offline.
  `overrust.lock` now records the tag, in a file of version 2; older OverRust
  versions refuse that file (``unknown key `tags` ``). Every other lockfile stays the
  same. With a lockfile from before, the first build asks upstream once more
  and says so if the tag had moved. `overrust update` follows such a tag. A good lockfile also answers where a tag
  is gone upstream.
* **`overrust remove` says when it cannot remove `overrust.lock`,** and
  changes nothing then; it said "removed" before.
* **A failed `overrust add`, `remove` or `update` leaves both files as they
  were.** `overrust.lock` could keep the change, and if `overrust.toml` could
  not be put back, the message still said that it was. The manifest is now
  replaced whole where the system allows it, so another program does not read
  half of it.
* **`--locked` accepts an `overrust.lock` with CRLF line endings.** Git for
  Windows checks files out so by default, and a fresh clone was refused; the
  editor said that the project's packages were not ready.
* **A build that runs during `overrust add` or `remove` no longer writes an
  old `overrust.lock` over the new one.**
* **Two `overrust` runs can fetch the same new package at once.** One of them
  could fail with a Git error about a file in the cache.
* **`overrust test` no longer says that `--fidelity strict` fails a test it
  may pass.** Where strict can settle the doubt by running the test in another
  order, the note says "may fail"; a strict run prints no such note.
* **In a simulated run, several events of one kind reach a rule in one tick.**
  In tests, the debugger, `simulate`, `cost` and `compare`, two `damage`
  actions in one tick run a `took_damage` rule twice in the next tick, in
  order, as read in the game (2026-12-31); the second run came a tick later
  before. A rule that waits still drops the second. The work figures of some
  modes move slightly. What a mode does is unchanged; default and speed output
  use a simulated run for some choices, and changed in no program compared.
* **A generic struct literal takes its type from more values.** A list
  (`Bx { v: [1, 2], w: 3 }`), another generic literal and a function's result
  in a field say what the type parameter is; before, E0540 or E0313. And
  after such an error its fields are not reported as missing (E0420) as well.
* **An array literal of a generic struct needs no type written.**
  `let ls = [Pair { a: 1, b: 2 }];` was refused with "expected `Pair`, found
  `Pair<Number>`" (E0313), also with elements from a function and in a `for`.
* **Writing one field of an element of a local array of structs compiles.**
  `let mut ls = [Bag { .. }]; ls[0].last = 3;` was refused as "cannot assign to
  `ls`" (E0475) when another field was a constant that nothing writes.
* **A list declared without a value no longer starts with an extra 0.** With
  `global xs: [Number];`, `xs.push(5)` gave `[0, 5]` in the game, and nothing
  said so: a variable starts at 0, and the game keeps that 0 as the first
  element. Such a list, also a player's or a struct's field, is set to
  `Empty Array` at the start now where it could show. `= []` did that already.
  Variables declared `Any` and OverPy input are as before (docs/overpy.md).
  The simulator gave `[5]` and hid it; it does as the game does now.
* **A constant typed `Any` no longer ends up where the game refuses it.** With
  `fn f(x: Any) -> Number { distance_between(x, p) }`, `f(0)` compiled to
  `Distance Between(0, ..)`, which the game does not import, and nothing said
  so. The same for `true`, `false` or a text as a position, for a vector used
  as a condition (`!x`) and for `null` as a number (`vector(x, 5, 6)`), and
  with `let x: Any`, `const x: Any` and `as Any`. The constant now goes through
  a variable. Where none can be set first, as in a rule condition or a HUD
  text, it is E0536. `null` as a position stays: the game takes it.
* **An element of a row written on several players at once is refused** (E0550).
  `all_players().rows[0][0] = 50` gave every player the first player's row,
  without a word. Where the target only may be several players, typed `Any`, it
  is a warning (W0116). A `for` loop over the players does what was meant.
* **A random value of the wrong type is drawn at each use.** In `a + a`, where
  `a` is `abs(vector(random_real(0, 1), 0, 0) as Any as Number)`, both read
  one draw.
* **Calls nested in calls no longer take gigabytes to compile.** With a function
  that uses its argument twice, `f(f(...))` 24 deep took 1.6 to 3.2 GB; it takes
  no more than any small program now. With a subroutine in the program,
  `--goal size` did not end from about 30 levels on.
* **Array functions nested in the closures of others ran out of variables**
  (E0500) after some ten levels when a function reads its argument twice: each
  use took a variable of its own. They share one now.
* **The editor kept a program's old errors after an edit in a package it
  uses**, until the next key press in the program itself. Every open program
  that reads the file is checked again now, also when the file or
  `overrust.lock` changes on disk. A program no longer replaces the errors of
  a package's file that is open too.
* **The editor told you to add a package that `overrust.toml` already lists**
  (E0510) while `overrust.lock` was missing. Only E0519, which says what to
  do, is shown.
* **`use kit::*` brought in a package's private items too.** They could be
  used from outside, and a private name of the first package hid a public one
  of the second. Only `pub` items come in now. A program that used a private
  item this way usually no longer compiles: the message names the package, and
  the item needs `pub` there. **Where the name also means something else, it
  now means that, without a message**: a game function of the same name
  (`count_of`), or a `pub` item of another package read by `use p::*`.
* **A `use` that names no package was accepted in a program without packages**,
  as in `use zone::two;` for a file loaded by `mod zone;`. It is an error
  (E0510), as it was beside any `use std::...`. Remove the line: the items of
  a `mod` file are used by their names alone.
* `overrust test`, `simulate` and `cost` no longer print "rests on" with nothing
  after it, for a run that relies on derived behaviour only.
* **A `&self` method called on a struct made at the call reads the values the
  struct was made with.** In `Num { v: n * 2 }.bump()`, where `bump` changes
  `n` before it reads `self.v`, the field was computed again from the new `n`.
  The same went for a payload (`P::Some(n * 5).f()`), and a random field was
  drawn again at each read. The compiled text was wrong in every release from
  rc.1 to rc.9. A struct first kept in a variable was right.
* **`std::ui::score_row` shows the right number for a key that reads the player
  more than once**, such as `|p| p.points * 2 + p.extra`. The name followed the
  order, but the number stayed that of the player who held the row when it was
  made; the compiler warned (W0114). A row takes 5 elements more.
* **A program's own `enum` hides an imported struct of its name**, as its own
  struct already did: with `use std::timer::*;`, a variable of its own
  `enum Cooldown` was taken for `std::timer::Cooldown` and refused (E0333).
* **`Host Player` is one player in `simulate`, `cost`, `compare` and the
  profile the compiler optimises with**: the first of the world who is not a
  bot, and nobody before the players join. It was another player each tick, so
  a rule for the host started again and again, and work figures of programs
  that read it were wrong. `overrust test` had it right. What a program does in
  the game was never affected; at the default goal a few programs come out a
  few elements different, because a move is judged by the right figures.
* **`Chase ... Over Time` takes its first step at the pace of the others** in
  the simulator. It was one tick ahead and arrived a tick early.
* **`If-Then-Else` counts the work of both branches** in the simulator, as the
  game evaluates both (read in game with one kind of probe). It counted only
  the branch taken, so work figures of programs that use it were too low.
  Results of a run do not change. Guarding costly work with `If-Then-Else`
  does not save it; `If` does.

## [1.0.0-rc.9] - 2026-12-25

The second Phase III release: smaller compiled output at every goal, a
debugger that shows the right values, a simulator closer to the game, and more
warnings where a program can go wrong without a word. It has all of 1.0.0-rc.6
to rc.8, and everything developed beside them since 1.0.0-rc.5. How it was
checked:
[docs/qualification/v1.0.0-rc.9.md](docs/qualification/v1.0.0-rc.9.md).

**Compile and paste a mode again** if it

* assigns the result of a function to several players, or
* has two struct fields whose names meet, such as `v.x_b` and `v.x.b`, or
  `v.x_b` and `v_x.b`: rc.8 gives both one variable, without a warning.

Both are the first entries below. Of the 48 programs measured, none gets
larger at the default goal and most get smaller:

| 48 OverPy programs, elements in all | rc.8 | rc.9 | |
|---|---|---|---|
| default goal | 583,437 | 576,804 | -1.14% |
| `--goal speed` | 584,234 | 577,534 | -1.15% |
| `--goal size` | 565,906 | 553,752 | -2.15% |

**What can stop working:**

* `check` and `compile` refuse two things the game refuses at import (E0506,
  E0507), and names the Workshop does not take: in Workshop text and OverPy,
  and a method marked `#[subroutine]` whose name is not ASCII (E0302).
* Some variables and subroutines get another name in the output: `box_größe`
  is `box_gre`, and the second of two that met gets a number (`v_x_b_2`).
* `overrust stats --by-function` and `--variables` are refused for OverPy
  source, for which they printed zeros.
* `analyze --deny` and a CI check that allows no warnings can fail on new
  findings (W0115, W0109 on locals, W0110, W0512, W0513, W0601, W0602, W0605,
  W0616).
* A test can fail that relied on the simulator giving several players one
  random value, or one value from a Set that reads what it writes; so can
  `overrust test --fidelity strict`, which reports more assumptions.
* `overrust cost` runs 60 s unless told otherwise (it was 10 s).

**What it costs:** `--goal size` takes longer to compile, about 1.5 times
rc.8's time summed over those programs, as it builds a program in more than
one way and keeps the smallest. The other goals take about what they took. The
compiled text is harder to read, with `True` and `False` where a 1 or a 0 was
(`--no-opt=short-numbers` keeps the numbers).

The figures in an entry compare with the build before that change, not with
rc.8; "corpus" is the same 48 programs.

### Fixed: wrong in game

* **Fixed: the result of a function assigned to several players could come out
  different for each of them.** A function whose result is one expression was
  written into the assignment, so `gs.n = f(gs[0].n)` became `gs.n = gs[0].n +
  5`, and `gs.n = roll()` one random value that the game works out for each
  player. This was so at every goal and with `--no-opt`. The result of a
  function or a closure is now kept in a variable first when it reads the
  variable written or is random, also in `+=`, in an index, in `push` and in a
  struct's fields. It costs that variable and one action, and only where the
  target is not known from its type to be one player. That a compiled program
  goes wrong this way was seen in the compiled text and the simulator, not in
  game; that the game works such a value out again for each player was read
  there (see 1.0.0-rc.8 below). What you write in the assignment itself stays
  there: `gs.n = (gs as Any).n + 5` and `gs.n = random_integer(1, 6)`. A call
  inside the closure of an array method (`xs.map(|x| roll())`) stays there
  too: use a `let`. A group is still taken for one player wherever the source
  calls it `Player`: in a cast (`(group as Player).n = f()`), in a variable,
  parameter, field or function result declared so, or in an array whose first
  element is one. `.opy` programs and `migrate` are not affected. No program
  of this repository changes. rc.6 to rc.8 do this (earlier ones were not
  checked); there, keep the result in a declared `global` first.
* **Fixed: two struct fields could share one variable.** With `v.x_b = 1;
  v.x.b = 2; r = v.x_b + v.x.b;` both fields were the variable `v_x_b`, so `r`
  was 4 and not 3, at every goal and with `--no-opt`, and nothing said so. It
  takes two paths that give one name: a field `x_b` beside a field `b` of a
  struct `x`, or `v.x_b` beside `v_x.b`. Each now has a variable of its own.
  Seen in the compiled text and the simulator, not in game. rc.6 to rc.8 do
  this (earlier ones were not checked); there, rename one of the two.

### Fixed: refused at import

* **`check` and `compile` refuse two things the game refuses at import.** Seen
  2026-12-17 (game 2.26.0.1 - 156318.1), both passed by `check` in rc.1 to
  rc.8: **E0506**, a subroutine defined by more than one rule ("Multiple rules
  define the same subroutine"), and **E0507**, one Workshop setting (kind,
  category and name) written at more than one place ("Each Workshop Setting
  may only be referenced once and must have a unique Name (ignoring case and
  spacing)"). Workshop text is checked as read and as compiled, OverPy and
  OverRust as compiled. OverRust could write a setting twice: a function that
  reads one, called from two rules (or twice in one rule with `--no-opt`), or
  a rule condition and an action that both read it; OverPy could too (a macro
  used twice, a `def` written twice). They are now refused at the place that
  repeats it; read the setting once into a global (`global s: Number =
  workshop_setting_integer(..);`). A `const` cannot hold a setting (E0312),
  the standard library reads none, and a program without such a repeat is not
  affected. **W0512** warns of two different settings whose names are the same
  ignoring case and spacing: the game's message says they are refused, but a
  probe of 2026-12-05, on an earlier build, imported five settings of
  different kinds named alike (`verify/locale/4-values.ow`, which passes
  `check` with the warning), and one kind named alike but for case or spacing
  was never tried. `#[allow(W0512)]` takes it. Two forms with disabled code
  were seen on 2026-12-21: a subroutine's disabled rule before its enabled one
  imports, and is not reported; a setting repeated in a disabled action after
  an action of the same rule is refused, and is E0507. Any other repeat with a
  disabled rule, action or condition is **W0513**, a warning that says it was
  never tried (`#[allow(W0513)]` takes it). OverPy projects define a
  subroutine again with `@Disabled` (156 of the 1,972 OverPy corpus files):
  they compile as before, and warn unless the disabled definition comes first.
  Builds only looked at are not checked: a test's build, `explain`'s
  baselines, the editor's unoptimised costs, and `simulate`, `debug`, `trace`
  and the debug adapter with `--no-opt`; `compile --no-opt` is. The editor
  checks OverPy programs as `check` does. In Workshop text the report
  underlines the whole action. `const-settings` (opportunity O7 of the size
  study: a setting written at each read of the global that holds it) is
  impossible as specified. Ledger: `import.subroutine-unique`,
  `import.setting-unique`, `import.setting-name-unique`,
  `import.unique-disabled`.

### Fixed: debugger

Those that name `--goal size` are about builds rc.8's debugger could not be
given: `debug`, `trace` and VS Code take a goal from this release on.

* **Fixed: the debugger could show a local with another local's value.** A
  local that is not needed any more gives its Workshop variable to a later
  one. A local that had ended was shown with that one's value where the source
  comes before the change but runs after it: in a caller's frame during and
  after an inlined call or a `#[subroutine]` that takes the variable, at the
  head and first lines of a loop from its second pass on, and at a watchpoint
  that stops on the `End` of an `if`. `--no-opt` did the same. The debugger
  now follows which statement wrote each variable last, and shows such a local
  as `not live here`. Compiled programs do not change.
* **Fixed: at `--goal size`, code the compiler shares between places
  (`_outline`) was shown in the debugger and in `trace` as the first of
  them:** its line, its callers and its locals, sometimes on top of the real
  ones. It is now shown as the place that runs it, and a breakpoint on one
  place no longer stops at the others.
* **Fixed: a local given a function's result could show an earlier local's
  value** in the debugger (`let v = f(); a = v + 2; b = v + 2;`), where the
  optimizer drops its assignment. It shows as `<inlined>`, and the earlier
  local is no longer shown so by mistake.
* **Fixed: a `#[subroutine]`'s parameter that its body never reads showed
  `null`** in the debugger. No call passes it, so it shows as `<never read>`.
* **Fixed: at `--goal size`, a `#[subroutine]` written in place of its only
  call hid its callers** in the debugger's stack. It is now a frame like any
  inlined function.
* **Fixed: at `--goal size`, the debugger could show a caller's wrong values**
  for a step after a recursive call in another call's argument returned.
* **VS Code debugs the build you paste:** debugging a program follows the
  `overrust.goal` setting, and a launch configuration can give its own `goal`.
  Before, it was always the `balanced` build. Tests are still debugged at
  `balanced`, the goal they run at.
* **Fixed: two dead links in the VS Code extension's readme.**
* **Fixed: the debugger and `#[subroutine]`s that call themselves.** An outer
  call's value that was saved for after the inner call was shown wrong when
  that was not the first call of the body. A local or parameter that nothing
  reads after the call showed the inner call's value; it is `not live here`.

### Added: language and tests

* **`examples/flagship`, a whole mode** ("Lightline"): teams, rounds, a HUD,
  beacons, and its own tests and scenarios. The entries below that name the
  flagship mean it.
* **A `match` and an `if let` can produce a struct or an enum value.** `p =
  match k { 0 => P { a: 1, b: 2 }, _ => P { a: 3, b: 4 } };`, an `if let
  Some(x) = o { .. } else { .. }` and a `match` on an enum with payloads (the
  payload bound in each arm) give their fields to a global, a player variable,
  a field, a nested struct, an element of an array of structs or a `let`, as
  `if` / `else` already did for two branches. Only the arm taken runs, its
  fields in source order, and an arm may read the variable the value is stored
  in (`p = match k { 0 => P { a: p.b, b: p.a }, .. }` swaps). That holds in an
  argument the game keeps evaluating too, where rc.6 to rc.8 refuse it
  (E0335). Neither is allowed in a condition or a closure (E0335, with the
  cure: store the value in a `let` first). A function gives one with `return
  match .. { .. };`. Written as its last expression, without `return`, a
  `match` is still refused (E0462), and so is an `if let` outside an argument
  the game keeps evaluating. tests/behaviour/match_values.ovr checks 51 cases
  in the simulator in every mode (docs/language.md).
* **Tests can read what a text or effect shows** (flagship friction T3).
  `shown_string(id, viewer)`, `shown_to(id, player)`, `shown_color(id,
  viewer)`, `shown_sort_order(id)`, `shown_value(id)`, `shown_position(id)`
  and `shown_radius(id)` give what a living HUD or in-world text, progress
  bar, effect, beam or icon shows now: the parts its re-evaluation option
  names evaluated again in its creator's context (`Evaluate Once` kept, `Local
  Player` the viewer), the others as created, so a test checks that a value
  updates live, or that it does not. They are values of tests only
  (`catalog/testing.def`, tagged `test`): anywhere else they are E0474, as in
  Workshop text given as a program, and `compile --test` warns that the game
  refuses a build that reads one. `std::entity`'s `Pool` gains `raw_at(i)` and
  `raw_of(player)` to reach the ids it keeps. The flagship gains seven tests
  of its HUD: the team lines' scores and rounds, the clock line in each phase,
  the surge bars' sides, the board's ranks, every sort order, each panel's
  player, and a beacon's ring and label following its owner (docs/testing.md,
  "What a text or effect shows"; fidelity entry `entity.shown`).
* **`overrust stats` gives each rule's estimated size** against the game's 98
  KB per rule (flagship friction T6), from the provisional model W0503 uses
  (`overrust_workshop::rule_size`): the text lists the ten largest (`largest
  rules, estimated KB ...`, the flagship's `lay_out_round` 15.0), and `--json`
  gains `rule_sizes` (`{"limit_kb":98,"provisional":true,
  "rules":[{"name":"lay_out_round","kb":15.00},...]}`, every rule, largest
  first; the JSON `schema` stays 1, as only a key is added). Source and the
  Workshop text it compiles to give the same sizes.

### Added and changed: warnings

* **W0110 counts the runs that can overlap, not the callers.** It warns of
  recursion that waits while values are on the shared stack, and now uses the
  runs W0109 uses. Values mixed in the simulator and nothing was said for: one
  each-player rule on the global stack, also through `start_rule` or another
  subroutine; two rules that reach the recursion through one subroutine; and a
  rule that both starts and calls it. It warned though nothing could mix for:
  a disabled second rule; one rule that reaches it through two subroutines in
  turn; and rules no player passes both of, on a stack for each player. The
  message names the runs, also those of other recursion on the same stack, and
  the help says what to do in each case: it joins only recursion that clashes,
  and leaves out what cannot be done or cannot help with the rules that call
  it. `#[allow(W0110)]` on the recursive subroutine silences it, for callers
  that take turns by a flag, which is not followed; it was refused (E0117).
  Compiled output does not change.
* **The help of W0109 says to call the subroutine from one rule only, without
  `start_rule`**: one rule that starts and calls it overlaps itself. For one
  set for the whole game it says a global rule, as an each-player rule is a
  run for every player. It no longer offers `#[subroutine(player)]` for what a
  `left` rule runs, nor one rule for what both a global rule and a player's
  rule run.
* **W0106, W0109, W0110 and W0112 name a method with its type** (`A::walk`),
  as two types may have methods of one name.
* **W0106 and W0112 name only what the source names**, not `__iter`, `__i` or
  `_arg`, and say "a value it works out" when nothing else is left.
* **W0115: a subroutine that a global rule runs uses the event player.** A
  global rule has none, so `event_player()`, `victim()` and the other event
  values read 0 in the subroutine, a `player` variable by its bare name too,
  and a write to one is lost (in the simulator; not read in game). Nothing
  said so. One warning for each subroutine now names what it uses and the
  global rules that run it, directly, with `start_rule` or through others. A
  use under a test for a player, such as `if entity_exists(event_player())` or
  after `let p = event_player(); if p == null { return; }`, gives none
  (docs/diagnostics.md lists the tests known), nor does a subroutine with
  `#[allow(W0115)]`. Every goal and `--no-opt` give the same warnings for a
  program that compiles, except that `--goal size` gives none where it has
  removed every such use. Compiled programs are unchanged.
* **W0109 covers a subroutine's locals, not only its parameters.** A `let`, a
  `for` counter or a struct kept across a `wait` is a variable of the
  subroutine, so a run that starts during the wait overwrites it, and `check`
  said nothing. One warning for each subroutine now names every parameter and
  local read after such a wait, the runs that overlap and a way out for them.
  Two situations are told apart:
  * *different players*: `#[subroutine(global)] fn mark() { let who =
    event_player(); wait(1); kill(who); }` run by a single each-player rule
    has one set of locals for all players. This was missed for parameters too.
    `#[subroutine(player)]` is the cure;
  * *the same player twice*: `#[subroutine(player)] fn pay(n: Number) {
    wait(1); event_player().coins += n; }` run by a `died` and an
    `elimination` rule still clashes. Read `n` before the wait, or make the
    rules take turns.

  `start_rule` beside a call, and one caller that two rules run, count too. So
  does a local the game reads during the wait: in a `wait_until` condition, or
  for an action that goes on reading its arguments by its re-evaluation option
  (chases, texts, effects, facing, throttle, acceleration, scaling, damage and
  healing modification and others). No longer reported: a parameter the wait
  itself reads (`wait(t)`), one written again before it is read, one that is
  the same constant or the event player in every call, and callers that are
  disabled, never run, or whose filters exclude each other. `#[allow(W0109)]`
  on the subroutine works now: it was refused (E0117). Limits: what such an
  action reads after the subroutine has ended is not reported, also where a
  helper starts it and its caller waits; one stopped before the wait still
  warns; and that `start_rule` keeps one run for each player is assumed, not
  measured. Compiled output does not change (docs/language.md, Subroutines,
  Waits).
* **`overrust --explain` shows a note's list as a list**, not run together in
  one paragraph.

### Compiled output: every goal

* **Every goal drops temporaries a program does not need** (M3): `dead-temp`
  removes the assignments of a local nothing reads (the id `let _ = top(..)`
  keeps), `copy-coalesce` writes a value straight to the variable a temporary
  was copied to, and `tmp-forward` writes a temporary's value where the next
  statement reads it once (the shape hoisting leaves). Each refuses what could
  change behaviour: a random draw, a wait, call, loop or jump in the way, a
  read on any later path, a subroutine's rule, a rule that jumps by counting,
  a user's variable (even one named `_tmp0`), and a variable that a rule's
  condition or a `Wait Until` reads, if it would be written twice, or before
  another such variable (a precaution; not read in game). In-repo, 21 outputs
  change at the default goal, 549 elements and 3.4% of the work fewer, and 18
  at the speed goal (534 and 3.9%); none grows or does more work, and each
  ends the same in the simulator (but for `verify.ovr`, which prints its own
  element count). Under `--goal size`, which had the passes already, three
  grow by 11 elements in all for the last of those rules. No corpus program
  changes. Each turns off with `--no-opt=<name>` (docs/optimisation.md,
  "Needless temporaries"). The debugger shows such a local in the variable
  that now holds it, or as inlined; a breakpoint on a removed line moves to
  the next. A name shown in another variable (`let t = g;`, or a parameter
  given `g`) now shows as not live once that variable may have changed, where
  it showed the new value: for a parameter, at every goal and before this too.
  W0605 is new for a text made in an endless loop whose id nobody keeps (`let
  _ = top(..)`), which the leftover id hid, and W0616 where such a loop also
  destroys the texts: `analyze --deny possible` can now fail on them. W0608
  and W0115 say nothing of a read that was removed.
* **Every goal writes a 0 or 1 as `False` or `True` where the game was seen to
  read it as the number** (`short-numbers`), one element less each, as `--goal
  size` did already: `Wait(True, Ignore Condition)`, the 0 as y of a `Vector`,
  an array index, the step 1 of a `For Global Variable` over proven numbers
  (the list is `read_slots::READ`). On the 48 corpus programs 1.14% fewer
  elements at the default and speed goals, none larger, each behaving as
  before in `overrust compare`; no more work is run. The text is harder to
  read, and `overrust decompile` of it gives `wait(true as Any)`:
  `--no-opt=short-numbers` keeps the numbers (but for the count of a `Skip If`
  that `--goal size` itself writes).
* **A `Vector` whose x or z may be a Bool or a `Null` keeps its 0 as y**,
  `--goal size` included: two Bools in one vector were not read in game. A
  variable counts if any write in the program may store one in it, directly or
  through another variable, and so do a player, who may be `Null`, and any
  element of an array: whether one read past the end is a 0 or a `Null` was
  not read.
* Hoisting and `--experimental outline` price code that first runs after the
  optimiser's 5-second profile from a longer one
  (docs/design/late-profile.md). A payload loop behind a `wait(8)`, or a mode
  with a setup phase, counted zero runs there and looked cold: a move out of
  it that costs elements was declined, and the outline pass called it free
  (`--experimental outline` added 18.4% work for 14 elements on a hot loop
  starting at 8 s). When such a move that costs elements depends on code that
  a rule parked in a timed `wait` will start, the program is profiled for 60 s
  and decided again, and the new decision is kept only if it is measured to do
  no more work (and, for the same work, no more elements). What the first
  profile ran keeps its counts; the search for moves is greedy, so its
  decisions can still change through the late ones. Programs with no such code
  are untouched and compile as fast, and the longer profile simulates only the
  rules the late rules depend on, and not at all above about 270 rules of
  them, so a program of 2,000 rules compiles in 1.1 times the time it did (3.5
  s with the whole program simulated). Of the in-repo programs one default
  output changes (`verify/runtime/runtime.ow`, 6 more elements for 14.5% less
  work), and no program tested does more work.

### Compiled output: `--goal size`

* `--goal size` puts elements first and may add work, with no bound for a
  program (docs/optimisation.md, "What `--goal size` trades for elements").
  Measured with `overrust cost` against the default goal on the corpus,
  summed: +0.41% at 60 s, +0.43% at 130 s, +0.28% at 300 s (+0.39%, +0.40%,
  +0.24% before M3-a); 6 of the 43 programs rated at 300 s do more than 0.6%
  more, the most +1.34% (+3.80% at 60 s). On in-repo programs, up to +31.2%:
  F2 alone takes tests/behaviour/checks.ovr from +8.1% to +31.2% for 308 fewer
  elements (each call writes a text argument the inlined copy evaluated only
  when a check failed). On probes written to make it add work, up to +20.3%.
  That section of the document said the size goal moved work by under 0.03%;
  it gave too short a run. The research example `size_work` prints two builds'
  work at every 10 s of a long run; it is not part of the CLI or of any
  compile, and is built only with the compiler's `research` feature.
* **`--goal size` writes a subroutine called once in place of its call, and
  compiles a function called twice or more as a subroutine where that is
  smaller** (M3-a). The first frees subroutine slots for outlining; the second
  (F2) applies only to OverRust functions with no call in a loop, no wait, no
  control action of their own and no `Last ...` value across the call, and
  keeps a set of them only if the whole program, compiled again, is smaller
  and says nothing new (one more lowering and at most 13 more compilations:
  the program as it is, then at most 12 sets). On the corpus the first saves
  1,015 elements in 29 programs and the second none. No other goal does this.
  Both passes keep the Workshop's limits (tests/size_limits.rs) and the
  behaviour (tests/inline_subs.rs, tests/auto_subs.rs, tests/subs_random.rs);
  F2 checks each subroutine made of a function, the copies `left` rules and
  the initial values of globals call included, with their callers.
* **`--goal size` writes a condition `!(a || b)` as one condition per
  operand** (De Morgan, M3), each negated as `Skip If` negates it. Refused for
  an operand that draws a random value or is not known to be a Bool. On the
  corpus: 235 elements fewer in 9 programs, and +0.025% work summed at 60 s
  (+0.028% at 300 s), 6 of the 7 rated programs it changes doing more (at most
  +0.33%): each piece the game checks is a `Compare` and a `False` of its own.
  That is why the default and speed goals do not run it, nor a numeric
  `--goal` (a rate, not the goal `size`), with one exception: a program those
  goals make larger than the element limit is optimised again for size
  (W0502), and that fallback splits too, so its output changes and it may now
  fit where it gave E0501. `Is Alive` and `Is Dead` are not taken for each
  other's negation (not read in game for an array or a player who left while
  dead): such a piece is `Is Alive(p) == False`, at no element cost.
  `--no-opt=de-morgan` turns it off, and `--no-opt=filter-split` the speed
  goal's filter-split. None of the 159 in-repo programs changes.
* **`--goal size` takes the third call level G11 read in game** (2026-12-17):
  outlining and automatic subroutines may now put a sequence reading `Event
  Player` alone three calls deep where every chain of calls starts at an
  `Ongoing - Each Player` or `Player Took Damage` rule (the events G11 and G9
  read it from; nothing a `Start Rule` reaches, which no sitting read), and
  one touching `Last Created Entity` alone (made by `Create Effect`) where
  every chain starts at an `Ongoing - Global` rule (G11d's). On the corpus
  3,163 elements fewer in 25 of 48 programs (-0.56%, none larger); limiting
  the roots so cost 512 of the 3,688 a lift from any player or subroutine rule
  took, and leaving out what a `Start Rule` reaches 13 more. Work, measured
  for that wider lift: -0.007% summed at 60, 130 and 300 s, 9 programs doing
  more, the most +0.64% (in a program the limit now leaves as it was). No
  in-repo output changes. No other goal does this. Every changed corpus output
  behaves as before in `overrust compare` (60 s, all scenarios and bots).
* `--goal size` alone writes an `If` of one action as `Skip If` (below), and
  was the first to write a few 0s and 1s as `False` and `True` in Number slots
  that were read in game with those values (`Wait(True)`, the y of a `Vector`
  as `False`, an array index, `Skip If(c, True)`, `Set Match Time(True)`, ...;
  the list is `read_slots::READ`, each with its run), the `Skip If` (negating
  only `!x`, `==`/`!=`, `Is Alive`/`Is Dead` and `<`/`>=` between two numbers
  by what they are). `--goal size` does not pack string tables: whether the
  game's profanity filter sees a word formed across the `0` that joins the
  packed pieces was not read. `--experimental pack-strings` still packs them,
  in any goal. No corpus program gets larger, and each behaves the same in the
  simulator. Everything else that `--experimental const-forms` writes, and
  every other Number slot, stays as written under `--goal size`: nobody read
  it.
* **`--goal size` writes more 0s and 1s short, as E01 read them in game**
  (2026-12-21): the index 0 or 1 of `Set` and `Modify Player Variable At
  Index`, and the step 1 of a `For Global Variable`, one element less each.
  The step only where every write to the control variable in the program, and
  the stop, is proven a number: E01 did not read a `True` added to a Bool or
  `Null`. `--experimental const-forms` writes the step under the same proof.
  Read and not written: the start of a `For` as False (the variable may then
  hold a False, which orders below 0), and x, z and a True y of a `Vector`
  (E01 used the components in arithmetic only, so they may be stored as Bools
  that order differently; the 0 as y is written as before). On the corpus
  2,431 elements fewer in 33 of 48 programs (-0.44%, none larger), each
  behaving as before in `overrust compare`. A value `--goal size` kept in a
  variable may now be written out where it is used, if only then a step is
  proven and the whole is smaller. `analyze` and the compiler's warnings now
  read a step `True` as 1, so a program that writes one itself can get a W0601
  (a loop that never ends) it did not get before, at every goal.
* **Under `--goal size`, hoisting no longer makes a program larger.** Hoisting
  ran before outlining and priced its moves rule by rule; a value hoisted in
  some copies of a repeated sequence only kept outlining from merging them,
  and 4 corpus programs (and `examples/flagship`, by 29 elements) were larger
  hoisted than with `--no-opt=hoist`. The size goal now also finishes the
  program without hoisting, and with hoisting after outlining, and keeps the
  smallest, unless it cannot be finished, is over a hard limit, or brings one
  more rule near the size limit for a rule (W0503). For a given set of
  subroutines it is never larger hoisted than not; F2 still chooses its set
  from trials hoisted first, and only the build given out weighs the three (on
  600 random programs with functions that left 80 up to 15 elements larger
  than weighing in every trial would, none larger than before). The static
  analysis reads the program hoisted first, as before, and says the same. On
  the 42 corpus programs with rules the size goal is 1,181 elements smaller
  (557,199 to 556,018), 29 programs change and none grows, none is larger than
  without hoisting, and the work summed over 40 programs falls 0.165% (two
  programs do about 0.5% more, from more outlined calls). The flagship goes
  from 2,966 to 2,902 elements. Compiling at size costs, once per build where
  hoisting moved anything, an outlining run, a hoisting run and three finishes
  more (F2's trials add nothing): 5.4 s to 8.7 s of CPU summed over the corpus
  programs, not from an idle machine. Default and speed outputs are unchanged
  (docs/optimisation.md, "Hoisting is weighed after outlining").
* `--goal size` and `--experimental outline` compile long programs faster,
  with the same output. Each round of sharing repeated statements also counted
  the runs of statements that hold one, or two in a row, found nowhere else. A
  program of 1,200 assignments in 6 rules, half of them shared, took 1.4 s and
  takes 0.06 s at the size goal.

### Compiled output: `--goal speed` and experiments

* **`--goal speed` filters by the first operand of a predicate**
  (filter-split, M3): `Filtered Array(X, A && B)` is `Filtered Array(Filtered
  Array(X, A), B)`, and `Is True For Any` alike, so `B` is evaluated only for
  the elements `A` keeps. Refused for an operand that draws a random value or
  is not known to be a Bool, `Current Array Index` after the first operand,
  `Is True For All` and `Or`. On the corpus the speed goal does 0.75% less
  work at 60 s and 300 s (0.78% at 130 s), up to 14.1% less in one program; 8
  programs do more, at most 0.16% (an element `A` keeps is visited twice).
  Elements 27 fewer. No other goal does this (docs/optimisation.md, "Filters
  and conditions").
* **`--experimental condition-order` changes no element and no longer makes
  `h11_arena` do more work.** It handed its 5 s profile to hoisting, which
  then took its profile-guided path even where no condition moved (`streaks`
  +1 element, each calibration paste +5), and a 5 s profile ordered
  `h11_arena`'s "Lobby" rule for the first seconds only (+14.9% work over 60
  s). It now decides over 60 s (a program over the late profile's cap keeps
  its order) and hoisting decides as without the flag: `h11_arena` does 18.4%
  less work with it, and no corpus or in-repo program changes its element
  count. The flag now saves 14.1% of the corpus's work at 60 s, against 20.7%
  before: the rest came from the profile-guided hoisting, not from any order
  (+37 elements). Its compile CPU on the corpus, summed, is 18.3 s against 5.7
  s before (3.6 s without the flag). See docs/optimisation.md,
  "condition-order decides over 60 s", and tests/condition_order.rs.
* `--experimental condition-order` compiles faster and decides the same: its
  60 s profile is taken without the per-action counts, work classes and
  re-evaluated texts it does not read, only for the rules it may reorder, and
  observes a check in full only when the strict on-change model makes it; a
  program with no rule to reorder is not simulated. The output is byte for
  byte the same at every goal, with the flag and without, on the corpus and
  in-repo. Corpus compile CPU with the flag, summed, median of 5: 18.05 s to
  15.03 s (3.48 s without it), so the flag still costs 4.3 times the default
  goal's compile (5.0 times on an idle machine, from 6.1); 9.45 s of that is
  the 60 s simulation itself (docs/optimisation.md, "condition-order decides
  over 60 s").
* `--experimental skip-if` also negates `Is Alive`/`Is Dead` and a `<`/`>=`
  between two numbers by what they are (not `Min`, `Max`, `Number(x)`);
  `--experimental const-forms` no longer leaves `String Slice` alone and
  leaves `Number(..)` and `Set Player Score` alone; `--experimental
  pack-strings` leaves an array with a text of spaces only.

### Simulator

* **An assignment to several players does what the game was seen to do.** A
  Set whose value reads the variable it writes is worked out again for each
  player in turn, after the write to the one before: `gs.n = (gs as Any).n +
  5`, from 100, 200 and 400 with the player at 400 first, gives 410, 410 and
  405, as in game (2026-12-23, game 2.26.0.1). A read of a variable of several
  players is the first player's. rc.8 and earlier gave all of them one value
  (docs/fidelity.md).
* **`overrust cost --prices fitted-2026-12-13` charges every check of a
  condition that gives a player as a point** (`Distance Between(Event Player,
  p)`). The registered counts, which stay the default, miss those checks.
* **Simulator: a Set on several players draws a random value for each.** In
  game a `Random Integer` set on three players gave each a different number
  (read 2026-12-23, game 2.26.0.1); the simulator gave all three the same. A
  test that relied on that can now fail: keep the number in a `let` to give
  all players the same one. Other random values are taken to do as `Random
  Integer` does and are marked as not read (docs/fidelity.md).
* **The simulator counts a living text's re-evaluations right when a choice in
  it reads where a player stands, or `Local Player`.** The work of such a text
  was remembered while its variables were unchanged, but two other things can
  change the choice: a player used as a point moves (`Distance Between(Event
  Player, p) < 5`, also with the player in a variable), and the player the
  simulator answers for `Local Player` may be another once someone joins.
  Since 1.0.0-rc.4 `overrust cost` could therefore give a wrong `reevaluation`
  and, inside it, a wrong count of custom strings, array elements and other
  surcharges, and with them a wrong estimate of the load: the first in every
  world, the second in the bot world. What a program does and what is compiled
  do not depend on those counts. Builds with debug assertions stopped at the
  check of the remembered count.
* **Simulator: a condition that reads a player as a point follows the
  player.** `Distance Between(Event Player, p)` was taken as unchanged while
  the player walked. `Has Spawned` of a player who left is False.
* **`overrust simulate` and `overrust compare` name the rules whose event
  never happened**, so a run that agrees because nothing ran says so (over
  MCP, beside the JSON as a text of its own). The ledger of what the simulator
  assumes (docs/fidelity.md) has 164 rows, from 117 in rc.8. `overrust test
  --fidelity strict` can therefore fail a test that passed it before. Among
  the rows a run newly records, each something the game does otherwise or that
  has not been read: `Move Player To Team` (`world.move-to-team`), `Set Team
  Score` and `Modify Team Score` (`world.team-score-actions`), `Is In Spawn
  Room` (`world.hero-select`), a rule started by drawing a random value in its
  conditions again (`cond.random`), appending to an element read past the end
  of an array (`array.append-past-end`), an array that is not empty compared
  with a number, Bool or Null (`compare.array-number`), and a number or other
  value given where a position is expected (`num.vector-argument`).
* The simulator reads a True, False or Null in the Number slots that were read
  in game as 1, 0 and 0 before an action records it or a value draws from it;
  in any other Number slot the argument stays as written and the run records
  `num.bool-argument-other`, now assumed (reported by `compare` and `test`).
  The fidelity ledger gains `num.bool-argument` (measured), `num.bool-operand`
  and `text.split-literal`. Run 17 of the 2026-12-13 sitting moved a dummy
  bot, not the host; the ledger said the host.

### Static analysis

* **A `For` whose step is `True` no longer hides that its loop waits** (W0601,
  `possible`): the step was not read as the 1 it is.
* **W0102 no longer reports a call that runs actions and returns a value**
  (`s.hit();` where `hit` changes `s` and returns the count). A call whose
  result is dropped and that has no effect is still reported, also of a
  function that takes `let`s or `return`s to compute its result (`fn f(n:
  Number) -> Number { return n * 2; }`): its temporaries and the `Set` of its
  `return` are not effects.
* **W0609 takes the writes of `#[test]` code**: a rule waiting for a value
  only a test sets (directly or through a function it calls) was reported as
  never able to fire.
* **W0602 follows `Skip` and `Skip If` in Workshop text.** The measure of the
  work between two waits took both for ordinary actions, so a `Wait` they go
  past counted as always run and a heavy loop round it was not reported: a
  loop of 1,100 turns with `Skip If(.., 1); Wait(..);` read 7 units and gave
  no warning, where the same loop with `If(..); Wait(..); End;` gives 6,052
  and W0602. The jumps are now followed where they land, also out of and into
  `If`s and loops and past the end of the rule. A count known only when the
  rule runs may land on any later action, and the heaviest case is reported,
  so such a rule can now get a W0602 for a wait it never skips. A second
  `Else` in an `If` (OverPy's `switch`) is followed too. Wrong in every
  release candidate from rc.1 to rc.8, for text that has a `Skip` in it.
* **W0602 follows every action that moves control, in OverRust and in Workshop
  text:** also `Loop`, `Loop If`, `Break`, `Continue` and `Abort`.
  * `Loop` is a jump to the start of the rule or subroutine. The work from the
    last wait to it joins the work from the start to the first wait, wherever
    it stands. The work is unbounded only where a path without a wait goes
    round through a `Loop` again, which W0601 reports; where only further
    turns of a `For` allow that, they bound it. rc.1 to rc.8 read only a
    `Loop` that stood in no block.
  * `Break` and `Continue` go to the end of their loop or its next turn.
    `Abort` in a subroutine returns to the caller, so the work before it runs
    on into the caller's: a `Wait` after the `Abort` no longer hides it.
  * Paths that a `Break` or an `Abort` keeps apart are no longer added
    together, so the figure for a rule can be lower than it was. A function
    that returns early is no longer listed as unbounded for that.
  * A `While` with a constant condition is never entered or never ends by its
    test, and code that no path reaches behind an unconditional jump is no
    longer counted. A rule can so lose a warning it had for work it never
    does.
  * A loop of unknown length (a `For` to a variable) that leaves a rule
    without a bound, and without a W0601, no longer hides the rest: the rule
    is listed as unbounded, and W0602 says it does at least so much with one
    turn of each such loop, where that is over the budget.
* **A rule without conditions never takes `Loop If Condition Is False`** or
  `Abort If Condition Is False`, and always takes their `True` forms, also in
  a rule that waits: W0601 and W0602 read them so. Not inside a subroutine,
  whose conditions are its caller's.
* **A `For` with a step of 0 and the start before the stop has no known end:**
  it counts up and never arrives (check F1). W0602 took it for no turns at
  all. With the start at or past the stop it has no turn, and W0601 no longer
  reports it.
* **W0601 reports a `For` that a `Skip` enters past its head while something
  else writes its variable again** between its turns: such a loop can run
  without end. It was taken for bounded.
* **`Skip If(.., True)` and `Wait(True)` in Workshop text are read as 1 by
  every check.** The other checks did follow skips, but took a count written
  `True` for an unknown one that may land anywhere. They reported loops that
  never wait (W0601) and values read after a wait (W0608) on paths no run
  takes, or pointed W0608 at the wrong read. A text remade once a second after
  `Wait(True)` (W0616) was only a heuristic finding. Wrong from rc.1 to rc.8,
  for text with such a count.

### Commands

* `overrust trace` and `overrust debug` take `--goal` and `--experimental`, as
  `compile` does, and run that build (`trace game.ovr --goal size` lists the
  `Skip If` the size goal writes for a one-action `If`). They took only
  `--no-opt` before, so a trace of a size build was not possible.
* `overrust help stats`, `help cost`, the command list and
  docs/reference/README.md say why Workshop text is measured as written by
  default (rc.5): the figures are those of the text the game will count when
  pasted, and `--optimise` measures the text `compile` would write from it.
  `help cost` lists `--optimise`, which it lacked. The default is unchanged.
* `overrust cost` runs each scenario for 60 s unless `--seconds` says
  otherwise (it was 10 s, the default of `simulate` and `test`, which stay 10
  s): the flagship's 15 s warmup took the whole default run, which then
  measured setup alone (flagship friction T1; condition values 3,367/s at 10 s
  against 30,331/s over 120 s). A run that ends while a rule is in a wait it
  began in the first two seconds, as a warmup's is, says so (`note: the run
  ended at 10.0 s with rule "Warmup" in a wait begun at the start that ends at
  15.0 s; ...`) and names a `--seconds` that runs past it; the JSON gains a
  `waiting` list per scenario (`[{"rule":"Warmup", "until":15.008}]`, empty
  when none). Nothing else in the text or the JSON changes; a script that
  relies on the old length passes `--seconds 10`.

### Other fixes

* **Every name the compiler writes is a Workshop name, and each is written
  once for its kind.** Names made of identifiers that are not ASCII keep only
  ASCII letters, digits and `_`: the subroutines `--goal size` makes of
  functions (`fn café` gave `café`, now `caf`) and the variables of struct
  fields (`box_größe`, now `box_gre`); a name left empty or led by a digit, or
  by an `_` it did not have, is led by `f` (`ß` is `f`). A `#[subroutine]`
  method of a struct whose name is not ASCII is refused (E0302), as such a
  function already was. The later declared of two fields whose paths give one
  name is numbered (`v_a_b_2`). A method's `#[subroutine]` named as another
  subroutine (`S.m` and `fn S_m`, or two structs `S` of different packages)
  was written twice, with every call `Call Subroutine(S_m)`, which the game
  refuses at import (E0506's reading); it is now numbered (`S_m_2`) and a name
  you wrote keeps its own. A package variable or function whose long name is
  not ASCII crashed the compiler instead of giving E0302. A field whose
  variable would take a name you wrote is refused (E0303) as before, the
  message naming the field as you wrote it. Programs whose names are ASCII and
  meet nowhere compile to the same text (docs/language.md, Structs and
  Subroutines). Workshop text and OverPy that name a variable or subroutine
  with a name the Workshop does not take (`globalvar café`, a 40-character
  name) are refused (E0302) as OverRust source is: they were written as given.
* **`overrust watch` never shows a result for files that changed while it
  compiled.** It drops that round and compiles again.
* **`overrust fmt` keeps two comments apart** where only a carriage return,
  without a line feed, stood between them.
* **A team compared in a function or a condition reads back** (E0700). `fn
  f(t: Team) { if t == Team::Team1 { .. } }` folded to `If(Team 1 == Team 1)`,
  which `check` took but `simulate`, `cost` and every reading of Workshop text
  refused ("unknown value `Team 1`"): a bare constant in a Bool place was
  looked up only among Bool constants. A place that expects a kind of constant
  still takes only that kind; elsewhere a name of one kind is read as that
  kind. The four names of two kinds (`Team 1` and `Team 2`, a team or a
  colour; `Practice Range` and `Junkenstein's Revenge`, a map or a game mode)
  take the kind of what they are compared with where that is known (`Practice
  Range == Current Game Mode` is a game mode, `Team 1 == Color(Red)` a colour,
  with W0707), else a team name is a team, as the game and the compiler write
  it; a map or mode name nothing decides is still E0700 where a Bool is
  expected. Teams were the only constants the compiler writes bare; Workshop
  text in a marked language reads back too (tests/read_back_teams.rs).
* **An item named as a package wins in paths.** A program that depends on `s`
  and declares an `enum s` or a `struct s` could not write `s::A` or
  `s::new()`: E0510 said there was no package `s` and that the program
  depended on it. Such paths now reach the item; a path that names nothing of
  it is E0510 saying that the item hides the package, with the item's kind
  (for a value path of an enum, E0412 with that note). Where the package that
  writes the path does not depend on `s`, E0510 says so and who does, as
  before.
* **`overrust stats` of OverPy source counts its player variables and
  subroutines.** It reported 0 player variables and no subroutines (rc.5):
  compiling OverPy tracks no variables of its own, so `stats` now counts the
  Workshop text the source compiles to, as written, as it does for Workshop
  text after `--optimise` (variables used and unused, subroutines declared and
  used, strings and disabled code too). The `mode` line still says `compiled`.
  `--by-function` and `--variables`, which report on the functions and
  allocator OverPy is compiled without, are refused for it (they printed
  tables of zeros), as for Workshop text.
* **Several compiles at once in a package folder could stop with "missing
  `version = 1`"** where `overrust.lock` was missing or out of date: one read
  the file while another was still writing it. It is now written beside its
  place and renamed. Where it cannot be replaced it is still written in place,
  and a reader can then see part of it: through a link, in a folder that takes
  no new file, a file of another owner (Unix), and on Windows while some
  programs hold it open. rc.6 to rc.8 do this.

## [1.0.0-rc.8] - 2026-12-24

A corrective release for 1.0.0-rc.7: one kind of program that gave a wrong
result without a warning. It is built from 1.0.0-rc.7 (`v1.0.0-rc.7`) with
this correction only; no other Phase III development is in it. Compile and
paste a mode again if it works a value out from a player variable first and
then assigns it to that variable of several players. How this release was
checked:
[docs/qualification/v1.0.0-rc.8.md](docs/qualification/v1.0.0-rc.8.md).

### Fixed: wrong in game

* **Fixed: a value kept in a local and then assigned to several players
  could come out different for each of them.** `let v = (gs as Any).n + 5;
  gs.n = v;`, with `gs` an array of players, was compiled as `gs.n = gs.n +
  5`, at every goal. With 400 on the first player of the group and 200 and
  100 on the others, rc.7's output left 405, 410 and 410, and the corrected
  output 405 on all three, as the program says (both seen in game
  2026-12-23, at the default goal). That fits the value of a Set being
  worked out again for each player in turn, after the write to the one
  before.
  `inline-locals` now leaves the value in its variable when it reads the
  variable written and the target may be several players. That it is one
  player is proved from what the program writes to its variables; a declared
  `Player` does not count, since `gs as Any` may be passed there. A value
  naming one of the players (`host_player().n * 2`) changes on the way too
  (seen in game, with hand-written Workshop code). That an index and the
  value of `+=` do was not seen; they are kept in their variable as well.
  rc.1 to rc.7 do this, also with a function's arguments, `give(gs,
  host_player().n + 5)`. There, compile with `--no-opt=inline-locals` (the
  `let` program then gave 405 for all in game), keep the value in a declared
  `global`, or write the players one at a time (`for p in gs { p.n = v; }`);
  the last two were checked in the compiled text and the simulator.
  Not changed: the result of a function that is one expression, or an
  argument it returns, is still written into the assignment, as if you had
  written it there (`gs.n = f(gs[0].n)`), with `--no-opt` too. Use a `let`.

### Documentation

* `gs.n = (gs as Any).n + 5` written directly stays one Set, as in 1.0.0-rc.7
  and as `overrust migrate` writes it. In game it does not give all players
  one value, as the texts of rc.7 said; the results fit working it out again
  for each player in turn. Put the value in a `let` first to give all of
  them one value (docs/language.md).
* The simulator is as in rc.7: it gives all players of such a Set one value,
  so `simulate`, `test` and `compare` do not show the difference.

## [1.0.0-rc.7] - 2026-12-22

A corrective release for 1.0.0-rc.6: four kinds of program that gave a wrong
result without a warning, `#!disableOptimizations` followed in `.opy`
programs as OverPy follows it, and `analyze --deny`. It is built from
1.0.0-rc.6 (`v1.0.0-rc.6`) with these corrections only; no other Phase III
development is in it. Compile and paste a mode again if it

* updates an array element whose index can be -1 (often from `index_of`
  finding nothing),
* calls a function with a default parameter that writes a variable or waits,
* has a `for x in arr` whose body waits with `(1).wait()` or calls
  `call_subroutine(..)`,
* assigns to a variable of a group of players from its own old value,
* has a global rule that runs a `#[subroutine(player)]` (it may now be
  refused, with E0504), or
* is an `.opy` program with `#!disableOptimizations`.

A CI check that uses `analyze --deny` may start to fail: read its entry
below. How this release was checked:
[docs/qualification/v1.0.0-rc.7.md](docs/qualification/v1.0.0-rc.7.md).

### Fixed: wrong in game

* **Fixed: `arr[i] = arr[i] + 5` at a negative index.** It compiled to one
  `Modify ... At Index`, which at -1 reads and writes element 0 (seen in
  game 2026-12-21: [10, 20, 30] became [15, 20, 30]). As written, the read
  at -1 gives 0 and the write goes to element 0, so the result is
  [5, 20, 30]. The Modify is now used only where the index is proved to be
  0 or more: a literal, `len()`, `abs`, `max(i, 0)`, sums and products of
  these, and the counter of a `for k in 0..n` whose body neither writes it
  nor may wait. (While a body waits, another run of the same `left` rule or
  subroutine may write a negative number to the variable the counter is
  in.) A body that calls a `#[subroutine]` counts as one that may wait, also
  when the subroutine never does. Any other index keeps the Set, which
  costs the elements of the read. rc.1 to rc.6 do this.
  The written `arr[i] += 5` stays a Modify, so at -1 it still reads and
  writes element 0. Test the index first (`if i >= 0 { .. }`) where it can
  be -1 and the element should stay as it is.
* **Fixed: a write or a wait in a parameter's default was not seen.** With
  `fn h(x: Number = clear())`, a call `h()` runs `clear()`. Three things
  went wrong when such a default wrote or waited: `if let Some(z) = v` and
  `let Some(z) = v else` read `v` again after the default had changed it, so
  `z` was the new value, or 0; `for x in arr` also visited what the default
  pushed to `arr`; and it followed another rule's changes to `arr` during
  the wait. The value and the array are now kept as they were. In the body
  of a `for x in arr`, a wait written as a method, `(1).wait()`, one behind
  `call_subroutine(s)`, and one in the player of `for p.i in ..` were missed
  in the same way. (A body with `call_subroutine(s)` now copies the array
  also when `s` never waits.) rc.1 to rc.6 do this in `for x in arr`, rc.4 to
  rc.6 in `if let` and `let .. else`.

* **Fixed: an assignment to a group of players added to each player's own
  value.** `gs.n = (gs as Any).n + 5`, with `gs` an array of players, is a
  Set, not an addition to each player's own value. It compiled to one
  `Modify Player Variable`, which adds 5 to each player's own. The Modify is
  now used only where the target's type is `Player`. On an array of players
  such a read is E0419 without the `as Any`, so few programs have it;
  `overrust migrate` writes it, and a variable of type `Any` may hold a
  group. An `Any` that holds one player gets the Set too, which does the
  same and costs the elements of the read: declare it `Player`. A group put
  into a name declared `Player` is still taken for one player. rc.1 to rc.6
  do this. The written `gs.n += 5` stays a Modify and adds to each player's
  own. (Corrected in 1.0.0-rc.8: this entry said that the Set works out one
  value and gives it to all of them, as the simulator does. The game, read
  on 2026-12-23, gave results that fit working it out again for each player
  in turn.)

* **Fixed: a global rule that runs a `#[subroutine(player)]` read 0 for what
  the subroutine keeps.** Such a subroutine keeps its parameters, result and
  locals on the event player, and a global rule has none. With `feed` at 5,
  `#[subroutine(player)] fn show() { let k = feed; feed = 9; seen = k; }` run
  by a global rule set `seen` to 0, and nothing said so. This is now an
  error (E0504), whether the rule calls the subroutine, starts it with
  `start_rule` or reaches it through others. Before, only a parameter or a
  result passed by the rule itself was refused.
  **The help of W0106 led there**: for a subroutine that both player and
  global rules run, it said to mark it `#[subroutine(player)]`. It now says
  to finish with the values before the wait, or to give the global rules a
  subroutine of their own. If you followed the old advice, check that mode.
  *Programs refused from now on:* those where a global rule can reach a
  `#[subroutine(player)]` that keeps a value there, also where the call is
  never reached at run time or the value changes nothing. *Ways out:* write `#[subroutine]`, which keeps
  the values in global variables; or give the global rules a subroutine of
  their own; or run it from player rules only. One that keeps nothing on the
  player still compiles, and disabled rules and calls do not count. A
  `player` variable that such a subroutine reads by its bare name, or
  `event_player()` or another event value in it, still reads 0 without a
  message. rc.1 to rc.6 do this. (That the values read 0 is what the
  simulator does; it was not read in game. docs/language.md, Functions.)

### Fixed: OverPy

* **Fixed: OverPy's `#!disableOptimizations` was ignored for an update at
  an array index or of a group of players.** Under it OverPy writes `xs[i] += 5` (and
  `xs[i] = xs[i] + 5`, `++`, `min=`, `.append(5)`, `.remove(5)`, ...) as a
  Set and not a Modify, and at index -1 the two differ: from `[10, 20, 30]`
  the Set gives `[5, 20, 30]`, the Modify `[15, 20, 30]`. OverRust wrote the
  Modify; it now writes the Set wherever the directive holds in OverPy (the
  guide has the details). Such programs get larger. An update of a group
  of players, `getPlayers(Team.ALL).n += 5` or `.ps[i] += 5`, is a Set there
  too, which gives all of them one value, as OverPy's does. `.opy` programs
  without the directive compile to the same text as before: at -1 they keep the
  Modify, as OverPy writes it. [The OverPy guide](docs/overpy.md#array-index--1)
  says what `.opy`, `.ovr` and Workshop text each do there, and what to
  check when moving a program to `.ovr`.

### Fixed: tools

* **`analyze --deny possible` and `--deny heuristic` fail on surer findings
  too.** The levels were compared the wrong way round, so a program with a
  proven finding, such as a loop that never ends, exited 0 under
  `--deny possible`, `--deny simulated` and `--deny heuristic`, and a CI
  check with one of them passed. `--deny proven` also failed on findings
  less sure than proven. rc.1 to rc.6 do this. If you used `--deny proven`
  to work around it, change it to `--deny possible`: `--deny proven` now
  passes findings that are only possible or simulated.

## [1.0.0-rc.6] - 2026-12-18

A corrective release for 1.0.0-rc.5: three fixes of programs that were
wrong in game, a fourth found while reviewing one of them, and the
warning W0114. It is built from 1.0.0-rc.5 (`v1.0.0-rc.5`) with these
fixes only; no other Phase III development is in it. Compile and paste a
mode again if it calls a function in a HUD or in-world text, an effect,
a chase, a `start_*` action or a `wait_until` condition, builds an array
of structs whose later element calls a function, or has a value
`match`, `if`, `&&` or `||` whose branch calls a function with a loop.
A helper that ends with an `if let`, or with a `match` nested in its
tail, is now accepted in an argument the game keeps evaluating, and is
still refused elsewhere (E0462). How this release was checked:
[docs/qualification/v1.0.0-rc.6.md](docs/qualification/v1.0.0-rc.6.md).

### Fixed: wrong in game

* **Fixed: an array literal of structs read an earlier element after a
  later element's call.** In `arr = [P { a: k, b: 2 }, P { a: setk(7), b: 0 }]`,
  where `setk` writes `k`, `arr[0].a` was 7; it is 1, as written. An
  element's fields are now read before a later element's statements run,
  as struct-literal fields and function arguments already were.
  tests/behaviour/array_literal_order.ovr checks 7 cases in every mode.
* **Fixed: a branch not taken could run a loop.** A value `match`, `if`,
  `&&` or `||` ran every branch's statements when they wrote only the
  branch's own locals, so in `match k { 0 => 0, _ => halvings(k) }` the
  loop in `halvings` ran for `k == 0`, never ended, and the server crashed
  (too many actions in one tick). Only straight-line writes of a branch's
  own locals still run whether it is taken or not; a branch with a loop or
  an `If` is an `If` statement and runs only when taken, for struct values
  too. tests/behaviour/untaken_arms.ovr checks 7 cases in every mode.
  Programs with such a branch compile to an `If` there (a few elements
  more: tests/behaviour/checks.ovr grows by 8).
* **Fixed: a helper in an argument the game keeps evaluating froze it.**
  `create_in_world_text(all_players(), owner_name(owner), ..)`, with
  `owner_name` a `match` on its parameter (or an `if` with an early
  `return`), copied `owner` into a variable once, before the action, so the
  text never followed `owner`. A function whose body can be written as one
  expression (`let`s of values, `if c { return a; }`, a final value, an
  `if`/`else` of values or of structs, a `match` or `if let` of values) is
  now inlined there as one, reading its arguments in place; a `match` or
  `if let` in such an argument reads its scrutinee in place too. So a
  helper that ends with an `if let`, or with a `match` nested in its tail
  (`if c { return a; } match o { .. }`), is now accepted in an argument
  the game keeps evaluating; elsewhere it is still refused, as before
  (E0462: it must end with a value). A helper that gives a struct or an
  enum through a `match` or an `if let` is refused there too (E0335, with
  no further error for the value). A helper that runs
  an action (a call with side effects, a `?`) keeps its statements, so a
  `let` read after such a call keeps the value from before it. A
  parameter or `let` that is not a plain read (a variable, a constant)
  and is read more than once, or is random, is still computed once, so
  the inlined expression never repeats a computation (a field of a
  struct counts its own reads). Programs with such a
  helper in a HUD text, an effect, a chase, a `start_*` action or a
  `wait_until` condition compile differently there; others are
  unchanged. tests/behaviour/live_helpers.ovr and live_order.ovr check 13
  cases in every mode, and tests/live_args.rs every argument of every
  such action.
* **Fixed: a random field of a struct read twice in a helper was drawn
  twice.** In `fn diff(p: P) -> Number { p.a - p.a }` called as
  `diff(P { a: random_real(0, 1), b: 0 })`, each read of `p.a` was its own
  `Random Real`, so the result was not 0. A random field of a struct
  parameter or `let` that the helper reads more than once is now drawn
  once into a variable, as a random scalar argument already was, in every
  argument, not only in those the game keeps evaluating (found in the
  review of the fix above). tests/behaviour/live_order.ovr checks it in
  live arguments in every mode, and tests/live_args.rs in an assignment.

### Added: warnings

* **W0114: an argument the game keeps evaluating will not update.** Where
  the value needs actions first (a `#[subroutine]`, a loop, a `let mut`,
  a call that changes a variable), it is computed once, when the action
  runs, as before; W0114 now names the argument and says it will not
  update. Only the compiler's own variables count: a variable the
  program declares is read live whatever wrote it. Not reported for an
  action without a re-evaluation option (other than `wait_until`; that
  `create_projectile`, `start_camera` and the like go on evaluating is not
  established), in `evaluate_once(..)`, for an argument the
  action's re-evaluation option leaves out, or under `#[allow(W0114)]`
  (which `#[allow]` now takes on rules and functions).

### Known issues

None of these gives wrong output. Those of 1.0.0-rc.5 remain, each with
its workaround as given there: a struct named like a type parameter hides
it (E0440); N9, an unused package's trait method for a type it does not
declare is refused if it reads the package's globals (E0410); N10, two
traits giving one type methods of the same name are refused (E0303);
R8-3c, with `--goal size` a mode near the 128-subroutine limit can leave
a test too few subroutines (E0476); the debugger runs a test compiled
with the whole program; and a test's build is not counted against the
Workshop's limits. New:

* A function that gives an enum with payloads through a `match` or an
  `if let` is refused in an argument the game keeps evaluating (E0335),
  and when that value is passed on to another function, the parameter it
  is bound to reports a second error, E0313 ("expected a struct, found
  `St`"). The second error follows from the first and goes with it.
  Outside such an argument the same program gives E0462 and follow-on
  errors, as in 1.0.0-rc.5.

## [1.0.0-rc.5] - 2026-12-17

The first Phase III work on top of 1.0.0-rc.4: fixes found in game, two
unstable libraries, and better tools. Compile and paste a mode again if it
has a loop or a local in a `left` rule, or calls a `#[subroutine]` in an
initial value, in a parameter's default or as `Self::f(..)`. How this
release was checked: [docs/qualification/v1.0.0-rc.5.md](docs/qualification/v1.0.0-rc.5.md).

### Fixed: wrong in game

* **Fixed: a default argument could change an argument given before
  it.** With a default `m: Number = bump()` that changes `acc`, a
  subroutine call `f(n: acc)` passed the changed `acc`; a plain function,
  method, trait method or generic call `f(z: bump2(), n: acc)` gave `z`
  the changed value too, not what `bump2()` returned. Every call now
  takes the arguments it gives left to right, as written, then runs the
  defaults of the parameters it leaves out, in parameter order; what a
  default does changes no value taken before it (docs/language.md; in
  1.0.0-rc.4 too). tests/behaviour/arg_order.ovr checks five call forms
  and six call shapes in the simulator.
* **Fixed: a declared type counted as proof that a value is a Bool.** A
  function declared `-> Bool` or `-> [Bool]`, a `Bool` parameter, field,
  variable or `let` holding an `Any` let the optimiser treat the value as a
  Bool, turning `!!x` into `x` and `!x` into `x == False`. With a value
  that is not a Bool (a number, an array) the rule then did something else
  in game: `!!slots[1]` gave 5 instead of True, and a condition `!slots[2]`
  on an array held true. Only values that are a Bool by what they are
  count now (comparisons, `and`, `or`, `not`, actions' Bool results), in
  1.0.0-rc.4 too. Some modes are a few characters longer: 30 of 792 public
  compiles, at most 22 characters.
* **Fixed: loops and locals in a `left` rule.** In game the player who left
  has no player variables any more: they read 0 and writes to them are
  lost (2026-12-13, facts pastes P8 and P9). The compiler kept a `left`
  rule's loop counters, locals and temporaries there, so a `for` ran no
  turns and a `while` on a local never ended. They are global variables
  now. A subroutine that a `left` rule shares with other rules is compiled
  twice, so the others keep their player's own variables and compile as if
  the `left` rule were not there; the copy costs its elements and one
  subroutine. **Any mode with a loop or a local in a `left` rule should be
  compiled and pasted again.** A mode that already declares 128 global
  variables and has such a rule is now refused (E0500): free one variable.
* **Fixed: a subroutine could run with another call's argument.** A
  parameter that every call passes the same literal becomes that literal,
  but three kinds of call were not counted (in 1.0.0-rc.4 too): those in
  the initial value of a variable, in the default of a parameter, and
  written `Self::f(..)`. With `global g: Number = f(7);` and every rule
  calling `f(2)`, `g` was worked out with 2, with no warning. **A mode
  with such a call should be compiled and pasted again.**
* **Fixed: a `#[subroutine]` method kept its locals in global variables**
  even if only player rules ran it, so a wait in it mixed up players. It
  keeps them on the player, as docs/language.md says. So does one that
  only the initial values of player variables run.
* **Fixed: `index_of` on an array of arrays.** The game's `Index Of Array
  Value` looks for the first element of the needle in the rows laid end
  to end (`[5, 6]` in `[[1, 2, 3], [5, 6]]` is 3), so `rows.index_of(row)`
  gave the wrong position or found a row that was not there. It now asks
  each row with `Array Contains`, which compares whole rows. A needle that
  names the element of an enclosing closure, or is drawn in a condition,
  is refused (E0549). `verify/arrays.ow` changes (re-paste).
* **Fixed: constant folding at the number ceiling.** The game holds a
  number above some point between 1e8 and 1e30 at one ceiling value, so
  `3e38 / 1e30` is 1 and `3e38 > 1e30` False; the folder gave 3e8 and True.
  It no longer folds an operand or a result above 1e8.
* **Fixed: a paste the game refused.** A text destroy of a literal `null`
  (`destroy_hud_text(null)` and its three kin, also from OverPy source, or
  after inlining) failed the whole import. Such an action does nothing and
  is now dropped; in a rule with `skip` it becomes `Abort If(False)`, which
  keeps the count.

### Now refused

* E0407 in a `#[subroutine]` that player rules run, where the initial
  value of a global runs it too (directly or through another subroutine,
  and also when a `left` rule runs it, or only `left` rules and initial
  values run it) and it reads a bare player variable: the copy the initial value runs
  has no player, and read `Event Player`'s variable with none (in
  1.0.0-rc.4 too). Without the player rule this was already E0407.
* A rule or function of the mode that calls a `#[test]` function (E0477).
* **Fixed: the type of a vector plus or minus a number.** The game gives
  the number, the vector counted as 0 (2026-12-13), but `add(v, 1)` and
  `subtract(v, 0)` had the type `Vector`. They are a `Number` now, so
  using one as a vector, which lost it in game, is an error. `v + x` with
  an `Any` is an `Any`. (`v + 1` was an error already.)
  The error (E0313) says so.
* **Fixed:** a method call's receiver is now checked as the first argument
  it is. `r.max()` with `r: Array<Number>` compiled to `Max(Global.r, 0)`
  and `r.abs()` to `Absolute Value(Global.r)`, while `max(r, 0)` and
  `abs(r)` were refused: the receiver of a catalog method (E0451), of a
  user function or `impl` method (E0313), the `self` argument of
  `Type::method(x)` (E0313) and the receiver of `push`, `remove` and
  `remove_at` (E0444) now get the code the positional form gives. A
  program that compiled by this hole is refused; no other program's text
  changes by this.

### Subroutines, tests and warnings

* Which rules run a subroutine is taken from the calls the compiler
  resolves, not from names: a program is lowered a second time when a
  first guess was wrong. The initial value of a global may call a
  subroutine that player rules run: it runs a copy that keeps its locals
  in global variables, as a `left` rule does. A copy takes one of the 128
  subroutines and global variables for its locals, so a mode near a limit
  can get E0309 or E0500.
* **Tests no longer affect the mode.** The compiled text is the same with
  and without the `#[test]` functions. Before, a package that only a test
  used put its rules and variables in the mode, also where the test was a
  dependency's, and a test that proved a value a Bool could change how a
  rule read it. A standard module that only a test names is no longer read
  for the mode. In a test's build the mode is compiled as `compile`
  compiles it: the test calls copies of the subroutines it runs
  (`name_test`), so its arguments no longer change what the mode's calls
  decided and it shares no variable with them (docs/testing.md says what
  that covers).
* W0112 warns where such a local is read again later (after a wait, or by a
  text, an effect or a chase), which players leaving together would share,
  and W0113 where a `left` rule uses the leaver's own player variables.
  W0106 no longer counts a local last read before the wait.
* **Added:** W0503, a warning for a rule that is near or over the game's
  size limit (98 KB per rule, as Script Diagnostics measures it; the game
  refuses a paste over it with "CUSTOM GAME SETTINGS TOO LARGE"). The
  compiler had no such check, and the figure the project compared against,
  a rule's text, was 2.5 times too low: the outline probe's largest rule is
  29 KB of text and measured 72 KB in game (2026-12-12). The game's figure
  follows what the rule is made of, by kind: about 30 bytes per number literal, 37 per global variable read, 31 per player variable read, 34 per bare variable name, 16 per value call, 23 per enum literal, 10 per action and 1 per character of a string. Fitted to 22
  in-game readings (the large pastes and the probes `verify/rulesize/k-*.ow`
  read 2026-12-12), within 2% of each. The warning fires when 1.05 times
  that estimate reaches 98 KB, from about 93 KB; `promo-o9`'s rule, which
  loaded at 95 KB, is flagged as near the limit. The model is provisional:
  no reading isolates a bare variable name, global reads rest on large rules
  and on probes the game refused, and a kind of rule no reading has measured
  may be larger than estimated. Two earlier models, by element and action
  counts and by numbers, values and literals alone, were refuted by those
  readings (references 40% under, actions 3x over). The readings are in
  `overrust_workshop::rule_size` and the fidelity ledger
  (`limit.rule-size`); `verify/rulesize/` holds the probes, with narrower
  ones (`k2-*`) for the costs left open. It changes no output (`verify/promo-o9.ovr` gains the
  warning).

### Compiled output

* **Fixed:** whether a `let` of a constant stays a constant no longer
  depends on other functions. A `v.x` passed to a call, or an assignment
  to a `v`, anywhere in the program (in a function never called, too) made
  every `let v` a variable. Now only the body that declares it counts, so
  some programs use fewer variables and elements; of the public programs,
  only the two `closure_params` ones change, and they do the same in the
  simulator.
* **Checked:** `overrust test` compares the mode's rules in each test's
  build with what `overrust compile` gives (the compiler's own names
  apart). If they differ, the test is not run and fails, naming the rule,
  so a test never passes against a mode that is not the one shipped.
  For this, a test's build decides the mode without the standard modules
  only tests use (their methods' names no longer change how a `let` is
  compiled), a struct `let` is judged by its own body alone, and
  `element_count!()` reads the shipped mode's count there. With
  `--experimental inspector-off` the comparison is with the mode compiled
  with the Inspector on, as a test's build has it. The passes that decide
  over the whole program (simulating it, moving code out of loops,
  outlining, constant tables) see the mode's rules alone, so a test that
  sets a global the mode only reads, or repeats the mode's code, no longer
  changes them; outlining breaks a tie by where the code appears.
  A trait's provided methods are bodies of their own when a `let` is
  judged, so an uncalled function no longer changes them, and such a
  method can assign its own local (`let mut t = 0; t += 1;` was refused
  with E0475, as in 1.0.0-rc.4). A test
  whose build does not compile now prints the errors and where they are.
* **Changed:** a test's build is now the mode exactly as `compile` gives
  it, compiled on its own and left as it is, then the test's own rules
  (its rule, its copies of subroutines and the rules of packages only
  tests use). These share only the declared variables with the mode, by
  name; what else they need takes variables and subroutine numbers the
  mode leaves free, and the initial values of a helper package the mode
  does not use are set by a rule of the test's. So nothing a test adds can
  change the mode, near the Workshop's limits included, and a test using
  a helper package with initial values is no longer refused as "not run"
  (rc.5 review, rounds 7 and 8). A test that needs more than the mode
  leaves fails before it runs, saying how much it needs (E0476, at the test); a
  test's elements do not count against the element limit, as its build
  is only simulated. The debugger still runs a test's build compiled as a
  whole, and now says so when it starts.
  A package only tests use no longer counts against the mode's variable
  limit in `compile` (it gave E0306, as in 1.0.0-rc.4; review N7).
  A dependency the mode does not use (declared only, or used by tests
  only) no longer changes how the mode compiles: nothing of it is kept,
  so a method of the same name as one of the mode's no longer changes a
  `let` (text only; also in 1.0.0-rc.4; review N8). Its `impl Trait for
  T` of a type it does not declare stays, as such a method can be called
  without naming the package, but nothing of the package ships for it
  unless the mode reaches it otherwise, as in 1.0.0-rc.4; it stays only
  for a built-in type or a type of a package or std module the build
  uses. Such
  an impl's method names still count where the mode's methods are matched
  by name, so an unused dependency that implements a method of the same
  name for a type the mode uses can still change a `let` (text only,
  behaviour the same; as in 1.0.0-rc.4).
  The check that a test's build holds the mode as shipped is now exact:
  every rule byte for byte, and every variable and subroutine of the mode
  with its number and name (compiler-made names were numbered anew in
  each rule, so a read of `_tmp1` for `_tmp0` passed).
* **Fixed:** `std::players::nearest_enemy` could return a dead enemy, as
  the game's `Closest Player To` counts dead players (G6, verified in
  game). It now gives the nearest living enemy, as documented (also in
  1.0.0-rc.4; rc.5 review). It costs 5 elements more (13 where it took 8
  in docs/std-costs.md).
* **Docs:** the standard library now says what some functions did
  without saying: `zone::Circle` measures in three dimensions (a sphere);
  `vec::rotate_y` and `vec::on_circle` turn opposite ways; `Countdown::extend`
  restarts an ended countdown; `Cooldown::fraction` can exceed 1;
  `inverse_lerp`, `remap` and `snap` do not check for division by zero;
  `hud::match_time` counts from when the game began; a `Round` with no
  initial value is round 0; `sum_by` adds at most 1,000 elements.
* **Changed output at the default goal.** Values hoisted into temporaries
  now share global variables by lifetime, and the pass leaves one global
  free, so a mode uses fewer of them; and a move out of a loop that could
  change at most 1% of the elements is decided without simulating the
  program. Many modes therefore compile to slightly different text than in
  1.0.0-rc.4 (counted before the fixes below: 24 of 238 public sources
  and 30 of the 48 corpus programs). Run one after the other in the
  simulator, the old and the new text of these do the same, but for `index_of` on rows (above) and a mode that prints
  its own element count.
* **Changed:** `--goal size` now outlines repeated action sequences into
  generated subroutines (`_outline0`, ...), as `--experimental outline`
  did (check A10, passed in game), and it is a goal of its own for the
  first time: on the 48 corpus programs OverRust compiles it gives about
  3% fewer elements than `--goal size` gave in 1.0.0-rc.4 (565,906 against
  583,300), none larger, at 0.34% more simulated work (at most 4.31%). It
  can use many more subroutines, up to the 128. The search for repeats
  makes `--goal size` compile more slowly than before: 2.2 times
  1.0.0-rc.4's time on the 48 corpus programs (median program 1.38 times,
  slowest 4.1 times), where the default goal now compiles them 32.5%
  faster than 1.0.0-rc.4 (rc.5 review, round 9). The default goal
  does not outline.
  Refusals new for every goal that outlines: a sequence that calls a
  subroutine which can wait stays in its rule, the rules of a recursive
  subroutine are left as they are, a creation (`Last Created Entity`, `Last
  Text ID`, ...) is never separated from the reads of what it made, and a
  sequence reading `Victim` or another event value is shared only between
  rules of one event;
  a call counts as what its subroutine does,
  a call to one that refers to the rule's conditions (`Abort If Condition
  Is ...`) stays, and no chain of calls gets deeper than two levels (three in some
  cases, next entry); a generated name skips a
  name the program already uses. See
  [docs/optimisation.md](docs/optimisation.md) and the
  [size study](docs/research/phase3/size-study.md). A program that a goal
  took over the element limit (W0502) is still redone for size without
  outlining.
* **Changed:** `--goal size` (and every goal that outlines) relaxes the
  guards of `outline` that the in-game sitting of 2026-12-12 (game
  2.26.0.0; checks G1 to G10, 21 of 21 rows passed, every row as the
  simulator predicted) answered, and no more than it answered. Calls may
  now nest three levels (was two; three is what G9 tested). `Last Created
  Entity` and `Last Text ID` are no longer kept together with their
  creation (G1, G6); the other `Last ...` kinds still are. A call to a
  subroutine that waits itself now moves out of a rule (G2); a wait two
  levels down, a sequence in a subroutine's rule, and a sequence that reads
  an event value other than `Event Player` or a `Last ...` value around a
  waiting call, stay. `Victim`, `Attacker` and `Event Damage` are shared
  between the damage taken, death and elimination events (G3, G7); other
  values and events, one event only. Unchanged: `Event Player` is not shared
  with a global rule (G8a), and a call to a subroutine that holds `Abort If
  Condition Is ...` or `Loop If Condition Is ...` stays (G5 tested one
  level only). A review narrowed the first version to what the rows ran: the
  third call level only for a sequence that reads nothing, or `Event
  Player`, `Victim`, `Event Damage` and `Last Text ID` in a rule for damage
  taken; the lift of `Last Created Entity` and `Last Text ID` only in a
  program that creates them with `Create Effect` and `Create HUD Text`
  alone; a waiting call only from an each-player rule that reads no event
  or `Last ...` value, with `Wait(..., Ignore Condition)` in the callee
  (not `Abort When False`, `Restart When True` or `Wait Until`). The
  questions for the next sheet are G11 in the size study. The default goal does not outline.
* **New experimental flags**, off by default:
  `const-forms` (0 and 1 as `False` and `True` where a number is taken),
  `pack-strings` (a constant array of texts as one text split at run time)
  and `skip-if` (an `If` of one action as `Skip If`).
  `--experimental all` includes them. `const-forms` never writes `False` or `True` in an ordered
  comparison or a `For` bound, nor for `players_within_radius`,
  `is_in_view_angle` and `wait_until`: a False does not order as 0 in the
  game.
* The `global-rules` experimental flag, which did nothing, is retired. It
  is still accepted, with a deprecation warning, so scripts keep working;
  it no longer appears in `--experimental help`.

### Simulator

* **The simulator changed: a test of yours can now pass or fail where it
  did not.** Each change follows a reading in game (2026-12-13) or is
  listed as assumed in [docs/fidelity.md](docs/fidelity.md):
  - In a `left` rule the leaver's player variables read 0, writes to them
    are lost, and a `For Player Variable` on the leaver runs no turn.
  - A vector plus or minus a number is the number; a result above 1e8 is
    held there; a Bool orders below every number; a write at index -1
    writes element 0; a slice's count rounds half up.
  - `Is Alive` of what is not a player is True; `Entity Exists` of a
    destroyed icon or of an in-world text is False.
  - `Match Time` follows `Set Match Time` and counts down.
  - A dummy bot whose slot a joining player takes stays for that tick and
    fires only `left` rules with no filter; the stand-in world no longer
    kills dummy bots at random.
* The simulator follows the 2026-12-12 sitting (game 2.26.0.0), each a
  ledger entry: a False orders below 0 and below -1 (`num.order-false`;
  other numbers unknown);
  `Is Alive(Null)` is True and `Is Dead(Null)` False; `asin(2)` and
  `acos(-2)` are not exactly 90 and 180; a number beyond the ceiling is held
  there, shown 100000000, not 0; `Index Of Array Value` flattens rows and
  `Array Contains` compares them whole; a leaving bot's icon stops
  existing. What the rows leave open is recorded as unknown
  (`num.ceiling-value`, `num.trig-ends`, `num.order-bool`,
  `array.index-of-edge`, `world.alive-left`).
* **Added:** a run that hits a simulator cap says so. The simulator stops
  a run at the first tick that passes the action cap (50,000,
  `sched.action-cap`), the provisional work budget (100,000 units,
  `sched.tick-budget`), a call depth, or its memory bounds, and the
  figures of such a run cover only the ticks that ran: two builds that
  both clipped reported the same work (2,584,000 actions a second for two
  corpus programs, hiding a -11.6% difference). `overrust cost` prints
  `clipping: none` or a `WARNING: clipped in the NAME scenario` line (cap,
  tick, ticks run) and a `clipped at tick` row, and `cost --json` has
  `clipped` at the top and in each scenario (clipped ticks by cap, first
  tick, ticks run and asked for); `simulate` prints the warning and
  `simulate --json` has `clipped`; `compare` names the
  worlds in which a side was clipped (it compares only the ticks before).
  Reporting only: no simulated behaviour, value or figure changed. The
  scripts that compare work (`bench/load_corpus.py`, `load_errata.py`,
  `load_estimate.py`, `opy_bench.py`, `bench/size-study/`) refuse a build
  that does not say, and mark a clipped row and leave its figure out. See
  [docs/fidelity.md](docs/fidelity.md#clipped-runs).

### Libraries (unstable)

* **`std::entity`, unstable** (RFC 0001, provisional API, no stability promise): typed handles for effects, beams, icons and the four kinds of text (`Fx`, `Marker`, `Hud`, `WorldText`, `HudBar`, `WorldBar`) with `none`, `destroy` and `is_none`, `adopt` for effects, beams and icons (none at the cap, where Last Created Entity reads Null), and `create(|| ..)` for texts, which runs the creating action only while `Text Count` is below 128 and names the text only if the count rose by one (`checked_text` returns the bare id; the compiler refuses, with E0530, a closure there that lowers to anything but one text-creating action, `if`s and assignments, such as a wait or a second text), because at the text cap the game keeps the previous Last Text ID, another feature's live text; shape helpers that create and adopt in one call, with closures for what the game re-reads (`Fx::effect`, `Fx::follow`, `Fx::at`, `Fx::beam`, `Marker::over`; their option arguments are typed `Any` until catalog option types can be parameter types); `Pool<H>` (`keep`, `release`, `release_gone`, `recycle_oldest`, `clear`, `len`, `holds`); `discard`, which destroys a handle given by value and returns none (`destroy` and `discard` issue no destroy for a none handle); and budget checks on the game's own counts (`entities_free`, `entities_fit`, `texts_free`, `texts_fit`); and a server-load `Throttle` (`calm`, `update`, `observe`, `level`, `is_calm`, `allows(up_to)`, with the levels `CALM`, `BUSY` and `OVERLOADED`) whose thresholds are the mode's, none measured. Like all of std it declares no variables and no rules: the mode writes the numbered glue rules E1 (death), E2 (leave: a flag, and a global sweep one second later, when a leaver was measured gone), E3 (reset, on its own flag `entity_reset`, so that another library's reset rule cannot clear it first) and E4 (the throttle's loop) shown in `docs/std/entity.md`, which appear verbatim in `examples/entity` and in `docs/std/entity-template.ovr` (a test keeps them identical). The proposed lints for a missing glue rule and for a risky `adopt()` are not built yet (docs/std/entity.md, "Diagnostics"). `docs/std-costs.md` now also lists trait-implementation methods, measures generic functions with a concrete type argument and closures of no argument, passes catalog option constants where a function forwards one, and writes a signature on one line; existing rows are unchanged. Programs that do not name `std::entity` compile as before, except for one new refusal: a catalog option constant passed through a parameter typed `Any` to a creating action that wants another option type (a `BeamEffect` where `Create Effect` wants an `Effect`) is now E0451, as it already was for a typed argument; it used to paste as an option of unknown effect.
* **`std::ui`, unstable** (RFC 0002, provisional API, no stability promise): HUD lines (`top`, `left`, `right`, and their `_for` variants with an audience), panels of three lines in one text (`panel_left`, `panel_left_for`), scoreboard rows sorted live by a key (`score_row`, a constant rank, `base` for the sort order), progress bars (`bar_top`, `bar_at`) and in-world labels (`label_at`). What the game re-reads is a closure, so a text reads the mode's variables live; sort order, colour and scale are plain values with defaults, given by name, read once (each text re-evaluates only who sees it and what it shows). Each function returns a `std::entity` handle and creates through `std::entity`'s checked creation (`Hud::create` and its kin over `checked_text`): it reads `Text Count`, creates only below 128, and names the text only if the count rose by exactly one, else returns none, because at the cap the game keeps the previous Last Text ID (L1); that no other rule runs between the read and the check is derived, not measured, and a closure that would act there is refused (E0530). The text budget is `std::entity`'s `texts_free(reserve)` and `texts_fit(n, reserve)`. One text reading `local_player()` costs one slot for the lobby (measured); that each viewer then sees their own values is assumed, not measured, and the docs say so. Like all of std it declares no variables and no rules: a mode with texts per player makes them in a global rule, keeps them in a `Pool<Hud>` and writes glue rule U1 (a `left` flag and a global sweep a second later, as `std::entity`'s E2), and resets with U2, on a flag of its own (`ui_reset`), so that it and `std::entity`'s E3 (now on `entity_reset`) both run when the mode's round start raises both flags (a test copies both libraries' glue rules into one mode and checks that one round start resets both), shown in `docs/std/ui.md` and copied verbatim into `examples/ui` and, but for U2's body, which names the mode's own handles, `docs/std/ui-template.ovr` (a test compares them). No diagnostic is added; the lints considered are not built yet. `docs/std-costs.md` now splits the old *Texts* and *Entities* columns into *Strings* (`Custom String` values), *Texts* (the text pool) and *Entities* (effects, beams and icons), and measures functions that give another std module's struct; existing figures are unchanged. Programs that do not name `std::ui` compile as before.
* [docs/std-costs.md](docs/std-costs.md) is the cost of one call of each
  public std function: elements, variables, texts and entities, and whether
  which arguments it reads more than once (so costs more than a read each
  time). It is generated
  (`cargo run -p overrust-compiler --example std_costs`) and a test and CI
  fail when it is out of date (Phase III D0.3).

### Commands and editor

* `overrust watch` compiles again each time a file of the program changes
  (`-o`, `--copy`, `--poll`), and `--copy`, for `compile` and `watch`, puts
  the Workshop text on the clipboard. `--copy` has not been checked on
  macOS and Linux.
* Printed diagnostics are grouped: the first three of each code, then a
  count of the rest. `--all-diagnostics` prints every one; JSON output and
  editors list all, as before.
* `overrust new` writes a README and a `.gitignore` too.
* **Editor:** syntax errors appear as soon as the text changes, and other
  errors at once after a pause (13 ms instead of 134 for one edit of a
  1,000-rule program). A function written with its Workshop or OverPy name
  is told its OverRust name (E0443), and completion offers those names.
* `overrust stats --by-function` reports where the elements go: each source
  function (std functions too) and rule with its own elements, its total
  with what it calls, and its calls, and a glue row for code with no
  source function; the rows and the glue add up to the program.
  `--variables` reports where the variables go, global and player against
  the 128 limits: declared, struct fields, pooled locals, a rule's own
  locals, subroutine slots and hoist temporaries, which add up to the
  totals `stats` already prints. `--json` writes the report (for Workshop
  text too, with its `mode`) as one JSON object, and `--top N` limits the
  rows. All report-only: the compiled text, the usual report and `-q` are
  unchanged (Phase III P7). A function whose body is one expression is
  inlined into its caller's statement, so its elements are the caller's;
  `calls` says how often it was inlined.
  A program over the element limit is accounted too; initial values of globals are
  one row; under `--goal size` each outlined subroutine is a row with its
  callers; packed struct variables are counted apart from fields; `--top`
  without `--by-function` warns; the JSON carries `"schema":1`.
* **Changed:** `overrust stats` and `overrust cost` of Workshop text
  (`.ow`, `.txt`, `.workshop`, or text that is Workshop text without an
  extension) measure the text as it is written. They used to compile it
  through the optimiser first (and `--no-opt` through the lowering again),
  so the counts were not the text's: redundant code the optimiser removes
  was missing, a trailing `End` the text has was not counted, a disabled
  condition was dropped, and `stats` reported no player variables. Now no
  pass runs, and nothing is dropped or renumbered; `stats` also lists the
  variables and subroutines declared and used, unused ones included, and
  the strings. `--optimise` (or `--optimize`) measures what the
  optimiser makes of the text instead, which is what the old default
  reported (the figures of an old run are the new `--optimise` ones,
  save for the trailing `End`, the disabled conditions and the players'
  variables). Every report names its `mode` (`as written`,
  `after optimisation`, or `compiled` for OverRust and OverPy source, whose
  figures are unchanged): the first line of `stats`, `mode:` in `cost`,
  `"mode"` in `cost --json`. A figure taken from an old `stats X.ow` is a
  figure of the optimiser's output; see
  [docs/qualification/errata-stats-as-written.md](docs/qualification/errata-stats-as-written.md)
  for those the project published. The MCP tools `overrust_stats` and
  `overrust_cost` take `optimise`.
* `--optimise` on OverRust or OverPy source warns that it changes nothing.
* A file with an extension that does not say what it is (none, or `.bak`)
  is read as Workshop text when its text is, by every command, as standard
  input already was.
* `overrust simulate --json` writes the result of a run as one JSON
  object (configuration, stop reason, every action, final global and
  player variables by name and index at full precision, work counts,
  `"schema": 2`); `--limit N` caps the effects listed. See
  [docs/getting-started.md](docs/getting-started.md). The MCP tool
  `overrust_simulate` takes `scenario`, `json` and `limit`, and the tool
  schemas list `file_name`.
* **Changed:** `simulate --scenario NAME` now runs in that world. It used
  to be ignored, so a list such as `all` or `duel,full` ran the default
  world; it now fails, because `simulate` runs one world. The default
  world (four players, an event every 47 ticks, no deaths) is not
  `skirmish`: `skirmish` has a death every 10 s. The other commands take it as before. With a named
  world the text header names it.
* **`overrust cost --prices fitted-2026-12-13`**, a refit of the fitted load table, opt-in and experimental; **it has not been validated on independent data**, and the report and the JSON (`"validated":false`) say so. A pre-registered in-game validation (2026-12-13) falsified `fitted-2026-12` for effects and beams (measured +42.65 and +44.25 against +9.83 and +9.88), destroys that find nothing (+2.33 against +8.48) and `Destroy All` in place of 8 destroys (-2.00 against -8.48); it supported an action costing about 0 beyond its values, and the HUD text, in-world text and icon prices. The refit prices create and destroy pairs by kind (HUD text, in-world text, icon, effect, beam: measured; the two halves are not separated) and a destroy action beyond the pair; progress bars are counted and not priced; the report marks entity rates outside the measured doses as extrapolated. `fitted-2026-12` gives the same figures as before and is marked superseded (`superseded_by`, `falsified` in the JSON). This is revision 2 of the refit, corrected before any release after an independent review: revision 1 weighted the rows by their measured load, which gave rows that read low more weight (a value 0.0567 and a condition value 0.192 load per 1000 a second, now 0.0597 and 0.242), and called its intervals 95%; they are now 3.18 standard deviations, for four sittings, and with a whole sitting left out such intervals held about 90% of its readings (24 of 26). The report names a known underestimate: rules with a condition on `Distance Between` whose inputs count as unchanged are charged nothing, and the game charged for them. The registered work units stay the default and the official measure, and T1's criterion is unchanged.
* `overrust cost --prices fitted-2026-12` prices the simulated work in load units (`Server Load Average`) from a fitted, versioned table (cost-model audit, 2026-12-13), with an interval from the fit's covariance and a session term; the JSON gains `load_estimate` only with the flag. Work the table cannot price is counted and reported as not priced, never as 0; actions, condition checks, calls, `Start Rule` and reevaluation are reported as assumed 0. `--prices registered` is the default and changes nothing; the tick budget stays in the registered units. Each class is marked measured (a direct probe), inferred (fitted from mixed rows, or derived) or unmeasured (assumed 0 or not priced), in the text and as `basis` in the JSON. The fitted load figure is an experimental secondary metric only: the registered work units stay the official measure for Phase III, T1's registered work criterion is unchanged, and nothing in the M1/T1 results changes.

### Other fixes

* **Fixed:** under `--goal size`, a finding of the static analysis in one
  rule hid the same one in another, and `#[allow]` on one silenced both.
  The analysis now reads the rules as written.
* **Fixed:** `overrust fmt` no longer moves the first item of an `impl` or
  a doc comment onto the line of the opening brace, nor writes
  `#[subroutine(global)]` as `r#global`. `fmt --check` therefore passes on
  some files it listed.
* **Fixed:** OverRust text that opens with a `settings` block is no longer
  taken for Workshop text by the MCP tools and the debugger.
* **Fixed:** an option constant of the wrong type (a `BeamEffect` for an
  effect) that reached an action through an `Any` parameter is refused
  (E0451).
* **Fixed:** `__removed_from_ow2__` is an unknown member outside `Map`,
  `Gamemode` and `Hero`, and W0653 names the depths it is about.

### Known issues

None of these gives wrong output.

* A struct named like a type parameter of a generic function or `impl`
  hides the parameter there, and calls through it are refused (E0440).
  Rename the struct or the parameter. In 1.0.0-rc.4 too.
* N9: a trait method a package implements for a type it does not
  declare (`impl KT for Number`), called from a mode that uses nothing of
  that package by name, is refused (E0410) if it reads the package's
  globals: the package counts as unused, so its globals are not kept.
  A `use` alone does not count; name something of the package
  (`tk::f()`, or `use tk::f;` and a call of `f`). In 1.0.0-rc.4 too.
* N10: two traits that give one type methods of the same name (`impl
  KitT for Vector` and `impl TkT for Vector`, each with `fn gett`) are
  refused (E0303, "defined more than once"), also when they come from
  dependencies the mode does not use: a declared but unused dependency
  can stop the mode compiling. Rename one method, or leave out the
  dependency the mode does not need. In 1.0.0-rc.4 too.
* R8-3c: with `--goal size`, which outlines repeated code into
  subroutines, a mode near the Workshop's 128 subroutines can leave a
  test too few of its own; the test then fails before it runs (E0476,
  "the test does not fit on the mode"), where 1.0.0-rc.4 ran it. The
  mode itself is unchanged. Run such a test at the default goal, or free
  a subroutine.
* The debugger (`overrust debug --test`, and editors through the debug
  adapter) runs a test compiled with the whole program, with debug
  information, not on the mode as `compile` gives it as `overrust test`
  does, so the mode's rules it steps through may differ from what ships.
  It says so when it starts.
* A test's build is only simulated, never pasted: its own elements and
  rule sizes are not counted against the Workshop's limits (E0501 and the
  rule size check), so a mode near the limit can still be tested. Only
  the mode, as `compile` gives it, is checked against them.

## [1.0.0-rc.4] - 2026-12-12

The Phase II release: language and compiler work on top of 1.0.0-rc.3,
with the simulator checked against new in-game readings. Every item, its
limits and how it was checked are in
[docs/qualification/phase2-final.md](docs/qualification/phase2-final.md);
how this release was checked is in
[docs/qualification/v1.0.0-rc.4.md](docs/qualification/v1.0.0-rc.4.md).

* **Language:** generics and traits with static dispatch (F); enums with
  payloads and exhaustive `match` (B3); `Option<Player>` with `if let`,
  `let .. else`, `match` and `?` (B2); closure parameters on inlined
  functions (B4); `#[each(...)]` on rules, variables, functions and
  constants (B5); every Workshop handle type written in source (B1).
* **Structs and calls:** arrays of structs with `find`, `min_by`,
  `max_by`, `sum` and `sum_by` (A4); `#[packed]` structs, opt-in (A5);
  recursion saves scalar values on a stack (A3); non-waiting calls are not
  yields (A1); E0500 says where variables go (A2).
* **Languages:** Workshop text in the 14 other text languages, read back
  whole (C1, C3); `--workshop-language` for `compile` (C2); `tr!`
  translations, with per-viewer choice opt-in (C4).
* **OverPy:** `compressed`, the string-width functions, `debug`,
  `arrayToString` and `buttonToString`, post-compile hooks and scripts
  (opt-in), directives and `migrate` (D2 to D6).
* **Tools:** language-server cache and features, fixes on diagnostics,
  `overrust --explain`, the VS Code Test Explorer, `overrust test --exact`
  (E1 to E3); long rules compile in linear time (E4).
* **Not in this release, or limited:** `Texture` names and OverPy's game
  strings (D1, deferred); arrays live across a recursive call (E0464);
  `Option` of types other than `Player`; generic enums, associated types,
  `where` and `dyn`; the playground writes English. The full list, with
  the trade-offs accepted (compile time 4-22% above 1.0.0-rc.1, memory
  3-8%), is in the qualification report above.
* Experimental, off by default: `const-tables`, `no-churn`,
  `packed-structs`.

### Added

* OverPy's `strVisualLength`, `spacesForLength` and `spacesForString` now
  compile (Phase II D4), from the widths of 368 characters of the HUD text
  font read in game on 2026-12-11 (`verify/widths/observed/widths.tsv`,
  embedded in the compiler). They are worked out when compiling and take
  literals, as in OverPy (E0984 otherwise). The numbers are the measured
  ones, not OverPy's. A padding is made of measured Unicode spaces, the
  nearest to the length: its error is at most 16 units of 1/512 em (a
  pixel at 2560x1440), 5.6 from a length of 128. A character the table
  lacks is E0977, naming it; nothing is guessed.
  `createCasedProgressBarIwt` is written as OverPy writes it, one
  `Create Progress Bar In-World Text` for each text, for a text with no
  lowercase letter; a lowercase letter needs the widths of its look-alike
  glyphs, which are not measured (E0977). The header font and kerning are
  not covered. See `docs/qualification/phase2-D4-widths.md`.
* `verify/widths.ow`: font width readings for the next sitting (Phase II
  D4). 368 characters are drawn in magenta rows, and
  `verify/widths/analyse.py` measures their widths off screenshots, in
  the unit of OverPy's width functions.
* `compressed([...])` writes an array of number literals or `vect(...)`
  literals as text decoded when the program runs (Phase II D4, first
  half), in an encoding of OverRust's own rather than OverPy's: a few
  Custom Strings of digits and ASCII punctuation, read back with `String
  Split`, `Index Of String Char` and `Char In String` (50 integers under
  1000: 42 elements instead of 102; 300: 87 instead of 602).
  `decompressNumbers(compress([...]))` and `decompressVectors(compress(...))`
  are the same. Where it would not save elements, a value cannot be
  written exactly, or it is inside a lambda, it is the plain array with
  warning W0906 saying why. The simulator decodes it identically.
  Checked in game on 2026-12-11: the game keeps every character, K1 to
  K16 passed (`verify/compressed.ow`, [qualification](docs/qualification/phase2-D4-compressed.md)).
  A very large rule can still be refused by the game, which measures a
  rule's size its own way (under 98 KB); the compiler does not check it.
* VS Code Test Explorer: the extension's test controller lists the
  `#[test]` functions of the workspace's `.ovr` files by file, runs each
  with `overrust test`, and shows passed, failed (message and the assert's
  line) or skipped (`#[ignore]`, unless run by itself); a run can be
  stopped, and a Debug profile starts the debugger on one test. The list
  comes from a new language server request, `overrust/tests` (a file's
  tests, their ranges, whether each is ignored, and the program's root
  file), which shares its code with the Run test lens. The language
  client now passes `.ovr` changes on disk to the server, so a `mod` line
  added outside the editor moves a file to its new program.
* `overrust test --exact`: with `--filter`, runs only the test with
  exactly that name, as cargo's `--exact` does (`--exact` alone is an
  error). The Run test lens uses it, so a lens on `add` no longer runs
  `add_more` too. The lens and the Test Explorer need an overrust newer
  than 1.0.0-rc.3 for it; with an older one they fall back to `--filter`
  alone.
* `--per-player-language`: each player sees the `--translation` table of
  their own text language (Phase II C4). Give one or more tables; each
  `tr!` text (and OverPy's `_("...")` and `t"..."`) is written as a choice
  made where the text is shown, from the viewer's game strings
  (`String Length(String("Defeat")) == 6` is en-US), with the text as
  written for languages without a table. The lengths are those measured
  in all 15 text languages (row 2j of the locale sitting, 2026-12-07).
  What nothing measured tells apart is said (W0438), not guessed: ko-KR
  writes the game's strings in English, so a ko-KR table is never chosen
  and ko-KR players see the `en` table (else the text as written);
  es-ES/es-MX and zh-CN/zh-TW take one table each. Opt-in, because it is
  not yet checked in game with players of different languages in one
  lobby (`verify/translations.ow`, row 2p) and costs a test per table at
  each text; one `--translation` still writes the whole build in its
  language, unchanged. Two `--translation` without the flag are refused.
  With OverPy's `#!translations`, the tables of the listed languages are
  chosen among (W0916 for a table not listed or a listed language without
  one); `_` of a run-time value and `#!translateWithPlayerVar` stay
  refused (E0973). An expression that reads a game string is no longer
  hoisted into a temporary (the server would evaluate it once for
  everyone); no program in the repository changes.
* Generics and traits (Phase II F, [qualification](docs/qualification/phase2-F-generics.md)).
  Functions take type parameters (`fn largest<T>(a: T, b: T) -> T`),
  inferred from the arguments, from the type the result is expected to
  have, or written (`largest::<Number>(a, b)`). Structs take them too
  (`struct Pool<T> { .. }`, `impl<T> Pool<T> { .. }`, `Pool<Player>`,
  `Pool::<Player>::new(8)`): each instance is a struct of its own.
  Traits (`trait Scored { fn score(self) -> Number; fn double(self) ->
  Number { self.score() * 2 } }`, `impl Scored for Zone`) have required
  and provided methods, and bounds (`T: Scored + Weighted`) are checked
  at the call. `impl` takes built-in types and enums too (`impl Vector {
  fn flat(self) -> Self { .. } }`, `impl Player { .. }`). Everything is
  monomorphised where functions are already inlined and resolved at
  compile time: nothing is left at run time and a program with no
  generics compiles as before. `dyn Trait` and `impl Trait` as a type are
  refused (E0545, E0546). New errors E0538 to E0547.
* OverPy's `debug(value)`, `arrayToString(array)` and
  `buttonToString(button)` compile (they were refused, E0971, now
  retired). They are designed from what the game showed on 2026-12-05
  (`verify/render.ow`, rows V1 to V22), not from OverPy's output: an
  array in a Custom String shows only its first element, so a list is
  written element by element, each shown only when `Count Of` says it is
  there (a read past the end is 0). `arrayToString` gives `[1, 2, 3]`,
  12 elements then `, ...+n`, `[]` for an empty array and a value that is
  not an array as itself; `debug` adds a HUD text on the left showing
  `source = value`; `buttonToString` gives the binding between brackets
  (`[SPACE]`, `[[LMB]]` for the mouse icon). Where this differs from
  OverPy (a nested array shows its first element, a mouse icon is
  bracketed, modifier keys keep the game's names, `debug` is one line) is
  listed in `docs/overpy.md`. `verify/debug.ow` was read in game on
  2026-12-11: the rows matched their predictions except D9, which the
  screen edge cuts (more than 128 characters show), and D10, the host's
  name, first read 0 because the paste took the host too early (read
  again with the wait for the host, it showed the name). D11 draws `[LMB]`
  as the mouse glyph.
* The simulator writes a value into a Custom String as the game does (an
  array as its first element or nothing, a vector as
  `(0.00, 1.00, 0.00)`), splits and replaces by a vector or an array as
  by its text, holds an empty array unequal to a number or Null, and
  gives an operand from `And` and `Or` (`Or(0, 5)` is 5): the readings of
  `render.ow` V1 to V16, which it now matches (ledger `text.array`,
  `text.vector`, `text.pattern`, `compare.empty-array`,
  `logic.operand`). Before, it wrote arrays as `{1, 2, 3}`, vectors as
  `(0, 1, 0)`, held `0 == Empty Array` true and gave True or False from
  `And` and `Or`.

* `Hero::Hudson`: the game's 55th hero (version 2.26.0.0 - 135905.1,
  sitting of 2026-12-09, row 2g, where the hero list read him with 275
  health, no armour and no shields). English writes him. No copy of the
  game in another language has shown his name (the language lists were
  taken with 54 heroes), so none is guessed: the 14 tables leave
  `c:Hero:Hudson` out, as `NOT_YET_NAMED` in the catalog's `locale.rs`
  allows (any other missing key is still a problem), and writing him in
  those languages is refused (E0520: "Hudson has no de-DE name yet: ...").
  Nothing reads as him there. An entry is to be removed when a copy shows
  the name. A table of your own (`--workshop-language x.tsv`) is not held
  to that list: it may leave him out (he is then refused when written) or
  name him, whatever its file name. The simulator's `All Heroes` and role
  lists now hold him (55 heroes); everything it draws or hashes from a
  hero keys on the hero's place among the older heroes, so a program that
  never names Hudson draws what it drew before.
* `arr.sum()` and `arr.sum_by(|x| expr)` (`|x, i|` also gives the index),
  on arrays of numbers and, for `sum_by`, on arrays of structs and their
  selections (`zones.filter(..).sum_by(|z| z.radius)`); an empty array
  gives 0. The Workshop has no element that adds up an array, so a sum is
  a loop into a temporary that adds in index order (the 32-bit sum a `for`
  loop gives); the closure is a statement of the loop, so an array
  function in it nests in nothing. A bare `sum()` adds two elements an
  iteration (a read past the end is 0): 5.86 values and 1.50 actions an
  element against 6.78 and 1.94 for one, measured with `overrust cost`;
  it also costs less than `map` then `sum`, a `while` loop, and a halving
  fold. A loop cannot run in a rule, `while` or `else if` condition, a
  closure of an array function, or an argument the game keeps
  evaluating (a HUD text): the new error E0537 says to compute it in a
  `let`. This completes Phase II A4. Not run in game: five rows in
  `verify/struct-arrays.ow`. ([details](docs/qualification/phase2-A4-sum.md))
* Text languages, from the sitting of 2026-12-09: the names of 54
  heroes and 70 maps and the map-list headers in all 14 languages; a
  switch `On` or `Off` written in the copied word in all 14 (it was
  refused in nine, not yet proven to import); a mode's map list in the
  word the language writes for it under every other mode, so a settings
  block listing Control's maps compiles in every language (inferred from
  the copies; no such paste has been imported outside English yet); and
  tr-TR
  `Hız` and `Küre` written for `Speed Of` and `Orb`, which the game
  reads them as (`Velocity Of` and `Sphere` stay refused, E0520, the
  message now saying why).
* Text languages: where a language gives a Balanced Overwatch mode its
  base mode's name (`Kontrolle` for Control and Control Balanced
  Overwatch in de-DE), the name reads as the base mode, which the game
  holds the Balanced mode as, and the base mode is written; only the
  Balanced mode is refused (E0520, which says to write the base mode).
  Before, both were refused in 13 or 14 languages. In English, and where
  a language names the two apart, the Balanced mode is still written
  under its own name. The catalog marks such a variant with
  `= BaseVariant` in `catalog/enums.def`.

* `--experimental const-tables` (Phase II B6): a constant array written
  more than once is set once in a global at the start, in
  `OverRust: initialize globals`, and read from it, where that saves
  elements. It stays off by default: `verify/const-tables.ow` (T1 to T7)
  passed in game on 2026-12-10, but the load A/B of the same day did not
  show it neutral, so it stays experimental under every goal
  ([decision](docs/qualification/phase2-B6.md)).
  The flag never gives a program more elements: a table is judged after
  hoisting, and when tables are made the program is finished with and
  without them and the smaller kept (the plain program on a tie or if
  the table variant fails to finish; on 229 corpus and committed
  programs: 33 smaller, 154 equal, none larger, 922 elements saved; one
  program was 1 element larger before). This is by elements only,
  whatever the goal; the server cost of reading a table variable rather
  than rebuilding the array is not measured. With the flag, programs
  that make a table take about twice as long to compile.

* `#[each(team: Team1 | Team2)]` on a rule, a variable, a function or a
  constant writes one copy per alternative, so paired rules and counters
  are written once. `{team}` in a name (`score_{team}`) or a rule's title
  stands for the alternative, several parameters make every combination
  (at most 64 copies), and a mistake inside a copy is shown at the source
  with the alternatives it was made with. New errors E0340 to E0346.
  Programs without `#[each]` compile as before. Not yet: `#[each]` on
  methods, structs and enums, and `{param}` inside string bodies.
  ([qualification](docs/qualification/phase2-B5.md))

* Enums with payloads: `enum State { Idle, Chasing { target: Player },
  Cooldown(Number) }`, so a state machine carries its data. A value is
  built with `State::Cooldown(5)` or `State::Chasing { target: p }`,
  taken apart by `match` and `if let` with bindings
  (`State::Chasing { target } => ..`, `State::Cooldown(t) => ..`, `..`
  and `_` for fields not wanted), and compared with `==` against a
  variant that carries nothing. It is stored like a struct, as a tag and
  slots the variants' fields share, so it can be a global, a player
  variable, a local, a field, a parameter or result and an array element.
  Refused with their own codes: a variant holding the enum itself
  (E0497), `==` of two values (E0498), a variant written without its
  fields or a pattern of the wrong shape (E0499). Programs without
  payloads compile as before. Not yet: a `match` or `if let` that produces
  an enum value, and `let` patterns.
  ([qualification](docs/qualification/phase2-B3-part2.md))

* W0111: a `match` statement that names some cases of an enum, a `Bool`
  or an option and has no `_` arm warns, listing the cases left out.
  (A `match` used as a value is E0489 already.)

* Language tables for the 14 Workshop text languages besides English,
  taken from the game (`catalog/locales/<lang>.tsv`, for
  `--workshop-language`), with every statistic Player Hero Stat takes.
  ([qualification](docs/qualification/phase2-C-tables.md))

* The language tables are built in: `--workshop-language de-DE` (or any
  of the 15 codes), and `decompile` reads a copy from any of them
  without being told which.
  ([qualification](docs/qualification/phase2-C-reader.md))

* `Option<Player>`: `Some(p)` is the player and `None` is Null, so an
  option costs nothing at run time. An option is not a player until its
  value is taken, with:
  * `if let` and `let .. else`;
  * `match` on `Some(x)` and `None`, as a statement or a value;
  * `if let` as a value;
  * `?`, which stops a rule, or returns `None` from a function, when
    there is no value;
  * `is_some`, `is_none` and `unwrap_or`.

  Other types, and options in arrays, wait on the in-game Null readings.
  ([part 1](docs/qualification/phase2-B2.md),
  [part 2](docs/qualification/phase2-B2-part2.md))

* A static-analysis finding in a function is shown once, with a label
  at the call in each rule it was found in ("inlined into rule `spawn`
  here"). Before, it was shown once, with nothing saying which rules run
  it. A label in another file than the diagnostic is now written as a
  note with its place instead of being left out, and `--message-format
  json` gives each diagnostic's labels as `"related"`.

* `overrust --explain CODE` prints a diagnostic's entry from
  docs/diagnostics.md: its section, its message, the confidence of an
  analysis finding and the longer note where there is one.

* Closure parameters on inlined functions: `fn count_where(arr, pred:
  fn(Number) -> Bool) -> Number { arr.filter(pred).len() }` takes a
  closure, `count_where(scores, |s| s > limit)`, which the call
  substitutes, so a loop or a test is written once. The closure may read
  the caller's locals, is evaluated where the function calls it as
  often as it does, and shares no names with the function. A function
  with a closure parameter is always inlined; runtime closures stay
  refused. New errors: E0530 (a closure of the wrong shape), E0531 (a
  closure parameter used as a value), E0532 (a closure stored or
  returned, or a closure type anywhere but a parameter), E0533 (a
  closure that changes a captured local, or that reads what the `&mut
  self` method it is given to changes, or calls a `#[subroutine]`) and E0534 (a closure-taking
  function that is a `#[subroutine]` or recurses, or one call that
  expands over 256 closure bodies). `|x| { expr }` is
  accepted for `|x| expr`. E0403 is no longer reported (E0532 replaces
  it). `std::array` has `count_where`, `any_where`, `all_where` and
  `sum_by`. ([details](docs/qualification/phase2-B4.md))

* Every Workshop handle type can be written in source: `DamageModId`,
  `HealModId`, `DamageOverTimeId` (`DotId`), `HealOverTimeId` (`HotId`)
  and the new `HealthPoolId`, beside `EntityId` and `TextId`.
  `last_created_health_pool()` is now a `HealthPoolId` and
  `remove_health_pool_from_player` takes one, where both were `Any`: an
  entity, a text id or a number passed there is E0451. A program that
  kept a health pool in a global initialised to a number (`global pool
  = 0;`), or compared one with a number, no longer compiles (E0313,
  E0416), as already for entity and text ids: declare the global
  `global pool: HealthPoolId;` and compare with `null`.
  ([details](docs/qualification/phase2-B1.md))

* Language server, robustness and speed: analysis and the compile for
  diagnostics are cached until a file they read changes, so a request
  after an edit analyses its program once and an unchanged program is
  never analysed again; diagnostics wait for the typing to pause; a
  request for the whole document (semantic tokens, hints, folding, lenses,
  outline) that an edit has made stale is answered ContentModified, and
  `$/cancelRequest` is honoured for a request not yet started. A panic in
  one request or compile is logged to the client and fails that request;
  the server goes on.
  ([qualification](docs/qualification/phase2-E1-E2.md))

* Language server features: semantic tokens, workspace symbols, inlay
  hints for the type of a `let` and for parameter names at calls, folding
  ranges, call hierarchy (incoming and outgoing), and a "Run test" lens on
  each `#[test]` function (the VS Code extension runs `overrust test` for
  it, and Test Explorer lists the tests, see above).
  ([qualification](docs/qualification/phase2-E1-E2.md))

* Fixes on diagnostics: a diagnostic can carry edits that remove its
  cause (never shown in its text). The editor offers them as quick fixes,
  and `overrust check --fix` (or `compile --fix`) writes them back.
  Certain: `=` in a condition, and a missing `;` before a line, a
  statement keyword, `}` or the end (E0100). Guesses, applied only by
  `--fix-guesses`: the nearest name for E0301, E0320, E0410, E0420 and
  E0443, and a `;` between two operands (`let a = 1 2;`). Files are
  replaced atomically, all or none.
  ([diagnostics](docs/diagnostics.md#fixes))

* `tr!("text", args...)` writes a translated text. `overrust compile
  --translation FILE.po` gives the build's language (a gettext table);
  OverPy's `_("...")`, `_("context", "...")`, `t"..."` and
  `#!translations` are written in one language: the source's, or the
  table's when `#!translations` lists its language (W0915 says which).
  A translation that shows other arguments than its text's is not used
  (W0437). `_` of a run-time value and `#!translateWithPlayerVar` stay
  refused (E0973). Without a table the text is written as it is.
  ([qualification](docs/qualification/phase2-C4.md))

* Settings blocks in the 14 other text languages are translated whole.
  Writing one with `--workshop-language` translates every block, setting
  and value (E0520 for a name the table lacks); reading one translates it
  back into English, or keeps it as written with W0708 when the table
  cannot read all of it. The tables were checked by copying five presets
  in all 14 languages: they prove 467 to 469 of the 472 settings the
  copies show. Hero and map list names need presets of their own.
  ([qualification](docs/qualification/phase2-C-settings.md))

* `--allow-scripts` runs OverPy's `__script__`, and `--allow-hooks` runs
  its `#!postCompileHook`, both through Node.js 22.13 or later (`node` on
  the path, or `OVERRUST_NODE`). Without the flags both are refused, as
  before; no hook is accepted without `--allow-hooks`. A script or hook
  runs the program author's code: Node's `vm` is not a sandbox.
  ([qualification](docs/qualification/phase2-D3.md))

* OverPy's rule names and pages: `#!rulePrefixTemplate` names every rule
  from an expression over `$rule`, `$prefix`, `$file`, `$path`,
  `$isDelimiter` and their case forms (one per program, E0979; E0980
  when the expression does not give a string). `@NewPage` pads the rule
  list with disabled rules to a page of 100. `#!debugElementCount` writes
  element counts as comments. `migrate` writes a `switch`, also one inside
  a case, as a `match`. ([qualification](docs/qualification/phase2-D5.md))

* OverPy's light colours, `Color.LIGHT_GRAY`, `LIGHT_RED`, `LIGHT_PURPLE`
  and `LIGHT_VIOLET`, compile as the custom colours OverPy writes for them.
  ([qualification](docs/qualification/phase2-D6.md))

* `find`, `min_by` and `max_by` on arrays and on arrays of structs. With
  no element they give what `first()` gives (0, or every field 0), not an
  `Option`. Of several elements with the same least or greatest key, the
  one the game's sort puts first or last; how the game orders ties is not
  checked. ([qualification](docs/qualification/phase2-A4-picks.md))

* `#[packed]` on a struct, and `--experimental packed-structs` for every
  struct, keep the fields in one array variable: `#[packed]` for each
  global, player or `let` variable of that type, the flag for global and
  player variables only. Opt-in: a whole copy is one action, and a field
  read costs more elements. Default output is unchanged. `verify/packed.ow`
  passed in game (P1 to P7, 2026-12-09); the default waits for the load
  sitting that prices indexed reads and writes.
  ([qualification](docs/qualification/phase2-A5.md))

### Fixed

* Constant folding no longer writes a number the game flushes to 0. A
  result below the least normal 32-bit number (about 1.2e-38) became a
  literal, though the game computes 0 for it (numerics.ow N5); where the
  platform's `powf` gives exactly 1e-45, `(1e15 ^ -3) ^ 0` folded to 1
  where the game gives 0. Found by the fold fuzz test on Linux and macOS;
  no program of the qualification corpus compiles differently. The same
  code is in 1.0.0-rc.3.

* A `#!define` used inside brackets is read as OverPy reads it, not as a
  comment, and one continued over lines is one line there (Phase II D3
  and D6).

* A `#!define` continued over lines and used in an f-string field lost
  its later lines without a message (`f"x{S}y"` with `S` = `"a" \` `"b"`
  gave "xay"). It is now E0947, as OverPy refuses it.
  ([qualification](docs/qualification/phase2-D6.md))

* Hoisting (and the pass that moves nested array operations and values of
  another type into temporaries) no longer moves an expression that reads
  `Local Player` into a variable. The game accepts a local value only in a
  visual or HUD action and refused a migrated OverPy program (2026-12-10)
  with "Local values may only be used in visual or HUD actions" over
  `Global._hoist15 = Local Player.x;`. Such an expression stays where it is
  written (hoisting), or is the new error E0548 where the nesting or type fix would have
  had to move it. Of the 92 migrated corpus programs 2 change (`65.m.ovr`,
  `81.m.ovr`, +1 element each); no committed `.ovr` program does.
* A `Number` literal where a `String` goes (`string_replace(.., (2 + 0) as Any)`,
  which folds to the literal `2`) is now moved into a pooled `_nestN`
  temporary like the pairs the game already refused (a `Vector` or a
  `String` where a `Number` goes), and is E0536 where it cannot be moved.
  The game refused `String Replace(.., 2)` ("Encountered a value of an
  incompatible type") on 2026-12-10; a probe the same day imported `2 + 0`,
  `Update Every Frame(2)`, a variable holding 2 and `Custom String("{0}", 2)`
  there, so only a bare literal moves. Of the 92 migrated corpus programs 2 change
  (`11.m.ovr`, `15.m.ovr`, +4 elements each); programs that put no `Number`
  in a `String` place are byte-identical.
* `--experimental const-tables` no longer moves the arguments of a Workshop
  setting into a table. The game refused `Workshop Setting Combo` with its
  options read from a variable ("The Options parameter of Workshop Setting
  Combo value must be set to a non-empty Array of Custom Strings",
  const-tables sitting of 2026-12-10); hoisting already left them alone.
* The game refused `verify/numerics.ow` ("Encountered a value of an
  incompatible type after 'Value(' on line 183", sitting of 2026-12-09):
  `abs(vector(..) as Number)` wrote `Absolute Value(Vector(..))`, and the
  game compares a value's declared type with the type its place takes (a
  variable has none). The pass that moves nested array operations out now
  also assigns such a value, wherever an `as` cast (or anything else)
  puts one of another type in a place, to a temporary global in the action
  before, and reads that; where no action can come before (a rule, `while`
  or `Wait Until` condition, a `for` range, a HUD or effect, a part of a
  closure that reads the element, a rule that skips by counting actions)
  it is the new error E0536 (OverRust source only). Only the pairs the
  game refused, a `Vector` or a `String` where a `Number` goes, are moved:
  any other pair is left as
  written (the game imported a `Vector` or a `String` where an array goes
  and a `Number` where a `Bool` goes, `verify/render.ow`), because moving
  the unknown pairs on a guess cost elements and variables in the migrated
  OverPy corpus. Programs without that cast compile as before (the 92
  migrated corpus programs: 0 differ). `verify/nesting/t1` to `t11` ran in game
  on 2026-12-10: only `t1` and `t4` were refused, the other nine were
  accepted as written. `verify/numerics.ovr` now reads the vector from a
  variable itself (the simulator corrections), so its paste no longer
  shows the move; probe `t1` does. The moved form is not recorded as
  imported in game.

* A branch of a conditional value ran when it was not taken, in two
  ways, both fixed (also released in 1.0.0-rc.3). (1) A function that ended with an `if` (or an `if`
  whose branches are structs) lowered both branches' statements before a
  `? :`, so `fn g() -> Number { if c == 1 { f() } else { 0 } }`, where
  `f` changes a variable, changed it whether or not `c == 1`; the same
  `if` in a rule (`let x = if c == 1 { f() } else { 0 };`) was right,
  except for a struct-valued one, which had the fault too. (2) Every
  conditional value (`if`, tail `if`, `match`, `if let`, `&&`, `||`) kept
  a branch that changed only locals as plain statements, and counted the
  caller's own local, changed through `&mut self` (`let mut ctr = ..;
  ctr.take()`), as such: with `c == 0` it still ran `ctr.n += 1`. A branch
  now stays on the compact `? :` only if it writes nothing but locals it
  made itself; otherwise an `If` / `Else` with a temporary runs it only
  when taken. Programs whose branches have no such statements compile to
  the same output (113 programs compared).
  1.0.0-rc.1 and 1.0.0-rc.2 have the same code and are affected in: `if`
  as a value and as a function's tail, `else if` chains, `match` as a
  value, `&&` and `||`, and a struct-valued `if` (and a function
  returning one). Only phase2 has, and so only phase2 fixes: `if let` as
  a value, a function ending with a `match`, and the `Option<Player>`
  matches.
  ([details](docs/qualification/phase2-tail-if.md))
* Workshop text in another language reads back whole: ru-RU and es-ES
  copies are no longer read as English (their keywords are the English
  ones), tr-TR `Kahraman` is read as Hero or Hero Of by its argument,
  and names that start with a number or `<` (tr-TR `<en>Ana<en>`)
  read. A name nothing tells apart is refused when writing (E0520)
  rather than written to be misread.
  ([qualification](docs/qualification/phase2-C-reader.md))
* `Modify Global Variable` with Min, Max or an array operation is
  written in every language: the tables now hold its name. `Number(5)`
  is written `5`, as the game writes it.

* The starting players join as measured in game
  (`evidence/join-tick-2026-12-07`): the host 60 ticks (0.96 s) after the
  global rules' first pass, each further player one tick after the one
  before. Before, they joined in that pass's tick (or, as an option, the
  next), which the game never does: there the host joined 49 to 84 ticks
  after it, varying from run to run. Both old timings stay as explicit
  options (`Join::SameTick`, `Join::NextTick`); `sched.join-tick` is now
  assumed, and `--fidelity strict` runs a test with players again with
  the host joining at the earliest and the latest delay measured (49 and
  84 ticks). A dummy bot made before the players join in a starting
  player's slot now leaves the match when that player joins, and the
  player takes the slot; before, the player went to the first free slot
  of their team. That is measured for every slot of either team
  (`sched.join-slot`, `sched.join-slot-other`), and so is the bot's
  `Player Left Match` (`sched.join-slot-left`). In game the bot leaves
  a tick or two after the join; the simulator removes it in the join's
  tick (`sched.join-slot-tick`, assumed). For a player who has left,
  `Hero Of` and `Slot Of` now give 0 and `Team Of` gives `All Teams`, as
  measured; before, they gave the player's last values
  ([details](docs/qualification/phase2-join-slot.md)).
  The decision aids (profile-guided compile, `overrust cost`,
  `overrust compare`, `overrust analyze --simulate`) still simulate the
  same-tick join, so their figures, findings and verdicts do not change
  (only the reliance summary lists `sched.join-tick` as assumed); simulate, test and
  measure outputs do, and seven of the compiler's behaviour programs
  (`checks`, `option`, `option_match`, `option_try`, `eval_order`,
  `structs`, `subroutines`) report
  failures under plain `overrust simulate`, as they would in the game,
  because they act on players in the first second
  ([details](docs/qualification/phase2-join-delay.md)). Moving the
  profile-guided compile to the measured join was measured and not
  adopted: some compiles got worse
  ([details](docs/qualification/phase2-profile-join.md)).

* `std::timer::Countdown::seconds_left()` and `show()` could read one
  second too many: the clock is a float, so a countdown started for 1
  second could read a hair over 1 and round up to 2. A thousandth of a
  second is now dropped before rounding up.
  ([details](docs/qualification/phase2-timer-round.md))

* A `#[test]` waits until its `players` have joined (at most 5 seconds),
  then one tick, before it starts. It waited one tick only, which the
  game showed is too early: players join about a second after the
  global rules' first pass. ([details](docs/qualification/phase2-test-wait.md))
* A constant-only enum (`HudLocation::Left`, `Icon::ArrowDown`,
  `ChaseRateReevaluation::None`) used as a value is E0451: an `Any`
  argument, a variable, an array, a comparison, an `if` or `match`
  value, `format!`, `as Any` or a user function. Before, the constant was
  written bare where the game takes a value, which neither the game nor
  `overrust` could read back. Found by the mutation fuzzer; see
  [the qualification](docs/qualification/phase2-enum-values.md).

* `overrust test --fidelity strict` runs every test with players again
  with them joining in the tick after the global rules' first pass, not
  only a test that recorded `sched.join-tick`: that reliance missed most
  of the ways a run can depend on the join tick. Strict takes about twice
  as long for such tests. See
  [the qualification](docs/qualification/phase2-join-tick.md).

* Profile-guided choices (hoisting under `--goal speed` or `balanced`,
  `--experimental outline` and `condition-order`) no longer use a
  simulated run that stopped part-way. Such a run covers only the time
  before it stopped, often one overloaded tick, and was scaled to the
  others' duration, so its counts could decide alone. Now only complete
  runs count; with none, the choice is made as without a profile
  ([details](docs/qualification/phase2-stopped-profiles.md)).

* Player variables are set when the player joins: the rule `OverRust:
  initialize player variables` is on `Player Joined Match`, not `Ongoing -
  Each Player`. In game the Each Player rule ran after the program's own
  `joined` rules and wiped what they set (sitting 2026-12-06, row 2j). It
  still runs once per player, at the start and for each player who joins
  later. The server-load estimate no longer counts a per-tick check for it.
  Global rules make their first pass before any player is in the match,
  so a player initialiser sees the globals' initialised values (measured
  in game).
  ([details](docs/qualification/phase2-init-joined.md))

* The simulator (`overrust test`, `simulate`, `compare` and the profiles
  `--goal speed` and the server-load estimate read) had every player
  present from the first rule. In game the global rules' first pass runs
  with no player present: `all_players()` is empty, `host_player()` is
  `null`, the player count is 0 (sitting 2026-12-07, Session 1's
  `s1-init-order`). The players then join, and their join rules see what
  that pass set. The simulator now does the same, seating the players in
  the same tick right after the pass; whether the game seats them in that
  tick or the next is not measured, and `--fidelity strict` checks a test
  that may depend on it under the other choice (`sched.join-tick`, which
  replaces `sched.first-tick-order`). A dummy bot made in that first pass
  may take a starting player's slot; the player then joins in the first
  free slot of their team (`sched.join-slot`, not measured). A global
  rule that acted on players
  without waiting now acts on nobody in its first pass. A `#[test]` now
  starts one tick in (`Wait(0.016, Ignore Condition)` first), once the
  players are there under either choice. Compiled output
  changes only where a profile moved: of 435 inputs, 6 by default and 7
  with `--goal speed` drop a hoist, each with the same behaviour.
  ([details](docs/qualification/phase2-first-global-pass.md))

* Compiling Workshop text could print the same analysis warning twice,
  word for word, at the same place.

* An argument the Workshop takes only as a constant (a HUD location, an
  effect type, a wait behaviour and the like) could be chosen by an
  `if`, a `match` or a `let` variable: `location: if n > 0 {
  HudLocation::Left } else { HudLocation::Right }` compiled to an
  `If-Then-Else`, and `let l = HudLocation::Left` to a variable holding
  `Left`, which the game has no value for. A choice made at compile time
  folded away when optimising, but not with `--no-opt`. These are now
  E0451. `let l = HudLocation::Left;` that is never assigned again stays
  allowed: `l` names the constant and is written as it wherever it is
  used. ([details](docs/qualification/phase2-enum-constants.md))

### Changed

* Non-waiting calls are not yields (Phase II A1,
  [qualification](docs/qualification/phase2-A1.md)). A call to a
  subroutine that cannot wait, directly or through others, no longer
  makes the caller's locals persistent, and the parameters and results
  of such a subroutine are pooled rather than pinned. Of 1,097 programs
  (corpus, tests and in-game pastes) one changes: `verify/calls.ovr`, with
  one global fewer. On the golden case `tests/cases/sub_pool.ovr` the
  global variables go from 45 to 12, at the same 444 elements.
  `verify/calls.ow` and `verify/audit.ow` were regenerated and need an
  in-game re-run.

* E0500 names where the variables go (Phase II A2,
  [qualification](docs/qualification/phase2-A2.md)). It points at the
  body that holds the most variables, notes what the declarations and the
  shared pool take, and names the locals that the three largest bodies
  keep across a wait; a local that a HUD or effect re-evaluates is marked
  `(shown)`. Folding the hoisting pool into the shared pool, and refining
  liveness, are deferred: the first could save at most 60 temporaries over
  1,068 programs, and the second acts on OverRust locals, which the corpus
  does not have.

* Recursion saves values on a stack (Phase II A3,
  [qualification](docs/qualification/phase2-A3.md)). Before a call that
  can re-enter its own subroutine, the caller pushes the scalar values it
  reads after the call onto a stack array and pops them afterwards, so
  `n * fact(n - 1)` compiles. This reverses the E0464 that 1.0.0-rc.2 gave
  for a `for` counter live across a recursive call: the counter is saved,
  and the loop runs as written. An array live across such a call keeps
  E0464. The 1,000-element depth limit is checked only in simulated games
  (W0652). W0110 warns when a recursive subroutine that waits is entered
  from two rules. The array operations the stack uses passed in game
  (`verify/arrays.ow`, 2026-12-10); a recursive program has not yet run in
  game.

* Under `--goal speed`, an expression function that reads an argument
  twice takes a temporary for it when every copy runs once per entry, as
  `balanced` and `size` already did (Phase II E3,
  [qualification](docs/qualification/phase2-E3-arg-temp.md)).

* `Option<Player>` (Phase II B2): the name bound by `if let Some(x) = v`,
  `let Some(x) = v else { .. }` and `match v { Some(x) => .. }` reads the
  variable `v` itself, not a copy of it, when `v` is a plain global,
  player variable or local and nothing in the scope of `x` can change it:
  no assignment to `v` or `x`, no wait, no call of a function or
  subroutine, no loop. Anything else keeps the copy, as before. Fewer
  elements and less work on every program that uses an option test; none
  uses more. ([details](docs/qualification/phase2-B2-part3.md))

* The compiler no longer writes an array operation with a closure inside
  the closure of another (`Filtered Array`, `Mapped Array`, `Sorted
  Array`, `Is True For Any/All`), as in `radii.any(|r|
  zones.max_by(|z| z.radius).radius == r)`. The game refused
  `verify/struct-arrays.ow` ("Cannot nest more than 1 level for some of
  the values in this script", sitting of 2026-12-09). A last pass computes
  an inner value that does not read the outer element into a temporary
  global (`_nestN`) in the action before the statement; what it cannot
  move (it reads the outer element or index, draws a random value, or
  stands in a rule, `while` or `Wait Until` condition, a `for` range or a
  HUD or effect, or the rule skips by counting actions) is the new error
  E0535. The game imported the compiled `struct-arrays.ow` and `verify/nesting.ow` on
  2026-12-10, and refused every probe with an array function inside the
  per-element argument of another, wherever it stands, including inside
  another function's array argument (`a1`, `a2`), which the pass moves
  too; a function in an array argument alone is fine (`c1`, `c2`)
  ([qualification](docs/qualification/phase2-nesting.md)).

* `Statistic::MeleeFinalBlows` is removed. The game's editor does not
  offer it in Player Hero Stat, and refuses a paste that uses it
  (statistic sitting 2026-12-08). A program using it is told so (E0412)
  instead of compiling to text the game rejects.

* Long rules compile in linear time: a rule of 32,000 `let`s took 6.1 s
  and now takes 0.15 s, and other rules of tens of thousands of
  statements compile 3 to 45 times faster. Compiled output is unchanged.
  ([details](docs/qualification/phase2-E4-speed.md))

* Custom strings are filled to the documented 128 characters instead of
  125: the `long-strings` pass (check A15 passed in game on 2026-12-01)
  is now a default, so programs with long texts compile to fewer
  elements, as OverPy writes them. `--no-opt=long-strings` turns it
  off; `--experimental long-strings` stays accepted and turns it back
  on. ([details](docs/qualification/phase2-long-strings.md))

* `no-churn` (O7) stays experimental (`--experimental no-churn`). It
  passes the in-game checks, but no measurement shows that dropping a
  same-tick repeat saves load. The load experiment measured repeats every
  4 ticks, which is not the pattern the pass rewrites. It will be
  promoted only on significant measurements of that exact pattern.
  ([details](docs/optimisation.md#no-churn-o7))

* The release build unwinds on a panic (`panic = "unwind"`) where it
  aborted, so the language server can fail one request instead of ending.
  The compiler's output is unchanged; the playground's build keeps
  `abort`.

## [1.0.0-rc.3] - 2026-12-09

A fix release for 1.0.0-rc.2.

### Fixed

* A conditional value ran statements of the branch not taken. Two
  faults, in 1.0.0-rc.1 and 1.0.0-rc.2:
  * A function that ended with an `if` (and a struct-valued `if`, in a
    function or a rule) produced each branch's statements before the
    `? :` that picks the value, so they ran whichever branch was taken:
    `fn g() -> Number { if c == 1 { f() } else { 0 } }`, where `f`
    changes a variable, changed it whether or not `c == 1`.
  * A branch whose statements changed only a local was kept outside the
    `If`, which is right for a local the branch made itself but not for
    one of the caller's: `let v = if c == 1 { ctr.take(3) } else { 0 };`
    with `take(&mut self)` counting in `ctr`, a local struct, counted
    with `c == 0`. This affected `if` as a value and as a function's
    last expression, `else if` chains, `match` as a value, `&&`, `||`,
    and struct-valued `if`.

  Such a branch now runs inside an `If` / `Else` that stores the value in
  a temporary. A branch whose statements change only its own locals, and
  one with no statements, compiles as before.
  ([details](docs/qualification/v1.0.0-rc.3.md))

* A constant-only enum (`HudLocation::Left`, `Icon::ArrowDown`,
  `ChaseRateReevaluation::DestinationAndRate`) used as a value is E0451:
  an `Any` argument, a variable or a `let`, an array, a comparison, an
  `if` or `match` value, `format!`, `as Any` or a user function. Before,
  the constant was written bare where the game takes a value
  (`Global.here = Right;`), which neither the game nor `overrust` could
  read back. Such a constant may still be passed directly to the argument
  that asks for it. Found by the mutation fuzzer while qualifying this
  release; the same fix as on the development branch.

## [1.0.0-rc.2] - 2026-12-03

A fix release for 1.0.0-rc.1.

### Fixed

* A `for` loop in a subroutine whose body makes a recursive call lost
  its counter: the loop reads the counter after the body, but the check
  for values live across a recursive call (E0464) did not count that
  read, so the program compiled and the inner run overwrote the counter.
  The loop then ran the wrong number of times (in the test case, 4 calls
  instead of 7). This is now E0464, naming the counter. Without a call
  stack, a loop around a recursive call has to save its counter itself:
  push it onto an array variable before the call and take it back after.
  ([details](docs/qualification/v1.0.0-rc.2.md))

## [1.0.0-rc.1] - 2026-12-02

The first release since 0.1.0 and the candidate for 1.0. Versions 0.1.1
to 0.9.0 were developed and qualified one at a time but never released
on their own: everything in their sections below is in this release.
The work is integrated on `main` with each version's history kept.

* **0.1.1**: correctness fixes found in game (the Workshop's own rounding
  and comparison rules, the element counter, safer optimisation).
* **0.2.0**: source maps, `#[test]` gameplay tests in the simulator, and
  optimisation reports (`overrust explain`).
* **0.3.0**: subroutine parameters and return values, and structs.
* **0.4.0**: static analysis and server stability checks
  (`overrust analyze`), checked against the game's limits.
* **0.5.0**: a source-level debugger (Debug Adapter Protocol) and an MCP
  server for AI agents.
* **0.6.0**: OverPy compatibility, conformance tests and benchmarks.
* **0.7.0**: packages, namespaces and a standard library.
* **0.9.0**: server-load measurement, server-load passes (two on by
  default, the rest behind `--experimental`) and stability lints.
* The website, playground and installers, below.
* The production-readiness audit before 1.0
  ([docs/qualification/v1.0-audit.md](docs/qualification/v1.0-audit.md)),
  and the in-game results of 2026-12-01 applied to every version.

How this release was checked is in
[docs/qualification/v1.0.0-rc.1.md](docs/qualification/v1.0.0-rc.1.md).

### Website and playground

* A website (`site/`, built for GitHub Pages from `main` and published
  by hand, `pages.yml`): a landing
  page, the documentation, a searchable reference of every action,
  value, constant and event, and an install page.
* A playground that runs the `overrust` command line itself, built for
  WebAssembly (`cargo build --profile web --target wasm32-wasip1`), in
  the browser: Workshop output as you type with source-line linking,
  diagnostics, the optimisation report, `#[test]`s, the simulator,
  analysis, formatting and importing Workshop text. Links hold the code
  itself; nothing is uploaded. A test runs both builds on the corpus and
  requires the same output.
* One-command installers, `install.sh` and `install.ps1`, which check the
  archive against the release's `SHA256SUMS.txt`.
* Optimisation runs its profiling on one thread when the platform cannot
  start one (WebAssembly), with the same results.
* The playground's compiler has a 16 MiB stack (600 nested inlined calls
  overflowed the default 1 MiB), and a program nested past what the
  browser allows (a 5,000-operand condition, 1,000 nested calls) ends
  with "nested too deeply for the browser" instead of an empty error.
  The command-line tool compiles such programs.

## [0.9.0] - not released on its own (in 1.0.0-rc.1)

Server load: measuring what the game spends, and passes that may spend
less. Two passes are on by default after an in-game promotion audit,
`living-players` (O9) and a conservative `loop-builtins` (O6); the other
six stay `--experimental` flags. The load saving of the two defaults was
measured in game on synthetic workloads only (O6: -3.8 and -4.3 load
units at 8 loops of 20 elements a tick; O9: -17.4 and -18.2 at 320
lists a tick, two sessions each). What they save in a real mode is not
measured: on the corpus the estimate is below what the harness detects.

### Changed

* `living-players` (O9) is a default pass: `Filtered Array(All
  Players(t), Is Alive / Is Dead / Is On Objective / Not Is On Objective
  / Hero Of == h)` becomes the built-in list, and `Count Of` such a list
  the `Number Of` value.
* `loop-builtins` (O6) is a default pass in a conservative form: `For`
  loops that filter, map, count or search an array of known type become
  array values. It does not rely on the first rule running before every
  other rule in the first tick (not verified in game for `Each Player`
  rules), so a loop over a global known to be an array only from its
  initialiser stays a loop. `--experimental loop-builtins` adds those.
* Both run only when optimising: `--no-opt` turns them off with every
  other pass, and `--no-opt=living-players` or `--no-opt=loop-builtins`
  turns one off alone, for diagnostics and bisecting a regression.
  `overrust explain` lists them. `--experimental living-players` only
  turns the pass back on after `--no-opt=living-players`.
* `no-churn` (O7) stays experimental. `Start Accelerating` and `Set
  Status` are permanently excluded from it (`sim::churn::EXCLUDED`,
  pinned by a test).

### Measurement

* Load harness v2 (`verify/load/`): one paste per experiment,
  `calibration/<id>.ow` (18) and `optimisations/<id>.ow` (9), about four
  minutes each, written by `gen.py`. Each runs a baseline block, the
  experiment's A and B as ABBAABBA blocks of 20 s, and a second baseline,
  and samples `Server Load Average` every 2 s. The mode manages its own
  bots, shows progress, results and the highest load seen in the left
  column (clear of the game's banners), and stops an experiment that
  passes a load of 180. No paste has more than 200 rules: on 2026-12-01
  the game closed the two big pastes, and a server's start-up load grows
  with its rule count (300 idle rules ran, 600 did not). `--only`,
  `--block` and `--noise` cover a combined paste, a rerun and a shorter
  one.
* `verify/load/probe.py` writes small diagnostic pastes (rule count,
  steady load, load spikes, HUD and bot churn, `Nearest Walkable Position`), each showing the highest
  load seen, to find what makes the game close a server.
* The harness fixed after the game closed its servers on 2026-12-01: five
  short HUD lines; a fast guard that stops a gradual overload (it cannot
  stop work that saturates a tick, which the experiments keep small
  instead); bot positions computed once, outside measured blocks;
  `P:nearest_walkable` dropped (one call takes about a tick, a burst in
  one tick closes the server); O7 runs 8 re-issues every 4 ticks (8 every
  tick was closed).
* Measured in game, 2026-12-01: O6, O7 and O9 save load in two sessions,
  each on a synthetic workload of its own pattern; O2, O3, O8 and O10
  show no saving. The derived prices do not fit the cost model, so no
  prices file is published.
* Promotion audit of O6, O7 and O9 (`verify/promo-o6.ovr`, `promo-o7.ovr`,
  `promo-o9.ovr`, built by `verify/gen-promo.py`). Every transformation was
  checked in game: O9 in Control, Escort, Deathmatch and Skirmish,
  including the objective and same-tick changes; O7 action by action; O6
  shape by shape, with `tests/loop_builtins_typed.rs` generating 2000
  typed programs. Recommendation: `living-players` and `loop-builtins` as
  defaults, `no-churn` experimental; the user approved it (see Changed).
* `verify/load/decode.py` turns the transcribed lines into a report
  (B - A with a t-interval per experiment, Holm-adjusted verdicts, the noise) and a
  prices file. `verify/load/wrap.py` adds the same sampler to any mode for
  an A/B of a real program.
* `verify/v09.ow`: behaviour checks A22 (event filters), A24 (re-issued
  status, scaling, acceleration), A26 (built-in player lists, members and
  order) and A27 (appending Null).
* The simulator counts work by class: actions, values, condition checks
  and values, and on top of them custom strings, subroutine calls, rule
  starts, ray casts, array elements, nearest walkable positions, entity
  creations and destructions; overall, per rule and in each class's
  busiest tick. Counting changes nothing a program does
  (`tests/accounting_neutral.rs`).
* An opt-in on-change condition model, next to every-tick: a rule's
  conditions count only when something they read can have changed.
* `overrust cost` gains `--conditions every-tick|on-change|strict`,
  `--prices FILE` (an estimate with its interval, only from a measured
  prices file) and `--json`.
* `bench/load_estimate.py` ranks programs by estimated load (with prices)
  or simulated work (without); `bench/load_corpus.py FLAG` checks a flag
  on a corpus: how many programs it changes, and that each behaves the
  same in the simulator. `--base ARGS` sets the first build's arguments
  (`default --base=--no-opt=living-players,loop-builtins` checks the
  v0.9 defaults).
* `bench/opy_diff.py` and `bench/opy_bench.py` read `OVERRUST_EXE`,
  `OVERRUST_BENCH_HOME` and `OVERRUST_BENCH_OUT`, so a worktree can
  compare against another checkout's OverPy install and corpus without
  writing over its results.

### Passes

`living-players` and `loop-builtins` are defaults (above); their flags
stay accepted. The rest are experimental.

| Flag | Pass | Waits on |
|---|---|---|
| `operand-order` | orders pure `And`/`Or` operands cheapest first | A21, load O2 |
| `event-filter` | moves hero, team and slot conditions of `Each Player` rules into the event filter | A22, load O3 |
| `global-rules` | documented no-op: no case was proved safe | A23, load O4 |
| `loop-builtins` | default in a conservative form; the flag adds loops over a global known to be an array only from the first rule | first-tick rule order for `Each Player` rules |
| `no-churn` | drops exact repeats of scaling, facing and forcing actions in one tick | A24, promotion audit, load O7 |
| `reevaluation` | narrows re-evaluation of HUD, effect and text creation to arguments that can change | A25, load O8 |
| `living-players` | default; the flag turns it back on after `--no-opt=living-players` | (promoted) |
| `inspector-off` | disables Inspector recording in modes that never use it | load O10 |

Each pass has rewrite and near-miss tests (`tests/serverload_passes.rs`,
`tests/serverload_rewrites.rs`), runs in the differential tests, and is
checked against a generator of server-load patterns
(`tests/serverload_patterns.rs`, 2000 programs) and the corpus. See
`docs/optimisation.md`.

### Fixed

* The language server's analysis could panic on a struct assignment in
  source with syntax errors (more values than places). Found by the
  fuzzer at 200,000 inputs; older than v0.9's passes.
* `no-churn` dropped a second `Start Accelerating` in the same tick, but
  the game stacks the two: the player accelerated faster, and one `Stop
  Accelerating` did not stop it. A repeated long `Set Status` followed by
  one `Clear Status` also differed in one in-game run of two. Neither
  action is rewritten any more, and the simulator records both repeats.

### Diagnostics

* W0612 (a `Start Rule` restart loop that can crash the server) now
  rates its confidence from the loop: proven, possible or heuristic, with
  the restart rate when the waits are known.
* W0615: a ray cast or `Nearest Walkable Position` in a condition of an
  ongoing rule.
* W0616: a text, effect or icon destroyed and created again within
  0.1 s in a loop.
* W0654 (`analyze --simulate`): more than 20 entity or bot creations and
  destructions in one tick by one rule.

## [0.7.0] - not released on its own (in 1.0.0-rc.1)

Packages, a standard library and reusable gameplay code.

### Packages

* A package is a folder with `overrust.toml`. Dependencies come from Git
  (`https`, `ssh`) by `version`, `tag` or `rev`, or from a `path`. See
  `docs/packages.md`.
* Minimal version selection: a requirement is a minimum and the smallest
  version that meets every requirement is chosen, so versions move only
  when a manifest changes. One copy of each package; a requirement across
  major versions, two pins or a cycle is an error naming the requirers.
* `overrust.lock` records each Git package's commit and a SHA-256 hash of
  its files, read from Git objects. Sorted, no timestamps: the same
  manifests write the same bytes. Files that do not match are refused,
  from the network and from the cache. A moved tag cannot change a locked
  build. Each entry records the requirement it was resolved for, so a
  changed requirement resolves again. A locked build reads the cache
  without running Git (15 ms, as a single file).
* New commands: `new`, `add`, `remove`, `update`, `fetch`, `tree`. Every
  build command takes `--locked` (CI) and `--offline`, and works without
  a file in a package folder.
* Git runs with only https and ssh enabled and no prompts; packages with
  symbolic links, submodules, escaping paths or over 16 MiB are refused.
  There are no build scripts.
* The package manager is a new crate, `overrust-pkg`, with no
  dependencies: its own TOML subset, semver, SHA-256 (NIST vectors) and
  resolver.

### Language

* `use kit::{a, b as c};`, `use kit::*;` and paths `kit::item` reach a
  package's `pub` items. Each package has its own namespace; locals still
  hide items. New errors E0510 to E0518.
* A dependency costs only what the program reaches: unused variables,
  subroutines and rules of dependencies are dropped. A package's rules
  run once the program names the package. Its variables and subroutines
  get its prefix in the Workshop (`kit_state`), its rules its name
  (`kit: Tick`). `overrust tree` shows each package's elements, rules and
  variables.
* A library may not set lobby settings (E0516) or pin slots (E0517).

### Standard library

* `std::math`, `vec`, `players`, `timer`, `zone`, `round` and `hud`,
  built into the compiler and loaded when named. std declares no
  variables and no rules. Timers (`Countdown`, `Cooldown`, `Stopwatch`)
  store a deadline, so no rule counts them down. Each module has tests
  run in the simulator. Reference: `docs/std.md`.

### Compiler

* An inlined method no longer copies the event player into a variable to
  keep its receiver (it saved one player variable per such call in
  reevaluated HUDs).
* The simulator evaluates `Opposite Team Of`.

## [0.6.0] - not released on its own (in 1.0.0-rc.1)

### OverPy compatibility

* A compatibility matrix, `docs/overpy-matrix.md`: every feature of
  OverPy's documentation with its status, how many corpus projects use it
  (`bench/opy_usage.py`) and its conformance snippets. The snippets
  (`bench/opy_snippets.txt`, 144, our own text) now cover every
  documented feature, and `tests/overpy_snippets.rs` checks them without
  OverPy.
* Newly compatible, each checked against OverPy's output: joined string
  literals take the first one's prefixes (a later prefix is E0975);
  `c"..."` strings; `\&name;` string entities (the published names);
  well-formed `<fg>`/`<tx>` tags only, and short texture ids written in
  full; `len(Enum)`, `Enum.toArray()` and extending built-in enums;
  `#!allowMacroRedeclaration` (a redeclared `#!define` or `enum` is E0976
  without it, a redeclared `macro` always); `splitDictArray` and
  `tabular`; HUD keyword arguments and `HudPosition.ACTUALLY_LEFT`;
  `compress`/`decompressNumbers`/`decompressVectors` (plain arrays,
  W0906).
* `spacesForString`, `spacesForLength`, `strVisualLength` and
  `createCasedProgressBarIwt` are refused with E0977, which says why.
* The OverPy corpus has a provenance manifest, `bench/opy_corpus.tsv`:
  each project's repository, pinned commit, licence and licence-file hash.
  Only licensed projects (or ones whose authors allow compatibility
  testing) are included; `bench/opy_corpus.py --verify` checks the clones.
* Lobby settings: `settings {...}` and `settings "file.json"` are
  translated to the Workshop's settings block, with `#!extension`s in
  it, instead of being dropped (W0902). Values may use defines, macros,
  `enum` members, arithmetic, strings and math functions, worked out
  when compiling as OverPy does. On the corpus, each settings block is
  the one OverPy writes (57 of 57). New: E0974, W0912.
* `a not b`, an operator missing before `not`, compiles as OverPy
  compiles it (`not b`), with warning W0913, instead of being an error.
* A HUD text written `""` is null, and a HUD with no text is left out
  (warning W0914), as OverPy writes them. On the corpus, OverRust's
  build of 91 of 100 programs behaves as OverPy's does in a 5 s
  comparison (86 before), and 89 migrated programs (84 before).
* `bench/opy_diff.py` compares each program for 60 simulated seconds, not
  5: owware's two copies run an empty endless loop after 20 s, which
  OverPy deletes and OverRust keeps (W0601). At 60 s, 89 of 100 programs
  behave as OverPy's build does.
* `bench/opy_fuzz.py` generates random OverPy programs and compares both
  compilers' builds. Of 2,000 (seed 4), 1,892 behave the same and none is
  refused by OverRust only; the 7 that differ come from OverPy's folding
  of inexact arithmetic and of a vector times 0, and powers of negative
  numbers are check A17 (`verify/strings-numbers.ow`: the game gives 0
  for every one, 2026-12-01).
* `bench/opy_bench.py`: compile time, peak memory, elements and simulated
  work of both compilers on the corpus (the v0.6 qualification report
  quotes it).
* `x = x op y` is one Modify action, as OverPy writes it (for `+ - * / %
  **`, `min`, `max` and `.concat`, with `x` first and no random index).
  The corpus loses 837 elements, and OverRust's build is smaller than
  OverPy's on 54 programs (53 before).
* Defines that grow exponentially (each level using the one below it
  twice) stop with error E0910 after 2,000,000 expansions instead of
  running for ever.

### Optimisation

* `--experimental long-strings` fills custom strings to the documented 128
  characters (125 by default), as OverPy does. In-game check A15
  (`verify/strings-numbers.ow`) decides whether it becomes a default; it
  passed on 2026-12-01 (both strings kept 128 characters). On the
  OverPy corpus it saves 3,310 elements, and makes the bots example
  smaller than OverPy's build (7,151 against 7,158; 8,291 without it).
* `--experimental f32-fold` folds number arithmetic whose result is exact
  in 32-bit precision, the game's (check I2): `0.5 / 0.7` becomes
  `0.71428573`. Check A16 decides whether it becomes a default: on
  2026-12-01 the game's `==` called `1 + 0.00001` equal to `1`, so it has
  a tolerance, the fold's premise is false, and it stays experimental. On the
  OverPy corpus it saves 2,144 elements; with `long-strings`, 5,454, and
  OverRust's build is smaller than OverPy's on 62 of 100 programs (54
  without them).

### Fixed after qualification (pre-1.0 audit)

* **`--experimental long-strings` turned a literal `{0}` into a
  placeholder.** v0.1.1 writes the `{` of such text as an argument;
  merging that argument back into its string spelled `{0}` again, so
  `"a{0}b"` showed `a0b`. A merge is now kept only if its text reads
  back as the same pieces. Found by the audit mode (`verify/audit.ovr`,
  X4) running in every compile mode.
* **`pass` in a rule that skips** emitted nothing, so a `Skip` counted
  over it skipped the following action instead. In a rule that uses
  `Skip`, `pass` is now a disabled placeholder action, so every count
  lands where the source says (in-game check P1 confirms disabled
  actions count).
* **Input that crashed or ran away:** `#!mainFile` with a multibyte quote
  and a `\x` or `\u` escape before a multibyte character panicked; a
  self-referencing `#!define` produced millions of errors (now one, with
  a budget on what expansion copies).
* **Missing required arguments** (`max([1, 5, 2])`, `vect(1, 2)`) were
  filled with the Workshop's defaults; they are now E0955, as OverPy
  refuses them.
* **A byte order mark** at the start of a `.opy` file was refused, and a
  **lone CR** line end compiled into a different program; the mark is
  skipped and a lone CR ends a line, as in Python.

## [0.5.0] - not released on its own (in 1.0.0-rc.1)

Debug programs in source terms, and let AI agents drive the compiler.
Programs compile to the same Workshop text as with 0.4.0: debug info is
built beside the output and changes none of it (checked on every program
in the test corpus, optimised and not, tests included).

### Debugger

* `overrust debug FILE` debugs a program, or one `#[test]` (`--test`),
  in the simulator: breakpoints on source lines (with conditions, hit
  counts and logpoints), stepping over, into and out of functions
  (inlined functions are frames of their own), and the stack, locals,
  globals, player variables, the event's values and the action about
  to run. `print` evaluates expressions of the program's names; `set`
  changes a variable.
* Step back and reverse continue: the simulator is deterministic, so the
  debugger replays the run to an earlier action. `goto N` jumps to an
  action count; `restart` starts again. Values set by hand are replayed
  at the same point.
* Watchpoints stop after a variable changes, saying which line changed
  it. The run also stops on a server crash (too many actions in a tick),
  a too-deep call chain or a failed `assert`, and optionally on any
  Inspector log.
* `overrust dap` is a Debug Adapter Protocol server, and the VS Code
  extension contributes an `overrust` debugger: F5 on a `.ovr` file,
  breakpoints in the gutter, data breakpoints on variables, step back,
  and `OverRust: Debug Test...`.
* `overrust trace FILE` prints what a run did, action by action with its
  source line and thread, plus each variable change; `--summary` counts
  the work per line, per thread and per variable. Filters: `--rule`,
  `--line`, `--var`, `--from`; `--message-format json`.
* Commands can come from a file or standard input (`--commands`), so a
  debugging session can be scripted.
* A local shows a value only where its Workshop variable holds it: the
  compiler shares variables between locals whose lifetimes do not
  overlap, so before its first assignment, or once another local has
  taken its variable, it shows `<not live here>` rather than another
  local's value. A local the compiler did away with shows as inlined.
* Replays (step back, reverse continue, goto, restart) count breakpoint
  hits from the start as the run did, so hit conditions mean the same in
  them, and they repeat no logpoint or condition output.
* Struct globals and player variables show under their own name with
  their fields, not as one Workshop variable per field. An array of
  structs lists its elements, each with its fields, and `print
  zones[1].radius` reads one element's field.
* Breakpoints the debugger cannot honour are refused with a reason rather
  than accepted or moved: line 0, a line past the end of the file, and a
  `continue`, which compiles to no action (moving it to the next line
  with code would stop in the other branch).

### MCP

* `overrust mcp` serves the compiler to AI agents over the Model Context
  Protocol (stdio): checking, compiling, element counts, static and
  simulated analysis, tests, simulation, profiling, optimisation
  reports, tracing, formatting, decompiling, behaviour comparison and
  debugging sessions (up to 8 at once), plus the documentation as
  resources. Tools take a file or the source text itself.
* Limits keep an agent's session usable and its machine safe: each call
  has a time limit (a debugging call's commands too), output is capped
  (at 16 MB read, 60 kB returned), tools read only `.ovr`, `.ow`, `.opy`
  and `.txt` files (by absolute path, so a path is never read as an
  option), source text is capped at 4 MB and written to a private folder
  the call cleans up, and an internal error ends the call, not the
  server. A message line is read up to 64 MiB and the rest of a longer
  one dropped, and a line that is too long or not UTF-8 is answered with
  an error while the session goes on.

## [0.4.0] - not released on its own (in 1.0.0-rc.1)

Find problems before players do: a static analysis of the program the
game runs, with simulated checks on request. Programs compile to the same
Workshop text as with 0.3.0.

### Analysis

* Every compile analyses the final program (after optimisation, so the
  same checks cover OverRust, pasted Workshop text and OverPy) and warns
  about what it finds. Each finding says how sure it is: **proven**
  (happens whenever that code runs), **possible** (depends on the game)
  or **heuristic** (a pattern that is often a problem). `compile`,
  `check` and the editor show proven and possible findings.
* Checks: a loop that can run forever without waiting (W0601), more work
  between two waits than a budget (W0602), subroutines calling each other
  with no wait (W0603), a rule's actions firing its own event (W0604),
  texts, effects and other entities created repeatedly and never
  destroyed (W0605), more than 128 texts at the start (W0606), an array
  that only grows (W0607), a value another rule or player can change
  during a wait (W0608), conditions that can never all hold (W0609), the
  event's other player read after a wait (W0610), a wait in a damage or
  healing rule (W0611), restarting a waiting subroutine from a repeating
  place (W0612), too many conditions checked from the first tick
  (W0613), and a `For` whose variable a chase action names (W0614).
* W0101 (loop body never waits) is retired: it warned on every bounded
  loop and treated every call as a wait. W0601 and W0602 replace it.
* `#[allow(W0605)]` on a rule or function silences analysis codes inside
  it (E0117 for anything else).

### Tools

* `overrust analyze FILE` reports every finding with its evidence, how
  many of each confidence, and the heaviest stretches of work between
  waits. `--all` adds heuristic findings, `--deny LEVEL` fails on
  findings at least that sure (for CI), `--tick-budget N` sets W0602's
  budget, `--message-format json` gives each finding's `"confidence"`.
* `--no-analysis` skips the analysis in `compile` and `check` (it costs
  about 1.8 ms on 1,000 rules).
* `analyze --simulate` plays the program in the simulator's scenarios for
  a minute (`--seconds`, `--scenario`) and reports what happened: a tick
  that hit the action limit (W0650), more than 128 texts at once or
  entities that kept growing (W0651), an array past 1,000 elements
  (W0652), calls nested too deep (W0653).
* The simulator keeps the texts, effects, icons and modifications that
  exist: `text_count()`, `entity_count()`, `damage_modification_count()`
  and `healing_modification_count()` follow create and destroy actions
  in `simulate` and `test`.
* The language server reports heuristic findings as hints and every
  finding's confidence in the diagnostic's data. VS Code gains
  *OverRust: Analyze*.
* `verify/limits.ow`: an in-game check of the limits and counts the
  analysis relies on (L1 to L6). It awaits its first run.

### Fixes

* Includes every fix of 0.1.1 and of 0.3.0, listed under those versions.
* `verify/limits.ow` ran on 2026-12-01 and confirmed both limits: the game
  keeps 128 texts (a creation over them makes nothing and leaves Last
  Text ID as it was) and 1,000 elements of an array. The simulator now
  keeps the same, so W0652 reports an array that reached 1,000.

### Known limitations

* W0602's budget is in simulated work units, not server load.
* `overrust load` from the roadmap was not built: `overrust cost` reports
  the same work, and pricing it as server load waits for the heavier
  in-game calibration.

## [0.3.0] - not released on its own (in 1.0.0-rc.1)

Subroutines that take and return values, and structs. Programs that use
neither compile to the same Workshop text as with 0.2.0.

### Language

* `#[subroutine]` functions take parameters (positional, named and
  default) and return a value (`-> T`, `return v;` or a final
  expression). Parameters and the result are variables of the subroutine;
  the caller writes them, calls, and copies the result out, so a later
  call never changes a result already read. Arguments are evaluated left
  to right, and a value read before a later call (or `&mut self` method)
  in the same expression keeps the value it had then.
* A parameter the body never uses costs nothing, and one every call
  passes the same number or boolean is a constant inside. `f(n - 1)`
  inside `f` writes the parameter with one Modify, as `n -= 1` does.
* Recursion is allowed when nothing of the subroutine is used after the
  call that re-enters it (tail calls, mutual recursion that finishes its
  work first); otherwise it is an error (E0464), since the Workshop has
  no call stack.
* `struct` declarations, struct literals with field shorthand and
  `..base`, field access and assignment at any depth, `==`/`!=` by field,
  and `impl` blocks with methods (`self`, `&self`, `&mut self`) and
  associated functions (`Zone::new(...)`). `Self` names the struct.
* Struct values are stored one Workshop variable per field (scalar
  replacement); an array of structs is one array per field, with `push`,
  `remove_at`, `len`, indexing, `zones[i].f = v`, `zones[i] = z` and
  `for z in zones`. A struct param of a subroutine gets variables only for
  the fields its body uses, and a `let` field that is a constant and
  never written gets none.
* New errors: E0115, E0116 (a parameter declared twice), E0330 to E0338
  (structs), E0464 (recursion that
  would overwrite a live value), E0465 (`start_rule`/`call_subroutine`
  on a subroutine with parameters or a result), E0466 (a call in a part
  of an expression the Workshop evaluates only sometimes). E0457 now also
  covers calls in `when`, closure and `while` conditions, and E0449 a
  parameter given twice in a call to a user function (it was dropped
  silently, or reported as a missing argument). E0310 and E0458 are
  retired.
* New warning W0109: a subroutine reads a parameter after a wait and is
  called from more than one rule, so a call during the wait overwrites
  it. W0106 (subroutine variables shared by players) covers parameters.

### Tools

* `verify/calls.ow`: an in-game check of what the calling convention
  assumes beyond the checks E6, A10 and Q3 already run: waits in a
  subroutine (C1), `Abort` in a nested call (C2), recursion 10 and 50
  levels deep (C3, C4), a parameter overwritten during a wait (C5), and
  how deep the game lets calls nest (C6). It awaits its first run.
* The language server lists structs, fields and methods as document
  symbols, and finds references to structs. The VS Code grammar
  highlights `impl` and `Self`.

### Known limitations

* The game's call depth limit is not known (C6); the simulator stops a
  program at 64 nested calls.
* Structs cannot be passed to actions, shown in messages or used as
  `Any` (E0333); arrays of structs support only the methods above.

### Changed after qualification

- E0464 follows control flow outside loops. A read of a subroutine's
  parameter or local after its recursive call no longer counts when a
  `return` always follows the call, or when the read is in another arm
  of the `if`, `else if` or `match` the call is in (an `else if` or
  `match` arm condition included). `if n > 5 { f(n - 1); return; }
  out.push(n);` and `match n { 0 => out.push(1), _ => f(n - 1) }` now
  compile. Inside a loop the check is unchanged, since the other arm runs
  on the next iteration. Every program rejected before that is still
  rejected reads the value after the call on some path; eight such
  variants stay in the error golden.
- E0464 also counts a later `if` or `match` that returns in every arm
  (an `if` with an `else`, a `match` with a `_` arm) as a `return` after
  the call (pre-1.0 audit). `f(n - 1); if c { return; } else { return; }`
  followed by a read of `n` now compiles.

### Fixed after qualification

* **The simulator stopped a program at 64 nested calls.** The game ran
  1,001 (check C6, 2026-12-01; C1 to C5 passed); the simulator now stops
  runaway recursion at 10,000.

* **A `#[disabled] return` counted as a return for E0464.** The game
  skips a disabled action, so the reads after it run after the recursive
  call: `f(n - 1); #[disabled] return; ... out.push(n)` compiled and
  pushed the overwritten `n`. A disabled `return` no longer ends the
  calls before it. Found by the pre-1.0 audit; tested in the error golden.
* **`for b in bags` over a global array of structs whose body waits**
  read the field arrays live, so another rule pushing to `bags` during
  the wait changed which elements the loop visited. The loop now runs
  over a copy, as 0.1.1 does for plain arrays.
* **`push` of a struct with an array field** (`bags.push(Bag { items:
  [1, 2, 3] })`) appended the field's elements one by one to the field's
  array, so the struct's fields no longer lined up. The field is now one
  element, as for any array pushed onto an array of arrays (see 0.1.1).
* **Evaluation order, beyond the 0.1.1 fix.** Subroutine arguments,
  named arguments and struct literal fields (`Pair { a: g, b: bump() }`)
  are evaluated in the order written too.
* **The same for structs.** `pts[i].x = f()` and `pts[i] = Pt { .. }`
  evaluated the place first; a struct argument of an expression function
  was read after the body's calls; `pts[i].method()` with `&self` read
  the element at the `i` the body had changed; and `for p in pts` saw
  the body's writes, pushes and `&mut self` calls. All now follow Rust.
* **`for i in 0..n step k {}` did not parse**: `k {}` was read as a struct
  literal. The step, like the range, cannot be a bare struct literal.
  Found by the mutation fuzzer through a decompiled program.
* **Assigning one field of a struct whose other fields have no variable
  was E0475.** `let mut l = R { q: g, m: 2 }; l.q.p.y = 5;` was rejected
  because `l.m`, a constant never written, is kept as a value; so was
  `self.x += k` in a `#[subroutine]` method that never reads `self.y`.
  Only the leaves being written need a variable now. Found by the random
  struct programs of `tests/structs_differential.rs`.
* **Struct `==` and `!=` read the left side after the right.** In
  `g == bump()`, where `bump` changes `g` (a subroutine, an inlined
  function or a `&mut self` method), the new `g` was compared. The left
  side is now the value it had before the right side ran, as for
  numbers. Found by the same tests, in every compile mode alike.

## [0.2.0] - not released on its own (in 1.0.0-rc.1)

Know what your mode does: source maps, gameplay tests and optimisation
reports.

It includes every fix of 0.1.1, listed under 0.1.1 below.

### Tools

* `compile --source-map FILE` writes where each line of the Workshop
  output came from, as JSON (`docs/source-maps.md`). Actions map to the
  statement they were compiled from, through optimisation, with the chain
  of calls an inlined function's code came through; compiled Workshop
  text maps to its input's lines.
* `cost` names the source line of each of the costliest actions
  (`main.ovr:4 via main.ovr:13` for inlined code), not only its rule.
* `simulate` names the source line of each action on the game, and where
  a run that stopped was (the loop that never waits, for instance).
* `explain` compiles a program with and without optimisation and lists
  the elements each rule and each source line costs in both, largest
  change first, with lines that changed alike grouped into one row.
* `test` runs the `#[test]` functions of a program (`docs/testing.md`):
  each is compiled with the whole program into one more rule and run in
  the simulator, in a world where nothing happens unless an action makes
  it happen. `assert`, `assert_eq` and their messages name the failing
  source line; `--filter` picks tests by name. `compile --test NAME`
  writes a test's build for the game, where its result is in the
  Inspector log.
* The test world: `damage`, `heal` and `kill` fire the damage, healing,
  death, final blow and elimination events with their event values;
  dummy bots join and leave the match and run the player rules;
  `press_button` and the holding actions drive `is_button_held`; forced
  heroes and the score actions are what `hero_of`, `score_of` and
  `team_score` read. A failed test lists the last actions on the game
  with their source lines.
* `#[test(players: N, seed: N, seconds: N, events: N)]` sets a test's
  world; `#[ignore]` skips a test unless it is asked for. `test --seed N`,
  `--ignored`, `--junit FILE` (JUnit XML) and `--message-format json`
  (one JSON object per test) are for CI.
* Errors inside tests (types, names, settings) are reported by `check`,
  `compile` and the language server, not only by `test`.
* `verify/events.ow`: an in-game check of the test world's event
  semantics, each row stating what the simulator predicts.
* `--no-opt=PASS,...` turns off single optimisation passes (`fold`,
  `inline-locals`, `hoist`; `--no-opt=help` lists them); `--no-opt` alone
  still turns off all of them.
* `explain` lists what each optimisation pass changes, measured by
  compiling once more with that pass off, with the source lines it
  changes most.
* The language server shows each line's elements at its end as inlay
  hints, and what the line costs unoptimised when that differs. VS Code:
  `overrust.elementHints` turns them off; new commands *Run Tests* and
  *Explain Optimisation*.

### Simulator

* With player events off (as in a test), deaths that actions cause still
  fire `Player Died` rules.
* A destroyed dummy bot no longer counts in player counts and lists.

### Fixes

* `explain -` read standard input once per build, so it compared against
  an empty program; it now asks for a file, as `test` does.
* `simulate`'s message for the simulator's memory bound had a run of
  spaces in the middle.
* After the in-game run of `verify/events.ow` (2026-12-01): in the test
  world, `press_button` no longer makes `is_button_held` true (the game's
  press does not start an `is_button_held` rule, T9), and `kill(p, null)`
  gives `Player Died` the victim as `Attacker` (the game's is not null,
  T5). `events.ow` starts when the host presses Interact outside the
  spawn room (Is In Spawn Room is false in hero select and inside a
  Skirmish spawn room) and runs in Team Deathmatch (Skirmish ignores
  score actions, T14); T3 expects what was healed, not what was asked.
  Twelve rows passed and are recorded in `verify/events-observed.txt`.

## [0.1.1] - not released on its own (in 1.0.0-rc.1)

A correctness release: programs that ran differently from Rust now run
as Rust does. Programs without the constructs below compile exactly as
with 0.1.0. See [docs/qualification/v0.1.1.md](docs/qualification/v0.1.1.md).

### Fixed

* **What the game showed on 2026-12-01** (in-game sitting):
  * The element count matches the editor again: the game counts one more
    element for every second hero constant in an action (twenty
    `Hero(Ana)` in one array are 53 elements, not 43), so the
    `verify/verify.ow` that was pasted counts 2,701, as the editor showed.
  * A comparison of two different constants is folded only when they are
    far apart (at least 1, or 1 %): the game's `==` has a tolerance
    (`1 + 0.00001 == 1` is True in game), so `0.1 < 0.2` and
    `1 == 1.00001` are left for the game to decide.
  * The simulator (`overrust test`, `overrust run`) now follows the game:
    every power of a negative base is 0, and `0 ** -1` is 0; a `For` with
    step 0 loops forever (W0107 was right); `Skip` counts disabled
    actions; an array keeps at most 1,000 elements.
  * `verify/verify.ow` starts when the host presses Interact outside the
    spawn room: Is In Spawn Room is already false in hero select and is
    false inside a Skirmish spawn room. `verify/audit.ow` adds X9, an
    information row on how near two numbers must be for `==`.

* **Pathological input no longer crashes or runs away** (pre-1.0 audit).
  The tool runs on a 512 MiB stack, so deep input (a 400 KB string, a
  20,000-operand condition) gets a diagnostic instead of a stack
  overflow. Strings over 65,536 characters, array literals over 10,000
  elements, calls over 10,000 arguments and names over 1,024 bytes are
  E0118 (a 10 MB string took minutes, a million-element array never
  finished, `format!` with 100,000 arguments used over 4 GB). OverPy
  expressions nest at most 256 deep (E0104; 500,000 parentheses
  overflowed the stack). At most 1,000 errors and 1,000 warnings are
  reported (E0119, W0119), and a diagnostic on a very long line shows a
  window of it: five megabytes of garbage on one line printed 265 MB.
  A closed output pipe (`overrust fmt - | head`) ends quietly with code 2.
  The language server keeps at most 4 KB of a header line, so a line
  without end costs no memory, and a header that is not UTF-8 is ignored
  instead of ending the session.

* **`push` of an array onto an array of arrays** appended its elements one
  by one (`grid.push(row)` on `[[1, 2]]` gave length 3, not 2), because
  `Append To Array` flattens an array argument. The pushed array is now
  one element, as `Vec::push` adds one; `remove` on an array of arrays
  likewise removes the row, and `with` and `without` likewise add and
  remove one row.
* **`a..=b` counting down** (`for i in 10..=0 step -1`) stopped one short:
  the stop was always `b + 1`. It is `b - 1` when the step is negative,
  chosen when the program runs if the step is a variable (a few elements
  for such a loop).
* **Literal `{0}`, `{1}` or `{2}` in a string** became a Custom String
  placeholder: `"a{0}b"` showed `a0b` in the game. The brace is now text.
* **An argument shown twice in `format!`** (`"{0}|{0}"`) was evaluated at
  each use, so a random value was drawn twice; it is evaluated once.
* **A user variable named like an optimiser temporary** (`_hoist9`) shared
  its name with the temporary, so the game read the two as one variable.
  The temporary now takes a free name.
* **`push` and `remove` did not check the element type.**
  `nums.push("ten")` or `nums.push([1, 2])` on an `Array<Number>`
  compiled silently; it is now E0313, as the same assignment is.
* **Functions that call each other many times over** made the compiler
  run for minutes or hours (25 functions that each call the next twice:
  checks walked the call tree once per path). Each check now visits a
  function once, and inlining over 100,000 calls stops with E0501, as
  such a program could not fit the element limit.
* **`for x in arr` over a global or player array whose body waits** read
  the array live, so another rule that changed it during the wait changed
  which elements the loop visited. The loop now runs over a copy.
* **Classic Mac line ends (a lone CR).** A `//` comment ran on to the
  next line feed and swallowed the code after it, in `.ovr` and Workshop text;
  diagnostics and editor positions treated the file as one line.
* **`+=` with a string on a number or vector.** `score += "ten"` on a
  `Number` stored a Custom String in it without an error; it is now
  E0479, as `-=` was and as `score = score + "ten"` (E0313) is. `+=`
  still appends to a `String` or an untyped place.
* **Evaluation order of inlined functions with statements.** Such a call
  ran its statements before the whole expression it was in, so
  `g + bump()`, where `bump` changes `g`, used the new `g` on the left,
  and `cond && f()`, `if c { f() } else { x }` and `match` arms ran `f`
  even when not taken. Expressions are now evaluated as in Rust (see
  "Evaluation order" in the language guide). Arguments the game keeps
  evaluating (HUDs, effects, `chase_*`, `wait_until`) are left as live
  reads, as before. Programs without such calls compile exactly as
  before.
* **An expression function reading a random argument twice** drew it
  twice (`fn zero(x) -> Number { x - x }` on `random_real(0, 10)` was
  not 0). It is drawn once; in conditions and closures it is E0460.
* **The `inline-locals` optimisation could make two locals share a
  variable while both were live.** Moving a value to its single read did
  not keep the locals it reads alive until there, so a local starting in
  between could take the same variable. Programs with functions that
  compute in locals could get wrong results with optimisation on.
* **Assignments evaluated the place before the value.** `a[i] = f()`
  read `i` before `f` ran, so an `f` that changed `i` wrote the wrong
  element; compound assignment did the same. The value is now evaluated
  first, as in Rust.
* **`grid[i][j] = v` evaluated `i` twice**, once to copy the row and once
  to store it back, so an index with a side effect ran twice, and a value
  that wrote `grid` was lost when the copied row was stored back. Each
  index is evaluated once, after the value.
* **`grid[i].push(v)` read `i` after `v`.** The array and its index are
  evaluated first, then the argument.
* **An expression function read its arguments after its body's calls.**
  In `fn f(a: Number) -> Number { bump() + a }`, `f(g)` saw the `g` that
  `bump` had already changed. Arguments are kept from the call.
* **`for x in arr` saw changes the body made to `arr`**, so pushing in
  the body never ended the loop. It runs over the array as it was.
* **A closure's element passed to an expression function with a closure
  of its own** read the inner closure's element. This is now E0406.
* **`continue` in an `if` inside another branch ran the rest of the loop
  body anyway.** In `match k { 0 => {} _ => { if c { continue; } } }
  rest`, and likewise for an `if` nested in an `if` or `else`, `rest` ran
  after the `continue`.

## [0.1.0] - 2026-11-29

The first public alpha. Requires Rust 1.88 to build from source.

### Language

* Global and player variables, `#[index(n)]`, constants, enums, inlined
  functions with early `return`, `#[subroutine]` functions, rules with
  events, filters and `when` conditions, `mod` files.
* `if`, `while`, `loop`, `for` over ranges and arrays, `match` statements
  and expressions, `break`, `continue`, compound assignment, 2D arrays,
  closures over arrays (`filter`, `map`, `sorted`, `all`, `any`, ...),
  method syntax, named and default arguments, `format!`, Unicode
  escapes, statement comments and `#[disabled]`.
* Static types for numbers, vectors, players, arrays, enums and the
  Workshop's constant types.

### Compiler

* Workshop text in the game's own infix form, or `--verbose-syntax` and
  `--portable` for other tools.
* Default optimisations whose game behaviour passed the in-game
  verification mode: constant folding, dead code and branch removal,
  pooled local variables, dropped `End`s and zero initialisers, and more.
  Unverified ones stay behind `--experimental` (`overrust --experimental
  help`).
* An element count that matched the game's editor on every calibration
  paste, and errors for the Workshop's limits.
* Checks on what reaches the game: event values in the wrong event,
  `settings` names, Workshop extensions, unused variables.
* A game string used as a value (`LocalizedString::Victory` outside
  `string(...)`) is that string, `String("Victory")`.
* `=` in a `when`, `if` or `while` condition is reported at each `=`,
  read as `==`, and parsing goes on.
* The element count matches the game's editor on every golden output:
  disabled rules, conditions and actions now count, and a game
  `String(..)` costs one element more.

### Simulator

* `Abort` in a called subroutine (and so `return` in a `#[subroutine]`)
  returns to the caller, as in the game.
* Null substituted into text shows as `0`, as in the game.

### Tools

* `check`, `stats`, `simulate` (headless runs), `cost` (profiler),
  `compare` (first difference in behaviour between two programs), `fmt`.
* `decompile`: Workshop text copied from the game to OverRust. OverPy
  projects compile directly (`compile main.opy`) or translate
  (`migrate`).
* `overrust help <command>`, `-` for standard input,
  `--message-format json`.
* Language server (`overrust lsp`) and a VS Code extension that bundles
  the binary (and makes it executable again on Linux and macOS if an
  unpacker dropped the bit). Rename reaches names inside format strings
  and changes only the name; it is refused where a use is spelt with an
  escape or where the new name would make a use mean something else.
* Workshop text is read with action, value and event names in any case,
  as the game reads it.
* A reference of every action, value, constant and event, generated from
  the catalog (`docs/reference/`).

[1.0.0-rc.9]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.9
[1.0.0-rc.8]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.8
[1.0.0-rc.7]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.7
[1.0.0-rc.6]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.6
[1.0.0-rc.5]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.5
[1.0.0-rc.4]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.4
[1.0.0-rc.3]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.3
[1.0.0-rc.2]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.2
[1.0.0-rc.1]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.1
[0.9.0]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.1
[0.7.0]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.1
[0.6.0]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.1
[0.5.0]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.1
[0.4.0]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.1
[0.3.0]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.1
[0.2.0]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.1
[0.1.1]: https://github.com/Sepinz/overrust/releases/tag/v1.0.0-rc.1
[0.1.0]: https://github.com/Sepinz/overrust/releases/tag/v0.1.0
