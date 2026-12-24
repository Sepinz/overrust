//! The `Number` slots that were read in game with a `True` or a `False` in
//! them, and with which values: the one list the simulator's coercion
//! (`num.bool-argument`) and the compiler's `short-numbers` both follow.
//!
//! A row is a callee, the parameters read together and the tuples of values
//! (`true` is 1, `false` is 0) the game was given there. `short-numbers`
//! writes a 0 or 1 short only where every parameter of a row
//! holds a literal and their values are one of its tuples; the simulator
//! reads a Bool or Null in these parameters, and in those of
//! [`READ_IN_ARITHMETIC`], as the number and nowhere else. Nothing else is
//! read: `Wait(False)`, `Random Integer(True, ..)`, `Vector(False, False,
//! ..)`, the step of a `For Player Variable`, the slots of `Damage`, `Set
//! Status`, `Modify Player Score` and the rest are not in it.
//!
//! One slot was read and is in neither list: `For Global Variable(i, False,
//! 4, 1)` counted 0 to 3 (E01 L2), but the paste only added the variable to
//! numbers and compared it with a stop of 4. A variable that held the
//! `False` on its first turn would have read the same, and would run a turn
//! too many for a stop of 0 (`False < 0` is True, `num.order-false`).
//!
//! The run ids are those of `C:/OverRust-durable/evidence/sitting-2026-12-12`
//! and `sitting-2026-12-13` (`NOTES.md`): `2b` is the run of `f1a.ow`, and so
//! on; `r17`, `r18` and `r15` are runs 17, 18 and 15 of 2026-12-13. `E01` is
//! `e01-size-slots.ow` of `sitting-2026-12-21` (game 2.26.0.1 - 156318.1).

/// One row of the list.
pub struct Read {
    /// The callee's catalog identifier.
    pub ident: &'static str,
    /// The names of the parameters read together.
    pub params: &'static [&'static str],
    /// The values read in them, one tuple per reading.
    pub tuples: &'static [&'static [bool]],
    /// Where it was read.
    pub run: &'static str,
}

const F: bool = false;
const T: bool = true;

pub const READ: &[Read] = &[
    // 2b, f1a.ow F1a: `Wait(True)` took 1.01 s. `Wait(False)` was not read.
    Read {
        ident: "wait",
        params: &["time"],
        tuples: &[&[T]],
        run: "2b F1a",
    },
    // 2f, f1e.ow F1e: `Skip(True)` and `Skip If(True, True)` skipped one action.
    Read {
        ident: "skip",
        params: &["number_of_actions"],
        tuples: &[&[T]],
        run: "2f F1e",
    },
    Read {
        ident: "skip_if",
        params: &["number_of_actions"],
        tuples: &[&[T]],
        run: "2f F1e",
    },
    // 2c, f1b.ow F1b: `Vector(10, False, 5)` was shown as (10.00, 0.00, 5.00):
    // the y component and False only. For x, z and True see
    // [`READ_IN_ARITHMETIC`].
    Read {
        ident: "vector",
        params: &["y"],
        tuples: &[&[F]],
        run: "2c F1b",
    },
    // E01 L1: `For Global Variable(i, 0, 4, True)` counted 0 to 3. The global
    // form only, with numbers for its start and stop; the start is left out
    // (see above). The control variable held a number each time the step was
    // added: the compiler writes it only where that is proven, and the
    // simulator lists any other as assumed. E15 L3 and L4 (2026-12-23, game
    // 2.26.0.1 - 156318.1): after a step of True the variable orders as a
    // number. Not read: a Bool as start or stop, a step of False.
    Read {
        ident: "for_global_var",
        params: &["step"],
        tuples: &[&[T]],
        run: "E01 L1",
    },
    // 2e, f1d.ow F1d: `a[True]` was 20 and `a[False]` 10 of [10, 20, 30].
    Read {
        ident: "value_in_array",
        params: &["index"],
        tuples: &[&[F], &[T]],
        run: "2e F1d",
    },
    // 2h, f1g.ow F1g: a HUD text of sort order True sorted as 1.
    Read {
        ident: "create_hud_text",
        params: &["sort_order"],
        tuples: &[&[T]],
        run: "2h F1g",
    },
    // 2l, f4a.ow F4a: `a[True] = 7` and `a[False] = 7`; 2m, f4b.ow F4b:
    // `c[True] += 5` and `c[False] += 5`, of globals. E01 S1 to S4: the same
    // four of a player variable.
    Read {
        ident: "set_global_var_at_index",
        params: &["index"],
        tuples: &[&[F], &[T]],
        run: "2l F4a",
    },
    Read {
        ident: "modify_global_var_at_index",
        params: &["index"],
        tuples: &[&[F], &[T]],
        run: "2m F4b",
    },
    Read {
        ident: "set_player_var_at_index",
        params: &["index"],
        tuples: &[&[F], &[T]],
        run: "E01 S1, S2",
    },
    Read {
        ident: "modify_player_var_at_index",
        params: &["index"],
        tuples: &[&[F], &[T]],
        run: "E01 S3, S4",
    },
    // 2o, f4d.ow F4d: `String Slice` of abcde with (True, True), (False,
    // True) and (True, False) gave B, A and nothing; (False, False) was not read.
    Read {
        ident: "string_slice",
        params: &["start_index", "length"],
        tuples: &[&[T, T], &[F, T], &[T, F]],
        run: "2o F4d",
    },
    // 2p, f4e.ow F4e: `Absolute Value(True)` 1 and `(False)` 0;
    // `Round To Integer(True, Up)` 1 (`False` was not read there).
    Read {
        ident: "abs",
        params: &["value"],
        tuples: &[&[F], &[T]],
        run: "2p F4e",
    },
    Read {
        ident: "round_to_integer",
        params: &["value"],
        tuples: &[&[T]],
        run: "2p F4e",
    },
    // 2s, f4j-tdm.ow F4j: `Set Match Time(True)` set 1 second.
    Read {
        ident: "set_match_time",
        params: &["time"],
        tuples: &[&[T]],
        run: "2s F4j",
    },
    // r17, r9-f1f-expanse.ow (2026-12-13): `Set Move Speed(Global.bot, True)`
    // moved a bot 0.12 m in 2 s (1% of 10.99 m), `(.., False)` 0 m.
    Read {
        ident: "set_move_speed",
        params: &["move_speed_percent"],
        tuples: &[&[F], &[T]],
        run: "r17 F1f",
    },
    // r18, r9-slots-title.ow: `Players In Slot(True)` was slot 1, `(False)` slot 0.
    Read {
        ident: "players_in_slot",
        params: &["slot"],
        tuples: &[&[F], &[T]],
        run: "r18 F4g/F4h",
    },
    // r15, arrays.ow F4c: slices of [10, 20, 30] by (True, True), (False,
    // True) and (True, False) were [20], [10] and nothing.
    Read {
        ident: "array_slice",
        params: &["start_index", "count"],
        tuples: &[&[T, T], &[F, T], &[T, F]],
        run: "r15 F4c",
    },
];

/// Slots read in game where a component given as a Bool was used in
/// arithmetic, or a draw in `==`, only. The simulator reads them as the number, which is what
/// was read; the compiler does not write them.
///
/// E01 V1 to V5: `Vector(False, 2, 3)`, `(2, 3, False)`, `(True, 2, 3)`,
/// `(2, 3, True)` and `(2, True, 3)`, each multiplied out of `X`, `Y` and `Z
/// Component Of`, gave the sums of the numbers. A component still holding
/// the Bool would give the same sums, and would then order differently (`False
/// < 0` is True, `num.order-false`).
///
/// E15 (2026-12-23, game 2.26.0.1 - 156318.1) read that too: a component
/// given as a True or a False ordered as the number 1 or 0, in x, y and z, one
/// Bool in each vector. That a stored False would have ordered otherwise was
/// read on an earlier build only (F1q, game 2.26.0.0). Not read: two Bools
/// in one vector, and `Null`. The compiler still writes only the False y of
/// [`READ`]; a row that moves there must keep to one Bool in a vector.
///
/// `Random Integer(False, True)` (2d, f1c.ow F1c) drew 0 and 1 only, counted
/// by `== 0` and `== 1`, which a drawn False and True pass too: whether the
/// draw is a number was not read, nor either bound beside another number.
pub const READ_IN_ARITHMETIC: &[Read] = &[
    Read {
        ident: "vector",
        params: &["x"],
        tuples: &[&[F], &[T]],
        run: "E01 V1, V3",
    },
    Read {
        ident: "vector",
        params: &["y"],
        tuples: &[&[T]],
        run: "E01 V5",
    },
    Read {
        ident: "vector",
        params: &["z"],
        tuples: &[&[F], &[T]],
        run: "E01 V2, V4",
    },
    Read {
        ident: "random_integer",
        params: &["min"],
        tuples: &[&[F]],
        run: "2d F1c",
    },
    Read {
        ident: "random_integer",
        params: &["max"],
        tuples: &[&[T]],
        run: "2d F1c",
    },
];

/// Whether the game was given `value` (`true` is a `True`, `false` a `False`
/// or `Null`) in the parameter `param` of `ident`, in a row of [`READ`] or
/// [`READ_IN_ARITHMETIC`]: the slots and values the simulator reads as the
/// number.
pub fn is_read(ident: &str, param: &str, value: bool) -> bool {
    let rows = READ.iter().chain(READ_IN_ARITHMETIC);
    rows.filter(|r| r.ident == ident).any(|r| {
        r.params
            .iter()
            .position(|p| *p == param)
            .is_some_and(|k| r.tuples.iter().any(|t| t[k] == value))
    })
}
