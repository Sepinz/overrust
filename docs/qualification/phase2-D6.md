# Qualification: the OverPy corpus re-run (Phase II D6)

_2026-12-04, branch `p2/overpy-d6` from `phase2/main` `3bae0d4`, brought
up to `c414e6a`._

D6 re-runs the OverPy corpus (121 main programs, run as inputs; OverPy
9.7 run on each as a black box, its source not read) after D3, with the
goal of no refusals other than the removed constant.

## What it changes

Two gaps that stopped corpus programs using scripts, each observed in
OverPy 9.7 (`probes/`):

* **OverPy's light colours.** `Color.LIGHT_GRAY`, `LIGHT_RED`,
  `LIGHT_PURPLE` and `LIGHT_VIOLET` have no name in the game; OverPy
  writes them as `Custom Color(168, 168, 168, 255)`,
  `(255, 112, 122, 255)`, `(210, 127, 243, 255)` and
  `(203, 135, 255, 255)`. OverRust now does the same (E0944 before).
* **A define continued over lines, used inside brackets, is one line.**
  OverPy joins `"a" \` and `"b"` into "ab", reads `1 + \` and `2` as 3,
  and refuses `1 \` and `2` inside brackets; used as statements, the lines
  stay statements. Also observed: nested continued defines and one with
  a parameter behave the same, and a continued define inside an f-string
  field is an error in OverPy ("should only have one line").
* **A continued define inside an f-string field is an error (E0947).**
  OverRust kept the first line of the field and silently lost the rest
  (`f"x{S}y"` with `S` = `"a" \` `"b"` gave "xay"); this was so on
  `phase2/main` too. It is now refused, as OverPy refuses it, also in an
  f-string written in a define's body (`#!define M f"x{S}y"`). Inside
  brackets in the field the lines are one, as OverPy reads them
  (`f"x{strLen(S)}y"` is "x2y"; `probes/d6probe3.txt`).

## Review

An independent review found no correctness bug, and one hang the full
test run had already caught: the first version scanned back over the
output's current line at each use of a define, which is quadratic when
every use is on one bracketed line, and made the existing test of
exponential defines run for 45 minutes before it was stopped (that log is
kept as `test-hung-a9d0743.log`). The count of open brackets now reads
each output token once; a test puts 20,000 uses on one line. Tests were
added for nested and parameterised continued defines.

A second review, of the E0947 fix, found that an f-string in a define's
body took another path that still lost the lines after the first; both
paths now share the check, and the error's description in
`docs/diagnostics.md` names the case. It also asked whether OverPy joins a
continued define inside brackets in a field as OverRust does; it does
(`d6probe3.txt`). The run of the full tests at the first fix (`396ba4f`)
was stopped after 339 passed and none failed (`prev-396ba4f/`).

## The corpus after D6

With `--allow-scripts --allow-hooks` (`triage.txt`), 99 of 121 programs
compile (98 before D6). Against OverPy on the same programs:

* both compile 94; OverRust only 5 (OverPy refuses them: unclosed
  bracket in Bastion's `src/` mains, a mode no longer in the game,
  `#!obfuscate`, a missing include); OverPy only 6; neither 16 (each an
  error in the program itself, which OverPy reports too, or a file
  missing from the corpus).
* What OverRust refuses and OverPy compiles:
  * the removed constant (`__removed_from_ow2__`, the goal's exception);
  * `Texture.ASSAULT` (2 programs: D1, from the sitting's data);
  * `debug()` (D2) and `#!translateWithPlayerVar` (C4's choice per
    player, from the sitting's data);
  * sanykey's `main.opy`: 33,476 elements, over the limit of 32,768;
    OverPy's build is 29,569. It uses `compressed([...])`, which OverRust
    writes as the plain array (W0906); that is D4. With `long-strings` it
    is 33,464, still over.
* Element counts where both compile: OverRust 1,024,306, OverPy
  1,016,074 (+0.8%), counted by OverRust's counter for both. Most of the
  gap is strings: OverRust fills custom strings to 125 characters, OverPy
  to 128. `--experimental long-strings` writes them as OverPy does (bots
  example 8,291 → 7,151; OverPy 7,151 by this counter), and check A15
  passed in game on 2026-12-01; making it the default is the next step.
  (Since done: [long-strings](phase2-long-strings.md) is a default
  pass.)

## Checks

At `6627b51`, against `overrust-s7a-merge-fcd6f2e.exe` (the compiler of
`c414e6a` is that of `612c4b3`):

* `cargo fmt --check`: clean. `cargo clippy --workspace --all-targets
  --locked -- -D warnings`: 0 (`clippy.txt`).
* `cargo test --release --workspace --locked`: 872 passed, 0 failed
  (`test.log`). `cargo +1.88 check`: 0 (`msrv.txt`).
* `compare.py` (`compare.txt`): the 422 inputs in each of the four modes
  and the 105 decompiled are identical in output, exit code and findings.
  On the OverPy corpus the only differences are programs that compile
  now and did not: Bastion's `src/externalMain.opy` (compile) and
  `src/devMain.opy` with it (migrate), each with and without the flags.
  No program's output changed.

Binary: `C:\OverRust-durable\bin\overrust-d6-6627b51.exe`.

Evidence: `C:\OverRust-durable\qual\overpy-d6-2026-12-04\`.
