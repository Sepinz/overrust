# Qualification: W0608 at a subroutine call

_2026-12-03, branch `p2/w0608-exposed` from `phase2/main` `d26ec86`._

## The defect

W0608 reports a global variable that a rule run by every player writes
before a wait and reads after it. At a `Call Subroutine` it counted every
variable the subroutine reads anywhere as read by the call. A subroutine
that gives a variable its own value before reading it was charged with
reading its caller's value. So were a variable it only changes with
`+=` and the like, which W0608 already treats as working on the current
value, and a `for` counter it sets itself.

Session 2 found it through Is Dummy Bot (S4, `f14df1a`): the new profiles
tipped `--goal speed` into hoisting `Global.cps[Event Player.runCurrentCp]`
in the subroutine `loadCpData` of a parkour program (opy_diff 35-37 and
the three ballkour sources). The hoist writes `Global._hoist15` and reads
it in the next nine actions, with no wait between: sound. The player rule
calls `loadCpData`, waits, and calls it again, so W0608 reported the second
call twice.

## The fix

`analysis/vars.rs`: for each subroutine, the global variables it can read
before giving them a value itself on every path (`exposed_reads`, a least
fixed point over the calls). At a call, W0608 counts only those. A write
on only some paths, or one inside a callee, does not count as given. A
wait between the subroutine's own write and read is found when its own
body is checked, as before. The other checks keep the whole summary.

## Checks

* `tests/analysis.rs::a_subroutine_that_writes_before_it_reads_keeps_nothing_across_the_wait`:
  a subroutine that writes first is quiet; one that reads the caller's
  value, one that writes only on some paths, and one whose own call reads
  first are still reported.
* Session 2's speed output for opy_diff `35.ow`, analysed again: 2 W0608
  with `f14df1a`, none with the fix.
* `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked
  -- -D warnings` are clean (`clippy.log`). `cargo test --release
  --workspace --locked`: 77 suites, 751 passed, 0 failed, 2 ignored
  (`workspace.log`). Rust 1.88: `cargo +1.88 check` is clean (`msrv.log`).
* **Against `d26ec86`, 420 inputs, default and `--goal speed`**
  (`compare.txt`): compiled output and exit codes are identical in both
  modes. W0608 findings change in 76 inputs: 1,532 removed, and 18 new.
  Each new one is on a variable that also lost a finding in that input.
  W0608 reports each variable once per rule, at its first suspect read,
  so removing a false first read shows the next one. No other code
  changes. A sample of the removed findings on user variables (opy_diff
  28: `special_spawns_count` and `money_amount` changed with `+=` in
  `call_reinforcements` and `iv_defend_portal`, and `temp_1`, a `for`
  counter) is false by W0608's own rules.

Evidence: `C:\OverRust-durable\qual\w0608-exposed-2026-12-03\`.
