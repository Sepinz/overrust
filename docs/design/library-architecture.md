# How libraries own state and rules (D0.2)

Status: **Decided — option (a), by the owner on 2026-12-13.**

The owner's decision, in substance:

- Libraries give types and functions. The mode declares every variable and
  writes every rule; where a rule is needed, the library documents it as a
  glue rule that calls one library function.
- Library state, resource ownership, execution order and generated costs
  stay visible in the mode. No automatic hooks and no hidden rules at this
  stage.
- Library functions are designed so that a future optional hook could call
  the same functions without an API redesign.
- The risk of a forgotten cleanup rule is met by documentation, tested
  examples, templates, and compiler diagnostics only where detection is
  reliable. No intrusive or unreliable warnings.
- `entity` and `ui` are implemented with provisional APIs until they are
  independently qualified and reviewed by outside developers.
- Hooks, option (b), are revisited only if practical gamemode development
  shows explicit glue rules to be a significant usability or correctness
  problem (the triggers in "What would change the decision" below).

The rest of this note is the analysis the decision was made on, unchanged.
Written 2026-12-12 on `phase3/koth-port` (from `phase3/main` `d5097a5`),
with the koth port ([friction log](../research/phase3/koth-port-friction.md))
as its evidence. Read with [phase3.md](phase3.md) D0–D2 and Principle 3,
[v0.7-packages.md](v0.7-packages.md) and [std.md](../std.md).

## The question

Three facts constrain every official library:

1. **std declares no variables and no rules.** A mode declares its state
   with std's types (`global hill: Circle`), and std's functions and
   methods are inlined where they are called. This is a design rule
   (`docs/std.md`), not something the compiler enforces.
2. **A package's rules always run once the mode mentions the package**,
   with every variable and subroutine they reach; whatever nothing reaches
   is pruned (`docs/packages.md`, "What a dependency costs").
3. **No library rule can act on state the mode declares.** A library
   cannot name the mode's items, so a library rule sees only the
   library's own variables.

So a library today can give the mode types and functions, or it can own
state and rules of its own, but it cannot run a rule over a variable the
mode declared with its type. D1 needs a decision before `entity` and `ui`
are drafted: (a) official packages for stateful libraries, with glue rules
the author writes; (b) a hook mechanism, a library rule over a type the
mode registers; (c) relaxing std's rule.

## Evidence

### The koth port

koth used `Round`, `Countdown` and `Circle`. **It needed no library rule
and no library-owned variable.** Its friction (F1–F7 in the log) was in
what the types express and cost:

- `Round`'s phase set is fixed (no overtime): +3 globals, +6 conditions,
  +24% condition values in a played full lobby;
- `Countdown` cannot pause, and the cheap way to act when it ends (wait
  on it in an action list, not test it in a condition) is undocumented;
- `Circle` stores a constant radius in a variable and counts by position;
- `show` helpers have fixed options and return no handle; the HUD helpers
  show the game's state, not the mode's;
- two struct fields the mode never reads (`Round`'s `number` and `since`)
  cost a global each.

Every rule the port has, the original had. Where a library rule might have
helped ("move the hill when the countdown ends"), a mode rule that waits on
the countdown was both clear and cheaper than any rule that polls it.

### What `entity` and `ui` need (phase3.md D1)

| Need | State | Rule | Who can own it today |
|---|---|---|---|
| typed handles for effects, beams, icons, texts | one variable per handle, declared where the mode keeps it (15 of 18 projects keep handles, 11 in arrays) | none | the mode, with a library type |
| pools within measured budgets | arrays and a count | none: creation and release are calls | the mode (`global fx: Pool`), or the library |
| cleanup on **death** | the dying player's handles (mode variables) | an `on died` rule over them | only the mode (fact 3) |
| cleanup on **leave** | the leaver's handles | an `on player_left` rule | the mode; the leaver's player variables read 0 in that rule and writes are lost (**measured** 2026-12-13, facts pastes P8 and P9; in-game question 8 in [phase3-work-packages.md](phase3-work-packages.md#questions-for-the-next-in-game-sitting)), so a registry of owners (global arrays, such as `std::entity`'s `Pool`) is needed, which either side can own |
| cleanup on **reset** | all handles | the mode's own reset rule | the mode |
| server-load throttle (the 17-line guard shared by 5 projects) | a flag or level | one global rule reading Server Load | either |
| HUD and screen-space builders, panels, bars, scoreboards | none (each text is created once and re-evaluates) | none | functions |
| per-player panels | none | an `on each_player` rule that creates them | the mode, or a library rule |
| text budget helpers | a count of live texts | none: creation and destruction are calls | either |

The measured limits bear on who should size state:

- effects, beams and icons stop at **128 each when created alone**
  (`verify/entities-observed.txt` N4–N6) and **share one 128** (pools.ow
  E2a, measured 2026-12-12, game 2.26.0.0), apart from the texts' 128
  (E2b);
- texts stop at **128** (L1), in **one server-wide pool counted per
  text, not per viewer** (pools.ow E1a, E1c, 2026-12-12, game 2.26.0.0);
  an icon made for a bot that left no longer exists (E5d);
- **128 global and 128 player variables**, and every struct field is a
  variable (the port: `Round` costs 3, `Circle` 2, `Countdown` 1).

A pool's size, a budget's ceiling and which entities count against it
depend on the mode and on measurements not yet made. A library that
declares its own pool fixes those numbers for every mode that mentions it.

## The options

### (a) Libraries own types and functions; the mode owns every variable and every rule

Stateful libraries ship as official packages (or unstable std modules,
below) whose types the mode declares. Where a rule is needed, the library
documents it as a **glue rule**: a numbered snippet of one to three lines
that calls one library function, which the author pastes
(`rule "fx: cleanup on death" on died(...) { fx.release(event_player()); }`).

- **Compiler:** nothing.
- **Fit to the evidence:** everything koth needed. Every `entity` and `ui`
  need above has a home: handles, pools and budgets are mode-declared
  values of library types, sized by the mode; cleanup and per-player panels
  are glue rules; the throttle is a library function the mode's rule calls.
- **Cost:** only what the mode declares and calls, visible in its own
  `stats`; the per-function cost table (D0.3) covers every call.
- **Risks:**
  - *A missing glue rule fails silently.* Nothing reports it: a missing
    death cleanup leaks entities towards the 128 cap, a missing leave
    cleanup leaks them for the rest of the match, and the mode works until
    the cap is reached, perhaps only in a full lobby late in a match.
  - *Pasted glue goes stale.* A glue rule is a copy in the mode. When a
    library function it calls is renamed, takes another argument or needs a
    second call, the copy is not updated with the library; a removed or
    renamed function fails to compile (good), but a changed meaning does
    not.
- **Mitigations:** glue rules are few, numbered and named in each
  library's page, and each calls exactly one library function, so the
  call is the contract and the library versions it like any API (a
  changed meaning is a new function); the library's simulator tests and
  example mode use the same snippets, so a wrong one fails a test; a
  library can expose a check (`fx.live()`) for the author's own `#[test]`.
  And a **lint** (a warning, proposed, not built): a library marks what a
  type needs (for example `Pool` needs `release` called from an `on died`
  and an `on player_left` rule), and the compiler warns when a mode
  declares a `Pool` but no rule of those events calls `release` on it.
  That is far less compiler work than hooks (one check over calls the
  compiler already resolves) and turns the silent failure into a
  diagnostic.
- **Principle 3:** fully met with no new machinery: simulator tests are
  modes with the glue rules; the in-game sheet runs the same; the cost
  table is per function; the docs show the glue; E1 uses it.

### (b) Hooks: a library rule over a type the mode registers

For example `impl Pool { #[on(died)] fn release_dead(&mut self) { ... } }`:
for each mode variable of type `Pool`, the compiler generates one rule on
that event calling the method on that variable.

- **Compiler:** a new attribute and event vocabulary; rule generation per
  variable (like `#[each]`), for globals and player variables, arrays of
  structs and packages; pruning; debug information and source maps for
  rules nobody wrote; `stats`, `cost` and `tree` attributing generated
  rules to the type; the language server; diagnostics; docs. Weeks, and
  language surface that is hard to take back once modes depend on it.
- **Fit:** removes the forgettable glue for cleanup and per-player panels.
  Nothing in koth needed it.
- **Cost and clarity:** rules appear in the output that the author did not
  write, one per variable per event, each with its own condition checks.
  Their order against the author's rules on the same event (both on
  `died`) decides what each sees, and must be specified and tested.
- **Principle 3:** needs new reporting (a hook's cost per registered
  variable) before a library using it can have a correct cost table.

### (c) Relax std's rule

Let std modules declare variables and rules, pruned when unused like any
package's.

- **Compiler:** almost nothing (std is already a package in all but name).
- **Fit:** gives std a place for the throttle and a registry, but does not
  answer fact 3: a std rule still cannot touch the mode's variables, so
  cleanup of mode-held handles still needs glue or hooks.
- **Cost:** library-owned state is sized by the library, not the mode,
  against 128-slot budgets the mode also spends; and std is versioned with
  the compiler, so a change to its state layout is a compiler release.
  phase3.md already admits new libraries to stable std only after two
  outside modes use them, so in M2 nothing new would be stable std anyway.

## Recommendation

**(a)**, with one rule stated for every official library:

> A library gives types and functions. The mode declares every variable
> (with the library's types) and writes every rule. Where a rule is needed,
> the library documents it as a glue rule that calls one library function,
> and the library's tests and example mode use exactly that snippet.

**What the koth evidence can and cannot decide.** koth needs no entity
cleanup and no per-player panels, the two needs hooks exist for, so its
port cannot choose between (a) and (b): it shows only that std's types
work without library rules for a mode like koth. The choice between (a)
and (b) rests on the D1 needs above and on cost, and is tested when
`entity` and `ui` are used by E1 and the design partners (the triggers
below).

Why (a): it is the only option the koth port and the D1 needs fully support
without compiler work; it keeps every number the limits depend on (pool
sizes, budgets, which entities count) in the mode, where the unmeasured
entity and text questions can be answered per mode; it keeps cost visible
in the mode's own `stats`; and it leaves (b) open, because hooks would call
the same functions the glue rules call.

Keep (b) as the planned escalation, with the triggers below. Do not relax
std's rule (c) now: it does not remove the glue for mode-held state, and it
moves state sizing into the library.

### Consequences

- **Compiler:** no change for this decision. What the port found in the
  compiler belongs elsewhere: struct fields nothing reads still take a
  variable each (F1, `Round`; an F-workstream measurement). Two
  formatter defects it found are fixed on this branch (friction log,
  tooling 1–2).
- **Packages and std:** no change to either system. Where `entity` and `ui`
  ship is the owner's existing choice (official packages or unstable std
  modules). Under (a) both work, with one difference that matters for
  adoption: **the playground compiles std but not packages**, so an
  official package cannot be tried in the browser (there is no `bundle`
  yet). If the libraries should work in the playground and in the A3
  first-hour test, ship them as unstable std modules; under (a) that needs
  no change to std's rule, because they declare nothing.
- **Docs:** each library page gets a "Rules you write" section listing its
  glue rules; `docs/std.md` keeps its rule and links this note; the
  Principle 3 checklist gains one item: "every glue rule is in the
  example mode and in a simulator test".
- **Existing programs and migration:** none. If (b) comes later, a glue
  rule becomes removable (the hook calls the same function); `overrust fix`
  could remove the duplicates.
- **D2 inputs from the port** (not decided here): a phase set the mode
  chooses, or overtime in `Round`; `Countdown::pause` and a documented
  "wait on it" pattern; `show` helpers that take options and return the
  handle; a circle of constant radius; HUD helpers over the mode's values.

### What would change the decision

- **Towards (b):** a forgotten or mis-copied glue rule causes a defect in
  E1, a migration study (E2) or a design partner's mode; or a typical mode
  needs more than about three glue rules per library; or design partners
  say the glue is the part they get wrong.
  *Recorded 2026-12-13:* the first library, `std::entity`, ships four
  numbered glue rules (E1 to E4, five rule bodies), and E2 is a protocol
  (a flag, a one-second wait, a re-loop), not one call; each further pool
  adds a line to E1, E2 and E3. That meets the second trigger. The lint
  that was to make a forgotten glue rule a diagnostic is not built
  (docs/std/entity.md, "Diagnostics"). Whether this moves the decision
  towards (b) is the owner's; the library stays unstable meanwhile.
  `std::ui` adds two more (U1, U2), so a mode that uses both libraries
  writes six numbered glue rules, and its round start raises both reset
  flags.
- **Towards library-owned state (a package that owns a registry or a
  budget, or (c)):** the leaver's player variables cannot be read on
  `player_left` (now measured, question 8) *and* a mode-declared registry
  costs too many variables; or the caps, now measured as one server-wide
  pool for texts and one for effects, beams and icons (E1, E2, 2026-12-12),
  are judged to need one owner of the count, safer than many.
- **Towards std placement for `entity`/`ui`:** the owner wants them in the
  playground before packages are.
