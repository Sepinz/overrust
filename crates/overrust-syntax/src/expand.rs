//! `#[each(team: Team1 | Team2)]`: compile-time expansion.
//!
//! Runs on the items of a file just parsed and replaces each item that
//! has `#[each]` by one copy per combination of alternatives. In a copy,
//! a name that is a parameter stands for its alternative, and `{param}`
//! in an identifier (`score_{team}`) or in a rule's name stands for the
//! alternative's text. A copy keeps the spans of the source it was made
//! from, so diagnostics point at what the user wrote; [`Ast::expanded`]
//! says which alternatives a copy was made with.

use crate::ast::*;
use crate::diag::{Diagnostic, Diagnostics};
use crate::intern::{Interner, Sym};
use crate::source::Span;

/// The most copies one item may make.
pub const MAX_COPIES: usize = 64;

/// Expands `#[each]` in `ast.items[from..]` and reports placeholders
/// found outside any `#[each]` item.
pub fn expand(ast: &mut Ast, from: usize, int: &mut Interner, diags: &mut Diagnostics) {
    let each = int.intern("each");
    let has_each = |it: &Item| it.attrs.iter().any(|a| a.name.sym == each);
    let nested = |it: &Item| match &it.kind {
        ItemKind::Impl { items, .. } => items.iter().any(has_each),
        _ => false,
    };
    if ast.placeholders.is_empty()
        && !ast.items[from..]
            .iter()
            .any(|it| has_each(it) || nested(it))
    {
        return;
    }
    let items: Vec<Item> = ast.items.drain(from..).collect();
    // What the program declares by name, which a parameter would hide.
    // Only this file's: the names of other files and packages are not in
    // the same scope, and the order files are read in must not matter.
    let names: Vec<(Sym, Span)> = items
        .iter()
        .filter_map(declared)
        .map(|i| (i.sym, i.span))
        .collect();
    let mut covered: Vec<Span> = Vec::new();
    let mut made: std::collections::HashMap<String, (Span, String)> = Default::default();
    for item in items {
        if let ItemKind::Impl { items: inner, .. } = &item.kind {
            for m in inner.iter().filter(|m| has_each(m)) {
                diags.push(unsupported(m, "a method"));
            }
        }
        if !has_each(&item) {
            ast.items.push(item);
            continue;
        }
        covered.push(item.span);
        for (copy, exp) in expand_item(ast, &item, each, &names, int, diags) {
            if let Some(e) = exp {
                if !matches!(copy.kind, ItemKind::Rule(_))
                    && let Some(n) = item_name(&copy, int)
                    && let Some((first, label)) =
                        made.insert(n.clone(), (item.span, e.label.clone()))
                {
                    diags.push(
                        Diagnostic::error(
                            "E0342",
                            format!(
                                "`{n}` is made by two `#[each]` items ({label}; {})",
                                e.label
                            ),
                            item.span,
                        )
                        .with_secondary(first, "the other one")
                        .with_help(
                            "write the parameters in the names so that no two copies share one",
                        ),
                    );
                }
                ast.expanded.insert(ast.items.len(), e);
            }
            ast.items.push(copy);
        }
    }
    for sp in std::mem::take(&mut ast.placeholders) {
        if !covered.iter().any(|c| sp.lo >= c.lo && sp.hi <= c.hi) {
            diags.push(
                Diagnostic::error(
                    "E0343",
                    "a `{name}` placeholder outside an `#[each]` item",
                    sp,
                )
                .with_label("no `#[each]` gives this a value")
                .with_help("put `#[each(name: a | b)]` on the item, or write the name out"),
            );
        }
    }
}

fn unsupported(item: &Item, what: &str) -> Diagnostic {
    Diagnostic::error(
        "E0346",
        format!("`#[each]` does not apply to {what}"),
        item.span,
    )
    .with_help("it goes on a `rule`, a `global` or `player` variable, a `fn` or a `const`")
}

/// One parameter with its alternatives.
struct Axis {
    name: Sym,
    text: String,
    alts: Vec<ExprId>,
}

/// A parameter bound to one alternative.
struct Bound {
    name: Sym,
    shown: String,
    alt: ExprId,
}

fn expand_item(
    ast: &mut Ast,
    item: &Item,
    each: Sym,
    names: &[(Sym, Span)],
    int: &mut Interner,
    diags: &mut Diagnostics,
) -> Vec<(Item, Option<Expansion>)> {
    let before = diags.list.len();
    let mut params: Vec<Axis> = Vec::new();
    for a in item.attrs.iter().filter(|a| a.name.sym == each) {
        if a.each.is_empty() {
            diags.push(
                Diagnostic::error("E0346", "`#[each]` needs a parameter", a.span)
                    .with_help("write `#[each(team: Team1 | Team2)]`"),
            );
        }
        for p in &a.each {
            if params.iter().any(|q| q.name == p.name.sym) {
                let n = int.resolve(p.name.sym).to_string();
                diags.push(
                    Diagnostic::error(
                        "E0346",
                        format!("`#[each]` parameter `{n}` is given twice"),
                        p.name.span,
                    )
                    .with_help(
                        "several parameters make every combination; each needs its own name",
                    ),
                );
                continue;
            }
            if let Some(&(_, at)) = names.iter().find(|(n, _)| *n == p.name.sym) {
                let n = int.resolve(p.name.sym).to_string();
                diags.push(
                    Diagnostic::error(
                        "E0346",
                        format!("`#[each]` parameter `{n}` has the name of an item"),
                        p.name.span,
                    )
                    .with_secondary(at, "declared here")
                    .with_help("inside the copies the parameter would replace it; rename one"),
                );
            }
            if p.alts.is_empty() {
                let n = int.resolve(p.name.sym).to_string();
                diags.push(
                    Diagnostic::error(
                        "E0341",
                        format!("`#[each]` parameter `{n}` has no alternatives"),
                        p.name.span,
                    )
                    .with_help(format!("write `{n}: a | b`")),
                );
            }
            for &alt in &p.alts {
                if let Some(sp) = non_constant(ast, alt) {
                    diags.push(
                        Diagnostic::error("E0344", "an `#[each]` alternative must be a constant", sp)
                            .with_help("use a number, a string, a name or a path such as `Team::Team1`, or arithmetic on those"),
                    );
                }
            }
            params.push(Axis {
                name: p.name.sym,
                text: int.resolve(p.name.sym).to_string(),
                alts: p.alts.clone(),
            });
        }
    }
    if !matches!(
        item.kind,
        ItemKind::Rule(_)
            | ItemKind::Global(_)
            | ItemKind::Player(_)
            | ItemKind::Const { .. }
            | ItemKind::Fn(_)
    ) {
        diags.push(unsupported(item, "this item"));
    }
    let copies = params
        .iter()
        .fold(1usize, |n, p| n.saturating_mul(p.alts.len().max(1)));
    if copies > MAX_COPIES {
        diags.push(
            Diagnostic::error(
                "E0345",
                format!("`#[each]` would make {copies} copies; the most is {MAX_COPIES}"),
                item.span,
            )
            .with_help("split the alternatives over two items, or drop a parameter"),
        );
    }
    if diags.list.len() > before {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut names: Vec<(String, String)> = Vec::new();
    for k in 0..copies {
        let mut rest = k;
        let mut bound: Vec<Bound> = Vec::new();
        // The first parameter changes slowest.
        for p in params.iter().rev() {
            let alt = p.alts[rest % p.alts.len()];
            rest /= p.alts.len();
            bound.push(Bound {
                name: p.name,
                shown: String::new(),
                alt,
            });
        }
        bound.reverse();
        for b in &mut bound {
            b.shown = shown(ast, int, b.alt);
        }
        let label = bound
            .iter()
            .zip(&params)
            .map(|(b, p)| format!("{} = {}", p.text, b.shown))
            .collect::<Vec<_>>()
            .join(", ");
        let suffix = format!(
            " [{}]",
            bound
                .iter()
                .map(|b| name_text(ast, int, b.alt, false).unwrap_or_else(|| b.shown.clone()))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let mut cx = Cx {
            ast,
            int,
            diags,
            bound: &bound,
            failed: false,
            used: vec![false; bound.len()],
            captures: Vec::new(),
        };
        let copy = cx.item(item, &suffix);
        cx.report_captures();
        if cx.failed {
            return Vec::new();
        }
        if let Some(n) = item_name(&copy, cx.int) {
            names.push((n, label.clone()));
        }
        out.push((copy, Some(Expansion { label, suffix })));
    }
    if let Some((n, a, b)) = first_duplicate(&names) {
        let rule = matches!(item.kind, ItemKind::Rule(_));
        let d = Diagnostic::error(
            "E0342",
            format!("`{n}` is made by two copies of this item ({a}; {b})"),
            item.span,
        );
        diags.push(if rule {
            d.with_help("give the alternatives different values")
        } else {
            d.with_help("write the parameter in the name, as in `score_{team}`")
        });
        return Vec::new();
    }
    out
}

fn first_duplicate(names: &[(String, String)]) -> Option<(&str, &str, &str)> {
    for (i, (n, a)) in names.iter().enumerate() {
        if let Some((_, b)) = names[i + 1..].iter().find(|(m, _)| m == n) {
            return Some((n, a, b));
        }
    }
    None
}

/// The name a copy declares, which must differ between copies.
fn item_name(it: &Item, int: &Interner) -> Option<String> {
    Some(match &it.kind {
        ItemKind::Global(d) | ItemKind::Player(d) => int.resolve(d.name.sym).to_string(),
        ItemKind::Const { name, .. } => int.resolve(name.sym).to_string(),
        ItemKind::Fn(f) => int.resolve(f.name.sym).to_string(),
        ItemKind::Rule(r) => r.name.as_ref()?.0.clone(),
        _ => return None,
    })
}

/// The span of the first part of `id` that is not a constant, if any: a
/// constant is a literal, a name or a path, or arithmetic on those.
fn non_constant(ast: &Ast, id: ExprId) -> Option<Span> {
    let e = ast.expr(id);
    match &e.kind {
        ExprKind::Num(_)
        | ExprKind::Str(_)
        | ExprKind::Bool(_)
        | ExprKind::Name(_)
        | ExprKind::Path(_)
        | ExprKind::Error => None,
        ExprKind::Paren(x) | ExprKind::Unary { expr: x, .. } => non_constant(ast, *x),
        ExprKind::Binary { lhs, rhs, .. } => {
            non_constant(ast, *lhs).or_else(|| non_constant(ast, *rhs))
        }
        _ => Some(e.span),
    }
}

/// How an alternative reads in a message.
fn shown(ast: &Ast, int: &Interner, id: ExprId) -> String {
    match &ast.expr(id).kind {
        ExprKind::Num(n) => format!("{n}"),
        ExprKind::Str(s) => format!("\"{}\"", int.resolve(*s)),
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::Name(i) => int.resolve(i.sym).to_string(),
        ExprKind::Path(p) => p
            .iter()
            .map(|i| int.resolve(i.sym))
            .collect::<Vec<_>>()
            .join("::"),
        ExprKind::Paren(x) => format!("({})", shown(ast, int, *x)),
        ExprKind::Unary {
            op: UnOp::Neg,
            expr,
        } => format!("-{}", shown(ast, int, *expr)),
        ExprKind::Unary {
            op: UnOp::Not,
            expr,
        } => format!("!{}", shown(ast, int, *expr)),
        ExprKind::Binary { op, lhs, rhs } => format!(
            "{} {} {}",
            shown(ast, int, *lhs),
            op.as_str(),
            shown(ast, int, *rhs)
        ),
        _ => "...".to_string(),
    }
}

/// The names an alternative starts from: what a local of the same name
/// would capture once the alternative is written in its place.
fn roots(ast: &Ast, id: ExprId, out: &mut Vec<Sym>) {
    match &ast.expr(id).kind {
        ExprKind::Name(i) => out.push(i.sym),
        ExprKind::Path(p) => out.extend(p.first().map(|i| i.sym)),
        ExprKind::Paren(x) | ExprKind::Unary { expr: x, .. } => roots(ast, *x, out),
        ExprKind::Binary { lhs, rhs, .. } => {
            roots(ast, *lhs, out);
            roots(ast, *rhs, out);
        }
        _ => {}
    }
}

/// The name an item declares, when written out (no placeholder).
fn declared(it: &Item) -> Option<Ident> {
    match &it.kind {
        ItemKind::Global(d) | ItemKind::Player(d) => Some(d.name),
        ItemKind::Const { name, .. }
        | ItemKind::Enum { name, .. }
        | ItemKind::Struct { name, .. } => Some(*name),
        ItemKind::Fn(f) => Some(f.name),
        _ => None,
    }
}

/// The text an alternative stands for in a name. `strict`: in an
/// identifier, so only letters, digits and `_`; otherwise in a rule's
/// title, where any text will do.
fn name_text(ast: &Ast, int: &Interner, id: ExprId, strict: bool) -> Option<String> {
    let t = match &ast.expr(id).kind {
        ExprKind::Name(i) => int.resolve(i.sym).to_string(),
        ExprKind::Path(p) => int.resolve(p.last()?.sym).to_string(),
        ExprKind::Num(n) if n.fract() == 0.0 && (0.0..1e15).contains(n) => format!("{}", *n as u64),
        ExprKind::Num(n) if !strict => format!("{n}"),
        ExprKind::Str(s) => int.resolve(*s).to_string(),
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::Paren(x) => return name_text(ast, int, *x, strict),
        ExprKind::Unary {
            op: UnOp::Neg,
            expr,
        } if !strict => {
            format!("-{}", name_text(ast, int, *expr, false)?)
        }
        _ => return None,
    };
    let ok = !strict || (!t.is_empty() && t.chars().all(|c| c.is_alphanumeric() || c == '_'));
    ok.then_some(t)
}

/// Builds one copy.
struct Cx<'a> {
    ast: &'a mut Ast,
    int: &'a mut Interner,
    diags: &'a mut Diagnostics,
    bound: &'a [Bound],
    failed: bool,
    /// Which parameters the body uses as a value.
    used: Vec<bool>,
    /// Locals named like what an alternative starts with: (parameter,
    /// local). An error only if that parameter is used.
    captures: Vec<(usize, Ident)>,
}

impl Cx<'_> {
    fn error(&mut self, d: Diagnostic) {
        self.failed = true;
        self.diags.push(d);
    }

    fn param(&self, sym: Sym) -> Option<&Bound> {
        self.bound.iter().find(|b| b.name == sym)
    }

    fn item(&mut self, it: &Item, suffix: &str) -> Item {
        let each = self.int.intern("each");
        let attrs = it
            .attrs
            .iter()
            .filter(|a| a.name.sym != each)
            .cloned()
            .collect();
        let kind = match &it.kind {
            ItemKind::Global(d) => ItemKind::Global(self.var_decl(d)),
            ItemKind::Player(d) => ItemKind::Player(self.var_decl(d)),
            ItemKind::Const { name, ty, value } => ItemKind::Const {
                name: self.ident(*name),
                ty: ty.as_ref().map(|t| self.ty(t)),
                value: self.expr(*value),
            },
            ItemKind::Fn(f) => ItemKind::Fn(FnDecl {
                name: self.ident(f.name),
                generics: f.generics.clone(),
                required: f.required,
                params: f
                    .params
                    .iter()
                    .map(|p| Param {
                        name: self.bind(p.name),
                        ty: p.ty.as_ref().map(|t| self.ty(t)),
                        default: p.default.map(|d| self.expr(d)),
                        receiver: p.receiver,
                    })
                    .collect(),
                ret: f.ret.as_ref().map(|t| self.ty(t)),
                body: self.block(&f.body),
            }),
            ItemKind::Rule(r) => ItemKind::Rule(RuleDecl {
                name: r
                    .name
                    .as_ref()
                    .map(|(n, sp)| (self.rule_name(n, *sp, suffix), *sp)),
                event: r.event.as_ref().map(|e| EventSpec {
                    name: e.name,
                    args: self.args(&e.args),
                    span: e.span,
                }),
                cond: r.cond.map(|c| self.expr(c)),
                body: self.block(&r.body),
            }),
            other => other.clone(),
        };
        Item {
            kind,
            attrs,
            doc: it.doc.clone(),
            is_pub: it.is_pub,
            span: it.span,
        }
    }

    fn var_decl(&mut self, d: &VarDecl) -> VarDecl {
        VarDecl {
            name: self.ident(d.name),
            ty: d.ty.as_ref().map(|t| self.ty(t)),
            init: d.init.map(|e| self.expr(e)),
        }
    }

    /// A rule's title: `{param}` is replaced; with none, the alternatives
    /// are appended.
    fn rule_name(&mut self, name: &str, span: Span, suffix: &str) -> String {
        if !name.contains('{') {
            return format!("{name}{suffix}");
        }
        let mut out = String::new();
        let mut rest = name;
        while let Some(i) = rest.find(['{', '}']) {
            out.push_str(&rest[..i]);
            let tail = &rest[i..];
            if tail.starts_with("{{") || tail.starts_with("}}") {
                out.push_str(&tail[..1]);
                rest = &tail[2..];
            } else if let Some(after) = tail.strip_prefix('}') {
                out.push('}');
                rest = after;
            } else if let Some(end) = tail.find('}') {
                let p = &tail[1..end];
                out.push_str(&self.lookup(p, span, false));
                rest = &tail[end + 1..];
            } else {
                self.error(
                    Diagnostic::error("E0346", "a `{` in a rule's name is never closed", span)
                        .with_help("write `{{` for a brace, or `{param}` for an alternative"),
                );
                return name.to_string();
            }
        }
        out.push_str(rest);
        out
    }

    /// The text of parameter `p` inside a name.
    fn lookup(&mut self, p: &str, span: Span, strict: bool) -> String {
        let sym = self.int.intern(p);
        let Some(alt) = self.param(sym).map(|b| b.alt) else {
            let known: Vec<String> = self
                .bound
                .iter()
                .map(|b| format!("`{}`", self.int.resolve(b.name)))
                .collect();
            self.error(
                Diagnostic::error("E0340", format!("`#[each]` has no parameter `{p}`"), span)
                    .with_help(format!("the parameters here are {}", known.join(", "))),
            );
            return String::new();
        };
        match name_text(self.ast, self.int, alt, strict) {
            Some(t) => t,
            None => {
                let sp = self.ast.expr(alt).span;
                self.error(
                    Diagnostic::error(
                        "E0346",
                        format!("the alternative for `{p}` cannot be part of a name"),
                        span,
                    )
                    .with_secondary(sp, "this one")
                    .with_help(if strict {
                        "in a name, use a name, a path, a whole number or a string of letters and digits"
                    } else {
                        "use a name, a path, a number or a string"
                    }),
                );
                String::new()
            }
        }
    }

    /// An identifier with its `{param}` placeholders replaced.
    fn ident(&mut self, i: Ident) -> Ident {
        let text = self.int.resolve(i.sym);
        if !text.contains('{') {
            return i;
        }
        let text = text.to_string();
        let mut out = String::new();
        let mut rest = text.as_str();
        while let Some(s) = rest.find('{') {
            out.push_str(&rest[..s]);
            let Some(e) = rest[s..].find('}') else { break };
            out.push_str(&self.lookup(&rest[s + 1..s + e], i.span, true));
            rest = &rest[s + e + 1..];
        }
        out.push_str(rest);
        Ident {
            sym: self.int.intern(&out),
            span: i.span,
        }
    }

    /// A name the copy declares: it may not take a parameter's name.
    fn bind(&mut self, i: Ident) -> Ident {
        if self.param(i.sym).is_some() {
            let n = self.int.resolve(i.sym).to_string();
            self.error(
                Diagnostic::error(
                    "E0346",
                    format!("`{n}` is an `#[each]` parameter, so a local cannot be named `{n}`"),
                    i.span,
                )
                .with_help("rename the local or the parameter"),
            );
        }
        for k in 0..self.bound.len() {
            let mut r = Vec::new();
            roots(self.ast, self.bound[k].alt, &mut r);
            if r.contains(&i.sym) {
                self.captures.push((k, i));
            }
        }
        self.ident(i)
    }

    fn report_captures(&mut self) {
        for (k, i) in std::mem::take(&mut self.captures) {
            if !self.used[k] {
                continue;
            }
            let (n, p) = (
                self.int.resolve(i.sym).to_string(),
                self.int.resolve(self.bound[k].name).to_string(),
            );
            self.error(
                Diagnostic::error(
                    "E0346",
                    format!("a local named `{n}` would capture the alternative `{n}` of `{p}`"),
                    i.span,
                )
                .with_help("rename the local"),
            );
        }
    }

    fn ty(&mut self, t: &Type) -> Type {
        let kind = match &t.kind {
            TypeKind::Named(i) => TypeKind::Named(self.ident(*i)),
            TypeKind::Array(x) => TypeKind::Array(Box::new(self.ty(x))),
            TypeKind::Option(x) => TypeKind::Option(Box::new(self.ty(x))),
            TypeKind::Generic { name, args } => TypeKind::Generic {
                name: self.ident(*name),
                args: args.iter().map(|a| self.ty(a)).collect(),
            },
            TypeKind::Fn { params, ret } => TypeKind::Fn {
                params: params.iter().map(|p| self.ty(p)).collect(),
                ret: ret.as_ref().map(|r| Box::new(self.ty(r))),
            },
        };
        Type { kind, span: t.span }
    }

    fn args(&mut self, args: &[Arg]) -> Vec<Arg> {
        args.iter()
            .map(|a| Arg {
                name: a.name.map(|n| self.ident(n)),
                value: self.expr(a.value),
            })
            .collect()
    }

    /// A copy of a `match` arm or `if let` pattern. The names a variant
    /// or `Some` pattern binds (`State::Cooling(t)`, `Chasing { n: t }`,
    /// `Chasing { n }`) are locals: they are checked like a `let` (E0346)
    /// and never replaced by an alternative. The rest of a pattern (paths,
    /// constants) is copied like any expression.
    fn pattern(&mut self, id: ExprId) -> ExprId {
        let e = self.ast.expr(id).clone();
        let kind = match e.kind {
            ExprKind::Paren(x) => ExprKind::Paren(self.pattern(x)),
            ExprKind::Call { callee, args }
                if matches!(
                    self.ast.expr(callee).kind,
                    ExprKind::Path(_) | ExprKind::Name(_)
                ) =>
            {
                ExprKind::Call {
                    callee: self.expr(callee),
                    args: args
                        .iter()
                        .map(|a| Arg {
                            name: a.name.map(|n| self.ident(n)),
                            value: self.binder(a.value),
                        })
                        .collect(),
                }
            }
            ExprKind::Struct {
                name,
                owner: Some(owner),
                fields,
                base,
                rest,
            } => ExprKind::Struct {
                name: self.ident(name),
                owner: Some(self.ident(owner)),
                fields: fields
                    .iter()
                    .map(|f| FieldInit {
                        name: self.ident(f.name),
                        value: self.binder(f.value),
                        shorthand: f.shorthand,
                    })
                    .collect(),
                base: base.map(|b| self.expr(b)),
                rest,
            },
            _ => return self.expr(id),
        };
        self.ast.alloc(kind, e.span)
    }

    /// A field of a variant pattern: a name it binds (checked like a
    /// local), `_`, or anything else, copied as an expression (the
    /// compiler refuses it, E0499).
    fn binder(&mut self, id: ExprId) -> ExprId {
        let e = self.ast.expr(id).clone();
        match e.kind {
            ExprKind::Name(i) if self.int.resolve(i.sym) != "_" => {
                let b = self.bind(i);
                self.ast.alloc(ExprKind::Name(b), e.span)
            }
            _ => self.expr(id),
        }
    }

    fn exprs(&mut self, ids: &[ExprId]) -> Vec<ExprId> {
        ids.iter().map(|&e| self.expr(e)).collect()
    }

    /// A copy of an alternative, all of it at `span`, the use it replaces.
    fn alt(&mut self, id: ExprId, span: Span) -> ExprId {
        let kind = match self.ast.expr(id).kind.clone() {
            ExprKind::Path(p) => {
                ExprKind::Path(p.iter().map(|i| Ident { sym: i.sym, span }).collect())
            }
            ExprKind::Name(i) => ExprKind::Name(Ident { sym: i.sym, span }),
            ExprKind::Paren(x) => ExprKind::Paren(self.alt(x, span)),
            ExprKind::Unary { op, expr } => ExprKind::Unary {
                op,
                expr: self.alt(expr, span),
            },
            ExprKind::Binary { op, lhs, rhs } => ExprKind::Binary {
                op,
                lhs: self.alt(lhs, span),
                rhs: self.alt(rhs, span),
            },
            k => k,
        };
        self.ast.alloc(kind, span)
    }

    fn expr(&mut self, id: ExprId) -> ExprId {
        let e = self.ast.expr(id).clone();
        let kind = match e.kind {
            ExprKind::Name(i) => {
                if let Some(k) = self.bound.iter().position(|b| b.name == i.sym) {
                    self.used[k] = true;
                    return self.alt(self.bound[k].alt, e.span);
                }
                ExprKind::Name(self.ident(i))
            }
            ExprKind::Path(p) => ExprKind::Path(p.iter().map(|&i| self.ident(i)).collect()),
            ExprKind::Call { callee, args } => ExprKind::Call {
                callee: self.expr(callee),
                args: self.args(&args),
            },
            ExprKind::MethodCall { recv, method, args } => ExprKind::MethodCall {
                recv: self.expr(recv),
                method: self.ident(method),
                args: self.args(&args),
            },
            ExprKind::Field { base, field } => ExprKind::Field {
                base: self.expr(base),
                field: self.ident(field),
            },
            ExprKind::Index { base, index } => ExprKind::Index {
                base: self.expr(base),
                index: self.expr(index),
            },
            ExprKind::Unary { op, expr } => ExprKind::Unary {
                op,
                expr: self.expr(expr),
            },
            ExprKind::Binary { op, lhs, rhs } => ExprKind::Binary {
                op,
                lhs: self.expr(lhs),
                rhs: self.expr(rhs),
            },
            ExprKind::Array(v) => ExprKind::Array(self.exprs(&v)),
            ExprKind::If {
                cond,
                then,
                els,
                bind,
                pat,
            } => ExprKind::If {
                cond: self.expr(cond),
                then: self.expr(then),
                els: self.expr(els),
                bind: bind.map(|b| self.bind(b)),
                pat: pat.map(|p| self.pattern(p)),
            },
            ExprKind::Match { scrutinee, arms } => ExprKind::Match {
                scrutinee: self.expr(scrutinee),
                arms: arms
                    .iter()
                    .map(|a| MatchExprArm {
                        patterns: a.patterns.iter().map(|&p| self.pattern(p)).collect(),
                        wildcard: a.wildcard,
                        value: self.expr(a.value),
                        span: a.span,
                    })
                    .collect(),
            },
            ExprKind::Lambda { params, body } => ExprKind::Lambda {
                params: params.iter().map(|&p| self.bind(p)).collect(),
                body: self.expr(body),
            },
            ExprKind::Macro { name, args } => ExprKind::Macro {
                name,
                args: self.args(&args),
            },
            ExprKind::Range { lo, hi, inclusive } => ExprKind::Range {
                lo: self.expr(lo),
                hi: self.expr(hi),
                inclusive,
            },
            ExprKind::Paren(x) => ExprKind::Paren(self.expr(x)),
            ExprKind::Try(x) => ExprKind::Try(self.expr(x)),
            ExprKind::Cast { expr, ty } => ExprKind::Cast {
                expr: self.expr(expr),
                ty: self.ty(&ty),
            },
            ExprKind::Struct {
                name,
                owner,
                fields,
                base,
                rest,
            } => ExprKind::Struct {
                name: self.ident(name),
                owner: owner.map(|o| self.ident(o)),
                rest,
                fields: fields
                    .iter()
                    .map(|f| FieldInit {
                        name: self.ident(f.name),
                        value: self.expr(f.value),
                        shorthand: f.shorthand,
                    })
                    .collect(),
                base: base.map(|b| self.expr(b)),
            },
            k @ (ExprKind::Num(_)
            | ExprKind::Str(_)
            | ExprKind::Bool(_)
            | ExprKind::Null
            | ExprKind::Error) => k,
        };
        let new = self.ast.alloc(kind, e.span);
        if let Some(tf) = self.ast.turbofish.get(&id).cloned() {
            let args = tf.args.iter().map(|t| self.ty(t)).collect();
            self.ast
                .turbofish
                .insert(new, Turbofish { seg: tf.seg, args });
        }
        new
    }

    fn block(&mut self, b: &Block) -> Block {
        Block {
            stmts: b.stmts.iter().map(|s| self.stmt(s)).collect(),
            span: b.span,
        }
    }

    fn stmt(&mut self, s: &Stmt) -> Stmt {
        let kind = match &s.kind {
            StmtKind::Let {
                name,
                mutable,
                ty,
                init,
            } => StmtKind::Let {
                name: self.bind(*name),
                mutable: *mutable,
                ty: ty.as_ref().map(|t| self.ty(t)),
                init: init.map(|e| self.expr(e)),
            },
            StmtKind::Assign { op, target, value } => StmtKind::Assign {
                op: *op,
                target: self.expr(*target),
                value: self.expr(*value),
            },
            StmtKind::Expr(e) => StmtKind::Expr(self.expr(*e)),
            StmtKind::If {
                cond,
                then,
                els,
                bind,
                pat,
            } => StmtKind::If {
                cond: self.expr(*cond),
                then: self.block(then),
                els: els.as_ref().map(|e| match e {
                    Else::Block(b) => Else::Block(self.block(b)),
                    Else::If(s) => Else::If(Box::new(self.stmt(s))),
                }),
                bind: bind.map(|b| self.bind(b)),
                pat: pat.map(|p| self.pattern(p)),
            },
            StmtKind::LetElse { name, init, els } => StmtKind::LetElse {
                name: self.bind(*name),
                init: self.expr(*init),
                els: self.block(els),
            },
            StmtKind::While { cond, body } => StmtKind::While {
                cond: self.expr(*cond),
                body: self.block(body),
            },
            StmtKind::For {
                var,
                bind,
                iter,
                step,
                body,
            } => StmtKind::For {
                var: match bind {
                    ForBind::Local => self.bind(*var),
                    _ => self.ident(*var),
                },
                bind: match bind {
                    ForBind::Player(p) => ForBind::Player(self.expr(*p)),
                    b => *b,
                },
                iter: self.expr(*iter),
                step: step.map(|e| self.expr(e)),
                body: self.block(body),
            },
            StmtKind::Loop { body } => StmtKind::Loop {
                body: self.block(body),
            },
            StmtKind::Match { scrutinee, arms } => StmtKind::Match {
                scrutinee: self.expr(*scrutinee),
                arms: arms
                    .iter()
                    .map(|a| MatchArm {
                        patterns: a.patterns.iter().map(|&p| self.pattern(p)).collect(),
                        wildcard: a.wildcard,
                        body: self.block(&a.body),
                        span: a.span,
                    })
                    .collect(),
            },
            StmtKind::Break => StmtKind::Break,
            StmtKind::Continue => StmtKind::Continue,
            StmtKind::Return(e) => StmtKind::Return(e.map(|e| self.expr(e))),
            StmtKind::Block(b) => StmtKind::Block(self.block(b)),
        };
        Stmt {
            kind,
            span: s.span,
            doc: s.doc.clone(),
            disabled: s.disabled,
        }
    }
}
