# `std::ui` (unstable)

> **Unstable.** The API is provisional ([RFC 0002](../rfcs/0002-ui.md))
> and carries no stability promise: names, arguments and the glue rules
> below may change in any release until the library has been qualified
> independently and reviewed by outside developers.

`std::ui` makes the texts modes show (lines at the top, left and right,
panels, progress bars, in-world labels, scoreboard rows) one short call
each, with named arguments and defaults, and returns a handle for each:
the `std::entity` types `Hud`, `HudBar`, `WorldBar` and `WorldText`.
Every call creates through `std::entity`'s checked creation, which reads
the game's text count before and after. The text budget is
`std::entity`'s `texts_free` and `texts_fit`.

Like all of std it declares **no variables and no rules**
([library-architecture.md](../design/library-architecture.md), option (a)).
The mode declares the handles it wants to keep, and writes the
**glue rules** below if it has texts per player or resets them. Nothing
in the library runs unless a rule of the mode calls it.

The complete, tested example is [`examples/ui`](../../examples/ui/main.ovr);
a file to copy is [`ui-template.ovr`](ui-template.ovr).

```rust
use std::entity::{Hud, HudBar};
use std::ui::{top, bar_top};

global score1: Number;
global progress: Number;
global score_line: Hud;
global capture_bar: HudBar;

rule "HUD" {
    score_line = top(|| format!("Team 1: {}", score1), color: Color::Team1);
    capture_bar = bar_top(|| progress, || "Capture", sort: 3);
}
```

Evidence is marked as in the [fidelity ledger](../fidelity.md):
**measured** (read in game), **derived** (follows from measured facts),
**assumed** (the simulator's model, not read), **unknown**.

## Closures: what the game re-reads

Every argument the game keeps re-reading (who sees the text, what it
says, a bar's value, a label's position) is a **closure**: `|| score`, not
`score`. An inlined function evaluates a plain argument once, at the call,
and in a creating action the compiler then keeps that value in a variable
of its own: the text would show the value of the moment it was made, and
cost a variable for ever. A closure is substituted where the function uses
it, so the text reads the mode's own variable live, at no cost.

`sort`, `color`, `scale` and `base` are plain values with defaults, given
by name in any order (`sort: 1, color: Color::Team2`) or by position. The
game reads them once: no function re-evaluates them. Pass constants: a
variable or an expression there is kept in a variable per call site (the
[cost table](../std-costs.md#stdui) measures arguments as variables, so it
shows those variables; with constants there are none).

A closure over a rule's own `let` is kept in a variable of its own,
because a local's slot is reused once the rule moves on.

**A closure is an expression, not an action.** It runs inside the checked
creation, between the count read and the check, so the compiler refuses
(E0530) a closure that waits, loops, creates another text, calls a
subroutine, or does anything else that could let another rule's text in
between (see "The text budget"). Compute anything else before the call.

## Lines

| Function | Where, which font | Visible to |
|---|---|---|
| `top(text, sort = 0, color = White)` | top, header | everyone |
| `top_for(to, text, sort = 0, color = White)` | top, header | `to()` |
| `left(text, ..)`, `left_for(to, text, ..)` | left, subheader | everyone, `to()` |
| `right(text, ..)`, `right_for(to, text, ..)` | right, body | everyone, `to()` |

Each returns a `Hud`. Every line re-evaluates who sees it and its text
(`Visible To and String`). That a `to` re-evaluated this way shows the
text to players who join later is **assumed** (the simulator's
`entity.reevaluation`; only the string part is measured, entities.ow N1).

A call that gives a struct cannot be a statement on its own (E0333):
write `let _ = top(..)` to throw the handle away. That gives up the only
sign of failure: a text refused at the cap is then gone without a trace,
and nothing can destroy the text either. Keep the handle of anything the
mode may need to remake or remove.

### One text for everyone's own numbers

A HUD text costs one slot of the game's 128 **whoever sees it**
(measured for HUD texts, pools.ow E1a, E1c). A line per player takes one
slot per player: twelve in a full lobby. When every player sees the same
layout with their own values, one text for everyone that reads
`local_player()` costs one slot (measured, E1b):

```rust
let _ = left(|| format!("Kills: {}   Best streak: {}", local_player().kills, local_player().best_streak));
```

That each player then sees **their own** values is **assumed, not
measured**. The simulator evaluates `Local Player` once, as at the text's
creation (`entity.reevaluation`), so its tests count the slot and cannot
show what each player reads. The only reading in game (translations L2,
L7) had one client. Workshop practice relies on per-viewer evaluation;
this project has not read it, and it needs a sitting with two human
clients (a bot is not a viewer). If the game evaluated such a text once,
every player would see one player's numbers. Until it is read, a text per
player (below, U1) is the alternative that rests on measured rows. How
much server work a `local_player()` text costs against a text per player
is unknown too (RFC 0002 in-game question 4).

## Panels

A HUD text has three lines (header, subheader, body). A panel uses all
three in one text, so one slot:

| Function | Creates |
|---|---|
| `panel_left(title, line1, line2, sort = 0, color = White) -> Hud` | a panel on the left for everyone; `color` is the title's |
| `panel_left_for(to, title, line1, line2, sort = 0, color = White) -> Hud` | the same for `to()` |

```rust
let _ = panel_left(|| "Objective", || "Hold the hill", || format!("{} s on the hill", hill_time_total), sort: 1, color: Color::Yellow);
```

Three lines in one panel cost one slot; three lines as three texts cost
three. A panel per player costs one slot per player; make it from a
global rule and keep it in a pool, with U1 below.

## Scoreboards

`board_row(rank, board, key, color = White, base = 10) -> Hud` shows the
player at place `rank` of an array the mode keeps sorted, and that player's
key; `ranked(key)` sorts the players for it, highest first:

```rust
player hill_time: Number;
global board: Array<Player>;

rule "Rows" {
    let _ = board_row(0, || board, |p| p.hill_time, Color::Orange);
    let _ = board_row(1, || board, |p| p.hill_time);
    let _ = board_row(2, || board, |p| p.hill_time);
}

rule "Board" {
    loop {
        board = ranked(|p| p.hill_time);
        wait(1);
    }
}
```

The lobby is sorted once a second for all rows together. `score_row` below
needs no rule and no variable, but each row sorts the lobby twice whenever
it is re-evaluated. In a copy of `examples/flagship`, three rows this way
instead of three `score_row`s took 34 elements less and 18% fewer
reevaluations a second (103,969 to 84,849, 12 players, simulator), for 1
global variable, 1 rule, 4 actions and 54 values a second more. The order is
as old as the last sort; the key shown is always the present one. In both,
the rank must be a constant and the rows written out: in a loop every row
shows the last rank. A `board_row` takes 16 elements less than a `score_row`.

`score_row(rank, key, color = White, base = 10) -> Hud` is row `rank`
(0 first) of a board on the right, for everyone: `1. <player> <key>`, the
player with that rank by `key`, highest first, in sort order
`base + rank` (HUD texts sort ascending, top to bottom, measured F1g). One
text per row:

```rust
let _ = score_row(0, |p| p.hill_time, Color::Orange);
let _ = score_row(1, |p| p.hill_time);
let _ = score_row(2, |p| p.hill_time);
```

- **The rank must be a constant, and the rows written out.** `rank` is a
  plain parameter, so each call site keeps it in one variable. In a loop
  (`for i in 0..3`) that one call site's variable ends at the last rank,
  and every row reads it: all rows show the last rank, at the same sort
  order. `evaluate_once(i)` at the call does not help, because the
  variable is the function's copy, not the loop's. The compiler accepts
  the loop without a word (a test shows the shared variable).
- `base` moves the board: two boards on the right need bases at least as
  far apart as the longer board's rows, and the mode's own `right` lines
  should use sort orders outside `base` to `base + rows - 1`.
- `key` reads one player's number (`|p| p.hill_time`). It cannot build an
  array of its own (`|p| count_of(filtered_array(..))` is refused, E0406),
  because the row already sorts with a closure inside the text.
- Each row sorts the lobby twice whenever it is re-evaluated (the name and
  the key), and reads every player's key, so (in the simulator's model)
  it is re-evaluated whenever any of them changes: a board of N rows is
  2N sorts per change. `board_row` above does less.
- With fewer players than `rank + 1`, the row reads past the end of the
  sorted array; what the game shows for it is unknown. Ties are in the
  order the game's sort leaves them, unknown too.

## Bars and labels

| Function | Creates | Re-evaluates |
|---|---|---|
| `bar_top(value, label, sort = 0, color = White) -> HudBar` | a progress bar HUD text at the top, for everyone; `value` from 0 to 100 | who sees it and its values |
| `bar_at(at, value, label, color = White) -> WorldBar` | a progress bar in the world over `at()`, for everyone, not hidden by walls | who sees it, position and values |
| `label_at(at, text, scale = 1.5, color = White) -> WorldText` | a label in the world over `at()`, for everyone, hidden by walls | who sees it, position and text |

```rust
hill_bar = bar_at(|| hill_pos + vector(0, 4, 0), || progress, || "Hill", Color::Yellow);
```

## The text budget

`std::entity`'s two functions, imported from there:

| Function | Gives |
|---|---|
| `std::entity::texts_free(reserve) -> Number` | free text slots now, less `reserve` |
| `std::entity::texts_fit(n, reserve) -> Bool` | whether `n` more texts fit, keeping `reserve` free |

Both read the game's `Text Count`, so they count every text, the mode's
own and every library's. `reserve` is explicit (`texts_fit(1, 0)` for
none kept back); it keeps slots for texts the mode must always be able to
show:

```rust
rule "Bonus label" when is_button_held(host_player(), Button::Reload) {
    bonus.destroy();
    if texts_fit(1, TEXT_RESERVE) {
        bonus = label_at(|| hill_pos + vector(0, 2, 0), || "Bonus!");
    }
    free_texts = texts_free(TEXT_RESERVE);
}
```

**All or nothing.** No `ui` function loops, so one call is never half a
text. A run of calls is another matter: once one is refused at the cap,
the rest in that tick are refused too, so a HUD built call by call is cut
short at the bottom. Check the whole HUD first and make it in one go, as
the example's "HUD" rule does:

```rust
rule "HUD" when !hud_made && texts_fit(HUD_TEXTS, 0) {
    // .. the HUD_TEXTS creations, each kept in a handle ..
    hud_made = true;
}
```

**Every `ui` function adopts safely.** Each creates through
`Hud::create`, `HudBar::create`, `WorldBar::create` or
`WorldText::create`, which call `std::entity::checked_text`: it reads
`Text Count`, creates only below 128, and names the new text only if the
count rose by exactly one across the creation; otherwise it returns none
(`is_none()`). That is not caution: at the text cap the game refuses the
text and keeps the **previous** `Last Text ID` (measured for HUD texts,
L1, game 2.25.1, one run), so a function that created and then adopted
would hand back another feature's text, and destroying it, or keeping it
in a full pool (which destroys it at once), would remove that text. A text
created by hand with the catalog needs the same check: pass the creation
to `checked_text` or to the handle's `create`.

The cap check before the creation is not needed for correctness, since
the count-rise check alone gives none for a refused creation: it saves
issuing a creation the game would refuse.

The basis of the count-rise check is **derived, not measured**: that no
other rule runs between the count read and the check, because rules do
not interleave without a wait (`sched.order-mixed`, derived), and an event
an action such as `Damage` causes runs a tick later (T12). The compiler
enforces the rest (E0530): what runs between the read and the check may
be one text-creating action, `if`s and assignments, nothing else. If the
basis is wrong it can fail two ways:

- another rule's text lands between the read and the check: the count
  rises by two, and a live text gets no handle (it leaks);
- the count changes by anything other than +1 across a creation that
  succeeded: again a live text with no handle. A rule that retries on none
  (like the example's "Panels") would then make a second one.

Whether the game refuses a creation for any reason other than the cap is
unknown; the count-rise check would give none then too.

Comparing `Last Text ID` before and after the creation is **not** used:
whether a new text can get the id of a text destroyed since is unknown
(RFC 0002 in-game question 9), and if it can, destroying the last text and
creating in the same tick would look like a refused creation, giving none
for a live text that would then stay with no handle.

Rules of thumb, from the measurements:

- a HUD text costs one slot whoever sees it, and visible to nobody it
  still costs one (E1c): destroy texts you no longer show. That in-world
  texts and bars count the same way is **derived** (`Text Count` counts
  all four kinds, L2), not measured;
- a text per player costs one slot per player; one `local_player()` text
  costs one, if each viewer sees their own values (assumed, above);
- a progress bar takes a slot like any text. That bars and in-world texts
  are refused at 128 with the others is **derived** (L2), not measured:
  L1 and E1 created HUD texts only.

## Rules you write

These are the glue rules. They are numbered so the docs, the tests and a
future diagnostic can name them, and they appear verbatim in
[`examples/ui`](../../examples/ui/main.ovr); U1 also verbatim in
[`ui-template.ovr`](ui-template.ovr), whose U2 has the same comment and
rule header but resets the template's own texts. A test
(`crates/overrust-cli/tests/std_ui.rs`) fails if they differ. Rename
`personal` to your own pool.

A mode with **no text per player** needs no U1: shared texts stay for the
match and belong to nobody. Death needs none either: a death removes
nothing in the game (measured for a bot, E5b), and a HUD usually stays
through it.

**U1, on leave, for texts per player.** Make each per-player text in a
**global** rule, and keep it in a `Pool<Hud>` (`std::entity`) with the
player it belongs to, as the example's "Panels" rule does:

```rust
rule "Panels" {
    loop {
        for p in all_players() {
            if !personal.holds(p) && personal.len() < PANELS_MAX {
                personal.keep(
                    panel_left_for(
                        || evaluate_once(p),
                        || "You",
                        || hero_of(evaluate_once(p)),
                        || format!("Time on the hill: {} s", evaluate_once(p).hill_time),
                        sort: 2,
                        color: Color::SkyBlue,
                    ),
                    p,
                    PANELS_MAX,
                );
            }
        }
        wait(1);
    }
}
```

- **Why a global rule.** The game removes a HUD text a player's own rule
  made when that player leaves (measured for a dummy bot's HUD text,
  entities.ow N3, facts paste P4). A text made there would be gone before
  U1, which would then destroy an id the game had already removed.
- **`evaluate_once(p)`** keeps each text's player. Without it every text
  would read the loop's one variable `p` and follow the last player. That
  `Evaluate Once` keeps each text's own player is measured (facts paste
  P6, 2026-12-13: four texts made in one loop kept their players; the
  three bots share a name, so only bot against host is told apart).
- **`personal.len() < PANELS_MAX`** before the creation: a full pool's
  `keep` destroys the new text at once, so the rule waits for room (a
  leaver's entry is still in the pool until U1 sweeps it). At the text
  cap the creation gives none, `keep` keeps nothing, and the next pass
  tries again.

In a `left` rule the leaver's player variables read 0 and every write to
them is lost (facts pastes P8 and P9, 2026-12-13, a dummy bot). So the
`left` rule only raises a flag, and a global rule sweeps the pool with `release_gone()`, as `std::entity`'s E2
does, waiting the same second (facts paste F5e). A mode that has E2 can
add `personal.release_gone();` to E2's sweep instead (the identity test
then cannot see the folded copy).

```rust
// U1: the `left` rule only raises a flag, and a global rule sweeps the
// pool of per-player texts a second later. It cannot use the leaver's
// own variables: in a `left` rule they read 0 and writes to them are
// lost (facts pastes P8 and P9).
global ui_sweep: Bool;

rule "ui: cleanup on left" on left(team: All, player: All) {
    ui_sweep = true;
}

rule "ui: sweep the per-player texts" when ui_sweep {
    ui_sweep = false;
    // A bot no longer existed one second after it left (facts paste F5e);
    // sooner is not measured, so the sweep waits that second.
    wait(1);
    personal.release_gone();
    // Another leave during the wait raised the flag again: sweep again,
    // a second later.
    loop_if_condition_is_true();
}
```

What U1's destroy rests on, for a text a global rule made visible only to
the leaver:

- that the game does **not** remove such a text on leave: measured (facts
  paste P6 W1, twice, and check L6). A destroy of an id that is already
  dead does nothing (facts paste P3); that no new text has taken the id
  (C13) is **unknown**;
- all of it for dummy bots: a human player's leave is unknown (C31), and
  in-world texts and bars on leave are unknown (C30);
- either way U1 makes the pool forget the id, so `len()`, `holds()` and a
  later `clear()` are right.

U1's sweep is the part the simulator checks: it models N3 and L6, not the
open questions.

**U2, on reset.** The mode's round start sets `ui_reset`. U2 then destroys
the texts the round made, handle by handle and pool by pool, and the rules
that make them make them again (the example's "HUD" once `hud_made` is
false, "Panels" on its next pass). Its body names the mode's own handles;
the example's is:

```rust
// U2: a reset destroys the texts the round made; the rules that make them
// make them again (the body names this mode's own handles and pools). Its
// flag is its own, so another library's reset rule cannot clear it first;
// the mode's round start raises every library's reset flag.
global ui_reset: Bool;

rule "ui: reset" when ui_reset {
    ui_reset = false;
    team1_line.destroy();
    team2_line.destroy();
    first_row.destroy();
    second_row.destroy();
    third_row.destroy();
    capture_bar.destroy();
    hill_bar.destroy();
    hud_made = false;
    personal.clear();
}
```

What the game's own round transitions do to texts is not measured.

**Resetting with another library.** Each library's reset rule has a flag
of its own (`ui_reset` here; `entity_reset` for `std::entity`'s E3). With
one shared flag, whichever reset rule ran first would clear it and the other
would never run, so a mode that copied both libraries' rules would keep
one library's leftovers without a word. The mode's round start raises
every reset flag it has:

```rust
rule "New round" when is_button_held(host_player(), Button::Ultimate) {
    entity_reset = true;
    ui_reset = true;
}
```

One reset rule that clears every library's pools was the other option.
It was not chosen: its body would mix both libraries' lines, so neither
library's page could show it verbatim, and adding a library would mean
editing a rule another library documents. A test compiles a mode with
both libraries' documented glue rules, copied verbatim, and checks that
one round start resets both (`crates/overrust-cli/tests/std_ui.rs`).

**Not offered: destroying a leaver's own handle in the `left` rule**
(RFC 0002's first draft of U1, `personal.destroy()` on the leaver's
`player` variable). In a `left` rule that variable reads 0 (facts pastes
P8 and P9), so nothing would be destroyed; a text that must not outlive its owner
belongs in a pool, which U1 sweeps.

## What it costs

Every function is inlined. The cost of each call (elements, variables,
strings, text and entity slots) is in
[std-costs.md](../std-costs.md#stdui), generated and checked in CI like
the rest of std; it measures every argument as a variable, so `sort`,
`color` and `scale` show as variables there, and it does not count the
strings inside the closures a caller passes (its Strings column is 0 for
`top`; the caller's `format!` adds its own).

With constant options, as a mode writes them, each as an assignment to a
handle, measured with `overrust stats` against the same program without
the call:

| Call | Elements | Variables | Text slots |
|---|---:|---:|---:|
| `h = top(\|\| format!("Score {}", s))` | 33 | 2 shared temporaries | 1 |
| the same with `sort: 1, color: Color::Red` | 33 | 2 shared | 1 |
| `let _ = top(\|\| format!("Score {}", s))` | 29 | 2 shared | 1 |
| `h = left_for(\|\| event_player(), \|\| .., sort: 2)` in an `each_player` rule | 34 | 2 shared (player variables) | **1 per player** |
| `h = left(\|\| format!("Kills: {}", local_player().k))` | 34 | 2 shared | **1** |
| `h = panel_left(\|\| "Objective", \|\| "Hold the hill", \|\| format!("{} s", local_player().k), sort: 1)` | 42 | 2 shared | 1 |
| `h = score_row(1, \|p\| p.k)` | 64 | 2 shared | 1 |
| `hb = bar_top(\|\| s, \|\| "Capture", sort: 3)` | 32 | 2 shared | 1 |
| `wb = bar_at(\|\| v, \|\| s, \|\| "Hill")` | 33 | 2 shared | 1 |
| `wt = label_at(\|\| v, \|\| "Hill")` | 31 | 2 shared | 1 |
| `n = texts_free(8)` / `if texts_fit(3, 8) { .. }` | 4 / 10 | 0 | 0 |
| for comparison: `create_hud_text(..)`, then the id from `Last Text ID`, unchecked (wrong at the cap) | 13 | 0 | 1 |

The checked creation (the count read, the cap check, the count-rise check
and the id held until it is known) costs 20 elements and two shared
temporaries over the unchecked catalog call; the temporaries are
variables other rules reuse, not new state. RFC 0002 measured 22
elements and one temporary for `top`: its guard was the count-before
check alone. The count-rise check, added after the RFC, is the other 11
elements and the second temporary. The example's U1 is 2 + 49 elements
(`overrust stats examples/ui/main.ovr`).

**Server work** is re-evaluation, and the mode's expressions decide it.
In the simulator's model (its `entity.reevaluation` assumption, not
measured in game) a text is re-evaluated when what it reads changes, so a
text that reads the clock is re-evaluated every tick: show a variable a
rule updates once a second instead.

**Heavy actions.** Creating a text is one of W0654's heavy actions, which
it flags at more than 20 in one tick by one run of one rule. That limit is
a community report (diagnostics.md), not measured here, and W0654 runs
only in simulated games (`overrust test`), not in `check`. A rule that
builds a large HUD in one tick may `wait(0.016)` every 20 creations; the
library does not wait for you.

## Limits and failure behaviour

| Situation | What happens | What the library does |
|---|---|---|
| The text pool is full | nothing is created; Last Text ID **keeps the previous text's id** (L1, HUD texts, game 2.25.1) | every function creates only below 128 and names the text only if `Text Count` rose by one, else returns none; it never adopts after a refused creation. `texts_fit(n, reserve)` checks for several at once |
| A text no one can see | still one slot (E1c, HUD texts) | `destroy()` frees it |
| A per-player text, full lobby | one slot per player (E1a) | one `local_player()` text instead, where the layout is the same for all (per-viewer values assumed) |
| A player dies or respawns | nothing removed (E5b, E5c, bots) | nothing to do |
| A player leaves | see U1 above | U1, if the mode has per-player texts |
| The round resets | texts stay | U2: the mode destroys what it made for the round |
| A none handle is destroyed | nothing: `destroy()` issues no destroy for none | |
| A stored id after a destroy | whether a new text can get a destroyed id is unknown (in-game question 9) | `destroy()` sets the handle to none; a copy of the id the mode keeps elsewhere is not reset |
| A rank or other plain argument in a loop | the call site's one variable ends at the last value, and every text made there reads it | write the calls out |
| A clock in a text | re-evaluated every tick (in the simulator's model) | update a variable once a second and show that |

## Diagnostics

None is added by `std::ui`. Two existing checks apply:

- **E0530** refuses a closure that would act inside the checked creation
  (a wait, a loop, a second text, a subroutine call, Kill, Damage, Heal,
  Start Rule, a dummy bot).
- **W0605** warns when a rule that runs more than once creates a text and
  nothing in the program removes one (a handle thrown away with `let _ =`
  in a repeating rule). Its limit: it looks for any removal of that kind
  of text anywhere in the program, so a program with U1 (whose
  `release_gone()` destroys HUD texts) or any other HUD destroy gets no
  W0605 for a discarded `Hud`, even in a repeating rule.

Three lints were considered and are **not built yet**:

- **A missing U1** (per-player texts and no `left` rule). A mode that
  never lets players leave (a fixed lobby) does not need it; `#[allow]`
  would cover that, so the lint is possible.
- **A plain parameter's per-call-site copy, assigned in a loop and read
  by a re-evaluated argument** (`score_row(i, ..)` in a loop). It has no
  correct use, so a lint narrowed to it would have no false positives.
  A closure that reads a loop variable on purpose (`|| format!("Loading
  {} of {}", i, n)`) is a different case and stays allowed.
- **A `local_player()` text made in a player rule** (one per player, each
  visible to everyone, which costs a slot per player for nothing).

## Not yet available

- **Panels on the right or at the top**: only `panel_left` is offered,
  the layout RFC 0002 drafted; the location cannot be a parameter (E0301,
  below).
- **Columns** (`Name    Kills   Deaths`): aligning needs padding measured
  in the font's widths. OverRust has the measured widths of the HUD body
  font (the subheader font is approximately the body table scaled by
  0.745, not applied; the header font is not measured), and only in its
  OverPy front end; a built-in that gives the padding for a literal is a
  compiler feature not yet built. Until then, use one text per column,
  side by side by location and sort order (a slot per column per row).
- **One `line(location: ..)` instead of `top`/`left`/`right`**, and a
  choice of reevaluation option: a catalog option (`HudLocation`,
  `HudReevaluation`) cannot be a parameter's type (E0301).
- **`top(to: ..)` with a default audience**: a closure parameter cannot
  have a default yet (the declaration is accepted, every call that leaves
  it out is refused with E0450), so the audience has its own `_for`
  functions.
- **A struct-returning call as a statement**: E0333, hence `let _ =`.
- **One naming style with `std::entity`**: entity's shape helpers are
  associated functions (`Fx::follow`, `Marker::over`), `ui`'s free
  functions (`label_at`, not `WorldText::at`). Which style both use is
  open until either is stable.
