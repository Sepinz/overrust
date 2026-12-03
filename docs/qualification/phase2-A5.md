# Qualification: Phase II A5, packed structs

_2026-12-03, branch `p2/packed` from `phase2/main` `591e79d`, package A
item 5 of [docs/design/phase2.md](../design/phase2.md#a-data-layout-and-calls-p2layout)._

## What changed

`#[packed]` on a struct keeps each `global`, `player` and `let`
variable of that type in one array variable, leaf `k` at index `k`,
instead of one variable per leaf:

```
#[packed]
struct Zone { x: Number, y: Number, r: Number }
global z: Zone = Zone { x: 1, y: 0, r: 3 };
global w: Zone;

rule "go" { z.r = z.y + 2; w = z; out = w.r; }
```

```
Global.z = Array(1, 0, 3);          // initialisation rule
Global.w = Array(0, 0, 0);
...
Global.z[2] = Global.z[1] + 2;      // a field write: Set ... At Index
Global.w = Global.z;                // a whole copy: one action
Global.out = Global.w[2];           // a field read: Value In Array
```

* **Written whole first.** Every packed variable is written whole before
  anything else: its initialiser, with zeros included, or
  `Array(0, ..., 0)` when it has none. A packed local is written whole
  by its `let`. Field writes are therefore always within the array, and
  nothing writes past an array's end.
* **Whole assignments** to a packed variable are one action: a copy of
  another packed variable of the same type (`w = z`), or one `Array(...)`
  of the value's leaves (`w = Zone { .. }`).
* **`==` stays field by field**: comparing two arrays
  (`array.compare-arrays`) is not checked in game.
* **Not packed:** arrays of structs (packing them would need nested-index
  writes), parameters and results, and the fields of a struct inside an
  unpacked one (only the variable's own type counts).
* **Recursion.** A packed local is an array, so one live across a
  recursive call keeps E0464 (A3 saves scalars only).
* **`--experimental packed-structs`** packs every struct-typed `global`
  and `player` variable, as if each struct were `#[packed]`, but not
  locals. Locals already share variables, and packing them would refuse
  correct recursive programs (E0464). The flag is listed with the other
  experimental flags (check: arrays R6, R7).

Default output is unchanged: without `#[packed]` or the flag, nothing
packs.

## What it rests on

* In-range `Set Variable At Index` and `Value In Array`, already used by
  arrays of structs (A4; in-game row pending with `struct_arrays`).
* Reading a packed `global` or `player` variable before the
  initialisation rule has run reads `Value In Array` of the number 0.
  Session 2's ledger entry `array.index-non-array` (Unknown) records
  it. The simulator gives 0, as an unpacked unset field would. Probe
  rows `arrays.ow` R6 (`0[0]`, `0[1]`, `7[0]`, `7[1]`) and R7 (`x = 0;
  x[2] = 5`) ask the game (Session 2, `p2s/uncertainty` `3ff6f67`). The
  zero-array initialisation stays until they pass.
* **Cost:** the server cost of indexed reads and writes is not measured.
  The load sitting priced neither, and indexed reads and writes are in
  load sitting 2 (S7b). The trade-off below is in variables and
  elements only.

## Size

Each struct behaviour program, as is and with every struct `#[packed]`
(`overrust stats`, default options):

| Program | Elements | Global vars | Player vars |
|---|---|---|---|
| structs | 1234 → 1530 | 30 → 28 | 2 → 1 |
| fields_v03 | 258 → 411 | 8 → 7 | 0 → 0 |
| places_v03 | 542 → 549 | 14 → 13 | 0 → 0 |
| struct_eq_order | 351 → 394 | 15 → 14 | 0 → 0 |
| eval_order_v03 | 398 → 453 | 9 → 9 | 0 → 0 |
| live_v03 | 158 → 172 | 12 → 11 | 0 → 0 |
| struct_arrays | 1756 → 1902 | 26 → 26 | 0 → 0 |

Packing saves a variable per struct variable and costs 1–60% more
elements, as the design expected. It is for programs that are short of
variables, not elements: hence opt-in.

## Debug info

Agreed with Session 2 before it landed:

* `DebugStructVar.packed: Option<u16>`: the one variable. When it is
  set, each field's third element is the field's index in that variable,
  not a variable.
* A packed local's fields are `DebugValue::Element(scope, slot, k)` when
  its variable is pinned. Otherwise they are the new
  `DebugValue::LocalElement(scope, slot, k, start, until)`, which
  `DebugInfo::at` makes an `Element` inside `(start, until]` and
  `NotLive` elsewhere, as `Local` becomes `Var`. The indices are recorded
  while the expressions still exist (`Visibility::leaf_index`).
* The debugger (`overrust-debug`, Session 2's) shows a `LocalElement` as
  an `Element` for now; Session 2 adds the live range and the
  settable fields.

## Tests

* `tests/packed.rs` (10 tests), which check:
  * one variable written whole first, zeros and player variables
    included;
  * fields as elements and a whole copy in one action;
  * a literal assigned whole is one `Array`;
  * `==` field by field;
  * a packed local written whole;
  * nothing changes without the attribute;
  * `#[packed]` only on structs (E0114);
  * the debug info (variable, field indices, the local's elements);
  * the flag packs variables, not locals;
  * a packed local across a recursive call is E0464.
* `tests/simulate.rs::packed_structs_keep_behaviour_in_every_mode`: the
  eight behaviour programs with structs, every struct `#[packed]`, pass
  their checks in every mode. A ninth, `recursion_spill.ovr`, must be
  refused (E0464), and it is.
* `tests/structs_differential.rs::packed_struct_programs_run_as_rust_does`:
  the model-checked struct programs with every struct `#[packed]`
  (locals included) pass every check in every mode. At 2,000 programs it
  passes (`generators.log`). The existing generators run
  `--experimental all`, which now includes `packed-structs`, so they
  cover packed globals and player variables too.

## Workspace

* `cargo fmt --check` and `cargo clippy --workspace --all-targets
  --locked -- -D warnings` are clean.
* `cargo test --release --workspace --locked`: 74 suites, 736 passed,
  0 failed, 1 ignored (`workspace2.log`).
* Every generator at 2,000 programs each passes: structs, packed,
  differential, conditions, evaluation order, loop builtins, server
  load, accounting and debug. That is 74 suites, 736 passed, in 1,874 s
  (`generators.log`).
* Fuzzing at 200,000 iterations (`FUZZ_ITERS=200000`, the `robustness`
  suite): 4 passed, 0 failed, in 271 s (`fuzz.log`). Rust 1.88, the
  minimum version: `cargo +1.88 check --workspace --all-targets --locked`
  is clean (`msrv.log`).
* **Byte for byte:** `overrust-p2main-591e79d.exe` against the A5 build,
  default and `--no-opt`, on 418 inputs (the 327 of A3's manifest and
  the repository's `.ovr` files). All 836 compilations are identical in
  output and exit code (`compare.txt`).

Evidence: `C:\OverRust-durable\qual\a5-packed-2026-12-03\`
(`compare.py`, `compare.txt`, `sizes.txt`, the logs, the packed
programs).

## Open

* **In game:** arrays R6 and R7, and a packed row (a global, a player
  variable and a local, read and written) in the sitting with Session
  2's array paste.
* **Prices:** indexed reads and writes in load sitting 2 (S7b). Until
  then nothing packs by default.
* **Debugger:** Session 2's live range for `LocalElement` and settable
  packed fields.
