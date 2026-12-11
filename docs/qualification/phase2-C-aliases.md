# Qualification: Balanced Overwatch mode aliases

_2026-12-09, branch `p2/mode-aliases`, against phase2/main `778bec9`.
Part of Package C (text languages); see
[phase2-C-reader.md](phase2-C-reader.md#names-two-elements-share)._

## What changed

The game accepts a Balanced Overwatch mode and reads it back as its base
mode (sitting 2026-12-06 row 2h). `catalog/enums.def` now says so:
`ControlBalancedOverwatch "Control Balanced Overwatch" = Control`, and
likewise Escort, Hybrid and Push (`Variant::same`, `Enum::same_as`). The
catalog refuses an `=` naming no variant of the enum, the variant
itself, or a variant held as another.

Where a language gives a Balanced mode its base mode's name (de-DE
`Kontrolle`, 54 names in 13 or 14 languages), the reader reads the name
as the base mode and the base mode is written; only the Balanced mode is
refused (E0520, "write Control instead"). Before, both were refused, so
no program naming Control, Escort, Hybrid or Push could be written in
those languages. Name collisions fall from 63 to 9.

Not changed: English, and languages naming the two apart (fr-FR Control,
tr-TR Push), still write the Balanced mode under its own name. What `==`
makes of a Balanced mode and its base at run time is not known, and the
simulator treats them as two constants.

## Tests

* `crates/overrust-catalog/src/parse.rs`:
  `a_held_variant_names_another_of_its_enum` (an alias resolves; unknown,
  self, cycle and chain are refused).
* `tests/locale_roundtrip.rs`:
  * `a_mode_the_game_holds_as_another_reads_as_that_one`: the four
    pairs, the 54 shared names read as the base mode, exactly 54 held
    refusals, no base mode refused;
  * `de_de_writes_control_and_refuses_its_balanced_mode`;
  * the pinned refused list and the collision count (9).

## Review

Independent review: approve with fixes (validation of `=`, the refusal's
advice when the base is refused too, test counts, docs); recheck of
`937b19d`: approve.

## Evidence

Qualification `C:\OverRust-durable\qual\p2-alias-2026-12-09` (sealed
with `SHA256SUMS`), `937b19d` against phase2/main `778bec9` (built for
it, `BASE.txt`):

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, `cargo +1.88 check` | pass |
| `cargo test --release --workspace` | 108 suites, 1231 passed, 0 failed |
| generators at 2000 programs; fuzz, 200 000 inputs | pass |
| compare (verbose syntax, portable, decompile, OverPy corpus) | 0 differ |
| simulate and cost, 463 inputs and the 121-program corpus | 0 differ |
| behaviour; measure | 0 changed; 0 programs with more work |
| languages, 136 inputs x 14 | 0 differ |
| promotion pastes | out of date as on the base (they predate the branch) |

No output in the tree changes: no program of the tree names one of the
four modes in a language where it was refused and now compiles.
`verify/promo-o9.ovr` (a Control map list) now fails in every language
only on its map list (`Lijiang Tower`), which row 2m of the sitting
covers.
