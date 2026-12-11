# Phase II: compiler and language

_Started 2026-12-02, after 1.0.0-rc.1. Owner: compiler and language
(Session 1). Simulation, runtime fidelity and the load model are planned
separately (Session 2, `docs/design/simulator-fidelity.md`)._

**Closed 2026-12-11** at `phase2/main` `d737a83`
([final qualification](../qualification/phase2-final.md), with every
accepted limitation, deferred feature and trade-off). Not yet released.

The original roadmap ([ROADMAP.md](../ROADMAP.md)) made OverRust a
competitive alternative to OverPy. Phase II aims to make it the tool a
Workshop developer prefers: the language says more, the output costs
less, every client language works, OverPy projects keep working, and the
editor helps at every step.

## Principles

* **Independent implementation.** No competitor code or data tables.
  Game data comes from the game, through probe pastes in `verify/`.
* **Correct first.** Every new lowering is checked by the differential
  generators and the simulator, and every Workshop behaviour it relies on
  by an in-game check before it is on by default.
* **Cheap to run.** Compile time and memory stay where they are (the
  1,000-rule benchmark: about 30 ms and 17 MB). A feature that costs
  more is opt-in or made cheap first.
* **Efficient output.** A new representation is on by default only where
  it does not cost elements or server load. Where only the game can say,
  it waits for a measured price.
* **Packages, not increments.** Each package below is one branch
  (`p2/<topic>` from `phase2/main`), qualified as a whole and merged into
  `phase2/main` with a merge commit. Nothing reaches `main` without
  approval.

## What the inventory found

The three sources are [STATUS.md](../STATUS.md#known-limitations), the
OverPy matrix, and a read of the code (2026-12-02):

* **Structs** are scalar-replaced, one variable per field, so a mode with
  a few structs runs out of the 128 variables. Arrays of structs are
  struct-of-arrays with `push`, `remove_at`, `len` and `for` only (E0335
  for the rest), because a closure binds one `Current Array Element` and
  no single array holds a whole element.
* **Calls** use pinned slots per parameter and result. Recursion that
  reads a value after its own call is refused (E0464). Concurrent waiting
  subroutines share parameters (W0109), and the subroutine's own locals
  that live across a wait are shared without a warning. **Any** call
  counts as a yield, so every caller local live across a call becomes
  persistent even when the callee never waits.
* **Allocation** is interval colouring on lexical live ranges, optimal
  for that model. It loses on loops (a local's range is extended to the
  loop's end), on locals assigned again before they are read, on
  non-waiting calls (above), and on the hoisting pool, which is separate
  and can duplicate up to 8 variables. E0500 names no locals.
* **Types**: no `Option`, `null` is `Any`, four of six handle types
  cannot be written, enums have no payloads, `match` has no
  exhaustiveness, closures exist only as array-method arguments, there
  are no generics or traits, and `const` tables are pasted at every use.
* **Localisation**: none. One English name per catalog entry, English
  keywords in the emitter and parser, ASCII-only case folding. OverPy
  writes every client language and has translated mode strings.
* **OverPy**: 92 of the 100 corpus programs OverPy compiles also compile
  with OverRust (89 identical, 3 different by design). The 8 refusals
  are `#!postCompileHook` (2), translations (2), `Texture` (2),
  `__script__` (1) and a constant removed from the game (1, cannot be
  fixed). Partial or missing beyond the corpus: `debug()` and its
  stringifiers, `compressed`, string-width functions, three directives,
  `@NewPage`, more string entities, game-string validation.
* **Editor**: the language server recompiles everything on every request
  and keystroke, ignores cancellation, and dies on a panic (release
  builds abort). There are no semantic tokens, workspace symbols, type
  hints or test lenses, and quick fixes are parsed out of message text.
* **Speed**: a rule of 32,000 `let`s takes 7.8 s (quadratic); hoisting
  rescans each block after every move; analysis is 7% of a compile
  against a 3% target.

## Packages

Ordered by dependency and by what the user named first. Each one lists
what it needs from the game (in-game checks the user runs, batched into
one sitting with Session 2's) and from Session 2.

### A. Data layout and calls (`p2/layout`)

The four representation items the user put first, which share the
lowering of places, calls and slots.

1. **Non-waiting calls are not yields.** A call to a subroutine that
   cannot wait (transitively) keeps the caller's locals ephemeral. Its
   own ephemeral locals are coloured against what is live across the
   call, using a per-subroutine summary of the slots it uses. Parameter
   and result slots of such subroutines are pooled, not pinned.

   _Status (2026-12-02):_ done ([qualification](../qualification/phase2-A1.md)).
   `verify/calls.ow` and `verify/audit.ow` were regenerated, and need an
   in-game re-run.
2. **Allocation.** The hoisting pool joins the allocator's ephemeral
   pool. Liveness is refined where the lexical model is loose: a local
   assigned before any read starts a new range, and a loop extends a
   range only when the local is read before it is written in the loop.
   E0500 names the locals and rules that hold the variables.

   _Status (2026-12-03):_ E0500 now names the bodies and locals
   (`docs/qualification/phase2-A2.md`). The other two parts are deferred
   until a measurement shows they pay. Hoisting takes only globals that
   are free anyway: on 1,068 programs it uses 2,267 temporaries, but
   folding them into the pool could save at most 60 (the sum of
   `min(hoist temporaries, pooled temporaries)`). The liveness
   refinements act on OverRust locals, and the corpus is OverPy, which
   has none. They wait for a corpus of native OverRust programs.
3. **Re-entrant calls.** E0464 becomes a spill: before a re-entering
   call, the caller pushes its live values onto a stack array (per
   player for player subroutines), and pops them after the call. Only
   recursive edges pay. Frame depth times size is checked against the
   1,000-element limit. W0109 also covers a subroutine's own locals
   live across a wait. Concurrent waiting calls of one global subroutine
   stay a warning: per-invocation storage costs a `Value In Array` on
   every read.

   _Status (2026-12-03):_ done for scalar values
   (`docs/qualification/phase2-A3.md`). The push goes before the
   argument writes, the pop is the n+1 actions right after the call, and
   the debug info names each saved value (`DebugInfo.spills`). A live
   array keeps E0464 until the game shows how arrays nest in an array.
   Calls that do not re-enter compile byte for byte as before. The depth
   is not known at compile time, so the 1,000-element limit is checked in
   simulated games (W0652), not by the compiler. Overlapping waiting
   recursion warns (W0110). Fixing the read analysis found an rc.1
   miscompile: a `for` counter live across a recursive call was lost.
4. **Arrays of structs, every method.** Closures over a struct element
   bind it as an aggregate read through an index array: `filter`,
   `sorted`, `sort_by`, `shuffled`, `slice`, `any`, `all`, `contains`,
   `index_of`, `first`, `last`, `random`, `map` to a scalar, and the new
   `find`, `min_by`, `max_by` and `sum` (also for plain arrays).

   _Status (2026-12-09):_ done. Everything but `sum` was done on
   2026-12-04 (`docs/qualification/phase2-A4.md` and
   `docs/qualification/phase2-A4-picks.md`).
   `find`, `min_by` and
   `max_by` give what `first()` gives when there is no element (0, every
   field 0), not an `Option`: `first()` has no `Option` either, and
   package B should change them together if it adds one. Which element of
   several with the same least or greatest key `min_by` and `max_by` give
   depends on how the game's sort orders ties, which is not checked.
   `sum()` and `sum_by(|x| ..)` are a loop into a temporary, adding in
   index order (`docs/qualification/phase2-A4-sum.md`); a bare `sum()`
   adds two elements an iteration. A loop cannot go in a condition, a
   closure or a HUD argument (E0537). The in-game check is row 2d of
   the sitting (`verify/struct-arrays.ow`, now with `sum` rows).
5. **Packed structs (opt-in).** `#[packed]` on a struct, and
   `--experimental packed-structs` for every struct: the fields of a
   global, player or local struct live in one array variable. Copy and
   `==` get cheaper, field reads dearer (+3 elements, and a
   `Value In Array` the load sitting has priced at +12.6 per value).
   Arrays of structs stay struct-of-arrays (packing them would need
   nested-index writes, which the Workshop lacks). The default follows
   Session 2's per-tick prices of indexed reads and writes.

   _Status (2026-12-03):_ done as opt-in
   (`docs/qualification/phase2-A5.md`). Every packed variable is written
   whole first, so field writes stay in range. A whole copy is one
   action, and `==` stays field by field (comparing arrays is not
   measured). The flag packs `global` and `player` variables, not
   locals. Default output is byte for byte unchanged. On the behaviour
   programs it saves a variable per struct variable at 1–60% more
   elements. Arrays R6 and R7 passed in game on
   2026-12-10 (`verify/arrays.ow`); the default stays off until load
   sitting 2 prices indexed reads and writes.

Needs from the game: array edge cases the frame stack and packed fields
use (writing past the end, negative indices, nested rows, aliasing),
through Session 2's array paste. Needs from Session 2: per-op prices of
indexed reads and writes, and the debugger's view of packed fields and
spilled frames (the format is proposed before it is built).

### B. Types (`p2/types`)

1. **Typed handles**: every handle type can be written (`DamageModId`,
   `HealModId`, `DotId`, `HotId`, a health-pool id), and handles are not
   interchangeable.

   _Status (2026-12-04):_ done ([qualification](../qualification/phase2-B1.md)).
   Handles were already distinct types; four could not be named, and the
   health pool was `Any`.
2. **`Option<T>`**, lowered to the value or `null`: `if let Some(x) =`,
   `let Some(x) = .. else { .. }`, `?` in rules (`Abort If`) and inline
   functions, and an error when a possibly-null value is read as a
   struct or player.

   _Status (2026-12-05):_ first part qualified
   ([phase2-B2.md](../qualification/phase2-B2.md)): the type, `Some`,
   `None`, `if let`, `else if let`, `let .. else`, `is_some`, `is_none`,
   `unwrap_or`, and the error (E0313, E0419, E0451 with help) when an
   option is used as what it holds. `Option<Player>` only, and no option
   in an array, until the sitting's Null readings (row U) admit more.
   _Status (2026-12-07):_ second part
   ([phase2-B2-part2.md](../qualification/phase2-B2-part2.md)): `?` in
   rules, inlined functions and subroutines, `match` on `Some`/`None` as
   a statement or a value, and `if let` as a value.
   _Status (2026-12-09):_ third part
   ([phase2-B2-part3.md](../qualification/phase2-B2-part3.md)): `if let`,
   `let .. else` and `match` (statement or value) read a plain variable
   itself instead of a copy of it when nothing in the scope of the name
   writes it, waits, calls a function or subroutine, or loops. Left: `?`
   still copies (its value is used by the rest of an expression, which
   this analysis does not bound), and so does any source that is not a
   plain name.
3. **Exhaustive `match`** over enums (no `_` needed when every variant is
   covered), and **enums with payloads** stored like structs (a tag and
   the union of fields), so state machines carry their data.

   _Status (2026-12-05):_ exhaustive `match` qualified
   ([phase2-B3.md](../qualification/phase2-B3.md)): a
   `match` used as a value needs no `_` when its arms name every variant
   of a user enum, or `true` and `false`; E0489 lists the cases left
   out; a function may end with a `match` as its value.

   _Status (2026-12-08):_ second part
   ([phase2-B3-part2.md](../qualification/phase2-B3-part2.md)): enums with
   payloads, stored as a tag and shared slots, built with
   `State::Cooldown(5)`, taken apart by `match` and `if let`, compared
   with a variant that carries nothing; and W0111, a warning for a
   `match` statement that leaves cases out. Qualification numbers wait
   for Session 1. Left: a `match` or `if let` that produces an enum
   value (as for structs), and `let` patterns.
4. **Closure parameters on `fn`**, inline only: a function can take
   `|p| ...` and the call substitutes it, so std and users can write
   `count_where`, `max_by` and friends. Runtime closures stay refused.

   _Status (2026-12-08):_ done on `p2/closure-params`; the note records no
   in-game check ([phase2-B4.md](../qualification/phase2-B4.md)):
   `pred: fn(Number) -> Bool` parameters, closure literals or
   forwarded closure parameters as arguments, `pred(x)` and
   `arr.filter(pred)` inside, `std::array` (`count_where`, `any_where`,
   `all_where`, `sum_by`), errors E0530 to E0534. Captured locals are
   read only. Left: a named `fn` passed as a closure, closures with
   statements, closures over struct values that return a struct, and
   generic closure types (package F).
5. **Compile-time expansion**: `#[each(team: Team1 | Team2)]` on rules
   and items, so paired rules and counters are written once.

   _Status (2026-12-08):_ implemented
   ([phase2-B5.md](../qualification/phase2-B5.md)): on a `rule`, a
   variable, a `fn` or a `const`; one or several parameters (the
   product, up to 64 copies), alternatives that are constants, names or
   paths; `{param}` in identifiers and rule titles; E0340 to E0346;
   diagnostics point at the source and name the copy. Left: `#[each]` on
   methods, structs and enums, and `{param}` in strings inside bodies.
6. **Constant tables**: a `const` array used more than once lives in one
   global, set at start, when that costs fewer elements
   ([phase2-B6.md](../qualification/phase2-B6.md)): `--experimental
   const-tables`. `verify/const-tables.ow` passed in game (7 of 7); the
   load A/B of 2026-12-10 did not demonstrate neutrality, so it stays
   experimental under every goal (decision in phase2-B6.md).

### C. Localisation (`p2/locale`)

1. **Probe pastes** (`verify/locale/`): one paste per catalog class that
   uses every action, value, enum variant, event, filter and keyword in
   a known order. The user pastes each in an English client, switches
   the text language, and copies it back out, for each of the 15
   languages. A generator aligns the result with the catalog and writes
   `catalog/locales/<lang>.tsv`, our own data. The same sitting reads
   the game-string list, `Texture` names, settings keys and how each
   language writes numbers.

   _Status (2026-12-03):_ the pastes and the aligner are done
   (`verify/locale/`, the `locale_probe` and `locale_align` examples;
   [qualification](../qualification/phase2-C1.md), [presets](../qualification/phase2-C1-presets.md)). The tables were
   built from the sitting of 2026-12-08 (below). `Texture` names are not
   in the pastes: the catalog does not list them (D1).

   _Tables (2026-12-08):_ `catalog/locales/<lang>.tsv` for the 14 other
   languages, with the 33 statistics of a second sitting
   ([qualification](../qualification/phase2-C-tables.md)). Melee Final
   Blows is not in the game; ru-RU hero names and the tr-TR Hero/Hero Of
   name clash do not read back yet.

   _Reading every language (2026-12-08):_ the three defects that table
   sitting found are fixed, and every element reads back in all 15
   languages ([qualification](../qualification/phase2-C-reader.md)).
   Where languages write the same keywords and event names (ru-RU and
   es-ES write English ones), the one knowing more of the text's names
   is read. A name a language gives two elements is read by its
   arguments (tr-TR `Kahraman` is Hero for a hero, Hero Of for a
   player); one nothing tells apart is refused when writing (E0520:
   seven pairs in de-DE, ja-JP, pl-PL, th-TH and tr-TR). A Balanced
   Overwatch mode whose name is its base mode's reads as the base mode,
   which the game holds it as; only the Balanced mode is refused
   (2026-12-09). The tables are built in, and `decompile` reads every
   language by default. The settings block follows below.

   _Modifications (2026-12-08):_ the three modifications with no
   operator (`Modify Player Variable(.., Append To Array, ..)` and the
   two at-index forms) are in every table, from a sitting that also
   copied every settings page in all 15 languages
   ([qualification](../qualification/phase2-C-modify.md)). Those copies
   are the evidence for the settings names.

   _Settings (2026-12-08; tables rebuilt 2026-12-09):_ a settings table
   per language (`catalog/locales/settings/`, from the `settings_align`
   example), and the settings block translated whole when written (E0520
   for a name the table lacks) and when read (W0708 when it cannot). The
   game sorts a copied block's entries by their translated names, and
   most entries share a value, so one copy proved only 104 entries; five
   presets in which each entry of a block is present in a different set
   (`bench/settings_presets.py`), copied in all 14 languages, prove 467
   to 469 of the 472 settings the copies show. Hero and map list names
   (two so far) still need presets of their own
   ([qualification](../qualification/phase2-C-settings.md)).

   _Preset variant (2026-12-07):_ a client in another text language
   takes a mode only as a saved preset, and a mode with a script error
   cannot be saved, while the game refuses `Current Array Element` and
   `Current Array Index` outside an array. `locale_probe --preset`
   writes the paste that holds them with each wrapped as
   `Mapped Array(Global.p0, <value>)` (`probe::preset_variant`); the
   aligner takes a value out of exactly that wrapper, in the copy's own
   language, and of nothing else.
2. **Writing**: `--workshop-language <lang>` on `compile`, the language
   server and the playground, with every keyword, name and setting from
   the tables, and the infix forms where a language's names clash
   (Japanese Add and Append).

   _Status (2026-12-03):_ `compile --workshop-language` is done for
   English and for a table file (`overrust_catalog::locale`;
   [qualification](../qualification/phase2-C2.md)). A table is taken
   only whole, and what it cannot write is E0520, never English mixed
   in. Still open: the language server and the playground. The built-in
   tables are done (2026-12-08): `--workshop-language de-DE`. The
   settings block is written through the language's settings table
   (2026-12-08), which names only what the copies proved.
3. **Reading**: the parser and decompiler accept text from any client,
   detecting the language from its keywords, with Unicode case folding
   and separators.

   _Status (2026-12-04):_ done for the languages whose tables are given
   (`parse_workshop_in`, `decompile --workshop-language`;
   [qualification](../qualification/phase2-C3.md)). English reads exactly
   as before. The language is told from the block keywords and event
   names; names are matched per class, longest first, with Unicode case
   folding; a name a language gives two elements is an error naming
   both. Event filters and the game's strings come back under their
   English names. A settings block in another language is read back
   into English by its settings table (2026-12-08), or kept as written
   (W0708) when the table cannot read all of it.
4. **Translated strings**: `tr!("key")` with one table per language (in
   the package, gettext `.po` files), the viewer's language detected at
   run time from a localised string the client evaluates, and OverPy's
   `_()`, `t"..."` and `#!translations` lowered onto it.

   _Status (2026-12-04):_ the compile-time half is done (`tr!`,
   `--translation FILE.po`, OverPy's `#!translations`, `_("...")`,
   `_("context", "...")` and `t"..."`;
   [qualification](../qualification/phase2-C4.md)): a build is written in
   one language. Choosing one per player waits for the language probe in
   the sitting.

   _Per player (2026-12-10; read 2026-12-11 in one client, in English and
   then French: every text chose the client's language; L3 (the in-world
   text) passed in the English client on 2026-12-11; two clients of
   different languages at once remain unread, so it stays opt-in):_
   `--per-player-language` with one or more `--translation` tables writes
   each translated text as a choice made where it is shown, from the
   viewer's game strings, whose lengths row 2j measured in all 15
   languages ([qualification](../qualification/phase2-C4.md#per-player-at-run-time)).
   ko-KR writes those strings in English, so nothing measured tells its
   players from en-US ones: they see the `en` table, never a `ko` one
   (W0438). es-ES/es-MX and zh-CN/zh-TW are one choice each. Opt-in until
   row 2p (`verify/translations.ow`) shows two clients of different
   languages in one lobby each reading their own; texts shown outside a
   HUD or in-world text (messages, stored values) are read there too.

Needs from the game: the probe sitting (about 15 copy-and-paste rounds),
and checks of the language detection.

### D. OverPy parity (`p2/overpy`)

1. `Texture` names, the game-string list and string entities from the
   locale probes, with game strings validated in both languages.

   _Status (2026-12-10):_ not done. `Texture.NAME` is refused (E0949):
   OverPy's id table cannot be copied and no table of our own has been
   read from the game; a tag can be written in a string with
   `#!setupTags`. `\&name;` entities are read only for the names OverPy's
   documentation gives. Deferred (decision of 2026-12-10): only OverPy's
   own table says which id each of its names means, and it may not be
   copied, nor reproduced by running OverPy over every name.
2. `debug()`, `arrayToString`, `buttonToString`, designed afresh.

   _Status (2026-12-04):_ waits on the sitting. OverPy's output for them
   (read as a black box) relies on game behaviour nobody has measured:
   how arrays, vectors and Null are written into a Custom String, and
   what `Count Of`, `First Of`, `Value In Array`, `And`, `Or`,
   `If-Then-Else`, `String Split`, `String Replace`, `String Slice` and
   `Mapped Array` do with values they were not made for (a number for
   an array, `Empty Array` for a text, a text for an array), and what
   `Input Binding String` gives. Row 2k of the sitting
   (`verify/render.ow`, V1 to V22) shows each of these; a design of our
   own may need fewer of them. Until then they stay refused (E0971); the
   only corpus program that uses them is OverPy's own
   `tests/translations.opy`, which is refused for `_` of run-time values
   too (C4 chooses among literal texts only).

   _Status (2026-12-10):_ done, merged into phase2/main
   ([qualification](../qualification/phase2-D2.md)), from the readings of
   2026-12-05: the three compile, built only on `Count Of`, `Value In
   Array` within the array, `If-Then-Else`, `== Empty Array` and Custom
   Strings at most five deep. They rest on none of `And`/`Or` as values,
   `String Split`/`Replace` by a vector or an array, `Mapped Array` of a
   text or a binding's length. E0971 is retired. The differences from
   OverPy are listed in `docs/overpy.md`. No OverRust surface: `format!`
   already writes values, and no Phase II item asks for one. The
   simulator now writes values into a Custom String as the game did.
   `verify/debug.ow` read 2026-12-11: every row matched its prediction but
   D9 (the screen edge cuts it) and D10 (first read 0, as the paste took
   the host too early; the follow-up check, with the wait for the host,
   read the name). `translations.opy`
   is still refused, for C4's run-time `_()` (E0973) only.
3. `#!postCompileHook`: hooks that only reformat are accepted with a
   warning, and others run only with `--allow-hooks`, as an external
   command the user names (no JavaScript engine in the binary).
   `__script__` likewise runs only with `--allow-scripts`, through a
   `node` the user has. Without the flag, both are refused as now.

   _Status (2026-12-04):_ done, matched against OverPy 9.7 as a black
   box ([qualification](../qualification/phase2-D3.md)). Both run with
   Node.js 22.13 or later under its permission model, `__script__` with
   `--allow-scripts` and hooks with `--allow-hooks`. No hook is accepted
   without the flag: whether a hook only reformats cannot be known without
   running it. A `#!define` inside brackets is now read as OverPy reads
   it, not as a comment.
4. `compressed` with our own encoding; string-width functions from a
   width table measured in game.

   _Status (2026-12-11):_ both parts are done.
   `compressed` is done and passed in game (row 2s, K1 to K16, 2026-12-11,
   `verify/compressed-observed.txt`; a width-1 vector bug found by review fixed and
   covered at every kind and width)
   ([qualification](../qualification/phase2-D4-compressed.md)): an
   encoding of our own, 35 ASCII characters decoded with `String Split`,
   `Index Of String Char` and `Char In String`, the simulator decoding it
   identically; `verify/compressed.ow` asks the game whether it keeps
   every character. Where it would not save elements, or a value is not
   exact, the plain array is written (W0906, with the reason).
   `strVisualLength`, `spacesForLength` and `spacesForString` are worked
   out when compiling from the HUD text font's widths read in game on
   2026-12-11 (368 characters, `verify/widths/observed/widths.tsv`, in
   1/512 em, embedded in the compiler), with padding of measured Unicode
   spaces whose error is at most 16 units (1/32 em). `createCasedProgressBarIwt`
   is written as OverPy writes it for a text with no lowercase letter; a
   lowercase letter needs the widths of its look-alike glyphs (E0977). A
   character not in the table is an error naming it, never a guess. The
   header font is not covered (a different typeface), and neither is
   kerning. See [the qualification note](../qualification/phase2-D4-widths.md).
5. `#!rulePrefixTemplate`, `#!debugElementCount`, `@NewPage`; `migrate`
   writes OverPy's `switch` as a `match`.

   _Status (2026-12-04):_ done, matched against OverPy 9.7 as a black
   box (`docs/qualification/phase2-D5.md`): the template with its
   variables and expressions, the default naming of unnamed and
   delimiter rules, page padding, element-count comments, and a switch
   nested in a case migrated as a `match` of its own.
6. The corpus is re-run, with the goal of no refusals other than the
   removed constant.

   _Status (2026-12-04):_ re-run ([qualification](../qualification/phase2-D6.md)).
   OverPy's light colours and continued defines used inside brackets are
   done. What OverRust still refuses that OverPy compiles waits on other
   items: `Texture` (D1, deferred), and `_` of a run-time value or
   `#!translateWithPlayerVar` (C4 chooses per player among literal texts
   only, since 2026-12-10). `debug()` (D2) and `compressed` (D4) were done
   after this re-run, which predates them. Filling strings to 128 characters as OverPy does
   (`long-strings`, check A15 passed) is a default since
   [the promotion](../qualification/phase2-long-strings.md).

### E. Developer experience (`p2/dx`)

1. **Language server**: an incremental project cache (parse and analysis
   per file, recompiled on change with a debounce, cancellation), and an
   unwinding build so a panic fails one request instead of the server.

   _Status (2026-12-08):_ done, on `p2/lsp-cache`
   ([qualification](../qualification/phase2-E1-E2.md)). The cache is per
   program, not per file: a result is kept with the hash of every file it
   read and is dropped when one differs, so a change recompiles its own
   program only (the parse of the unchanged files is not reused). The
   release profile unwinds; every request and compile runs under
   `catch_unwind`. A compile in progress is not interrupted: cancellation
   is of work not yet begun.
2. **Features**: semantic tokens, workspace symbols, type and
   parameter-name inlay hints, folding, call hierarchy, a "Run test" lens
   and VS Code Test Explorer, and structured fixes on diagnostics
   (`fixes` on `Diagnostic`, used by quick fixes and `--fix`).

   _Status (2026-12-10):_ done
   ([qualification](../qualification/phase2-E1-E2.md)): semantic tokens,
   workspace symbols, type and parameter-name hints, folding, call
   hierarchy, a Run test lens, VS Code Test Explorer (on
   `p2/test-explorer`: a test controller fed by the server's
   `overrust/tests` request, one `overrust test --filter NAME --exact`
   per test; checked by node tests with a stand-in for VS Code and by an
   integration suite in a real VS Code 1.150.0 extension host), and fixes for
   E0100 (a missing `;`, `=` in a condition) and, as guesses, E0301,
   E0320, E0410, E0420 and E0443. The server shows no Workshop text, and a
   project has no language setting of its own (`--workshop-language` is a
   `compile` option), so the C2 remainder does not apply.
3. **Diagnostics**: `overrust --explain CODE`; analysis findings name the
   rules an inlined function belongs to; expression functions take a
   temporary for an expensive argument instead of duplicating it.

   _Status (2026-12-04):_ `overrust --explain CODE` is done
   ([qualification](../qualification/phase2-E3-explain.md)), and analysis
   findings name the rules an inlined function was found in
   ([qualification](../qualification/phase2-E3-inlined-rules.md)).
   _Status (2026-12-05):_ the temporary for an expensive argument is done
   ([qualification](../qualification/phase2-E3-arg-temp.md)): `balanced`
   and `size` already took one, and `--goal speed` now does when every
   copy runs once per entry.
4. **Speed**: the quadratic `let` case, hoisting without rescans, and
   analysis back under 3% of a compile.

   _Status (2026-12-04):_ long rules are linear: a rule of 32,000 `let`s
   compiles in 0.15 s instead of 6.1 s, with the same output
   ([qualification](../qualification/phase2-E4-speed.md)). Hoisting
   rewrites and rescans only what a move changes
   ([qualification](../qualification/phase2-E4-hoist.md)). Hoisting was
   never the slow part: on the test and corpus inputs most of a compile
   (75%) is the simulated profile that the `balanced` goal runs, which
   is Session 2's to speed up. The analysis measured 1.8% and 4.3% of a
   compile in two noisy runs; the 3% target is not settled.

### F. Generics and traits (`p2/generics`)

Monomorphised at inlining, which the design already does for untyped
parameters: generic functions and structs (`Pool<T>`, `Ring<T>`), traits
with methods resolved at compile time, and `impl` on built-in types
(`impl Player { .. }`). The largest change to `types.rs`, so it comes
after B has settled `Option` and payload enums.

_Status (2026-12-10):_ done, merged into phase2/main
([qualification](../qualification/phase2-F-generics.md)): generic
functions and structs, traits with default methods and bounds, and
`impl` on built-in types, all statically dispatched. Associated types,
const generics, generic enums, `where` clauses and `dyn` are not in it.

## Order and dependencies

```text
A (layout, calls) ──┬──────────────▶ B (types) ──▶ F (generics)
                    │                    ▲
probe pastes (C1) ──┼─▶ in-game sitting ─┴─▶ C (locale) ──▶ D (OverPy)
                    │      (with Session 2's array and load checks)
E (dx) ─────────────┴── runs alongside, merged when each part is done
```

* A first: it is what the user named first, and B's payload enums and
  `Option` reuse its places and storage.
* The probe pastes are built while A is under way, so one in-game
  sitting serves C, D and Session 2's array checks.
* C before D, since `Texture`, game strings and OverPy's translations
  come from the same data.
* E is independent and goes in pieces.

## Qualification of each package

* `cargo test --workspace`, debug and release; clippy, fmt, MSRV.
* The differential generators at 2,000 programs each, extended to the
  new constructs; fuzzing at 200,000.
* Output byte-identical to `phase2/main` on the corpus, Workshop and
  OverPy inputs where the package should change nothing, and a measured
  element and variable change where it should.
* The benchmarks: compile time and memory within noise of rc.1.
* A qualification note in `docs/qualification/`.

## Tried and not adopted

* Profile-guided compile on the measured join: the decision aids stay on
  the same-tick join (`Scenario::config_for_decisions`). Moving them
  made some compiles worse under the compiler's own objective
  ([phase2-profile-join.md](../qualification/phase2-profile-join.md)).
