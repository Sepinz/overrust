# Qualification: `condition-order` under the strict on-change model

_2026-12-03, branch `p2/condorder-strict` from `phase2/main` `776a892`,
following Session 2's S3 (the simulator counts condition checks under
`ConditionModel::OnChangeStrict` by default, check A19s)._

## What changed

The experimental `condition-order` pass reorders a rule's conditions by
what the profiles say each order costs. Its profiles now count only the
condition checks the game makes: under the strict on-change model a rule
whose inputs keep their values is not checked again, and a check that is
not made costs nothing, so it no longer weighs in the decision.

* `profile_all` (`crates/overrust-compiler/src/lib.rs`) takes an optional
  `ConditionModel`. `condition-order` asks for `OnChangeStrict`
  (`sim::profile_model`); hoist, outline and the `speed` goal keep the
  plain profile.
* The profiles `condition-order` takes are still handed on to hoist and
  outline, which read only the counts and values. Those are the same under
  any model: `a_condition_model_changes_only_the_condition_statistics`
  checks it on `examples/streaks.ovr`, `verify/v09.ovr` and King of the
  Hill, and checks that the strict model does skip checks there.

Default output cannot change: `condition-order` is off unless
`--experimental condition-order` (or `all`) asks for it.

## Effect on decisions

Session 2's measurement (`tests/onchange_impact.rs`, 244 programs, 4
worlds, 10 s each; `C:\OverRust-durable\evidence\s3-onchange`): counted
every tick, the pass reorders 3,677 rules in 140 programs; under the
strict model, 3,640 in 139. The decision differs for 127 rules in 50
programs (`onchange-impact.decisions.tsv`). In the repository's own
programs the decision changes only in `verify/v09.ovr` (3 rules) and King
of the Hill (4 rules); the rest are corpus programs.

## Checks

* `cargo fmt --check` and `cargo clippy --workspace --all-targets
  --locked -- -D warnings` are clean (`clippy.log`).
* `cargo test --release --workspace --locked`: 76 suites, 745 passed,
  0 failed, 2 ignored (`workspace.log`). The second ignored test is
  Session 2's `onchange_impact` measurement.
* The conditions and differential generators at 2,000 programs each
  (`CONDITIONS_PROGRAMS`, `DIFFERENTIAL_PROGRAMS`), which compare every
  mode, `--experimental all` included, against an unoptimised reference:
  5 passed, 0 failed (`generators.log`).
* Rust 1.88, the minimum version: `cargo +1.88 check --workspace
  --all-targets --locked` is clean (`msrv.log`).
* **Byte for byte:** `overrust-p2main-776a892.exe` against the new build
  on 419 inputs (A3's manifest and the repository's `.ovr` files). Default
  and `--no-opt`: all 838 compilations identical in output and exit code.
  With `--experimental condition-order`: 357 identical, 62 reordered
  differently, every one compiling with exit code 0 in both (`compare.txt`).

Evidence: `C:\OverRust-durable\qual\condorder-strict-2026-12-03\`.

## Open

`condition-order` stays experimental. It assumes the game stops at the
first false condition (runtime check S12), and the strict on-change model
rests on A19s. The flag's promotion still waits on S12.
