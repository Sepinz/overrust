# Qualification: `long-strings` as a default pass (Phase II)

_2026-12-04, branch `p2/long-strings` from `phase2/main` `bd5eb7f`._

Custom strings are now filled to the documented 128 characters instead of
125, by merging a nested string back into its parent where the result
keeps to 128 characters and 3 fields, as OverPy writes them. Until now
this was `--experimental long-strings`.

## Why it may be a default

Check A15 (`verify/strings-numbers.ow`) passed in game on 2026-12-01:
two custom strings of exactly 128 characters, one plain and one ending in
a `{0}` field, pasted and kept every character. The pass changes nothing
else: it writes the same text in fewer `Custom String` values.

## What changes

* `long-strings` is a default pass (`crate::passes`), the second: it runs
  at the end of `fold`'s stage, before `inline-locals`. So
  `--no-opt=long-strings` turns it off, `--no-opt=fold` and `--no-opt`
  stop it too, and `overrust explain` reports what it saves.
* `--experimental long-strings` stays accepted, as `living-players`'
  flag did: it turns the pass back on after `--no-opt=long-strings`.
* `overrust explain` now turns a promoted pass off together with its
  flag. Before, with the flag given, the pass's line showed +0, because
  the flag ran it again (found in review; also true of `living-players`
  since v0.9). A test covers it.
* Help, `--experimental help`, STATUS, CHANGELOG, ARCHITECTURE, the
  Phase II design and the `verify/` notes say so.

## Review

An independent review found no defect in the pass itself. It found the
`explain` miscount above, links to this note before it existed, D6's
note still calling the flag the way to 128 characters, and that
`--no-opt=fold` stopping the pass was not said. All four are fixed.

## Results

`compare.py`, at `70ee7b7`, against `overrust-d6-6627b51.exe` (the
compiler of `bd5eb7f`; `87cf5ab` changed only the simulator since). For
every OverRust input (the A3 manifest and every `.ovr` of the
repository: 422, in the default, `--goal speed`, `--verbose-syntax` and
`--portable` modes) and every OverPy corpus program (121, run as inputs,
with and without `--allow-scripts --allow-hooks`):

* **The default is the flag.** The new default output equals the old
  build's with `--experimental long-strings` for every input in every
  mode: output and exit code.
* **Off is as before.** `--no-opt=long-strings` gives the old build's
  default output for every input.
* **Same behaviour.** Each program whose output changes (35 OverRust
  inputs in each mode, 16 corpus programs) was run old against new with
  `overrust compare` in every scenario for 10 seconds; all are the same.
  `compare` renders each string to its text (a one-letter difference is
  reported), so the merged strings show the same text in the simulator.
* **Elements** (`overrust stats --no-opt` on each output, so the output
  is counted as written): no program grows. The OverPy corpus loses
  3,310 elements (390,698 → 387,388 over the 16 changed), as measured for
  the flag before. The largest: the bots example 8,291 → 7,151 (OverPy's
  output is 7,151 by OverRust's counter, D6), Junkenstein's Victory 32,449 → 32,118, the
  zombies PvE 23,891 → 23,643. The smallest saving is 12. OverRust inputs
  (many of them the corpus migrated): 812,095 → 805,439 in the default
  mode.

A first run at `eb66023` (`prev-eb66023/`) had the same equality and
behaviour results, but counted elements with `stats` re-optimising the
old output, which merged its strings too and hid most of the saving;
`compare.py` now counts with `--no-opt`.

## Checks

At `70ee7b7`:

* `cargo fmt --check`: clean. `cargo clippy --workspace --all-targets
  --locked -- -D warnings`: 0 (`clippy.txt`).
* `cargo test --release --workspace --locked`: 873 passed, 0 failed
  (`test.log`). `cargo +1.88 check`: 0 (`msrv.txt`).
* `compare.py`: as above (`compare.txt`, `compare.json`).

What is not checked: the game's server load. Fewer `Custom String`
values should cost no more, but that is not measured.

Binary: `C:\OverRust-durable\bin\overrust-ls-70ee7b7.exe`. Evidence:
`C:\OverRust-durable\qual\long-strings-2026-12-04\`.
