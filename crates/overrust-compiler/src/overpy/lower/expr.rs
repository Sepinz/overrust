//! Expressions: names, constants, operators, strings, arrays.

use super::*;
use crate::lower::strings::{Piece, build_string};

impl Lower<'_> {
    /// Lowers `e` where a value of type `ty` is expected (a bare enum
    /// literal when `ty` is one).
    pub(super) fn expr(&mut self, e: &ast::Expr, ty: Ty) -> ExprId {
        if let Some(en) = is_literal(ty) {
            return self.literal_arg(e, en);
        }
        match &e.k {
            E::Num(n) => self.b.num(*n),
            E::Str {
                prefix,
                text,
                fargs,
            } => self.string(prefix, text, fargs, e.span),
            E::Name(n) => self.name(n, e.span),
            E::Member(obj, name) => self.member(obj, name, e.span),
            E::Call(callee, args) => match self.underscore_string(e) {
                Some(u) => {
                    let written = self.string(&u.prefix, &u.text, &u.fargs, e.span);
                    self.per_viewer(written, |l| match l.underscore_string(e) {
                        Some(u) => l.string(&u.prefix, &u.text, &u.fargs, e.span),
                        None => written,
                    })
                }
                None => self.call_value(callee, args, e.span),
            },
            E::Index(a, i) => {
                if let E::Dict(entries) = &a.k {
                    return self.dict_lookup(entries, i);
                }
                let a = self.expr(a, Ty::ANY.array_of());
                let i = self.expr(i, Ty::NUMBER);
                let v = self.sp.value_in_array;
                self.b.value(v, &[a, i])
            }
            E::Unary(op, x) => self.unary(op, x, e.span),
            E::Binary(op, l, r) => self.binary(op, l, r, e.span),
            E::IfElse { cond, then, els } => {
                let c = self.expr(cond, Ty::BOOL);
                let t = self.expr(then, ty);
                let f = self.expr(els, ty);
                let v = self.sp.if_then_else;
                self.b.value(v, &[c, t, f])
            }
            E::List(items) => {
                if items.is_empty() {
                    let v = self.sp.empty_array;
                    return self.b.value0(v);
                }
                let el = if ty.depth > 0 { ty.element() } else { Ty::ANY };
                let xs: Vec<ExprId> = items.iter().map(|x| self.expr(x, el)).collect();
                let v = self.sp.array;
                self.b.value(v, &xs)
            }
            E::Comp {
                elem,
                var,
                index,
                iter,
                cond,
            } => self.comprehension(elem, var, index.as_deref(), iter, cond.as_deref()),
            E::Lambda(..) => {
                self.err(
                    "E0940",
                    "a lambda is only an argument of `filter`, `map`, `sorted`, `all` or `any`",
                    e.span,
                );
                self.b.null()
            }
            E::SettingType(..) => {
                self.err(
                    "E0940",
                    "a setting type is only the first argument of `createWorkshopSetting`",
                    e.span,
                );
                self.b.null()
            }
            E::Dict(..) => {
                self.err(
                    "E0940",
                    "a dictionary must be indexed: `{1: a, 2: b}[x]`",
                    e.span,
                );
                self.b.null()
            }
            E::Error => self.b.null(),
        }
    }

    /// `{k0: v0, k1: v1, default: d}[x]`: `[d, v0, v1][1 + index of x in
    /// [k0, k1]]` (without a default: `[v0, v1][index]`, Null if absent).
    fn dict_lookup(&mut self, entries: &[(Option<ast::Expr>, ast::Expr)], x: &ast::Expr) -> ExprId {
        let mut keys = Vec::new();
        let mut vals = Vec::new();
        let mut default = None;
        for (k, v) in entries {
            let v = self.expr(v, Ty::ANY);
            match k {
                Some(k) => {
                    keys.push(self.expr(k, Ty::ANY));
                    vals.push(v);
                }
                None => default = Some(v),
            }
        }
        let x = self.expr(x, Ty::ANY);
        let arr = self.sp.array;
        let keys = self.b.value(arr, &keys);
        let io = self.val("index_of_array_value");
        let mut ix = self.b.value(io, &[keys, x]);
        if let Some(d) = default {
            vals.insert(0, d);
            let one = self.b.num(1.0);
            let add = self.sp.add;
            ix = self.b.value(add, &[one, ix]);
        }
        let vals = self.b.value(arr, &vals);
        let via = self.sp.value_in_array;
        self.b.value(via, &[vals, ix])
    }

    /// An argument that must be a bare constant of enum `en`.
    fn literal_arg(&mut self, e: &ast::Expr, en: EnumId) -> ExprId {
        // `HudPosition.ACTUALLY_LEFT` is `Left` with padding (see
        // `enum_member`).
        if let E::Member(obj, cn) = &e.k
            && matches!(&obj.k, E::Name(n) if &**n == "HudPosition")
            && &**cn == "ACTUALLY_LEFT"
        {
            self.actually_left = true;
        }
        if let E::Member(obj, cn) = &e.k
            && let E::Name(_) = &obj.k
            && let Some(v) = self.n.variant(en, cn)
        {
            return self.b.literal(en, v);
        }
        if let Some(x) = self.macro_target(e) {
            return self.literal_arg(&x, en);
        }
        let c = catalog();
        let want = self
            .n
            .opy_enum
            .get(&en)
            .copied()
            .unwrap_or(c.enum_(en).name);
        self.err(
            "E0941",
            format!("expected a `{want}` constant (`{want}.NAME`)"),
            e.span,
        );
        let v = c.enum_(en).variants.first().map(|_| 0).unwrap_or(0);
        self.b.literal(en, v)
    }

    /// `Hero.ANA` as a value: typed constants are wrapped in their value
    /// (`Hero(Ana)`), other constants are bare.
    fn constant(&mut self, en: EnumId, v: u16) -> ExprId {
        let sp = self.sp;
        let lit = self.b.literal(en, v);
        let wrap = [
            (sp.hero_enum, sp.hero),
            (sp.color_enum, sp.color),
            (sp.button_enum, sp.button),
            (sp.team_enum, sp.team),
            (sp.map_enum, sp.map),
            (sp.game_mode_enum, sp.game_mode),
        ];
        match wrap.iter().find(|(e, _)| *e == en) {
            Some(&(_, val)) => self.b.value(val, &[lit]),
            None => lit,
        }
    }

    fn name(&mut self, n: &str, span: Span) -> ExprId {
        if let Some(e) = self.lambda_var(n, span) {
            return e;
        }
        if let Some(&i) = self.globals.get(n) {
            return self.b.add(Expr::Global(i));
        }
        if n == "RULE_CONDITION" || n == "ruleCondition" {
            return self.rule_condition();
        }
        if let Some(fs) = self.n.free.get(n)
            && let Some(f) = fs
                .iter()
                .find(|f| f.bare && matches!(f.elem, super::super::names::Elem::Value(_)))
            && let super::super::names::Elem::Value(v) = f.elem
        {
            return self.b.value0(v);
        }
        if let Some(i) = self.global(n) {
            return self.b.add(Expr::Global(i));
        }
        if let Some(m) = self.find_macro(n, false, None)
            && let Some(e) = self.expand_macro_expr(&m, None, &[], span)
        {
            return e;
        }
        if self.subs.contains_key(n) {
            self.err(
                "E0942",
                format!("`{n}` is a subroutine: call it with `{n}()`"),
                span,
            );
        } else {
            self.err("E0942", format!("unknown name `{n}`"), span);
        }
        self.b.null()
    }

    /// A lambda or comprehension variable: the current array element (or,
    /// for a lambda's second parameter, the current array index).
    fn lambda_var(&mut self, n: &str, span: Span) -> Option<ExprId> {
        let pos = self
            .lambdas
            .iter()
            .rposition(|(el, ix)| &**el == n || ix.as_deref() == Some(n))?;
        if pos + 1 != self.lambdas.len() {
            self.err(
                "E0943",
                format!("`{n}` belongs to an outer lambda: the Workshop sees only the innermost array element"),
                span,
            );
        }
        let is_index = self.lambdas[pos].1.as_deref() == Some(n);
        let v = if is_index {
            self.sp.current_array_index
        } else {
            self.sp.current_array_element
        };
        Some(self.b.value0(v))
    }

    fn member(&mut self, obj: &ast::Expr, name: &str, span: Span) -> ExprId {
        if let E::Name(en) = &obj.k {
            if let Some(e) = self.enum_member(en, name, span) {
                return e;
            }
            // OverPy's numeric constants (observed: written as literals).
            if &**en == "Math" {
                let x = match name {
                    "INFINITY" => Some(999_999_999_999.0),
                    "PI" => Some(std::f64::consts::PI),
                    "E" => Some(std::f64::consts::E),
                    _ => None,
                };
                if let Some(x) = x {
                    return self.b.num(x);
                }
                if name == "FUCKTON_OF_NEWLINES" {
                    // 125 line breaks (observed), to push HUD text apart.
                    let t = "
"
                    .repeat(125);
                    return build_string(&mut self.b, vec![Piece::Text(t)]);
                }
            }
            // OverPy's colours the game has no name for (observed:
            // written as these custom colours).
            if &**en == "Color" {
                let rgb = match name {
                    "LIGHT_GRAY" => Some([168.0, 168.0, 168.0]),
                    "LIGHT_RED" => Some([255.0, 112.0, 122.0]),
                    "LIGHT_PURPLE" => Some([210.0, 127.0, 243.0]),
                    "LIGHT_VIOLET" => Some([203.0, 135.0, 255.0]),
                    _ => None,
                };
                if let Some([r, g, b]) = rgb {
                    let args = [r, g, b, 255.0].map(|x| self.b.num(x));
                    let f = self.val("custom_color");
                    return self.b.value(f, &args);
                }
            }
            // `Vector.UP`: dotted built-in names.
            let dotted = format!("{en}.{name}");
            if let Some(fs) = self.n.free.get(dotted.as_str())
                && let Some(super::super::names::Elem::Value(v)) =
                    fs.iter().find(|f| f.bare).map(|f| f.elem)
            {
                return self.b.value0(v);
            }
        }
        if let Some(m) = self.find_macro(name, true, None)
            && m.params.is_none()
            && let Some(e) = self.expand_macro_expr(&m, Some(obj), &[], span)
        {
            return e;
        }
        if let Some(&i) = self.players.get(name) {
            let p = self.expr(obj, Ty::PLAYER);
            return self.b.add(Expr::Player(p, i));
        }
        let comp = match name {
            "x" => Some("x_component_of"),
            "y" => Some("y_component_of"),
            "z" => Some("z_component_of"),
            _ => None,
        };
        if let Some(c) = comp {
            let v = self.expr(obj, Ty::VECTOR);
            let f = self.val(c);
            return self.b.value(f, &[v]);
        }
        if let Some(i) = self.player(name) {
            let p = self.expr(obj, Ty::PLAYER);
            return self.b.add(Expr::Player(p, i));
        }
        // OverPy's decompiler writes this name for a map, mode or hero that
        // no longer exists, and compiles it to invalid Workshop text. On
        // other enums (a `Button`, say) OverPy itself refuses the name, so
        // it is just an unknown member there.
        if name.starts_with("__removed")
            && matches!(&obj.k, E::Name(o) if matches!(&**o, "Map" | "Gamemode" | "Hero"))
        {
            let d = Diagnostic::error(
                "E0944",
                format!("`{name}` stands for a value removed from the game"),
                span,
            )
            .with_note("OverPy writes this placeholder when it decompiles a removed value; its own output for it is not valid Workshop code")
            .with_help("replace it with a current value, or remove the code that uses it");
            self.diags.push(d);
            return self.b.null();
        }
        if matches!(&obj.k, E::Name(n) if &**n == "Texture") {
            let d = Diagnostic::error(
                "E0949",
                format!("`Texture.{name}` is not supported yet"),
                span,
            )
            .with_note("OverPy writes a texture as a `<TX...>` tag from its own table of texture ids, which OverRust does not have")
            .with_help("write the tag itself with `#!setupTags`, e.g. \"<TXC00000000020AF8>\" (ids: workshop.codes/wiki/articles/tx-reference-sheet)");
            self.diags.push(d);
            return self.b.null();
        }
        if let E::Name(o) = &obj.k
            && REFUSED.contains(&format!("{o}.{name}").as_str())
        {
            let d = Diagnostic::error(
                "E0944",
                format!("`{o}.{name}` is not in the game: it refuses this constant"),
                span,
            )
            .with_note("the game refused it when pasted (in-game sitting, 2026-12-06), so code that names it cannot be pasted")
            .with_help("replace it with a current constant, or remove the code that uses it");
            self.diags.push(d);
            return self.b.null();
        }
        self.err("E0944", format!("unknown member `{name}`"), span);
        self.b.null()
    }

    /// `E.MEMBER` of a user enum or an OverPy constant.
    pub(super) fn enum_member(&mut self, en: &str, name: &str, span: Span) -> Option<ExprId> {
        // OverPy's `HudPosition.ACTUALLY_LEFT` is `Left`, and the HUD it
        // positions is padded so that it really sits on the left.
        if en == "HudPosition" && name == "ACTUALLY_LEFT" && !self.enums.contains_key(en) {
            self.actually_left = true;
        }
        if let Some(members) = self.enums.get(en).cloned() {
            let mut next = 0.0;
            for (m, v) in &members {
                let value = match v {
                    Some(x) => {
                        if let E::Num(n) = x.k {
                            next = n;
                        }
                        Some(x)
                    }
                    None => None,
                };
                if &**m == name {
                    return Some(match value {
                        Some(x) if !matches!(x.k, E::Num(_)) => {
                            if self.depth > 32 {
                                self.err("E0945", "enum member refers to itself", span);
                                return Some(self.b.null());
                            }
                            self.depth += 1;
                            let e = self.expr(x, Ty::ANY);
                            self.depth -= 1;
                            e
                        }
                        _ => self.b.num(next),
                    });
                }
                next += 1.0;
            }
            // `enum Team:` adds members to a built-in enum, whose own
            // members stay (`Team.1`).
            if let Some(&(e, v)) = self.n.consts.get(&(en, name)).and_then(|c| c.first()) {
                return Some(self.constant(e, v));
            }
            self.err("E0945", format!("`{en}` has no member `{name}`"), span);
            return Some(self.b.null());
        }
        let cands = self.n.consts.get(&(en, name))?;
        let &(e, v) = cands.first()?;
        Some(self.constant(e, v))
    }

    fn unary(&mut self, op: &str, x: &ast::Expr, span: Span) -> ExprId {
        match op {
            "-" => {
                if let E::Num(n) = x.k {
                    return self.b.num(-n);
                }
                let v = self.expr(x, Ty::ANY);
                let m = self.b.num(-1.0);
                let mul = self.sp.multiply;
                self.b.value(mul, &[m, v])
            }
            "+" => self.expr(x, Ty::ANY),
            "not" => {
                let v = self.expr(x, Ty::BOOL);
                let not = self.sp.not;
                self.b.value(not, &[v])
            }
            _ => {
                self.err("E0946", format!("`{op}` is not supported"), span);
                self.b.null()
            }
        }
    }

    fn binary(&mut self, op: &str, l: &ast::Expr, r: &ast::Expr, span: Span) -> ExprId {
        let sp = self.sp;
        let arith = match op {
            "+" => Some(sp.add),
            "-" => Some(sp.subtract),
            "*" => Some(sp.multiply),
            "/" => Some(sp.divide),
            "%" => Some(sp.modulo),
            "**" => Some(sp.raise_to_power),
            "and" => Some(sp.and),
            "or" => Some(sp.or),
            _ => None,
        };
        if let Some(v) = arith {
            let ty = if matches!(op, "and" | "or") {
                Ty::BOOL
            } else {
                Ty::ANY
            };
            let a = self.expr(l, ty);
            let b = self.expr(r, ty);
            return self.b.value(v, &[a, b]);
        }
        let cmp = match op {
            "==" => Some("Eq"),
            "!=" => Some("Ne"),
            "<" => Some("Lt"),
            "<=" => Some("Le"),
            ">" => Some("Gt"),
            ">=" => Some("Ge"),
            _ => None,
        };
        if let Some(c) = cmp {
            let a = self.expr(l, Ty::ANY);
            let b = self.expr(r, Ty::ANY);
            return self.b.compare(a, c, b);
        }
        if op == "in" || op == "not in" {
            let x = self.expr(l, Ty::ANY);
            let arr = self.expr(r, Ty::ANY.array_of());
            let ac = self.val("array_contains");
            let v = self.b.value(ac, &[arr, x]);
            if op == "in" {
                return v;
            }
            let not = sp.not;
            return self.b.value(not, &[v]);
        }
        self.err("E0946", format!("`{op}` is not supported"), span);
        self.b.null()
    }

    fn comprehension(
        &mut self,
        elem: &ast::Expr,
        var: &str,
        index: Option<&str>,
        iter: &ast::Expr,
        cond: Option<&ast::Expr>,
    ) -> ExprId {
        let mut arr = self.expr(iter, Ty::ANY.array_of());
        if let Some(c) = cond {
            arr = self.with_lambda(
                var,
                index,
                |l| {
                    let c = l.expr(c, Ty::BOOL);
                    let f = l.sp.filtered_array;
                    (f, c)
                },
                arr,
            );
        }
        if matches!(&elem.k, E::Name(n) if &**n == var) {
            return arr;
        }
        self.with_lambda(
            var,
            index,
            |l| {
                let e = l.expr(elem, Ty::ANY);
                let f = l.sp.mapped_array;
                (f, e)
            },
            arr,
        )
    }

    /// `f(arr, body)` where `body` sees `var` as the current element.
    pub(super) fn with_lambda(
        &mut self,
        var: &str,
        index: Option<&str>,
        body: impl FnOnce(&mut Self) -> (ValueId, ExprId),
        arr: ExprId,
    ) -> ExprId {
        self.lambdas.push((var.into(), index.map(Into::into)));
        let (f, e) = body(self);
        self.lambdas.pop();
        self.b.value(f, &[arr, e])
    }

    /// The text of a non-game string after its prefixes: `b` enlarges a
    /// letter, `w` widens every character (in that order, as OverPy does);
    /// `p` and `f` leave the text as it is.
    pub(super) fn prefixed_text(&mut self, prefix: &str, text: &str, span: Span) -> String {
        // `t` first: the other prefixes apply to the translation.
        let translated;
        let text = if prefix.contains('t') {
            translated = self.translated(text, span);
            translated.as_str()
        } else {
            text
        };
        for p in prefix.chars() {
            if !matches!(p, 'f' | 'w' | 'b' | 'p' | 'c' | 't') {
                self.warn(
                    "W0906",
                    format!(
                        "the string prefix `{p}` is not supported yet: written as a plain string"
                    ),
                    span,
                );
            }
        }
        let big;
        let text = if prefix.contains('b') {
            match big_letter(text) {
                Some(t) => {
                    big = t;
                    big.as_str()
                }
                None => {
                    self.err(
                        "E0948",
                        format!(
                            "`b` needs a character it can enlarge, but \"{text}\" has none \
                             (one of `aAbBeEhHiIkKmMnNoOpPtTxXyYzZ.` or a space)"
                        ),
                        span,
                    );
                    text
                }
            }
        } else {
            text
        };
        let cased_text;
        let text = if prefix.contains('c') {
            cased_text = cased(text);
            cased_text.as_str()
        } else {
            text
        };
        if prefix.contains('w') {
            fullwidth(text)
        } else {
            text.to_string()
        }
    }

    fn string(&mut self, prefix: &str, text: &str, fargs: &[ast::Expr], span: Span) -> ExprId {
        let written = self.string_in(prefix, text, fargs, span);
        if prefix.contains('t') && !prefix.contains('l') {
            return self.per_viewer(written, |l| l.string_in(prefix, text, fargs, span));
        }
        written
    }

    /// [`Self::string`] in the language being built (`Lower::per_viewer`).
    fn string_in(&mut self, prefix: &str, text: &str, fargs: &[ast::Expr], span: Span) -> ExprId {
        if prefix.contains('l') {
            // The game's own (localized) strings.
            let t = self.b.text(text);
            let null = self.b.null();
            let s = self.sp.string;
            return self.b.value(s, &[t, null, null, null]);
        }
        let text = self.prefixed_text(prefix, text, span);
        if prefix.contains('f') {
            let args: Vec<ExprId> = fargs.iter().map(|a| self.expr(a, Ty::ANY)).collect();
            return self.template(&text, &args, span);
        }
        if let Some(k) = placeholder(&text) {
            let d = Diagnostic::error(
                "E0947",
                format!("the string uses argument {k}, but no arguments were given"),
                span,
            )
            .with_help("give the values with `.format(...)`, or write the braces as `{{` and `}}`");
            self.diags.push(d);
        }
        let pieces = self.tag_pieces(vec![Piece::Text(text)]);
        build_string(&mut self.b, pieces)
    }

    /// A format template (`{}`, `{0}`, `{{`) with its arguments. `{{` and
    /// `}}` stay doubled in the output, as OverPy writes them (observed;
    /// what the game shows for them is check B4 in docs/STATUS.md).
    pub(super) fn template(&mut self, text: &str, args: &[ExprId], span: Span) -> ExprId {
        let mut pieces = Vec::new();
        let mut buf = String::new();
        let mut next = 0usize;
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '{' if chars.peek() == Some(&'{') => {
                    chars.next();
                    buf.push_str("{{");
                }
                '}' if chars.peek() == Some(&'}') => {
                    chars.next();
                    buf.push_str("}}");
                }
                '{' => {
                    let mut inner = String::new();
                    for d in chars.by_ref() {
                        if d == '}' {
                            break;
                        }
                        inner.push(d);
                    }
                    let k = if inner.trim().is_empty() {
                        next += 1;
                        next - 1
                    } else {
                        match inner.trim().parse::<usize>() {
                            Ok(k) => k,
                            Err(_) => {
                                self.err(
                                    "E0947",
                                    format!("`{{{inner}}}` in a format string"),
                                    span,
                                );
                                continue;
                            }
                        }
                    };
                    match args.get(k) {
                        Some(&a) => {
                            if !buf.is_empty() {
                                pieces.push(Piece::Text(std::mem::take(&mut buf)));
                            }
                            crate::lower::strings::pieces_of(&self.b, a, &mut pieces, 0);
                        }
                        None => self.err(
                            "E0947",
                            format!(
                                "the format string needs {} argument{} (it uses `{{{k}}}`), but {} {} given",
                                k + 1,
                                if k == 0 { "" } else { "s" },
                                args.len(),
                                if args.len() == 1 { "was" } else { "were" }
                            ),
                            span,
                        ),
                    }
                }
                c => buf.push(c),
            }
        }
        if !buf.is_empty() {
            pieces.push(Piece::Text(buf));
        }
        if pieces.is_empty() {
            pieces.push(Piece::Text(String::new()));
        }
        let pieces = self.tag_pieces(pieces);
        build_string(&mut self.b, pieces)
    }
}

/// `w"..."`: ASCII letters, digits and signs as their full-width forms.
/// `w"..."`: ASCII as full-width forms, a space as U+2001 (observed), and
/// `{...}` format fields kept as written.
/// OverPy's `b"..."`: the first character that has a capital Greek
/// look-alike is replaced by it (`b"hello"` is `Ηello`), as observed with
/// `bench/opy_eval.js`. `None` when no character has one.
/// The `c` prefix: each lowercase Latin letter becomes a look-alike the
/// game does not uppercase (the mapping OverPy 9.7 writes, observed).
/// Format fields (`{0}`) are kept.
fn cased(text: &str) -> String {
    const LOOK_ALIKES: [char; 26] = [
        '\u{1ea1}', '\u{1e05}', '\u{188}', '\u{1e0d}', '\u{1eb9}', '\u{192}', '\u{1e5}', '\u{4bb}',
        '\u{456}', '\u{458}', '\u{1e33}', 'I', '\u{1e43}', '\u{1e47}', '\u{3bf}', '\u{1e57}',
        '\u{1eb}', '\u{1e5b}', '\u{455}', '\u{1e6d}', '\u{3c5}', '\u{3bd}', '\u{1e89}', '\u{4b3}',
        '\u{1ef5}', '\u{1e93}',
    ];
    let mut field = false;
    text.chars()
        .map(|c| {
            match c {
                '{' => field = true,
                '}' => field = false,
                _ => {}
            }
            if !field && c.is_ascii_lowercase() {
                LOOK_ALIKES[(c as u8 - b'a') as usize]
            } else {
                c
            }
        })
        .collect()
}

fn big_letter(text: &str) -> Option<String> {
    let map = |c: char| -> Option<char> {
        Some(match c.to_ascii_lowercase() {
            'a' => 'Α',
            'b' => 'Β',
            'e' => 'Ε',
            'h' => 'Η',
            'i' => 'Ι',
            'k' => 'Κ',
            'm' => 'Μ',
            'n' => 'Ν',
            'o' => 'Ο',
            'p' => 'Ρ',
            't' => 'Τ',
            'x' => 'Χ',
            'y' => 'Υ',
            'z' => 'Ζ',
            '.' => '\u{2024}',
            ' ' => '\u{2028}',
            _ => return None,
        })
    };
    let (at, big) = text.char_indices().find_map(|(i, c)| Some((i, map(c)?)))?;
    let skip = text[at..].chars().next().map_or(0, char::len_utf8);
    Some(format!("{}{big}{}", &text[..at], &text[at + skip..]))
}

pub(super) fn fullwidth(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    let mut field = false;
    for c in s.chars() {
        match c {
            '{' => {
                field = true;
                out.push(c);
            }
            '}' => {
                field = false;
                out.push(c);
            }
            _ if field => out.push(c),
            '!'..='~' => out.push(char::from_u32(c as u32 - 0x21 + 0xFF01).unwrap_or(c)),
            ' ' => out.push('\u{2001}'),
            c => out.push(c),
        }
    }
    out
}

/// The first `{}` or `{n}` placeholder of a plain string: OverPy formats
/// every string, so it refuses one with no arguments (observed). `{{` is a
/// literal brace; other braces (`{b}`, `{ x }`) are kept as text.
pub(super) fn placeholder(text: &str) -> Option<usize> {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'{' && b.get(i + 1) == Some(&b'{') {
            i += 2;
            continue;
        }
        if b[i] == b'{' {
            let close = text[i + 1..].find('}').map(|k| i + 1 + k)?;
            let inner = &text[i + 1..close];
            if inner.is_empty() {
                return Some(0);
            }
            if inner.bytes().all(|c| c.is_ascii_digit()) {
                return inner.parse().ok();
            }
        }
        i += 1;
    }
    None
}

/// OverPy constants of maps and modes the game refused when pasted (the
/// in-game sitting of 2026-12-06, row 2h).
const REFUSED: &[&str] = &[
    "Map.BUSAN_DOWNTOWN_LNY",
    "Map.BUSAN_DOWNTOWN_LUNAR_NEW_YEAR",
    "Map.EICHENWALDE_HALLOWEEN",
    "Gamemode.ASSAULT_BALANCED_OVERWATCH",
    "Gamemode.CONTROL_APRIL_FOOLS",
    "Gamemode.CONTROL_COMMUNITY",
    "Gamemode.ESCORT_APRIL_FOOLS",
    "Gamemode.ESCORT_COMMUNITY",
    "Gamemode.FLASHPOINT_APRIL_FOOLS",
    "Gamemode.HYBRID_APRIL_FOOLS",
    "Gamemode.HYBRID_COMMUNITY",
    "Gamemode.PUSH_APRIL_FOOLS",
    "Gamemode.PUSH_COMMUNITY",
];
