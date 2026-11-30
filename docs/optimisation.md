# Server-load optimisations (v0.9)

Each section describes one `--experimental` flag: what it rewrites, an
example, what it assumes about the game and which in-game check decides
it. None of them changes when anything happens. The simulator judges
every one (`tests/serverload_rewrites.rs`, `tests/serverload_patterns.rs`,
and the differential tests that run each flag); the saving is not yet
measured on the game's own load reading.

## O3 event-filter

Moves a hero, team or slot condition of an `Ongoing - Each Player` rule
into the rule's event filter, so the game does not check the rule for
players who do not match.

```text
event { Ongoing - Each Player; All; All; }        event { Ongoing - Each Player; Team 2; Ana; }
conditions {                                  =>  conditions {
    Hero Of(Event Player) == Hero(Ana);               Global.x > 1;
    Team Of(Event Player) == Team 2;              }
    Global.x > 1;
}
```

Rewritten: `Hero Of(Event Player) == Hero(X)` (either order) becomes the
player filter `X`; `Team Of(Event Player) == Team 1` or `Team 2` the team
filter; `Slot Of(Event Player) == n` (n an integer 0 to 11) the player
filter `Slot n` when there is no hero condition. At most one condition of
each kind; a rule with two hero (or two team, or two slot) conditions
keeps them all.

Left alone: any rule whose filters are not both `All`; any event but
`Ongoing - Each Player`; a rule whose conditions draw a random value
(the conditions before the moved one would no longer be evaluated for the
players the filter turns away); a rule whose actions can wait (`Wait`,
`Wait Until`, a `Loop` action, here or in a subroutine it calls); a rule
that reads its own conditions (`Abort If Condition Is False`, `Loop If
Condition Is True` and the like); `Hero Of` another player, `!=`, `All
Teams`, a slot that is not a literal.

Assumes (check A22): a condition and a filter agree whenever the
player's hero, team and slot stay the same. When they change, a
condition is checked again and starts the rule when it turns true; the
rewrite assumes a filter does the same for a player who comes to match it
(hero filters do work for players who pick their hero after joining,
which is every player). Whether a filter also stops a rule that is
running when the player stops matching (a condition does not) does not
matter here: the rules rewritten finish in the tick they start. The
simulator models a filter of an `Ongoing - Each Player` rule as a
condition checked first (`sim/filter.rs`), and models `Move Player To
Team` in the test world so team and slot changes can be tested.

## O4 global-rules

Does nothing: no case was found that the compiler can prove. An `Each
Player` rule that uses no player value still differs from one global
rule in three ways:

* its instances each run the actions, N times in the tick the conditions
  turn true: only actions whose second run changes nothing could merge;
* a player who joins while the conditions hold reruns the actions then;
  a rerun of `x = 5` undoes whatever another rule changed in between;
* with no players it never runs, and its first run waits for the first
  player, where a global rule runs at the start. When the first player is
  present relative to the global rules' first tick is not known (A23).

The one case surviving all three (a constant written to state that no
other rule writes, nor reads before a player exists) is too rare to
justify a proof that could be wrong. The common uses of the pattern (a
HUD made for all players in each player's rule, a counter) are the
non-idempotent ones, which must stay as they are.

## O7 no-churn

Drops an action that sets a state the game keeps when it repeats the
action just before it with the same arguments.

```text
Start Scaling Player(Event Player, 1.5, True);       Start Scaling Player(Event Player, 1.5, True);
Event Player.n = 1;                              =>  Event Player.n = 1;
Start Scaling Player(Event Player, 1.5, True);
```

Rewritten: `Set Status`, `Start Scaling Player`, `Start Scaling
Barriers`, `Start Accelerating`, `Start Facing`, `Start Forcing
Throttle`, `Start Forcing Player Outlines`, `Start Forcing Player
Position`, `Start Forcing Dummy Bot Name` and `Start Forcing Spawn Room`,
repeated in the same action list with the same argument expressions and
nothing in between but assignments to variables the arguments do not
read. The arguments may read only literals, `Event Player`, variables and
pure values of them, never a random value or the world (`Position Of`,
player lists). Not in a rule that jumps by counting actions (`Skip`).

Left alone: a repeat after a `Wait`, after any other action on the game
(a message, another `Start Scaling`), after an assignment to a variable
the arguments read; `Start Forcing Player To Be Hero` (changing hero is
not a state that a repeat leaves alone).

Not done: destroy-then-create of a HUD, effect or text as one creation
with re-evaluated arguments. A re-evaluated entity changes every tick
where the original changed only when recreated, and the entity ids
(`Last Text ID`, `Last Created Entity`) and counts differ; the simulator
does not show entities over time, so it could not judge such a rewrite.

Assumes (check A24): the repeat sets what the first just set, in the same
tick, so nothing visible changes; for a status with a duration, both
start the same duration in the same tick. The simulator records such an
immediate repeat once (`sim/churn.rs`); a repeat later or after anything
else is recorded as usual.

## O8 reevaluation

Narrows the re-evaluation option of a creation to the parts whose
arguments can change.

```text
Create HUD Text(All Players(All Teams), Custom String("Score"), Null, Null, Left, 0,
    Color(White), Color(White), Color(White), Visible To and String, Default Visibility);
=>  ... Color(White), Visible To, Default Visibility);
```

Rewritten: `Create HUD Text`, `Create In-World Text`, `Create Progress
Bar HUD Text`, `Create Progress Bar In-World Text`, `Create Icon`, `Create
Effect` and `Create Beam Effect` whose option is written as a literal. A
part (Visible To, String, Values, Position, Radius, Sort Order, Color) is
dropped when every argument it covers is a constant: a literal, or
`Custom String` without values, `String`, `Vector`, `Color`, `Custom
Color`, `Hero`, `Team`, `Button`, `Null`, `True`, `False`, the named
vectors and arithmetic, of constants. The new option is the narrowest of
the action's enum that covers every part that can change, and adds a part
the original did not have only if that part is constant too (an in-world
text has no option with Position but not Visible To).

Left alone: anything that reads a variable, a player or the world;
`Visible To` of `All Players(All Teams)`, which changes as players join and
leave; an option already as narrow as it can be; an option that is not a
literal.

Assumes (check A25): a constant argument shows the same whether or not it
is re-evaluated, and each part covers the parameters OverRust takes it to
cover (`overrust_workshop::sim::reeval`; where the game's documentation is
vague a part is taken to cover more, such as an in-world text's scale
under Position). The simulator records a creation with the parts of its
option that can change, and compares two creations on those rather than
on the option's literal value.
