# `std::ui` (unstable)

> **Unstable.** The API is provisional ([RFC 0002](../rfcs/0002-ui.md))
> and carries no stability promise: names, arguments and the glue rule
> below may change in any release until the library has been qualified
> independently and reviewed by outside developers.

`std::ui` makes the texts modes show (lines at the top, left and right,
panels, progress bars, in-world labels, scoreboard rows) one short call
each, with named arguments
and defaults, and returns a handle for each: the `std::entity` types
`Hud`, `HudBar`, `WorldBar` and `WorldText`. Every call checks the game's
text count before it creates, and the text budget is two functions that
read that count.

Like all of std it declares **no variables and no rules**
([library-architecture.md](../design/library-architecture.md), option (a)).
The mode declares the handles it wants to keep, and writes the one
**glue rule** below if it has texts per player. Nothing in the library
runs unless a rule of the mode calls it.

The complete, tested example is [`examples/ui`](../../examples/ui/main.ovr);
a file to copy is [`ui-template.ovr`](ui-template.ovr).

```rust
use std::entity::{Hud, HudBar};
use std::ui::{top, mine_left, bar_top};

global score1: Number;
global progress: Number;
global capture_bar: HudBar;
player kills: Number;

rule "HUD" {
    let _ = top(|| format!("Team 1: {}", score1), color: Color::Team1);
    let _ = mine_left(|| format!("Kills: {}", local_player().kills));
    capture_bar = bar_top(|| progress, || "Capture", sort: 3);
}
```

## Closures: what the game re-reads

Every argument the game keeps re-reading (who sees the text, what it
says, a bar's value, a label's position) is a **closure**: `|| score`, not
`score`. An inlined function evaluates a plain argument once, at the call,
and in a creating action the compiler then keeps that value in a variable
of its own: the text would show the value of the moment it was made, and
cost a variable for ever. A closure is substituted where the function uses
it, so the text reads the mode's own variable live, at no cost.

`sort`, `color` and `scale` are plain values with defaults, given by name
in any order (`sort: 1, color: Color::Team2`) or by position. Pass
constants: a variable or an expression there is kept in a variable per
call site (the [cost table](../std-costs.md#stdui) measures arguments as
variables, so it shows those variables; with constants there are none).

A closure over a rule's own `let` is kept in a variable of its own,
because a local's slot is reused once the rule moves on.

## Lines

| Function | Where, which font | Visible to |
|---|---|---|
| `top(text, sort = 0, color = White)` | top, header | everyone |
| `top_for(to, text, sort = 0, color = White)` | top, header | `to()` |
| `left(text, ..)`, `left_for(to, text, ..)` | left, subheader | everyone, `to()` |
| `right(text, ..)`, `right_for(to, text, ..)` | right, body | everyone, `to()` |
| `mine_left(text, ..)`, `mine_right(text, ..)` | as `left`, `right` | everyone, with `text` reading `local_player()` |

Each returns a `Hud`. Every line re-evaluates who sees it, its sort order
and its text (`Visible To Sort Order and String`). `to` is a closure too,
so players who join later are included.

A call that gives a struct cannot be a statement on its own (E0333):
write `let _ = top(..)` to throw the handle away, for a text the mode never
changes or destroys.

### One text for everyone's own numbers

A text costs one slot of the game's 128 **whoever sees it** (measured,
pools.ow E1a, E1c). A line made in an `each_player` rule for
`event_player()` takes one slot per player: twelve in a full lobby. When
every player sees the same layout with their own values, make one text
for everyone and read `local_player()`:

```rust
let _ = mine_left(|| format!("Kills: {}   Best streak: {}", local_player().kills, local_player().best_streak));
```

One slot for the lobby, no `each_player` rule, nothing to clean up when a
player leaves. `mine_left` and `mine_right` are `left` and `right` under a
name that says what they are for. How the game evaluates a
`local_player()` text (once per viewer, and where) is **not measured**:
the slot saving is measured, the server load against a text per player is
not (RFC 0002 in-game question 4).

## Panels

A HUD text has three lines (header, subheader, body). A panel uses all
three in one text, so one slot:

| Function | Creates |
|---|---|
| `panel_left(title, line1, line2, sort = 0, color = White) -> Hud` | a panel on the left for everyone; `color` is the title's |
| `panel_left_for(to, title, line1, line2, sort = 0, color = White) -> Hud` | the same for `to()`: a panel per player with `\|\| event_player()` |

```rust
let _ = panel_left(|| "Objective", || "Hold the hill", || format!("{} s on the hill", local_player().hill_time), sort: 1, color: Color::Yellow);
```

Three lines in one panel cost one slot; three lines as three texts cost
three. A panel per player (`panel_left_for(|| event_player(), ..)` in an
`each_player` rule) costs one slot per player and needs U1 below; a panel
that reads `local_player()` costs one for the lobby.

## Scoreboards

`score_row(rank, key, color = White) -> Hud` is row `rank` (0 first) of a
board on the right, for everyone: `1. <player> <key>`, the player with
that rank by `key`, highest first, in sort order `10 + rank`. One text per
row:

```rust
let _ = score_row(0, |p| p.hill_time, Color::Orange);
let _ = score_row(1, |p| p.hill_time);
let _ = score_row(2, |p| p.hill_time);
```

- **The rank must be a constant.** In a loop (`for i in 0..3`), a text
  that reads `i` reads the loop's variable for ever, so every row ends up
  showing the last rank; the compiler accepts it without a word. Write
  the rows out, or wrap each use in `evaluate_once(i)`.
- Each row sorts the lobby twice whenever it is re-evaluated (the name and
  the key), and reads every player's key, so (in the simulator's model)
  it is re-evaluated whenever any of them changes: a board of N rows is
  2N sorts per change. A board refreshed every few seconds into a global
  array, which the rows read, would cost less; it is not offered yet
  (RFC 0002 design question 2).
- With fewer players than `rank + 1`, the row reads past the end of the
  sorted array; what the game shows for it is not checked. Ties are in the
  order the game's sort leaves them, not checked either.

## Bars and labels

| Function | Creates | Re-evaluates |
|---|---|---|
| `bar_top(value, label, sort = 0, color = White) -> HudBar` | a progress bar HUD text at the top, for everyone; `value` from 0 to 100 | who sees it, its values and colour |
| `bar_at(at, value, label, color = White) -> WorldBar` | a progress bar in the world over `at()`, for everyone, not hidden by walls | who sees it, position, values and colour |
| `label_at(at, text, scale = 1.5, color = White) -> WorldText` | a label in the world over `at()`, for everyone, hidden by walls | who sees it, position and text |

```rust
hill_bar = bar_at(|| hill_pos + vector(0, 4, 0), || progress, || "Hill", Color::Yellow);
```

## The text budget

| Function | Gives |
|---|---|
| `texts_free(reserve = 0) -> Number` | free text slots now, less `reserve` |
| `texts_fit(n, reserve = 0) -> Bool` | whether `n` more texts fit, keeping `reserve` free |

Both read the game's `Text Count`, so they count every text, the mode's
own and every library's. They are `std::entity`'s `texts_free` and
`texts_fit` with `reserve` defaulting to 0. `reserve` keeps slots for texts
the mode must always be able to show:

```rust
rule "Bonus label" when is_button_held(host_player(), Button::Reload) {
    bonus.destroy();
    if texts_fit(1, TEXT_RESERVE) {
        bonus = label_at(|| hill_pos + vector(0, 2, 0), || "Bonus!");
    }
    free_texts = texts_free(TEXT_RESERVE);
}
```

**Every `ui` function makes adopting safe.** It reads `Text Count`,
creates only below 128, and adopts the new text's id only if the count
rose by exactly one across the creation; otherwise it returns none
(`is_none()`). That is not caution: at the text cap the game refuses the
text and keeps the **previous** `Last Text ID` (measured, L1, game 2.25.1,
one run), so a function that created and then adopted would hand back
another feature's text, and destroying it, or keeping it in a full pool
(which destroys it at once), would remove that text. A text created by
hand with the catalog and adopted needs the same check.

The basis of the count check is **derived, not measured**: that no other
rule runs between the count read and the check, because rules are taken
not to interleave without a wait. So nothing between them waits or fires
another rule at once (no subroutine call, no dummy bot, damage, heal,
kill or Start Rule), and a closure passed to a `ui` function is a value,
not an action. Whether the game refuses a creation for any reason other
than the cap is not known; the count-rise check would give none then too.

Comparing `Last Text ID` before and after the creation is **not** used:
whether a new text can get the id of a text destroyed since is not
measured (in-game question 9), and if it can, destroying the last text
and creating in the same tick would look like a refused creation, giving
none for a live text that would then stay with no handle.

Rules of thumb, from the measurements:

- a text costs one slot whoever sees it, and visible to nobody it still
  costs one (E1c): destroy texts you no longer show;
- a per-player text costs one slot per player: prefer `mine_left` and
  `mine_right` with `local_player()`;
- a progress bar takes a slot like any text. That bars are refused at 128
  with the others is **derived** (Text Count counts all four kinds, L2),
  not measured: L1 and E1 created HUD texts only.

## Rules you write

This is the glue rule. It is numbered so the docs, the tests and a future
diagnostic can name it, and it appears verbatim in
[`examples/ui`](../../examples/ui/main.ovr) and in
[`ui-template.ovr`](ui-template.ovr); a test
(`crates/overrust-cli/tests/std_ui.rs`) fails if they differ. Rename
`personal` to your own pool.

A mode with **no text per player** needs no glue rule: shared texts and
`mine_*` texts stay for the match and belong to nobody. Death needs none
either: a death removes nothing in the game (E5b), and a HUD usually stays
through it.

**U1, on leave, for texts per player.** Keep each per-player text in a
`Pool<Hud>` (`std::entity`) with the player it belongs to, as the
example's "Own panel" rule does:

```rust
own_panel = panel_left_for(|| event_player(), || "You", || hero_of(event_player()), || format!("Time on the hill: {} s", hill_time), sort: 2);
personal.keep(own_panel, event_player(), PANELS_MAX);
```

A `left` rule is a player rule: the compiler keeps a loop's counters in
the event player's own variables, and whether a `left` rule can still use
the leaver's variables is not measured (RFC 0001 in-game question 1, the
work packages' question 8). So the `left` rule only raises a flag, and a
global rule sweeps the pool with `release_gone()`, as `std::entity`'s E2
does. A mode that has E2 can add `personal.release_gone();` to E2's sweep
instead.

```rust
// U1: the `left` rule only raises a flag, and a global rule sweeps the
// pool of per-player texts, so the sweep's loop counters are global
// variables, not the leaver's own (whether a `left` rule can use the
// leaver's variables is not measured).
global ui_sweep: Bool;

rule "ui: cleanup on left" on left(team: All, player: All) {
    ui_sweep = true;
}

rule "ui: sweep the per-player texts" when ui_sweep {
    ui_sweep = false;
    // A tick later the leaver no longer exists (facts paste F5e).
    wait(0.016);
    personal.release_gone();
    // Another leave during the wait raised the flag again: sweep again.
    loop_if_condition_is_true();
}
```

What the game removes itself on a leave is partly measured: a HUD text
made by a bot's own player rule went when the bot left (entities.ow N3),
and a text made by another rule for a leaving player stays (check L6).
After a bot with two texts left, the count fell by one (pools.ow E5d);
which one is not known (RFC 0002 in-game question 3). So:

- a per-player text made by **another rule** (a global rule, or one
  player's rule for another) stays after its player leaves, and U1 is what
  destroys it;
- a per-player text made in the player's **own** rule is likely gone
  already, and U1's destroy of its id does nothing, as far as is known.
  Whether a destroy of an id the game already removed is harmless, and
  whether a new text can get that id in the tick before the sweep, are
  **not measured** (RFC 0002 in-game questions 6 and 9). Either way U1
  makes the pool forget the id, so a later `clear()` or `len()` is right.

U1's sweep is the only part of this the simulator can check: it models N3
and L6, not the open questions.

**Not offered: destroying a leaver's own handle in the `left` rule**
(RFC 0002's first draft of U1, `personal.destroy()` on the leaver's
`player` variable). It reads the leaver's variables in a `left` rule,
which is not measured to work; a text that must not outlive its owner
belongs in a pool, which U1 sweeps.

## What it costs

Every function is inlined. The cost of each call (elements, variables,
strings, text and entity slots) is in
[std-costs.md](../std-costs.md#stdui), generated and checked in CI like
the rest of std; it measures every argument as a variable, so `sort`,
`color` and `scale` show as variables there.

With constant options, as a mode writes them, each as an assignment to a
handle, measured with `overrust stats` against the same program without
the call:

| Call | Elements | Variables | Text slots |
|---|---:|---:|---:|
| `h = top(\|\| format!("Score {}", s))` | 33 | 2 shared temporaries | 1 |
| the same with `sort: 1, color: Color::Red` | 33 | 2 shared | 1 |
| `let _ = top(\|\| format!("Score {}", s))` | 29 | 2 shared | 1 |
| `h = left_for(\|\| event_player(), \|\| .., sort: 2)` in an `each_player` rule | 35 | 2 shared (player variables) | **1 per player** |
| `h = mine_left(\|\| format!("Kills: {}", local_player().k))` | 34 | 2 shared | **1** |
| `h = panel_left(\|\| "Objective", \|\| "Hold the hill", \|\| format!("{} s", local_player().k), sort: 1)` | 42 | 2 shared | 1 |
| `h = score_row(1, \|p\| p.k)` | 59 | 2 shared | 1 |
| `hb = bar_top(\|\| s, \|\| "Capture", sort: 3)` | 32 | 2 shared | 1 |
| `wb = bar_at(\|\| v, \|\| s, \|\| "Hill")` | 33 | 2 shared | 1 |
| `wt = label_at(\|\| v, \|\| "Hill")` | 31 | 2 shared | 1 |
| `texts_free(8)` / `if texts_fit(3, 8) { .. }` | 4 / 8 | 0 | 0 |
| for comparison: `create_hud_text(..)` then `h = Hud::adopt()`, unchecked (wrong at the cap) | 13 | 0 | 1 |

The count read, the cap check and the count-rise check cost about 20
elements and two shared temporaries over the unchecked catalog call (the
temporaries are variables other rules reuse, not new state). The
example's glue rule U1 is 2 + 49 elements
(`overrust stats examples/ui/main.ovr`).

**Server work** is re-evaluation, and the mode's expressions decide it.
In the simulator's model (its `entity.reevaluation` assumption, not
measured in game) a text is re-evaluated when what it reads changes, so a
text that reads the clock is re-evaluated every tick: show a variable a
rule updates once a second instead.

**Heavy actions.** Creating a text is one of W0654's heavy actions (more
than 20 in one tick by one run of one rule). A rule that builds a large
HUD in one tick should `wait(0.016)` every 20 creations; the library does
not wait for you.

## Limits and failure behaviour

| Situation | What happens | What the library does |
|---|---|---|
| The text pool is full | nothing is created; Last Text ID **keeps the previous text's id** (L1, game 2.25.1) | every function creates only below 128 and adopts only if `Text Count` rose by one, else returns none; it never adopts after a refused creation. `texts_fit(n, reserve)` checks for several at once |
| A text no one can see | still one slot (E1c) | `destroy()` frees it |
| A per-player text, full lobby | one slot per player (E1a) | `mine_left`, `mine_right` instead, where the layout is the same for all |
| A player dies or respawns | nothing removed (E5b, E5c) | nothing to do |
| A player leaves | see U1 above | U1, if the mode has per-player texts |
| The round resets | texts stay | the mode destroys what it made for the round |
| A none handle is destroyed | the destroy of Null is issued | whether the game minds is not measured (RFC 0002 in-game question 6) |
| A stored id after a destroy | whether a new text can get a destroyed id is not measured (in-game question 9) | `destroy()` sets the handle to none; a copy of the id the mode keeps elsewhere is not reset |
| A loop index in a text | the text reads the loop's variable for ever, so it shows its last value | use a constant, or `evaluate_once(i)` around each use |
| A clock in a text | re-evaluated every tick (in the simulator's model) | update a variable once a second and show that |

## Diagnostics

None is added. The existing W0605 already warns when a rule that runs more
than once creates a text and nothing in the program removes one (a handle
thrown away with `let _ =` in a repeating rule). Three lints were
considered and left out, because each would fire on correct programs:

- **A missing U1** (per-player texts and no `left` rule). A mode may make
  per-player texts in the players' own rules and rely on the game removing
  them (N3), keep them in a pool swept from another rule, or never let
  players leave (a fixed lobby). A warning would fire on correct programs.
- **A loop variable read in a re-evaluated text** (`for i in 0..3`, a text
  that reads `i`). A text that shows a loop's progress live (`Loading
  {i} of {n}`) reads it on purpose.
- **A plain value parameter in a re-evaluated argument** (frozen in a
  variable). A function that wants a text fixed at creation passes a
  value on purpose; std's own `sort` and `color` do.

## Not yet available

- **Panels on the right or at the top**: only `panel_left` is offered,
  the layout RFC 0002 drafted; the location cannot be a parameter (E0301,
  below).
- **Columns** (`Name    Kills   Deaths`): aligning needs padding measured
  in the font's widths. OverRust has the measured widths (the HUD body
  and subheader fonts) only in its OverPy front end; a built-in that
  gives the padding for a literal is a compiler feature not yet built.
  Until then, use one text per column, side by side by location and sort
  order (a slot per column per row).
- **One `line(location: ..)` instead of `top`/`left`/`right`**, and a
  choice of reevaluation option: a catalog option (`HudLocation`,
  `HudReevaluation`) cannot be a parameter's type (E0301).
- **`top(to: ..)` with a default audience**: a closure parameter cannot
  have a default yet (the declaration is accepted, every call that leaves
  it out is refused with E0450), so the audience has its own `_for`
  functions.
- **A struct-returning call as a statement**: E0333, hence `let _ =`.
