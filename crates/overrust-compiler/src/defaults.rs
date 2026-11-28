//! Converts catalog default values (Workshop text such as
//! `All Players(All Teams)` or `Ignore Condition`) into IR.

use overrust_catalog::{BaseTy, Ty, catalog};
use overrust_workshop::ExprId;
use overrust_workshop::build::Builder;

/// Parses `text` as a Workshop expression expected to have type `expected`.
/// Returns `None` if the text cannot be understood (a catalog bug).
pub fn lower_default(b: &mut Builder, text: &str, expected: Ty) -> Option<ExprId> {
    let mut p = P {
        s: text.trim(),
        i: 0,
    };
    let e = p.expr(b, expected)?;
    p.ws();
    (p.i == p.s.len()).then_some(e)
}

struct P<'a> {
    s: &'a str,
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s.as_bytes()[self.i] == b' ' {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.s.as_bytes().get(self.i).copied()
    }

    fn expr(&mut self, b: &mut Builder, expected: Ty) -> Option<ExprId> {
        self.ws();
        let c = self.peek()?;
        if c == b'-' || c.is_ascii_digit() {
            let start = self.i;
            self.i += 1;
            while matches!(self.peek(), Some(b'0'..=b'9' | b'.')) {
                self.i += 1;
            }
            let n: f64 = self.s[start..self.i].parse().ok()?;
            return Some(b.num(n));
        }
        if c == b'"' {
            let end = self.s[self.i + 1..].find('"')? + self.i + 1;
            let t = &self.s[self.i + 1..end];
            self.i = end + 1;
            let t = b.text(t);
            if expected.base == BaseTy::String && expected.depth == 0 {
                // A bare string where a String value is expected: wrap it.
                let cs = b.sp.custom_string;
                return Some(b.value(cs, &[t]));
            }
            return Some(t);
        }
        // A name: everything up to `(`, `,` or `)`.
        let start = self.i;
        while let Some(c) = self.peek() {
            if matches!(c, b'(' | b',' | b')') {
                break;
            }
            self.i += 1;
        }
        let name = self.s[start..self.i].trim_end();
        let cat = catalog();
        self.ws();
        if self.peek() == Some(b'(') {
            self.i += 1;
            let vid = cat.value_by_wname(name)?;
            let f = cat.value(vid);
            let mut args = Vec::new();
            loop {
                self.ws();
                if self.peek() == Some(b')') {
                    self.i += 1;
                    break;
                }
                let pty = f.params.get(args.len()).map(|p| p.ty).unwrap_or(Ty::ANY);
                // Custom String's first argument is raw text.
                let pty = if vid == b.sp.custom_string && args.is_empty() {
                    Ty::ANY
                } else {
                    pty
                };
                args.push(self.expr(b, pty)?);
                self.ws();
                match self.peek()? {
                    b',' => self.i += 1,
                    b')' => {
                        self.i += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            // Fill omitted trailing arguments with their own defaults.
            while args.len() < f.params.len() {
                let p = &f.params[args.len()];
                args.push(lower_default(b, p.default?, p.ty)?);
            }
            return Some(b.value(vid, &args));
        }
        // Bare enum literal of the expected enum.
        if let BaseTy::Literal(e) = expected.base {
            let v = cat.enum_(e).variant_by_wname(name)?;
            return Some(b.literal(e, v));
        }
        // Team constants are values written bare.
        if expected.base == BaseTy::Team || expected.base == BaseTy::Any {
            let te = b.sp.team_enum;
            if let Some(v) = cat.enum_(te).variant_by_wname(name) {
                let lit = b.literal(te, v);
                let t = b.sp.team;
                return Some(b.value(t, &[lit]));
            }
        }
        let vid = cat.value_by_wname(name)?;
        let f = cat.value(vid);
        let mut args = Vec::new();
        for p in &f.params {
            args.push(lower_default(b, p.default?, p.ty)?);
        }
        Some(b.value(vid, &args))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_workshop::emit::{EmitOptions, emit_expr};

    fn roundtrip(text: &str, ty: Ty) -> String {
        let mut b = Builder::new();
        let e = lower_default(&mut b, text, ty).unwrap_or_else(|| panic!("failed: {text}"));
        emit_expr(&b.prog, e, EmitOptions::default())
    }

    #[test]
    fn parses_defaults() {
        assert_eq!(
            roundtrip("All Players(All Teams)", Ty::ANY),
            "All Players(All Teams)"
        );
        assert_eq!(roundtrip("Vector(0, 0, 0)", Ty::VECTOR), "Vector(0, 0, 0)");
        assert_eq!(roundtrip("Event Player", Ty::PLAYER), "Event Player");
        assert_eq!(roundtrip("-1.5", Ty::NUMBER), "-1.5");
        assert_eq!(roundtrip("Color(White)", Ty::ANY), "Color(White)");
    }

    /// Every default in the catalog must be understood by `lower_default`.
    #[test]
    fn every_catalog_default_parses() {
        let cat = catalog();
        let mut failures = Vec::new();
        for f in cat.actions.iter().chain(cat.values.iter()) {
            for p in &f.params {
                if let Some(d) = p.default {
                    let mut b = Builder::new();
                    if lower_default(&mut b, d, p.ty).is_none() {
                        failures.push(format!(
                            "{} ({}) param {}: `{}`",
                            f.ident, f.line, p.name, d
                        ));
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} unparseable defaults:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}
