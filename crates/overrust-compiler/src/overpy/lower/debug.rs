//! OverPy's debugging helpers `debug(value)`, `arrayToString(array)` and
//! `buttonToString(button)` (Phase II D2), designed from what the game
//! was seen to do with values in a Custom String (`verify/render.ow`,
//! rows V1 to V22, read on 2026-12-05), not from OverPy's output:
//!
//! * an array written into a Custom String shows only its first element
//!   (V1, V2, V4) and an empty array shows nothing (V3), so a list is
//!   written element by element, each read by `Value In Array`;
//! * a read past the end gives 0 (V11), so each element is shown only when
//!   `Count Of` says it is there;
//! * `Count Of` of a number or Null is 0 (V7) and neither equals
//!   `Empty Array` (V8): a value that is not an array is shown as itself;
//! * six Custom Strings nested directly held 13 values (V16): a list is a
//!   tree of Custom Strings at most four deep, a debug line five;
//! * an input binding written between brackets shows them around its text
//!   or icon (V17, V21).
//!
//! What it does not rest on: `And` and `Or` as values (V9), `String Split`
//! on a vector or Null and `String Replace` by `Empty Array` (V13 to V15),
//! `Mapped Array` of a text (V19), and the length of a binding (V18). The
//! differences from OverPy's output are listed in `docs/overpy.md`.

use super::*;
use crate::lower::strings::{Piece, build_string};

/// How many elements `arrayToString` shows before `, ...+n`.
const LIST_SHOWN: usize = 12;
/// How many `debug` shows: its label shares the text.
const DEBUG_SHOWN: usize = 6;
/// The longest label `debug` writes before cutting it with `...`, so that
/// the label and the value fit in one Custom String of 128 characters.
const LABEL_MAX: usize = 60;

/// What is known of a value's type when it is compiled.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// Not an array: shown as the game shows it.
    Single,
    /// An array.
    Array,
    /// Either (OverPy's variables have no type).
    Unknown,
}

impl Lower<'_> {
    /// The single value argument of a helper, or an error.
    fn helper_arg<'e>(
        &mut self,
        n: &str,
        args: &'e [ast::Arg],
        span: Span,
    ) -> Option<&'e ast::Expr> {
        match args {
            [a] if a.name.is_none() => Some(&a.value),
            _ => {
                self.err("E0955", format!("`{n}` takes one value"), span);
                None
            }
        }
    }

    /// `debug(value)`: a HUD text on the left, above the others, that
    /// shows the value's source and the value, `label = value`, kept up to
    /// date.
    pub(super) fn debug_stmt(&mut self, args: &[ast::Arg], span: Span, out: &mut Vec<Stmt>) {
        let Some(arg) = self.helper_arg("debug", args, span) else {
            return;
        };
        let x = self.expr(arg, Ty::ANY);
        let shown = self.shown(x, DEBUG_SHOWN, false);
        let mut label = label(arg);
        if label.chars().count() > LABEL_MAX {
            label = label.chars().take(LABEL_MAX - 3).collect::<String>() + "...";
        }
        let text = build_string(
            &mut self.b,
            vec![Piece::Text(format!("{label} = ")), Piece::Arg(shown)],
        );
        let id = self.act("create_hud_text");
        let params = catalog().action(id).params.clone();
        let mut xs = Vec::with_capacity(params.len());
        for (k, p) in params.iter().enumerate() {
            let x = match k {
                2 => text,
                5 => self.b.num(-9999.0),
                _ => {
                    let d = match k {
                        0 => "All Players(All Teams)",
                        4 => "Left",
                        7 => "Color(White)",
                        9 => "Visible To Sort Order String and Color",
                        10 => "Default Visibility",
                        _ => "Null",
                    };
                    crate::defaults::lower_default(&mut self.b, d, p.ty)
                        .unwrap_or_else(|| self.b.null())
                }
            };
            xs.push(x);
        }
        self.push_action(id, xs, span, out);
    }

    /// `arrayToString(array)`: the elements between brackets, separated by
    /// commas, the first 12 of them and `...+n` for the rest. A value that
    /// is not an array is shown as itself.
    pub(super) fn array_to_string(&mut self, args: &[ast::Arg], span: Span) -> ExprId {
        let Some(arg) = self.helper_arg("arrayToString", args, span) else {
            return self.b.null();
        };
        let x = self.expr(arg, Ty::ANY);
        self.shown(x, LIST_SHOWN, true)
    }

    /// `buttonToString(button)`: the viewer's binding of the button
    /// between brackets, `[F]`, or for a mouse button its icon, `[[LMB]]`
    /// (V17, V21).
    pub(super) fn button_to_string(&mut self, args: &[ast::Arg], span: Span) -> ExprId {
        let Some(arg) = self.helper_arg("buttonToString", args, span) else {
            return self.b.null();
        };
        let ibs = self.val("input_binding_string");
        let ty = catalog().value(ibs).params[0].ty;
        let button = self.expr(arg, ty);
        let binding = self.b.value(ibs, &[button]);
        self.text_of("[{0}]", &[binding])
    }

    /// `Custom String(text, args...)` with the unused arguments null.
    fn text_of(&mut self, text: &str, args: &[ExprId]) -> ExprId {
        let t = self.b.text(text);
        let null = self.b.null();
        let mut all = vec![t];
        all.extend_from_slice(args);
        all.resize(4, null);
        let cs = self.sp.custom_string;
        self.b.value(cs, &all)
    }

    /// The text that shows `x`, a list of at most `n` elements if it is an
    /// array. `as_text`: a value known not to be an array is still made a
    /// text (`arrayToString`), rather than given as it is (`debug`, where
    /// it lands in a Custom String).
    fn shown(&mut self, x: ExprId, n: usize, as_text: bool) -> ExprId {
        match self.kind(x) {
            Kind::Single if as_text => self.text_of("{0}", &[x]),
            Kind::Single => x,
            k => self.bound(x, |l, a| {
                let list = l.list(a, n);
                if k == Kind::Array {
                    return list;
                }
                // An array is a list, and so is an empty one; any other
                // value is shown as itself. `Count Of` of a value that is
                // not an array is 0 (V7), and such a value is not equal to
                // `Empty Array` (V8). Only a value that counts 0 is
                // compared, so no two arrays with elements are.
                let count = l.count_of(a);
                let zero = l.b.num(0.0);
                let none = l.b.compare(count, "Eq", zero);
                let empty = l.b.value0(l.sp.empty_array);
                let is_empty = l.b.compare(a, "Eq", empty);
                let brackets = l.text_of("[]", &[]);
                let itself = l.text_of("{0}", &[a]);
                let ite = l.sp.if_then_else;
                let other = l.b.value(ite, &[is_empty, brackets, itself]);
                l.b.value(ite, &[none, other, list])
            }),
        }
    }

    /// `f(x)`, with `x` evaluated once: given to `f` as the current array
    /// element of a `Mapped Array` over an array of one, whose result shows
    /// as its only element (V2). A value of one element is given as it
    /// is, and so is any value inside a lambda, where a second `Mapped
    /// Array` would be a nest the game refuses.
    fn bound(&mut self, x: ExprId, f: impl FnOnce(&mut Self, ExprId) -> ExprId) -> ExprId {
        if self.single(x) || !self.lambdas.is_empty() {
            return f(self, x);
        }
        let one = self.b.value(self.sp.array, &[x]);
        let cae = self.b.value0(self.sp.current_array_element);
        let body = f(self, cae);
        let mapped = self.sp.mapped_array;
        self.b.value(mapped, &[one, body])
    }

    fn count_of(&mut self, a: ExprId) -> ExprId {
        let c = self.sp.count_of;
        self.b.value(c, &[a])
    }

    /// `[a0, a1, ...]`: element `i` shown when `Count Of(a) > i`, as a
    /// read past the end gives 0 (V11). The pieces are nested three to a
    /// Custom String, a tree rather than a chain, so that 13 pieces are
    /// four deep.
    fn list(&mut self, a: ExprId, n: usize) -> ExprId {
        let mut pieces = Vec::with_capacity(n + 1);
        for i in 0..n {
            pieces.push(self.element(a, i));
        }
        // `, ...+n` when more remain.
        let count = self.count_of(a);
        let shown = self.b.num(n as f64);
        let more = self.b.compare(count, "Gt", shown);
        let sub = self.sp.subtract;
        let rest = self.b.value(sub, &[count, shown]);
        let tail = self.text_of(", ...+{0}", &[rest]);
        let none = self.text_of("", &[]);
        let ite = self.sp.if_then_else;
        pieces.push(self.b.value(ite, &[more, tail, none]));
        while pieces.len() > 3 {
            pieces = pieces
                .chunks(3)
                .map(|c| match c {
                    [one] => *one,
                    _ => {
                        let text = ["{0}", "{1}", "{2}"][..c.len()].concat();
                        self.text_of(&text, c)
                    }
                })
                .collect();
        }
        let text = format!("[{}]", ["{0}", "{1}", "{2}"][..pieces.len()].concat());
        self.text_of(&text, &pieces)
    }

    /// Element `i` of `a` (after `, ` but for the first), or nothing when
    /// `a` has no element `i`.
    fn element(&mut self, a: ExprId, i: usize) -> ExprId {
        let count = self.count_of(a);
        let at = self.b.num(i as f64);
        let there = self.b.compare(count, "Gt", at);
        let via = self.sp.value_in_array;
        let read = self.b.value(via, &[a, at]);
        let shown = if i == 0 {
            read
        } else {
            self.text_of(", {0}", &[read])
        };
        let none = self.text_of("", &[]);
        let ite = self.sp.if_then_else;
        self.b.value(ite, &[there, shown, none])
    }

    /// Whether `x` is one element: reading it again costs no more than
    /// binding it.
    fn single(&self, x: ExprId) -> bool {
        match self.b.get(x) {
            Expr::Num(_) | Expr::Text(_) | Expr::Literal(..) | Expr::Global(_) => true,
            Expr::Value(_, args) => args.is_empty(),
            _ => false,
        }
    }

    fn kind(&self, x: ExprId) -> Kind {
        match self.b.get(x) {
            Expr::Num(_) | Expr::Text(_) | Expr::Literal(..) => Kind::Single,
            Expr::Value(v, _) => {
                let ret = catalog().value(*v).ret;
                if ret.is_array() {
                    Kind::Array
                } else if matches!(ret.base, BaseTy::Any | BaseTy::Players) {
                    Kind::Unknown
                } else {
                    Kind::Single
                }
            }
            _ => Kind::Unknown,
        }
    }
}

/// The source of `e` as OverPy writes it, for `debug`'s label: printed
/// from the syntax tree, so that a value from a macro reads as what it
/// stands for.
pub(super) fn label(e: &ast::Expr) -> String {
    let mut out = String::new();
    write_expr(e, 0, &mut out);
    out
}

/// How tightly an operator binds (higher binds tighter), as the parser
/// reads them.
fn precedence(e: &E) -> u8 {
    match e {
        E::IfElse { .. } | E::Lambda(..) => 1,
        E::Binary("or", ..) => 2,
        E::Binary("and", ..) => 3,
        E::Unary("not", _) => 4,
        E::Binary("==" | "!=" | "<" | "<=" | ">" | ">=" | "in" | "not in", ..) => 5,
        E::Binary("|", ..) => 6,
        E::Binary("^", ..) => 7,
        E::Binary("&", ..) => 8,
        E::Binary("+" | "-", ..) => 9,
        E::Binary("*" | "/" | "%", ..) => 10,
        E::Unary(..) => 11,
        E::Binary("**", ..) => 12,
        _ => 13,
    }
}

fn write_expr(e: &ast::Expr, min: u8, out: &mut String) {
    let p = precedence(&e.k);
    if p < min {
        out.push('(');
        write_expr(e, 0, out);
        out.push(')');
        return;
    }
    match &e.k {
        E::Num(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                out.push_str(&format!("{}", *n as i64));
            } else {
                out.push_str(&format!("{n}"));
            }
        }
        E::Str {
            prefix,
            text,
            fargs,
        } => {
            out.push_str(prefix);
            out.push('"');
            let mut fields = fargs.iter();
            let mut rest: &str = text;
            while let Some(at) = rest.find("{}") {
                let Some(f) = fields.next() else { break };
                push_text(&rest[..at], out);
                out.push('{');
                write_expr(f, 0, out);
                out.push('}');
                rest = &rest[at + 2..];
            }
            push_text(rest, out);
            out.push('"');
        }
        E::Name(n) => out.push_str(n),
        E::Member(o, n) => {
            write_expr(o, 13, out);
            out.push('.');
            out.push_str(n);
        }
        E::Call(f, args) => {
            write_expr(f, 13, out);
            out.push('(');
            for (k, a) in args.iter().enumerate() {
                if k > 0 {
                    out.push_str(", ");
                }
                if let Some(n) = &a.name {
                    out.push_str(n);
                    out.push('=');
                }
                write_expr(&a.value, 0, out);
            }
            out.push(')');
        }
        E::Index(a, i) => {
            write_expr(a, 13, out);
            out.push('[');
            write_expr(i, 0, out);
            out.push(']');
        }
        E::Unary(op, x) => {
            out.push_str(op);
            if *op == "not" {
                out.push(' ');
            }
            write_expr(x, p, out);
        }
        E::Binary(op, l, r) => {
            // Left-associative but for `**`: the operand on the other side
            // needs brackets at the same precedence.
            let (lp, rp) = if *op == "**" { (p + 1, p) } else { (p, p + 1) };
            write_expr(l, lp, out);
            out.push(' ');
            out.push_str(op);
            out.push(' ');
            write_expr(r, rp, out);
        }
        E::IfElse { cond, then, els } => {
            write_expr(then, 2, out);
            out.push_str(" if ");
            write_expr(cond, 2, out);
            out.push_str(" else ");
            write_expr(els, 1, out);
        }
        E::List(xs) => {
            out.push('[');
            for (k, x) in xs.iter().enumerate() {
                if k > 0 {
                    out.push_str(", ");
                }
                write_expr(x, 0, out);
            }
            out.push(']');
        }
        E::Dict(kvs) => {
            out.push('{');
            for (k, (key, v)) in kvs.iter().enumerate() {
                if k > 0 {
                    out.push_str(", ");
                }
                match key {
                    Some(key) => write_expr(key, 0, out),
                    None => out.push_str("default"),
                }
                out.push_str(": ");
                write_expr(v, 0, out);
            }
            out.push('}');
        }
        E::Comp {
            elem,
            var,
            index,
            iter,
            cond,
        } => {
            out.push('[');
            write_expr(elem, 0, out);
            out.push_str(" for ");
            out.push_str(var);
            if let Some(i) = index {
                out.push_str(", ");
                out.push_str(i);
            }
            out.push_str(" in ");
            write_expr(iter, 2, out);
            if let Some(c) = cond {
                out.push_str(" if ");
                write_expr(c, 2, out);
            }
            out.push(']');
        }
        E::Lambda(ps, body) => {
            out.push_str("lambda ");
            out.push_str(&ps.join(", "));
            out.push_str(": ");
            write_expr(body, 0, out);
        }
        E::SettingType(n, xs) => {
            out.push_str(n);
            out.push('[');
            for (k, x) in xs.iter().enumerate() {
                if k > 0 {
                    out.push_str(", ");
                }
                write_expr(x, 0, out);
            }
            out.push(']');
        }
        E::Error => out.push('?'),
    }
}

/// A string literal's text in a label, with a line break or other
/// control character as a space so that the label stays on one line. No
/// backslash is written: one changed what the game made of the text after
/// it (V18).
fn push_text(t: &str, out: &mut String) {
    out.extend(t.chars().map(|c| if c.is_control() { ' ' } else { c }));
}

#[cfg(test)]
mod tests {
    use crate::overpy;
    use overrust_syntax::{Diagnostics, SourceMap};
    use overrust_workshop::emit::{EmitOptions, emit};
    use std::path::Path;

    fn compile(src: &str) -> (String, Diagnostics) {
        let mut sm = SourceMap::new();
        let root = sm.add("main.opy", src);
        let mut d = Diagnostics::new();
        let mut load = |_: &Path| Err::<String, String>("no includes".into());
        let prog = overpy::compile(&mut sm, root, Path::new("main.opy"), &mut load, &mut d);
        let opts = EmitOptions {
            infix: false,
            portable: true,
            lang: None,
        };
        (emit(&prog, opts), d)
    }

    fn rule(body: &str) -> String {
        let src = format!(
            "globalvar A\nglobalvar B\nplayervar P\nrule \"r\":\n    @Event eachPlayer\n{body}"
        );
        let (t, d) = compile(&src);
        assert!(!d.has_errors(), "{d:?}\n{t}");
        t
    }

    fn codes(body: &str) -> Vec<&'static str> {
        let (_, d) = compile(&format!("globalvar A\nrule \"r\":\n{body}"));
        d.list.iter().map(|d| d.code).collect()
    }

    /// The deepest nesting of `Custom String`s in `t`.
    fn custom_string_depth(t: &str) -> usize {
        let (mut stack, mut deepest) = (Vec::new(), 0);
        let b = t.as_bytes();
        let mut in_text = false;
        for (i, &c) in b.iter().enumerate() {
            match c {
                b'"' if i == 0 || b[i - 1] != b'\\' => in_text = !in_text,
                _ if in_text => {}
                b'(' => {
                    stack.push(t[..i].ends_with("Custom String"));
                    deepest = deepest.max(stack.iter().filter(|&&x| x).count());
                }
                b')' => {
                    stack.pop();
                }
                _ => {}
            }
        }
        deepest
    }

    fn label_of(src: &str) -> String {
        let mut d = Diagnostics::new();
        let toks = overpy::lex::lex(src, 0, overpy::lex::Mode::File, &mut d);
        let items = overpy::parse::parse(&toks, &mut d);
        assert!(!d.has_errors(), "{d:?}");
        let Some(overpy::ast::Item::Rule { body, .. }) = items.first() else {
            panic!("a rule");
        };
        let overpy::ast::S::Expr(e) = &body[0].k else {
            panic!("an expression");
        };
        super::label(e)
    }

    #[test]
    fn labels_are_written_as_overpy_reads_them() {
        let l = |e: &str| label_of(&format!("rule \"r\":\n    {e}\n"));
        assert_eq!(l("(a + b) * c"), "(a + b) * c");
        assert_eq!(l("a + b * c"), "a + b * c");
        assert_eq!(l("a - (b - c)"), "a - (b - c)");
        assert_eq!(l("(a - b) - c"), "a - b - c");
        assert_eq!(l("-(a + 1)"), "-(a + 1)");
        assert_eq!(l("not (a and b) or c"), "not (a and b) or c");
        assert_eq!(l("eventPlayer.P[0]"), "eventPlayer.P[0]");
        assert_eq!(l("f(1, x=2.5)"), "f(1, x=2.5)");
        assert_eq!(l("a if b else c"), "a if b else c");
        assert_eq!(
            l("[x * 2 for x in A if x > 1]"),
            "[x * 2 for x in A if x > 1]"
        );
        assert_eq!(l("sorted(A, lambda x: -x)"), "sorted(A, lambda x: -x)");
        assert_eq!(l("f\"a{x + 1}b\""), "f\"a{x + 1}b\"");
        // A line break in a string is a space: the label stays one line.
        assert_eq!(l("t\"one\\ntwo\""), "t\"one two\"");
    }

    #[test]
    fn debug_is_a_left_hud_text_of_label_and_value() {
        let t = rule("    debug(B + 1)\n");
        assert!(
            t.contains(
                "Create HUD Text(All Players(All Teams), Null, Custom String(\"B + 1 = {0}\""
            ),
            "{t}"
        );
        assert!(
            t.contains(
                "Left, -9999, Null, Color(White), Null, Visible To Sort Order String and Color, Default Visibility)"
            ),
            "{t}"
        );
        // A text is shown as it is.
        let t = rule("    debug(\"x\")\n");
        assert!(
            t.contains("Custom String(\"\\\"x\\\" = {0}\", Custom String(\"x\"))"),
            "{t}"
        );
        // A long label is cut.
        let long = "A + A + A + A + A + A + A + A + A + A + A + A + A + A + A + A + A";
        let t = rule(&format!("    debug({long})\n"));
        let cut = &long[..57];
        assert!(t.contains(&format!("\"{cut}... = {{0}}\"")), "{t}");
    }

    #[test]
    fn a_list_is_shown_element_by_element_and_bound_once() {
        // A variable is read again where it is needed: one element.
        let t = rule("    A = arrayToString(B)\n");
        assert!(!t.contains("Mapped Array"), "{t}");
        assert!(t.contains("Value In Array(Global Variable(B), 11)"), "{t}");
        assert!(!t.contains("Value In Array(Global Variable(B), 12)"), "{t}");
        assert!(t.contains("Custom String(\", ...+{0}\""), "{t}");
        // Anything larger is evaluated once, as the element of a Mapped
        // Array over an array of one.
        let t = rule("    A = arrayToString(eventPlayer.P)\n");
        assert!(
            t.contains("Mapped Array(Array(Player Variable(Event Player, P)), "),
            "{t}"
        );
        assert_eq!(
            t.matches("Player Variable(Event Player, P)").count(),
            1,
            "{t}"
        );
        // An array is not tested for being one.
        let t = rule("    A = arrayToString([1, 2])\n");
        assert!(!t.contains("Empty Array"), "{t}");
        // A value known not to be an array is its text.
        let t = rule("    A = arrayToString(B + 1 == 2)\n");
        assert!(
            t.contains("Set Global Variable(A, Custom String(\"{0}\", Compare("),
            "{t}"
        );
        assert!(!t.contains("Count Of"), "{t}");
    }

    #[test]
    fn a_list_inside_a_lambda_is_not_a_second_mapped_array() {
        let t = rule("    A = [arrayToString(x + 1) for x in B]\n");
        assert_eq!(t.matches("Mapped Array(").count(), 1, "{t}");
    }

    #[test]
    fn custom_strings_nest_at_most_as_deep_as_measured() {
        // V16: six nested Custom Strings showed all their values.
        for body in [
            "    A = arrayToString(B)\n",
            "    A = arrayToString(eventPlayer.P)\n",
            "    debug(B)\n",
            "    debug(eventPlayer.P)\n",
        ] {
            let t = rule(body);
            let depth = custom_string_depth(&t);
            assert!(depth <= 5, "{body}: {depth}\n{t}");
        }
    }

    #[test]
    fn button_to_string_brackets_the_binding() {
        let t = rule("    A = buttonToString(Button.JUMP)\n");
        assert!(
            t.contains("Set Global Variable(A, Custom String(\"[{0}]\", Input Binding String(Button(Jump))))"),
            "{t}"
        );
    }

    #[test]
    fn misuse_is_an_error() {
        assert_eq!(codes("    debug()\n"), ["E0955"]);
        assert_eq!(codes("    debug(1, 2)\n"), ["E0955"]);
        assert_eq!(codes("    A = arrayToString(value=1)\n"), ["E0955"]);
        assert_eq!(codes("    A = debug(1)\n"), ["E0957"]);
        assert!(codes("    debug(A)\n    A = arrayToString(A)\n").is_empty());
    }

    #[test]
    fn a_macro_of_the_same_name_wins() {
        let (t, d) = compile(
            "globalvar A\nmacro arrayToString(x): x + 1\nrule \"r\":\n    A = arrayToString(2)\n",
        );
        assert!(!d.has_errors(), "{d:?}");
        assert!(t.contains("Set Global Variable(A, Add(2, 1))"), "{t}");
    }
}
