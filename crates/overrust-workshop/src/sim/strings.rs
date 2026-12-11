//! The Workshop's string functions on texts the simulator knows exactly.
//!
//! `String Slice`, `Char In String`, `Index Of String Char`, `String Split`
//! and `String Replace` are computed when their string arguments are known
//! texts; anything else (a game string, an unmodelled value) keeps the
//! deterministic stand-in value (`eval::oracle_typed`). Indices count
//! characters (Unicode scalar values).
//!
//! Checks A13 and I9 of `verify/verify.ovr` tested the edges in game: an
//! index out of range is an empty string, an empty separator or pattern
//! leaves the text whole (one piece), `String Slice` rounds its start and
//! length (half up: 1.5 is 2) and ends at start + length before clamping,
//! so (-1, 2) is one character, and `Char In String` rounds its index.

use super::value::Value;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StrOp {
    Slice,
    CharAt,
    IndexOf,
    Split,
    Replace,
}

fn text(v: &Value) -> Option<&str> {
    match v {
        Value::Str(s) => Some(s),
        _ => None,
    }
}

/// A separator, pattern or replacement: a text, or a number written as the
/// game writes it in text (OverPy's optimiser splits on `First Of(Null)`,
/// the number 0, meaning `"0"`).
/// A vector or an array is its text in a Custom String (render.ow V13 to
/// V15: `First Of(Up)` splits at `(0.00, 1.00, 0.00)`, `Empty Array` is
/// the empty text; `text.pattern`).
fn pattern(v: &Value) -> Option<String> {
    match v {
        Value::Str(s) => Some(s.to_string()),
        Value::Num(_) | Value::Null | Value::Vector(_) | Value::Array(_) => {
            let mut out = String::new();
            super::value::write_text(&mut out, v);
            Some(out)
        }
        _ => None,
    }
}

/// Whether `op` read one of the ASCII marks `{ } \ " < >`, which the game
/// was not seen to keep one by one in these functions
/// (`text.punctuation-other`); the other 26 marks were (`text.punctuation`,
/// compressed.ow K1 to K16), as were letters, digits and spaces.
pub(crate) fn reads_unmeasured_punctuation(op: StrOp, args: &[Value]) -> bool {
    matches!(op, StrOp::CharAt | StrOp::IndexOf | StrOp::Split)
        && args.iter().any(
            |v| matches!(v, Value::Str(s) if s.chars().any(|c| matches!(c, '{' | '}' | '\\' | '"' | '<' | '>'))),
        )
}

/// A number rounded half up, as the string functions round indices.
fn rounded(v: &Value) -> Option<f64> {
    match v {
        Value::Num(_) | Value::Bool(_) | Value::Null => Some((v.to_num() + 0.5).floor()),
        _ => None,
    }
}

fn str_value(s: impl Into<Rc<str>>) -> Value {
    Value::Str(s.into())
}

/// The result of `op` on `args`, or `None` when an argument is not a known
/// text or number.
pub(crate) fn eval(op: StrOp, args: &[Value]) -> Option<Value> {
    // OverPy's optimiser writes the empty string as `Char In String(Empty
    // Array, False)`: nothing has no characters.
    let nothing = match args.first()? {
        Value::Null => true,
        Value::Array(a) => a.is_empty(),
        _ => false,
    };
    if op == StrOp::CharAt && nothing {
        return Some(str_value(""));
    }
    let s = text(args.first()?)?;
    let count = s.chars().count() as f64;
    let clamp = |x: f64| x.clamp(0.0, count) as usize;
    Some(match op {
        StrOp::Slice => {
            // Seen in game (A13, I9): start and length are rounded (1.5 is
            // 2) and the end is start + length before clamping, so (-1, 2)
            // is one character.
            let start = rounded(args.get(1)?)?;
            let end = start + rounded(args.get(2)?)?;
            let (from, to) = (clamp(start), clamp(end));
            str_value(
                s.chars()
                    .skip(from)
                    .take(to.saturating_sub(from))
                    .collect::<String>(),
            )
        }
        StrOp::CharAt => {
            let i = rounded(args.get(1)?)?;
            let c = (i >= 0.0).then(|| s.chars().nth(i as usize)).flatten();
            str_value(c.map(String::from).unwrap_or_default())
        }
        StrOp::IndexOf => {
            let pat = pattern(args.get(1)?)?;
            let at = s.find(&pat).map_or(-1.0, |b| s[..b].chars().count() as f64);
            Value::num(at)
        }
        StrOp::Split => {
            let sep = pattern(args.get(1)?)?;
            if sep.is_empty() {
                Value::array(vec![str_value(s)])
            } else {
                Value::array(s.split(&sep).map(str_value).collect())
            }
        }
        StrOp::Replace => {
            let (pat, with) = (pattern(args.get(1)?)?, pattern(args.get(2)?)?);
            if pat.is_empty() {
                str_value(s)
            } else {
                str_value(s.replace(&pat, &with))
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: &str) -> Value {
        str_value(t)
    }

    #[test]
    fn computes_on_known_texts() {
        let n = Value::num;
        assert!(
            eval(StrOp::Slice, &[s("héllo"), n(1.0), n(3.0)])
                .unwrap()
                .same(&s("éll"))
        );
        assert!(
            eval(StrOp::Slice, &[s("abc"), n(-2.0), n(9.0)])
                .unwrap()
                .same(&s("abc"))
        );
        // As seen in game (A13).
        assert!(
            eval(StrOp::Slice, &[s("abcde"), n(-1.0), n(2.0)])
                .unwrap()
                .same(&s("a"))
        );
        assert!(
            eval(StrOp::Slice, &[s("abcde"), n(1.5), n(2.0)])
                .unwrap()
                .same(&s("cd"))
        );
        assert!(
            eval(StrOp::CharAt, &[s("abc"), n(2.0)])
                .unwrap()
                .same(&s("c"))
        );
        assert!(
            eval(StrOp::CharAt, &[s("abc"), n(5.0)])
                .unwrap()
                .same(&s(""))
        );
        assert!(
            eval(StrOp::IndexOf, &[s("ébc"), s("c")])
                .unwrap()
                .same(&n(2.0))
        );
        assert!(
            eval(StrOp::IndexOf, &[s("abc"), s("z")])
                .unwrap()
                .same(&n(-1.0))
        );
        let split = eval(StrOp::Split, &[s("a0b00c"), s("0")]).unwrap();
        assert!(split.same(&Value::array(vec![s("a"), s("b"), s(""), s("c")])));
        let by_zero = eval(StrOp::Split, &[s("a0b"), Value::Null]).unwrap();
        assert!(by_zero.same(&Value::array(vec![s("a"), s("b")])));
        let empty = Value::array(Vec::new());
        assert!(
            eval(StrOp::CharAt, &[empty, Value::Bool(false)])
                .unwrap()
                .same(&s(""))
        );
        assert!(
            eval(StrOp::Replace, &[s("aXbX"), s("X"), s("y")])
                .unwrap()
                .same(&s("ayby"))
        );
    }

    #[test]
    fn unknown_texts_are_not_computed() {
        assert!(
            eval(
                StrOp::Slice,
                &[Value::Opaque(3), Value::num(0.0), Value::num(1.0)]
            )
            .is_none()
        );
        assert!(eval(StrOp::IndexOf, &[s("abc"), Value::Opaque(1)]).is_none());
    }
}
