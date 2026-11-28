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

    /// A number, with -0 and non-finite results normalised to 0 (the game
    /// has no NaN or infinity that a program can observe).
    pub fn num(n: f64) -> Value {
        Value::Num(if n.is_finite() && n != 0.0 { n } else { 0.0 })
    }

    pub fn vector(v: [f64; 3]) -> Value {
        Value::Vector(v.map(|c| if c.is_finite() && c != 0.0 { c } else { 0.0 }))
    }

    pub fn array(items: Vec<Value>) -> Value {
        Value::Array(Rc::new(items))
    }

    /// The value as a number.
    pub fn to_num(&self) -> f64 {
        match self {
            Value::Null => 0.0,
            Value::Num(n) => *n,
            Value::Bool(b) => f64::from(u8::from(*b)),
            Value::Vector(v) => v[0],
            Value::Str(_) => 0.0,
            Value::Player(p) => f64::from(*p) + 1.0,
            Value::Enum(_, v) => f64::from(*v),
            Value::Array(a) => a.first().map_or(0.0, Value::to_num),
            Value::Opaque(h) => (h % 1000) as f64,
        }
    }

    /// The value as a condition.
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Num(n) => *n != 0.0,
            Value::Bool(b) => *b,
            Value::Vector(v) => v.iter().any(|c| *c != 0.0),
            Value::Str(s) => !s.is_empty(),
            Value::Player(_) | Value::Enum(..) => true,
            Value::Array(a) => !a.is_empty(),
            Value::Opaque(h) => h & 1 == 1,
        }
    }

    /// The elements of the value used as an array: an array's own, none
    /// for null and for 0 (a variable's initial value, so that appending to
    /// a fresh variable gives a one-element array: unverified in game), and
    /// the value itself otherwise.
    pub fn items(&self) -> Rc<Vec<Value>> {
        match self {
            Value::Array(a) => a.clone(),
            Value::Null => Rc::new(Vec::new()),
            Value::Num(n) if *n == 0.0 => Rc::new(Vec::new()),
            v => Rc::new(vec![v.clone()]),
        }
    }

    fn is_numeric(&self) -> bool {
        matches!(self, Value::Null | Value::Num(_) | Value::Bool(_))
    }

    /// The game's `==`: numbers, booleans and null compare by number;
    /// vectors by component; arrays element by element; an array against a
    /// number by its number (an empty array is 0).
    pub fn loose_eq(&self, other: &Value) -> bool {
        match (self, other) {
            (a, b) if a.is_numeric() && b.is_numeric() => a.to_num() == b.to_num(),
            (Value::Array(a), b) | (b, Value::Array(a)) if b.is_numeric() => {
                a.first().map_or(0.0, Value::to_num) == b.to_num()
            }
            (Value::Vector(a), Value::Vector(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Player(a), Value::Player(b)) => a == b,
            (Value::Enum(e, a), Value::Enum(f, b)) => e == f && a == b,
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.loose_eq(y))
            }
            (Value::Opaque(a), Value::Opaque(b)) => a == b,
            _ => false,
        }
    }

    /// Equality for comparing two runs: like `==`, but types must agree and
    /// numbers may differ by rounding (constant folding reassociates).
    pub fn same(&self, other: &Value) -> bool {
        fn close(a: f64, b: f64) -> bool {
            a == b || (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
        }
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Num(a), Value::Num(b)) => close(*a, *b),
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Vector(a), Value::Vector(b)) => (0..3).all(|k| close(a[k], b[k])),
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
            Value::Enum(e, v) => mix(h, (u64::from(e.0) << 20) | u64::from(*v) | 1 << 40),
            Value::Array(a) => {
                mix(h, 6 + a.len() as u64);
                a.iter().for_each(|x| x.hash_into(h));
            }
            Value::Opaque(x) => mix(h, *x),
        }
    }
}

/// Numbers as the game displays them in text: integers without decimals
/// (check A8), others with up to two.
pub fn write_num(out: &mut String, n: f64) {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        let _ = write!(out, "{}", n as i64);
    } else {
        let s = format!("{n:.2}");
        out.push_str(s.trim_end_matches('0').trim_end_matches('.'));
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = String::new();
        match self {
            Value::Null => s.push_str("null"),
            Value::Num(n) => write_num(&mut s, *n),
            Value::Bool(b) => s.push_str(if *b { "True" } else { "False" }),
            Value::Vector(v) => {
                s.push('(');
                for (k, c) in v.iter().enumerate() {
                    if k > 0 {
                        s.push_str(", ");
                    }
                    write_num(&mut s, *c);
                }
                s.push(')');
            }
            Value::Str(t) => s.push_str(t),
            Value::Player(p) => {
                let _ = write!(s, "Player {p}");
            }
            Value::Enum(e, v) => {
                let c = overrust_catalog::catalog();
                s.push_str(c.enum_(*e).variants[*v as usize].wname);
            }
            Value::Array(a) => {
                s.push('{');
                for (k, x) in a.iter().enumerate() {
                    if k > 0 {
                        s.push_str(", ");
                    }
                    let _ = write!(s, "{x}");
                }
                s.push('}');
            }
            Value::Opaque(h) => {
                let _ = write!(s, "#{:06x}", h & 0xff_ffff);
            }
        }
        f.write_str(&s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coercions() {
        assert_eq!(Value::Null.to_num(), 0.0);
        assert!(Value::Null.loose_eq(&Value::ZERO));
        assert!(Value::array(vec![]).loose_eq(&Value::ZERO));
        assert!(Value::Bool(true).loose_eq(&Value::Num(1.0)));
        assert!(!Value::Bool(true).same(&Value::Num(1.0)));
        assert!(Value::Num(0.1 + 0.2).same(&Value::Num(0.3)));
        assert!(matches!(Value::num(f64::NAN), Value::Num(n) if n == 0.0));
        assert_eq!(Value::Null.items().len(), 0);
        assert_eq!(Value::Num(3.0).items().len(), 1);
        assert_eq!(Value::ZERO.items().len(), 0);
    }

    #[test]
    fn display() {
        let v = Value::array(vec![
            Value::Num(1.0),
            Value::Num(2.5),
            Value::vector([0.0, 1.0, 0.126]),
        ]);
        assert_eq!(v.to_string(), "{1, 2.5, (0, 1, 0.13)}");
    }

    #[test]
    fn hashing_ignores_rounding() {
        let (mut a, mut b) = (0u64, 0u64);
        Value::Num(0.1 + 0.2).hash_into(&mut a);
        Value::Num(0.3).hash_into(&mut b);
        assert_eq!(a, b);
    }
}
