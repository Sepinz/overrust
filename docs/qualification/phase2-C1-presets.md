# Qualification: Phase II C1, the preset variant of the locale probes

_2026-12-07, branch `p2/locale-presets` on `phase2/main` `12a884a`. An
addition to [phase2-C1.md](phase2-C1.md)._

## What is new

The sitting of 2026-12-07 found that a client in another text language
(de-DE) accepts neither Import Settings nor a Workshop paste of English
text. So the locale mode has to reach that client as a saved preset.
Two things stand in the way:

* Save Preset stays greyed while the mode has a script error.
* The game refuses `Current Array Element` and `Current Array Index`
  outside an array.

The change:

* `probe::preset_variant` writes the preset variant of a probe paste.
  The two array values are wrapped as `Mapped Array(Global.p0, <value>)`.
  It returns an error, not the paste unchanged, when the catalog lacks
  Mapped Array or one of the two values, or when the paste does not hold
  each value's rule exactly once.
* `locale_probe --preset <dir>` writes the pastes that way, applied to
  the one paste that holds the array values. `--preset` without a
  directory, an unknown flag, or a second directory is a usage error
  (exit 2). It no longer overwrites the checked-in English probes.
* The aligner takes a value out of exactly that wrapper, and of nothing
  else. The wrapper must be:
  * the copy's own localised Mapped Array head, read from its
    `v:mapped_array` rule;
  * two arguments, with the copy's Global prefix and `.p0` first;
  * around a bare inner value: no call, string, variable or operator.

  No operator form gets past the check. Neither
  `Zugeordnetes Array(Global.p0, Global.p1) + 1` nor
  `-Wert im Array(Global.p0, X)` is learned as a name. A value with no
  call is still read as it is.

Nothing in the compiler changes. The tables are data, still waiting on
the sitting.

## Review

Session 1 reviewed each round. The code is S2's.

| Round | Commit | Found | Outcome |
|---|---|---|---|
| 1 | `2a0e8fc` | BLOCK: the aligner took apart any call by position, so a malformed or foreign wrapper could be learned as a name | `095fab3`: only the exact wrapper, in the copy's own language; tests for German and zh-CN, eight malformed wrappers, a missing `mapped_array` rule |
| 2 | `095fab3` | An operator around a call fell through the check; `preset_variant` returned the paste unchanged on error; doc comments | `679a9bf`: no operator fall-through, errors returned, negatives for both keys |
| 3 | `679a9bf` | LOW: `--preset` with no directory overwrote the English probes; unknown flags were ignored | `7a15e76`: usage errors; checked by Session 1 |

## Evidence

C:\OverRust-durable\qual\p2-locale-presets-2026-12-07 (SHA256SUMS).

* Base: `bin/overrust-p2main-12a884a-s1.exe`.
* New: `bin/overrust-p2loc-9b1945b-s1.exe` (`7a15e76` merged with
  `phase2/main`).

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 92 suites, 1023 tests, all ok |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| The 15 aligned tables of sitting-2026-12-05 | rebuild byte-identical (S2, each round) |
| Compiled output, four modes, 440 inputs | 0 differ |
| Decompile, 109 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate, with and without scripts | 0 differ |
| `overrust simulate` and cost, 440 inputs and the corpus | 0 differ |
| Behaviour and measure | 0 changed outputs |
