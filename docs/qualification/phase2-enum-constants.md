# Qualification: constant-only arguments are written as constants

_2026-12-04, branch `p2/enum-constants` (b4fc3a2, review fixes 0351a8c),
against phase2/main dff1a42. A fix found while writing the D2 paste._

## The bug

Some Workshop arguments take only a bare constant: a HUD location
(`Left`), an effect type, a wait behaviour and the like (`Literal` types
in the catalog). The game has no value of these types. OverRust refused a
constant passed through `as Any` (E0451), but not one chosen by an `if`,
a `match` or a variable:

| Source | Output before |
|---|---|
| `location: if n > 0 { HudLocation::Left } else { HudLocation::Right }` | `(Global.n > 0) ? Left : Right` |
| `location: match n { 0 => HudLocation::Left, _ => HudLocation::Top }` | `(Global.n == 0) ? Left : Top` |
| `let l = HudLocation::Left;` and `location: l` | `Global.l = Left;` and `Global.l` |
| `location: if true { .. } else { .. }`, or an `if` on a constant parameter | folded to `Left` when optimising; `True ? Left : Right` with `--no-opt` |

The decompiler already reads such text as an error ("must be a
`HudLocation` constant, written as one"), so the output did not even
read back. The D2 paste (`verify/render.ovr`) hit it: its unoptimised
output had an `If-Then-Else` for every HUD location.

## The fix

* A constant-only argument must be the constant itself (E0451), whatever
  its type, not only when it is `Any`.
* `let l = HudLocation::Left;` binds `l` as a name for the constant: no
  variable, and `l` is written as `Left` wherever it is used. Assigning
  to it is E0475. A `let` of anything else of such a type (an `if`, a
  `match`) is E0451, and the name is bound as an error so its uses add
  nothing.
* Untyped function parameters already substitute the constant, so
  `row(HudLocation::Right)` and `row(l)` still compile to `Right` and
  `Left`.

## Evidence

C:\OverRust-durable\qual\enum-constants-2026-12-04 (SHA256SUMS). Base:
`bin/overrust-a4p-cc3ed5e.exe` (phase2/main dff1a42's compiler: later
commits changed tests, verify/ and docs only). New:
`bin/overrust-enum-0351a8c.exe`. The runs of b4fc3a2 were stopped when
the review fixes came and are kept in `prev-b4fc3a2/`.

| Check | Result |
|---|---|
| Compiled output, four modes, 424 OverRust inputs | identical except the new `tests/cases/enum-constants.err.ovr`, which the base compiles (exit 0) and the branch refuses |
| Decompile, 106 `.ow` files | identical |
| OverPy corpus, 121 programs, compile and migrate, with and without scripts and hooks | identical |
| `overrust simulate` and `overrust cost` | identical except `enum-constants.err.ovr` |
| `tests/enum_constants.rs` | a bound or passed constant is the bare constant with and without optimisation |
| Error cases (`tests/cases/enum-constants.err.ovr`) | `if`, `match`, a constant `if`, a stored choice, an assignment, through an untyped parameter, an array element, `wait`'s behaviour, `play_effect`'s type |
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite (0351a8c) | 86 suites, 882 tests, all ok |
| Review (rust-reviewer agent) | no critical or high findings and no regression found; fixed: the E0475 note now names these `let`s, missing cases added |

No program in the repository or the corpus used any of these forms.

## Not done

* A constant-only value used as a value through `Any` (`let s: Any = l`,
  or `HudLocation::Left as Any` in a `format!`) still compiles to the
  bare constant in a value slot, as before. It is a separate route and
  rarer.
* `let mut l = HudLocation::Left;` is accepted when never assigned; the
  `mut` means nothing.
