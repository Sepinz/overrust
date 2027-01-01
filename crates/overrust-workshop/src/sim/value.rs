//! Runtime values of the simulator.
//!
//! The Workshop is dynamically typed and forgiving: a null reads as 0, a
//! player reads as its position where a vector is expected, an array reads
//! as its first element where a number is. The coercions below are the
//! simulator's model of that; where the game's behaviour is unknown they
//! pick one rule and apply it everywhere, so that two programs the
//! optimiser claims are equivalent are judged by the same rules.

use overrust_catalog::EnumId;
use std::fmt::{self, Write};
use std::rc::Rc;

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Num(f64),
    Bool(bool),
    Vector([f64; 3]),
    Str(Rc<str>),
    /// A player of the simulated world, by index.
    Player(u8),
    /// An enum constant (`Hero(Ana)`, `Team 1`, `Color(Red)`, ...).
    Enum(EnumId, u16),
    Array(Rc<Vec<Value>>),
    /// The value of something the simulator does not model, derived
    /// deterministically from its inputs (see `eval::oracle`).
    Opaque(u64),
}

impl Value {
    pub const ZERO: Value = Value::Num(0.0);

    /// A number, rounded to 32 bits (measured in game, check I2:
    /// `16777216 + 1` is 16777216), with -0 and NaN normalised to 0 and a
    /// number beyond [`NUMBER_CEILING`], an infinity included, held at it
    /// (the game has no NaN or infinity that a program can observe).
    pub fn num(n: f64) -> Value {
        Value::Num(f32_num(n))
    }

    pub fn vector(v: [f64; 3]) -> Value {
        Value::Vector(v.map(f32_num))
    }

    pub fn array(items: Vec<Value>) -> Value {
        Value::Array(Rc::new(items))
    }

    /// The value as a number: a vector, a text, a player, a hero and a team
    /// are 0, an array is its first element (e26.ow N1 to N3).
    pub fn to_num(&self) -> f64 {
        match self {
            Value::Null => 0.0,
            Value::Num(n) => *n,
            Value::Bool(b) => f64::from(u8::from(*b)),
            Value::Vector(_) | Value::Str(_) | Value::Player(_) | Value::Enum(..) => 0.0,
            Value::Array(a) => a.first().map_or(0.0, Value::to_num),
            Value::Opaque(h) => (h % 1000) as f64,
        }
    }

    /// The value as a condition: an array is what its first element is
    /// (e25.ow T1 to T4).
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Num(n) => *n != 0.0,
            Value::Bool(b) => *b,
            Value::Vector(v) => v.iter().any(|c| *c != 0.0),
            Value::Str(s) => !s.is_empty(),
            Value::Player(_) | Value::Enum(..) => true,
            Value::Array(a) => a.first().is_some_and(Value::truthy),
            Value::Opaque(h) => h & 1 == 1,
        }
    }

    /// The elements of the value used as an array: an array's own, none
    /// for null and for 0 (a variable's initial value, so that appending to
    /// a fresh variable gives a one-element array: unverified in game), and
    /// the value itself otherwise. `Count Of` does not count through this:
    /// in the game any value that is not an array counts 0 (nesting/t9).
    ///
    /// Null and 0 give one empty array shared by the thread. Sharing is
    /// safe because nothing in the workspace mutates an array through its
    /// `Rc` (no `Rc::get_mut` or `Rc::make_mut`: callers that change one
    /// clone its items first) and nothing tells arrays apart by address:
    /// the one use of `Rc::ptr_eq` (`debug::identical`) is a shortcut
    /// for equal contents. Even a future in-place change could not reach
    /// it: the thread keeps a reference, so `Rc::get_mut` finds it shared
    /// and `Rc::make_mut` copies. Audited 2026-12-05; the test
    /// `the_shared_empty_array_stays_empty` guards it.
    pub fn items(&self) -> Rc<Vec<Value>> {
        thread_local! {
            /// One empty array, shared.
            static EMPTY: Rc<Vec<Value>> = Rc::new(Vec::new());
        }
        match self {
            Value::Array(a) => a.clone(),
            Value::Null => EMPTY.with(Rc::clone),
            Value::Num(n) if *n == 0.0 => EMPTY.with(Rc::clone),
            v => Rc::new(vec![v.clone()]),
        }
    }

    pub(crate) fn is_numeric(&self) -> bool {
        matches!(self, Value::Null | Value::Num(_) | Value::Bool(_))
    }

    /// The game's `==`: a boolean asks whether the other value counts as
    /// true (check A11: `7 == True` and `2 == True`, `0 == False`; e25.ow
    /// K1, K5, K7: a player, a text, a vector, a hero, a team and `[1, 2]`);
    /// numbers and null compare by number, within the band of [`num_eq`];
    /// vectors by component; arrays element by element; an array equals no
    /// number nor Null, empty (render.ow V8) or not (e25.ow K1, K2).
    pub fn loose_eq(&self, other: &Value) -> bool {
        self.eq_banded(other).0
    }

    /// [`Value::loose_eq`], and whether the verdict rested on the band:
    /// two numbers were compared that are close but not identical
    /// (`fidelity::near_equal`), so the band's unmeasured size could change
    /// it.
    pub fn eq_banded(&self, other: &Value) -> (bool, bool) {
        let all = |k: &mut dyn Iterator<Item = (bool, bool)>| {
            k.fold((true, false), |(e, b), (x, y)| (e && x, b || y))
        };
        match (self, other) {
            // What an unknown value counts as is made up: not equal.
            (Value::Bool(b), x) | (x, Value::Bool(b)) if !matches!(x, Value::Opaque(_)) => {
                (*b == x.truthy(), false)
            }
            (a, b) if a.is_numeric() && b.is_numeric() => num_eq(a.to_num(), b.to_num()),
            (Value::Vector(a), Value::Vector(b)) => all(&mut (0..3).map(|i| num_eq(a[i], b[i]))),
            (Value::Str(a), Value::Str(b)) => (a == b, false),
            (Value::Player(a), Value::Player(b)) => (a == b, false),
            (Value::Enum(e, a), Value::Enum(f, b)) => (e == f && a == b, false),
            (Value::Array(a), Value::Array(b)) => {
                if a.len() != b.len() {
                    return (false, false);
                }
                all(&mut a.iter().zip(b.iter()).map(|(x, y)| x.eq_banded(y)))
            }
            (Value::Opaque(a), Value::Opaque(b)) => (a == b, false),
            _ => (false, false),
        }
    }

    /// Equality for comparing two runs: like `==`, but types must agree and
    /// numbers may differ by rounding. The game's numbers are 32-bit, and
    /// two compilers fold constants in different orders and precisions, so
    /// numbers within a few 32-bit steps (relative 1e-6) are the same.
    pub fn same(&self, other: &Value) -> bool {
        // Two whole numbers must be equal: a constant that differs by one
        // is a different program, at any magnitude. Otherwise a few 32-bit
        // steps (the game's precision, 2^-23 relative) of rounding are
        // allowed, so folding at compile time matches the game's runtime.
        fn close(a: f64, b: f64) -> bool {
            if a == b {
                return true;
            }
            if a.fract() == 0.0 && b.fract() == 0.0 {
                return false;
            }
            (a - b).abs() <= 4.0 * f64::from(f32::EPSILON) * a.abs().max(b.abs()).max(1.0)
        }
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Num(a), Value::Num(b)) => close(*a, *b),
            (Value::Bool(a), Value::Bool(b)) => a == b,
            // A vector's components are compared at the scale of the
            // vector: `Direction Towards` of two far points loses digits in
            // its small components (32-bit cancellation), whoever folds it.
            (Value::Vector(a), Value::Vector(b)) => {
                let scale = (0..3)
                    .map(|k| a[k].abs().max(b[k].abs()))
                    .fold(1.0, f64::max);
                (0..3).all(|k| a[k] == b[k] || (a[k] - b[k]).abs() <= 1e-5 * scale)
            }
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.same(y))
            }
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b) && a.loose_eq(b),
        }
    }

    /// A stable hash, with numbers rounded so that results which differ only
    /// by floating-point rounding hash alike.
    pub fn hash_into(&self, h: &mut u64) {
        fn mix(h: &mut u64, x: u64) {
            *h = (*h ^ x).wrapping_mul(0x0100_0000_01b3).rotate_left(29);
        }
        fn num(h: &mut u64, n: f64) {
            mix(h, ((n * 1e6).round() as i64) as u64);
        }
        match self {
            Value::Null => mix(h, 1),
            Value::Num(n) => num(h, *n),
            Value::Bool(b) => mix(h, 2 + u64::from(*b)),
            Value::Vector(v) => {
                mix(h, 4);
                v.iter().for_each(|c| num(h, *c));
            }
            Value::Str(s) => {
                mix(h, 5);
                s.bytes().for_each(|b| mix(h, u64::from(b)));
            }
            Value::Player(p) => mix(h, 0x100 + u64::from(*p)),
            Value::Enum(e, v) => mix(
                h,
                (u64::from(e.0) << 20) | super::oracle::enum_key(*e, *v) | 1 << 40,
            ),
            Value::Array(a) => {
                mix(h, 6 + a.len() as u64);
                a.iter().for_each(|x| x.hash_into(h));
            }
            Value::Opaque(x) => mix(h, *x),
        }
    }
}

/// The simulator's value of the game's number ceiling M: a number above
/// 1e8 is held here, with its sign (`num.overflow`).
///
/// Two sittings read it:
///
/// * n-ledger.ow N4 (2026-12-12): `3e38 * 10`, `3e38` and `1e30`, worked
///   out at run time, are one value M; `M > 1e8` is True and `M == 1e8`
///   False; a HUD text writes it as `100000000` ([`CEILING_TEXT`]).
/// * num-a.ow Q2 (2026-12-13, run 11): powers of ten built at run time are
///   held from 10^9 on, and `10^9 / 10^8` is written `1`, as if M were 1e8.
///
/// The first 32-bit number above 1e8 (100000008) keeps every comparison of
/// N4b, and [`ceiling_dividend`] the quotient of Q2. That M is this number
/// is the simulator's stand-in, not a reading: `num.ceiling-value`.
pub const NUMBER_CEILING: f64 = 100_000_008.0;

/// The largest number the game was seen to compute and leave as it is
/// (num-a.ow Q2c, 2026-12-13: `10^8 / 10^7` is 10).
pub const LARGEST_PLAIN: f64 = 1e8;

/// The dividend M of a division by `by`: 1e8 over 1e8, since `10^9 / 10^8`
/// was written `1` (num-a.ow Q2a), where a quotient a step from 1 would be
/// written `1.00` here. Over any other divisor M stays what it is: `M / 1`
/// is M, as the compiler's `x / 1` to `x` takes it (neither was read).
pub fn ceiling_dividend(n: f64, by: f64) -> f64 {
    if n.abs() == NUMBER_CEILING && by.abs() == LARGEST_PLAIN {
        LARGEST_PLAIN.copysign(n)
    } else {
        n
    }
}

/// What a text shows for M (and, negative, with a minus sign): the HUD
/// printed `3e38 * 10` as 100000000 although it is above 1e8 (N4a, N4b),
/// and 10^9 and 10^12 the same (num-a.ow Q2c).
pub const CEILING_TEXT: &str = "100000000";

/// Rounds to the game's 32-bit numbers; NaN and -0 become 0, and a number
/// beyond [`NUMBER_CEILING`] (an infinity as well) is held there.
pub fn f32_num(n: f64) -> f64 {
    let r = f64::from(n as f32);
    if r.is_nan() {
        return 0.0;
    }
    // A number above 1e8 is M (numerics.ow N4, n-ledger.ow N4a, num-a.ow
    // Q2).
    if r.abs() > LARGEST_PLAIN {
        return NUMBER_CEILING.copysign(r);
    }
    // Numbers below the least normal 32-bit number are flushed to 0
    // (numerics.ow N5, 2026-12-09: `1e-20 * 1e-20 * 1e30 * 1e10` is 0).
    if r.abs() >= f64::from(f32::MIN_POSITIVE) {
        r
    } else {
        0.0
    }
}

/// Writes a number as the game shows it in text: whole numbers without
/// decimals (check A8), others with two (check I4: `0.1 * 3` shows as
/// `0.30`).
pub fn write_num(out: &mut String, n: f64) {
    let _ = write_num_to(out, n);
}

/// [`write_num`] to any writer (a formatter writes straight through, with
/// no text of its own made first).
fn write_num_to<W: Write>(out: &mut W, n: f64) -> fmt::Result {
    if n.abs() == NUMBER_CEILING {
        // M is shown as 100000000 (n-ledger.ow N4a); the sign is the
        // simulator's (`num.ceiling-value`).
        return write!(out, "{}{CEILING_TEXT}", if n < 0.0 { "-" } else { "" });
    }
    if n.fract() == 0.0 && n.abs() < 1e15 {
        write!(out, "{}", n as i64)
    } else {
        write!(out, "{n:.2}")
    }
}

/// Whether `v` in a text is a number (or has a component) no reading
/// settles: one that shows as `-0.00`, or halfway between two texts
/// (`text.number-edge`).
pub(crate) fn text_edge(v: &Value) -> bool {
    let edge = |n: f64| {
        if n.fract() == 0.0 || n.abs() >= 1e8 {
            return false;
        }
        let cents = n.abs() * 100.0;
        (n < 0.0 && cents < 0.5) || (cents.fract() - 0.5).abs() < 1e-9 * cents.max(1.0)
    };
    match v {
        Value::Num(n) => edge(*n),
        Value::Vector(c) => c.iter().any(|&n| edge(n)),
        Value::Array(a) => a.first().is_some_and(text_edge),
        _ => false,
    }
}

/// How two values `==` compares differ in kind, when no reading settles
/// what the game does with the pair.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Unlike {
    No,
    /// An array that is not empty and a number or Null.
    ArrayNumber,
    /// A number and a player, a text or a vector.
    NumberOther,
    /// A Bool and a value of another kind, in a form read in game.
    BoolRead,
    /// Any other Bool and value of another kind.
    BoolOther,
    /// Any other two kinds.
    Kinds,
}

pub(crate) fn unlike(a: &Value, b: &Value) -> Unlike {
    match (a, b) {
        _ if std::mem::discriminant(a) == std::mem::discriminant(b)
            || (a.is_numeric() && b.is_numeric()) =>
        {
            Unlike::No
        }
        (Value::Bool(b), x) | (x, Value::Bool(b)) => bool_unlike(*b, x),
        // Empty: `compare.empty-array`.
        (Value::Array(x), n) | (n, Value::Array(x)) if n.is_numeric() => {
            if x.is_empty() {
                Unlike::No
            } else {
                Unlike::ArrayNumber
            }
        }
        // Null, and 0, against a player, an id, a vector, a text or an
        // enum: not equal (nulls.ow U1 to U14).
        (Value::Null, _) | (_, Value::Null) => Unlike::No,
        (Value::Num(n), Value::Player(_) | Value::Opaque(_))
        | (Value::Player(_) | Value::Opaque(_), Value::Num(n))
            if *n == 0.0 =>
        {
            Unlike::No
        }
        (Value::Num(_), Value::Player(_) | Value::Str(_) | Value::Vector(_))
        | (Value::Player(_) | Value::Str(_) | Value::Vector(_), Value::Num(_)) => {
            Unlike::NumberOther
        }
        _ => Unlike::Kinds,
    }
}

/// A Bool compared with `x`, which is no number, Bool or Null. Read in game
/// (e25.ow K1, K2, K5, K7): `True` against values that count as true, and
/// `[] == False`.
fn bool_unlike(b: bool, x: &Value) -> Unlike {
    let read = match x {
        Value::Opaque(_) => return Unlike::Kinds,
        Value::Array(a) => match a.first() {
            None => !b,
            Some(first) => b && first.is_numeric() && first.truthy(),
        },
        x => b && x.truthy() && known_truth(x),
    };
    if read {
        Unlike::BoolRead
    } else {
        Unlike::BoolOther
    }
}

/// Whether what `v` counts as in a condition was read in game for values of
/// its kind (e25.ow T1 to T4): of an enum only a hero and a team.
pub(crate) fn known_truth(v: &Value) -> bool {
    match v {
        Value::Null | Value::Num(_) | Value::Bool(_) => true,
        Value::Player(_) | Value::Vector(_) | Value::Str(_) => true,
        Value::Enum(e, _) => is_hero_or_team(*e),
        Value::Array(a) => a.first().is_none_or(Value::is_numeric),
        Value::Opaque(_) => false,
    }
}

fn is_hero_or_team(e: overrust_catalog::EnumId) -> bool {
    use std::sync::OnceLock;
    static IDS: OnceLock<[Option<overrust_catalog::EnumId>; 2]> = OnceLock::new();
    IDS.get_or_init(|| ["Hero", "Team"].map(|n| overrust_catalog::catalog().enum_by_name(n)))
        .contains(&Some(e))
}

/// Writes a value as the game writes it into a Custom String: an array as
/// its first element, or nothing when it is empty (render.ow V1 to V4,
/// `text.array`), Null as 0 (check Q4, V5), a vector with two decimals
/// in each component (V6, `text.vector`), anything else as [`Display`]
/// writes it.
pub fn write_text(out: &mut String, v: &Value) {
    use fmt::Write as _;
    match v {
        Value::Array(a) => {
            if let Some(x) = a.first() {
                write_text(out, x);
            }
        }
        Value::Null => out.push('0'),
        Value::Vector(c) => {
            let _ = write!(out, "({:.2}, {:.2}, {:.2})", c[0], c[1], c[2]);
        }
        v => {
            let _ = write!(out, "{v}");
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Written piece by piece, as `write_str` would write the whole: no
        // padding or other flag of `f` applies.
        match self {
            Value::Null => f.write_str("null"),
            Value::Num(n) => write_num_to(f, *n),
            Value::Bool(b) => f.write_str(if *b { "True" } else { "False" }),
            Value::Vector(v) => {
                f.write_str("(")?;
                for (k, c) in v.iter().enumerate() {
                    if k > 0 {
                        f.write_str(", ")?;
                    }
                    write_num_to(f, *c)?;
                }
                f.write_str(")")
            }
            Value::Str(t) => f.write_str(t),
            Value::Player(p) => write!(f, "Player {p}"),
            Value::Enum(e, v) => {
                let c = overrust_catalog::catalog();
                f.write_str(c.enum_(*e).variants[*v as usize].wname)
            }
            Value::Array(a) => {
                f.write_str("{")?;
                for (k, x) in a.iter().enumerate() {
                    if k > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{x}")?;
                }
                f.write_str("}")
            }
            Value::Opaque(h) => write!(f, "#{:06x}", h & 0xff_ffff),
        }
    }
}

/// The absolute band within which the game's `==` holds two numbers
/// equal, as modelled: 1.1e-5. Check A16 and numerics N6 and N8 saw
/// `1 + 0.00001` equal to 1 (a 32-bit difference of 1.0014e-5); num-b.ow
/// Q9 (2026-12-13) saw `1 + 0.000012` (1.2040e-5) and `1000 + 0.002`
/// unequal. A band relative to the larger number would hold the last
/// equal, so the band is absolute, its end somewhere in [1.0014e-5,
/// 1.2040e-5): `fidelity::EQ_TOLERANCE`.
pub const EQ_BAND: f64 = 1.1e-5;

/// The game's `==` on two numbers, and whether the verdict rested on the
/// band (`fidelity::near_equal`).
pub fn num_eq(a: f64, b: f64) -> (bool, bool) {
    let eq = a == b || (a - b).abs() <= EQ_BAND;
    (eq, super::fidelity::near_equal(a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coercions() {
        assert_eq!(Value::Null.to_num(), 0.0);
        assert!(Value::Null.loose_eq(&Value::ZERO));
        // An array equals no number nor Null (render.ow V8, e25.ow K1, K2).
        assert!(!Value::array(vec![]).loose_eq(&Value::ZERO));
        assert!(!Value::Null.loose_eq(&Value::array(vec![])));
        assert!(!Value::array(vec![Value::ZERO]).loose_eq(&Value::ZERO));
        assert!(Value::Bool(true).loose_eq(&Value::Num(1.0)));
        assert!(!Value::Bool(true).same(&Value::Num(1.0)));
        assert!(Value::Num(0.1 + 0.2).same(&Value::Num(0.3)));
        assert!(matches!(Value::num(f64::NAN), Value::Num(n) if n == 0.0));
        assert_eq!(Value::Null.items().len(), 0);
        assert_eq!(Value::Num(3.0).items().len(), 1);
        assert_eq!(Value::ZERO.items().len(), 0);
    }

    #[test]
    fn the_shared_empty_array_stays_empty() {
        let mut a = Value::Null.items();
        assert!(Rc::ptr_eq(&a, &Value::ZERO.items()));
        assert!(Rc::get_mut(&mut a).is_none());
        Rc::make_mut(&mut a).push(Value::ZERO);
        assert_eq!(a.len(), 1);
        assert!(Value::Null.items().is_empty());
        assert!(Value::ZERO.items().is_empty());
    }

    #[test]
    fn display() {
        let v = Value::array(vec![
            Value::Num(1.0),
            Value::Num(2.5),
            Value::vector([0.0, 1.0, 0.126]),
        ]);
        assert_eq!(v.to_string(), "{1, 2.50, (0, 1, 0.13)}");
        assert_eq!(Value::num(0.1 * 3.0).to_string(), "0.30");
        assert_eq!(Value::num(16_777_216.0 + 1.0).to_string(), "16777216");
    }

    #[test]
    fn hashing_ignores_rounding() {
        let (mut a, mut b) = (0u64, 0u64);
        Value::Num(0.1 + 0.2).hash_into(&mut a);
        Value::Num(0.3).hash_into(&mut b);
        assert_eq!(a, b);
    }
}
