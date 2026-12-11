# Qualification: Phase II D2, OverPy's `debug`, `arrayToString` and `buttonToString`

_2026-12-10, branch `p2/d2-debug` from `phase2/main` `070f431`.
Package D item 2 of [docs/design/phase2.md](../design/phase2.md); the
readings it rests on are [phase2-D2-readings](phase2-D2-readings.md)._

## What is new

The three helpers compile (they were refused with E0971, now retired),
designed from what the game showed in row 2k of the sitting of
2026-12-05 (`verify/render.ow`, V1 to V22; the answers are now kept in
`verify/render-observed.txt`). OverPy was run only as a black box
(`C:\OverRust-durable\qual\overpy-d2-2026-12-04\probes`): its output
tells what the helpers mean, not how ours are built.

| Helper | OverRust writes | Rests on |
|---|---|---|
| `arrayToString(a)` | `[a0, a1, ...]`: element `i` is `If-Then-Else(Count Of(a) > i, Custom String(", {0}", a[i]), "")`, 12 of them and `, ...+n` for the rest, in a tree of Custom Strings three to a level (four deep). A value not known to be an array: `Count Of(a) == 0` and then `a == Empty Array` choose between the list, `[]` and the value itself | an array in a Custom String shows only its first element (V1, V2, V4), an empty one nothing (V3); a read past the end is 0 (V11), so each element is gated; `Count Of` of a number or Null is 0 (V7) and neither equals `Empty Array` (V8); six direct nests held 13 values (V16) |
| `debug(x)` | a HUD text on the left, sort order -9999, white, kept up to date, reading `source = value`; the value as `arrayToString` writes it with 6 elements, or as it is when known not to be an array | the same |
| `buttonToString(b)` | `Custom String("[{0}]", Input Binding String(b))` | the binding as text (V17) and written between brackets (V21: `[[LMB]]`) |

A value larger than one element is evaluated once: it is the element of
a `Mapped Array` over an array of one (whose result shows as its
element, V2). Inside a lambda it is read again instead, since a second
`Mapped Array` there is a nest the game refuses (nesting probes,
2026-12-10).

Not relied on: `And`/`Or` as values (V9), `String Split` on a vector or
Null and `String Replace` by `Empty Array` (V13 to V15), `Mapped Array`
of a text (V19), the length of a binding (V18), splitting on a private
use character (V20). OverPy's output uses all of these.

### Differences from OverPy (also in `docs/overpy.md`)

* A nested array shows its first element (`[1, 3]` for `[[1, 2], [3]]`)
  where OverPy writes `[1, …+1]`: telling an array element from a vector
  or a text would need `Count Of` of those, which is not measured.
* A mouse button's icon is bracketed (`[[LMB]]`) and modifier keys keep
  the game's names (`[LSHIFT]`), where OverPy writes the bare icon and
  `[SHIFT]`: telling an icon from a one-letter key needs the length of a
  backslash-prefixed key text, which the sitting did not read (V18 gave
  26 for the icon, which no plain rule explains).
* `debug` writes `source = value` on one line, without OverPy's em-space
  padding and look-alike letters; its layout was not read either way. A
  label over 60 characters is cut with `...`. The label is printed from
  the syntax tree, with a line break in a string as a space, and no
  backslash (V18 showed a backslash changing what follows).
* `...` is ASCII (OverPy writes `…`, which no paste has shown).
* Element counts are higher (`overrust stats`, the rule's 3 elements
  taken off): `arrayToString` of a variable is 270 optimised, against
  about 190 for OverPy's output (199 with its literal array and rule);
  `debug` of a variable 186 against about 172. That is the price of
  gating each element by `Count Of` rather than relying on reads past the
  end and on `String Replace` by `Empty Array`.

### Nothing left refused

Every part could be built from the readings, so no part stays refused.
E0971 is retired; wrong arguments are E0955 (`takes one value`), and
`debug(...)` used as a value is E0957.

### The simulator

The simulator wrote arrays into a Custom String as `{1, 2, 3}`, vectors
as `(0, 1, 0)`, held `0 == Empty Array` true and gave True or False from
`And` and `Or`, against V1 to V9. It now follows the readings, each a
ledger entry: `text.array` and `text.vector` (measured), `text.pattern`
(derived: a vector or an array as a `String Split` or `String Replace`
argument is its text, V13 to V15), `compare.empty-array` (measured, V8)
and `logic.operand` (derived from V9's four cases). Two empty arrays
compared no longer record `array.compare-arrays` (every candidate rule
holds them equal). `tests/render_paste.rs` now runs `render.ow` in the
simulator and requires V1 to V16 to read as the game read them (case
aside: the HUD font is all capitals). Not modelled: a player's bindings
and names (V17 to V22).

These are in `sim/**`, Session 2's area, and are sent for its review.

## In game

`verify/debug.ow` (from `verify/debug.opy`, README "OverPy debugging
helper checks") shows the three helpers' output next to the simulator's
prediction: lists of every kind, a vector, a text, True and a player in
an untyped variable (whose `Count Of` and `== Empty Array` are not
measured), a 240-character list (whether a text longer than 128
characters shows whole), and the four bindings.

It was read on 2026-12-11 (`verify/debug-observed.txt`, game 2.26.0.0,
English client). Every row matched its prediction except two. D9 shows
more than 128 characters before the screen edge cuts it, so the 240
characters are not all seen. D10 (the host's name) first read 0: the
paste took the host too early. The paste now waits for the host, and the
follow-up check read the name. D11 draws the mouse binding `[LMB]` as the
mouse glyph.

## Tests

* `overpy/lower/debug.rs`: labels, the HUD's arguments, binding once and
  not inside a lambda, no test for an array known to be one, Custom
  String depth at most 5, `buttonToString`, misuse (E0955, E0957), a
  user macro of the same name winning.
* `tests/debug_paste.rs`: the paste is the compiled source; the
  simulator shows each row's prediction, and `debug`'s three texts.
* `tests/render_paste.rs`: the simulator matches V1 to V16.
* `bench/opy_snippets.txt`: the three helper snippets are `!differs`
  (were `!reject`).

## The corpus and unchanged output

`compare.py` against `phase2/main` `070f431`
(`C:\OverRust-durable\qual\overpy-d2-debug-2026-12-10\compare.txt`):

* 469 OverRust inputs in the default, `--verbose-syntax` and
  `--portable` modes: identical but for one OverPy corpus program,
  `nebulaOW__parkour-framework/fake_ta.opy`, and two files derived from
  it in `bench/out/opy_diff` (`89.m.ovr`, `89.ow`); `--goal speed`:
  identical. 170 decompiled `.ow` files: identical. W06xx findings:
  unchanged.
* `fake_ta.opy` uses none of the three helpers: in the subroutine
  "Ability Count Text sub" a profile-guided hoist of `Event
  Player.Checkpoint > 8` and `Count Of(Global.CPposition) > 9` is no
  longer taken. Reverting each simulator change in turn isolates the
  cause: `And` and `Or` returning an operand (`logic.operand`). The
  condition `(Is Using Ability 1 || Ability Cooldown(Ability 1)) >= 1`
  of "Mission Uppercut & Headbounce" now compares the cooldown, as
  render.ow V9 says the game does, where it compared True. With the
  oracle's random per-tick ability state, the rule and the subroutine
  it calls then run more often, and the hoist no longer pays. The
  subroutine's own values are the same in both simulators. It is a
  default-output change from the simulator, for review before
  integration (trace: `C:\OverRust-durable\session-notes\d2-faketa-hoist-2026-12-10.md`).
* OverPy corpus, 121 programs: 87 compile before and after (91 with
  `--allow-scripts --allow-hooks`); only `fake_ta.opy`'s output changes.
  The one program that uses a helper, OverPy's `tests/translations.opy`,
  is still refused: no longer for `debug` (E0971), but for C4's run-time
  `_()` of a variable (E0973, six places, done separately on
  `p2/tr-runtime`), and for two gaps of its own that are not D2:
  `getAllPlayers` named without a call (E0942) and `bigMessage(text=...)`
  by keyword (E0955). OverPy compiles it.
