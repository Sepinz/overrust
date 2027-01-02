//! Enums with payloads (Phase II B3, second part).
//!
//! `enum State { Idle, Chasing { target: Player }, Cooldown(Number) }` is
//! stored like a struct, as its leaves: leaf 0 is the tag (the variant's
//! number), and the others are *slots* that the variants' fields share.
//! A field takes the first slot of its type that no other field of its
//! variant has taken, so `Chasing { target: Player }` and
//! `Cooldown(Number)` need one slot each, and a variant with a `Number`
//! and a `Player` next to a variant with two numbers needs two number
//! slots and one player slot, not four slots. Everything that holds a
//! struct (globals, player variables, locals, fields, parameters, results,
//! arrays) holds the enum the same way, so none of that is enum-specific.
//!
//! Only variants are written in source: the tag and the slots are not
//! fields. A value is built by `State::Chasing { target: p }`,
//! `State::Cooldown(3)` or `State::Idle`, taken apart by `match` and
//! `if let`, and compared with `==` against a variant that carries
//! nothing (which tests the tag).
//!
//! Slots a variant does not use hold zeros or Null when a value is built,
//! and are left alone when it is assigned to a place (`state = State::Idle`
//! writes the tag only): nothing reads them, as a pattern reads only its
//! own variant's fields.

use super::scan;
use super::stmt::Place;
use super::structs::{FieldDef, Leaf, LeafDef};
use super::*;
use overrust_syntax::ast::{
    Arg, Block, Else, ExprId as AstExpr, ExprKind, FieldInit, MatchArm, MatchExprArm, VariantFields,
};

/// A variant of an enum with payloads.
#[derive(Clone, Debug)]
pub struct VariantDef {
    pub name: Sym,
    /// The tag: its discriminant.
    pub tag: f64,
    /// Declared `Name { a: T }` (fields have names), not `Name(T)`.
    pub named: bool,
    pub fields: Vec<VarField>,
}

/// A field of a variant.
#[derive(Clone, Debug)]
pub struct VarField {
    /// `None` for a tuple variant's.
    pub name: Option<Sym>,
    pub ty: Type,
    /// The enum's leaves holding it, one per leaf of its type.
    pub slots: Vec<usize>,
}

/// What the arguments of a variant written as a value are.
pub(crate) enum CtorArgs<'x> {
    /// `State::Idle`
    Bare,
    /// `State::Cooldown(3)`
    Tuple(&'x [Arg]),
    /// `State::Chasing { target: p }`
    Named(&'x [FieldInit]),
}

/// A variant pattern: the variant, and the names bound to its fields.
pub(crate) struct Pat {
    vi: usize,
    binds: Vec<(Ident, usize)>,
}

impl<'a> Lowerer<'a> {
    // ------------------------------------------------------------ layout

    /// Lays out enum `si`: the tag, then the slots the variants share.
    pub(crate) fn layout_enum(&mut self, si: usize) {
        let ast: &'a Ast = self.ast;
        let ItemKind::Enum { variants, .. } = &ast.items[self.structs[si].item].kind else {
            unreachable!("enum items")
        };
        let tags: Vec<f64> = match self.structs[si].enum_idx {
            Some(ei) => self.enums[ei as usize]
                .variants
                .iter()
                .map(|v| v.1)
                .collect(),
            None => Vec::new(),
        };
        let mut pool: Vec<Type> = Vec::new();
        let mut defs: Vec<VariantDef> = Vec::new();
        let mut too_big = false;
        for (vi, v) in variants.iter().enumerate() {
            let list: Vec<(Option<Ident>, &overrust_syntax::ast::Type)> = match &v.fields {
                VariantFields::Unit => Vec::new(),
                VariantFields::Tuple(ts) => ts.iter().map(|t| (None, t)).collect(),
                VariantFields::Named(fs) => fs.iter().map(|f| (Some(f.name), &f.ty)).collect(),
            };
            let mut used = vec![false; pool.len()];
            let mut fields: Vec<VarField> = Vec::new();
            for (name, aty) in list {
                if let Some(n) = name
                    && fields.iter().any(|f| f.name == Some(n.sym))
                {
                    let s = self.name(n.sym).to_string();
                    self.err("E0332", format!("field `{s}` is declared twice"), n.span);
                }
                let ty = self.resolve_type(aty);
                let leaf_tys: Vec<Type> = match ty.base {
                    Base::Struct(inner) if ty.depth == 0 => {
                        self.layout(inner as usize);
                        let more = self.structs[inner as usize].leaves.len();
                        if !too_big && self.leaves_fit(si, 1 + pool.len(), more, aty.span) {
                            let leaves = self.structs[inner as usize].leaves.iter();
                            leaves.map(|l| l.ty).collect()
                        } else {
                            too_big = true;
                            Vec::new()
                        }
                    }
                    Base::Struct(_) => {
                        self.err(
                            "E0335",
                            "a field of a variant cannot be an array of structs",
                            aty.span,
                        )
                        .with_help("declare the array as a `global` or `player` variable");
                        Vec::new()
                    }
                    _ => vec![ty],
                };
                let mut slots = Vec::new();
                for lt in leaf_tys {
                    let p = match (0..pool.len()).find(|&p| pool[p] == lt && !used[p]) {
                        Some(p) => p,
                        None => {
                            pool.push(lt);
                            used.push(false);
                            pool.len() - 1
                        }
                    };
                    used[p] = true;
                    slots.push(1 + p);
                }
                fields.push(VarField {
                    name: name.map(|n| n.sym),
                    ty,
                    slots,
                });
            }
            defs.push(VariantDef {
                name: v.name.sym,
                tag: tags.get(vi).copied().unwrap_or(vi as f64),
                named: matches!(v.fields, VariantFields::Named(_)),
                fields,
            });
        }
        if too_big {
            // Reported: each field one value of no type, so that what holds
            // this enum is not too big in turn.
            pool = vec![Type::ERROR];
            for f in defs.iter_mut().flat_map(|d| &mut d.fields) {
                f.ty = Type::ERROR;
                f.slots = vec![1];
            }
        }
        let tag = self.int.intern("tag");
        let mut leaves = vec![LeafDef {
            path: vec![tag],
            ty: Type::NUMBER,
        }];
        let mut fdefs = vec![FieldDef {
            name: tag,
            ty: Type::NUMBER,
            first: 0,
            count: 1,
            span: self.structs[si].span,
        }];
        for (k, t) in pool.iter().enumerate() {
            let n = self.int.intern(&format!("s{k}"));
            leaves.push(LeafDef {
                path: vec![n],
                ty: *t,
            });
            fdefs.push(FieldDef {
                name: n,
                ty: *t,
                first: k + 1,
                count: 1,
                span: self.structs[si].span,
            });
        }
        let s = &mut self.structs[si];
        s.fields = fdefs;
        s.leaves = leaves;
        s.variants = defs;
        s.set_laid_out();
    }

    // ----------------------------------------------------------- lookups

    /// The enum with payloads an enum name written in a path or pattern
    /// stands for (`Self` inside its `impl`).
    pub(crate) fn enum_named(&self, id: Ident) -> Option<usize> {
        let si = if self.name(id.sym) == "Self" {
            self.cur_impl? as usize
        } else {
            match self.item(&id)? {
                ItemRef::Struct(s) => *s as usize,
                _ => return None,
            }
        };
        self.structs.get(si).filter(|s| s.is_enum).map(|_| si)
    }

    /// The type of `Enum::Variant` when `Enum` has payloads.
    pub(crate) fn enum_of_path(&self, segs: &[Ident]) -> Option<Type> {
        let [en, var] = segs else { return None };
        let si = self.enum_named(*en)?;
        // `State::fresh()` names a function of its `impl`, not a variant.
        let s = &self.structs[si];
        let function = s.methods.iter().any(|(m, _)| *m == var.sym)
            && !s.variants.iter().any(|v| v.name == var.sym);
        (!function).then_some(Type::of(Base::Struct(si as u16)))
    }

    /// Whether `callee`, a path of an enum with payloads
    /// ([`Self::is_variant_path`]), names one of its variants.
    pub(crate) fn names_a_variant(&self, callee: AstExpr) -> bool {
        let ExprKind::Path(segs) = &self.ast.expr(callee).kind else {
            return false;
        };
        let [en, var] = segs.as_slice() else {
            return false;
        };
        self.enum_named(*en)
            .is_some_and(|si| self.structs[si].variants.iter().any(|v| v.name == var.sym))
    }

    /// Whether `callee` is `Enum::Variant` of an enum with payloads.
    pub(crate) fn is_variant_path(&self, callee: AstExpr) -> bool {
        matches!(&self.ast.expr(callee).kind,
            ExprKind::Path(segs) if self.enum_of_path(segs).is_some())
    }

    /// Whether `e` writes a variant as a value (`State::Idle`,
    /// `State::Cooldown(3)`, `State::Chasing { target: p }`).
    pub(crate) fn is_variant_ctor(&self, e: AstExpr) -> bool {
        match &self.ast.expr(e).kind {
            ExprKind::Paren(x) => self.is_variant_ctor(*x),
            ExprKind::Path(segs) => self.enum_of_path(segs).is_some(),
            ExprKind::Call { callee, .. } => self.is_variant_path(*callee),
            ExprKind::Struct { owner: Some(o), .. } => self.enum_named(*o).is_some(),
            _ => false,
        }
    }

    /// Whether a value of `t` holds an enum with payloads: it is one, or a
    /// struct (or array of them) with a field that does. Comparing such a
    /// value leaf by leaf would compare slots no variant uses.
    pub(crate) fn holds_enum(&self, t: Type) -> bool {
        let Base::Struct(i) = t.base else {
            return false;
        };
        let mut seen = vec![i as usize];
        let mut stack = vec![i as usize];
        while let Some(si) = stack.pop() {
            let s = &self.structs[si];
            if s.is_enum {
                return true;
            }
            for f in &s.fields {
                if let Base::Struct(j) = f.ty.base
                    && !seen.contains(&(j as usize))
                {
                    seen.push(j as usize);
                    stack.push(j as usize);
                }
            }
        }
        false
    }

    /// E0498 for a comparison of values that hold an enum with payloads.
    pub(crate) fn refuse_enum_compare(&mut self, t: Type, what: &str, span: Span) {
        let s = self.ty_str(t);
        self.err("E0498", format!("{what} `{s}`, which holds an enum with payloads"), span)
            .with_note("slots a variant does not use hold old values, so comparing the fields one by one would compare them too")
            .with_help("compare the fields that matter, or `match` on the enum");
    }

    /// Whether `leaves` are those of a value of enum `si`: one for the
    /// tag and one per slot. Not so when the enum's declaration or the
    /// value had errors; then nothing is lowered, and a diagnostic is
    /// given if none was.
    pub(crate) fn enum_leaves_ok(&mut self, si: usize, leaves: &[Leaf], span: Span) -> bool {
        let n = self.structs[si].leaves.len();
        if n > 0 && leaves.len() == n {
            return true;
        }
        if !self.diags.has_errors() {
            let name = self.name(self.structs[si].name).to_string();
            self.err(
                "E0499",
                format!("cannot use a value of enum `{name}` here"),
                span,
            );
        }
        false
    }

    /// The enum (struct index) a type is, if it has payloads.
    pub(crate) fn enum_of_type(&self, t: Type) -> Option<usize> {
        match t.base {
            Base::Struct(i)
                if t.depth == 0 && self.structs.get(i as usize).is_some_and(|s| s.is_enum) =>
            {
                Some(i as usize)
            }
            _ => None,
        }
    }

    /// The variant `var` of enum `si`, or E0412.
    fn variant_of(&mut self, si: usize, var: Ident) -> Option<usize> {
        let en = self.structs[si].name;
        if let Some(vi) = self.structs[si]
            .variants
            .iter()
            .position(|v| v.name == var.sym)
        {
            let (e, v) = (self.name(en).to_string(), self.name(var.sym).to_string());
            let tag = self.structs[si].variants[vi].tag;
            let decl = self.variant_span(en, var.sym);
            self.note_variant(var.span, &e, &v, decl, Some(tag));
            return Some(vi);
        }
        let (e, v) = (self.name(en).to_string(), self.name(var.sym).to_string());
        let cands: Vec<String> = self.structs[si]
            .variants
            .iter()
            .map(|d| self.name(d.name).to_string())
            .collect();
        let sug = suggest(&v, cands.iter().map(String::as_str)).map(str::to_string);
        // An enum named as a package hides it in paths.
        let note = self.enum_package_note(Ident {
            sym: en,
            span: var.span,
        });
        let d = self.err("E0412", format!("no variant `{v}` in enum `{e}`"), var.span);
        if let Some(s) = sug {
            d.help.push(format!("did you mean `{e}::{s}`?"));
        }
        if let Some(note) = note {
            d.notes.push(note);
        }
        None
    }

    /// `Enum::Variant` as written in `v`: `Enum` and the variant's name.
    fn variant_name(&self, si: usize, vi: usize) -> String {
        let s = &self.structs[si];
        format!("{}::{}", self.name(s.name), self.name(s.variants[vi].name))
    }

    /// The zero a slot holds when no field gives it a value.
    fn filler(&mut self, t: Type) -> ExprId {
        if t.depth > 0 {
            return self.b.null();
        }
        match t.base {
            Base::Number | Base::Enum(_) => self.b.num(0.0),
            Base::Bool => self.b.bool(false),
            _ => self.b.null(),
        }
    }

    // ------------------------------------------------------ construction

    /// A variant written as a value: its type, its leaves, and which of
    /// them are fillers (slots the variant does not use).
    pub(crate) fn variant_value(&mut self, e: AstExpr) -> Option<(Type, Vec<Leaf>, Vec<bool>)> {
        let ast = self.ast;
        let span = self.span_of(e);
        match &ast.expr(e).kind {
            ExprKind::Paren(x) => self.variant_value(*x),
            ExprKind::Path(segs) if segs.len() == 2 => {
                self.construct(segs[0], segs[1], &CtorArgs::Bare, span)
            }
            ExprKind::Call { callee, args } => {
                let ExprKind::Path(segs) = &ast.expr(*callee).kind else {
                    return None;
                };
                if segs.len() != 2 {
                    return None;
                }
                self.construct(segs[0], segs[1], &CtorArgs::Tuple(args), span)
            }
            ExprKind::Struct {
                owner: Some(o),
                name,
                fields,
                ..
            } => self.construct(*o, *name, &CtorArgs::Named(fields), span),
            _ => None,
        }
    }

    /// `Enum::Variant { .. }` as a value.
    pub(crate) fn variant_literal(
        &mut self,
        owner: Ident,
        name: Ident,
        fields: &[FieldInit],
        span: Span,
    ) -> Option<(Type, Vec<Leaf>)> {
        let (t, l, _) = self.construct(owner, name, &CtorArgs::Named(fields), span)?;
        Some((t, l))
    }

    /// Checks the arguments of a variant against its fields; for each
    /// one, its field and value, in the order written.
    fn variant_args(
        &mut self,
        si: usize,
        vi: usize,
        args: &CtorArgs,
        span: Span,
    ) -> Option<Vec<(usize, AstExpr)>> {
        let vd = self.structs[si].variants[vi].clone();
        let vname = self.variant_name(si, vi);
        let n = vd.fields.len();
        match args {
            CtorArgs::Bare | CtorArgs::Tuple(_) if n == 0 => {
                let given = match args {
                    CtorArgs::Tuple(a) => a.len(),
                    _ => 0,
                };
                if given > 0 {
                    self.err("E0499", format!("`{vname}` takes no fields"), span);
                    return None;
                }
                Some(Vec::new())
            }
            CtorArgs::Bare => {
                let help = if vd.named {
                    format!("write `{vname} {{ .. }}` with its fields")
                } else {
                    format!("write `{vname}(..)` with its fields")
                };
                self.err("E0499", format!("`{vname}` has fields"), span)
                    .with_help(help);
                None
            }
            CtorArgs::Tuple(a) if vd.named => {
                let _ = a;
                self.err(
                    "E0499",
                    format!("`{vname}` has named fields: write `{vname} {{ .. }}`"),
                    span,
                );
                None
            }
            CtorArgs::Tuple(a) => {
                if a.len() != n || a.iter().any(|x| x.name.is_some()) {
                    self.err(
                        "E0499",
                        format!("`{vname}` takes {n} field(s), found {}", a.len()),
                        span,
                    );
                    return None;
                }
                Some(a.iter().enumerate().map(|(k, x)| (k, x.value)).collect())
            }
            CtorArgs::Named(_) if !vd.named => {
                self.err(
                    "E0499",
                    format!("`{vname}` has unnamed fields: write `{vname}(..)`"),
                    span,
                );
                None
            }
            CtorArgs::Named(fs) => {
                let mut out: Vec<(usize, AstExpr)> = Vec::new();
                let mut ok = true;
                for f in *fs {
                    let Some(k) = vd.fields.iter().position(|d| d.name == Some(f.name.sym)) else {
                        let fname = self.name(f.name.sym).to_string();
                        self.err(
                            "E0420",
                            format!("no field `{fname}` on variant `{vname}`"),
                            f.name.span,
                        );
                        ok = false;
                        continue;
                    };
                    if out.iter().any(|o| o.0 == k) {
                        let fname = self.name(f.name.sym).to_string();
                        self.err(
                            "E0332",
                            format!("field `{fname}` is given twice"),
                            f.name.span,
                        );
                        ok = false;
                        continue;
                    }
                    out.push((k, f.value));
                }
                let missing: Vec<String> = vd
                    .fields
                    .iter()
                    .enumerate()
                    .filter(|(k, _)| !out.iter().any(|o| o.0 == *k))
                    .filter_map(|(_, d)| d.name)
                    .map(|s| format!("`{}`", self.name(s)))
                    .collect();
                if ok && !missing.is_empty() {
                    self.err(
                        "E0331",
                        format!("missing field(s) {} in `{vname}`", missing.join(", ")),
                        span,
                    );
                    ok = false;
                }
                ok.then_some(out)
            }
        }
    }

    /// Builds the value of a variant. Arguments are evaluated in the
    /// order written, as in a struct literal.
    pub(crate) fn construct(
        &mut self,
        owner: Ident,
        var: Ident,
        args: &CtorArgs,
        span: Span,
    ) -> Option<(Type, Vec<Leaf>, Vec<bool>)> {
        let Some(si) = self.enum_named(owner) else {
            let n = self.name(owner.sym).to_string();
            self.err(
                "E0330",
                format!("cannot find enum `{n}` with variants that carry fields"),
                owner.span,
            )
            .with_help("an enum whose variants carry nothing is written `Enum::Variant`");
            self.lower_ctor_args(args);
            return None;
        };
        if self.name(owner.sym) != "Self" {
            self.note_item(owner.span, ItemRef::Struct(si as u16));
        }
        // A call `s::bump()` with no variant `bump`, where the enum hides
        // a package `s`: E0510 says so, as for an enum without data (a
        // path `s::C` is E0412 with a note, as there too).
        let named = self.structs[si].variants.iter().any(|v| v.name == var.sym);
        if !named
            && matches!(args, CtorArgs::Tuple(_))
            && self.name(owner.sym) != "Self"
            && self.hides_a_package(owner)
        {
            self.lower_ctor_args(args);
            return None;
        }
        let Some(vi) = self.variant_of(si, var) else {
            self.lower_ctor_args(args);
            return None;
        };
        let Some(given) = self.variant_args(si, vi, args, span) else {
            self.lower_ctor_args(args);
            return None;
        };
        let vd = self.structs[si].variants[vi].clone();
        let n = self.structs[si].leaves.len();
        if n == 0 {
            // The enum's declaration had errors.
            self.lower_ctor_args(args);
            return None;
        }
        let mut out: Vec<Option<Leaf>> = vec![None; n];
        out[0] = Some(Leaf::V(self.b.num(vd.tag), Type::NUMBER));
        for (k, &(fi, value)) in given.iter().enumerate() {
            let rest: Vec<AstExpr> = given[k + 1..].iter().map(|g| g.1).collect();
            let later = self.hazard(&rest);
            let (fty, slots) = (vd.fields[fi].ty, vd.fields[fi].slots.clone());
            let mut m = self.mark();
            let v = self.val(value, Some(fty));
            self.check_val(fty, &v, self.span_of(value));
            self.settle_leaves(&mut m, &mut out);
            let v = self.copy_val_before(v, later);
            let ls = self.leaves(v);
            if ls.len() == slots.len() {
                for (l, s) in ls.into_iter().zip(slots) {
                    if let Some(slot) = out.get_mut(s) {
                        *slot = Some(l);
                    }
                }
            } else if !v_failed(&ls, fty) && !self.diags.has_errors() {
                // A value that lowered without error has one leaf per
                // slot of its field; anything else is a compiler bug.
                self.err(
                    "E0498",
                    "internal error: a field of a variant has the wrong number of leaves",
                    self.span_of(value),
                );
            }
        }
        let tys = self.leaf_types(Type::of(Base::Struct(si as u16)));
        let mut filler = Vec::with_capacity(n);
        let mut leaves = Vec::with_capacity(n);
        for (l, t) in out.into_iter().zip(tys) {
            filler.push(l.is_none());
            leaves.push(match l {
                Some(l) => l,
                None => Leaf::V(self.filler(t), t),
            });
        }
        Some((Type::of(Base::Struct(si as u16)), leaves, filler))
    }

    /// Lowers the arguments of a variant that could not be built, for
    /// their own mistakes.
    fn lower_ctor_args(&mut self, args: &CtorArgs) {
        match args {
            CtorArgs::Bare => {}
            CtorArgs::Tuple(a) => {
                for x in *a {
                    self.val(x.value, None);
                }
            }
            CtorArgs::Named(fs) => {
                for f in *fs {
                    self.val(f.value, None);
                }
            }
        }
    }

    // --------------------------------------------------------- comparing

    /// `==` and `!=` of an enum with payloads: against a variant that
    /// carries nothing, the tag is tested. `None` when neither side is
    /// an enum with payloads.
    pub(crate) fn enum_eq(
        &mut self,
        ne: bool,
        l: AstExpr,
        r: AstExpr,
        span: Span,
    ) -> Option<(ExprId, Type)> {
        let lt = self.peek_struct(l).and_then(|t| self.enum_of_type(t));
        let rt = self.peek_struct(r).and_then(|t| self.enum_of_type(t));
        if lt.is_none() && rt.is_none() {
            return None;
        }
        let op = if ne { "Ne" } else { "Eq" };
        let unit_l = self.unit_variant(l);
        let unit_r = self.unit_variant(r);
        let (value, tag, want) = match (unit_l, unit_r) {
            (_, Some((si, tag))) if unit_l.is_none() => (l, tag, si),
            (Some((si, tag)), _) if unit_r.is_none() => (r, tag, si),
            (Some((a, ta)), Some((b, tb))) if a == b => {
                let (x, y) = (self.b.num(ta), self.b.num(tb));
                return Some((self.b.compare(x, op, y), Type::BOOL));
            }
            _ if lt.is_none() || rt.is_none() => return None,
            _ => {
                self.err(
                    "E0498",
                    "enums with payloads can only be compared with a variant that carries nothing",
                    span,
                )
                .with_note(
                    "`==` tests the tag; two values with the same tag can carry different fields",
                )
                .with_help("test the variant (`x == State::Idle`), or `match` on the value");
                return Some((self.b.null(), Type::ERROR));
            }
        };
        let want_t = Type::of(Base::Struct(want as u16));
        let (vt, leaves) = self.agg(value, Some(want_t))?;
        if vt != want_t {
            let (sa, sb) = (self.ty_str(vt), self.ty_str(want_t));
            self.err("E0416", format!("cannot compare `{sa}` with `{sb}`"), span);
            return Some((self.b.null(), Type::ERROR));
        }
        if !self.enum_leaves_ok(want, &leaves, span) {
            return Some((self.b.null(), Type::ERROR));
        }
        let t = self.leaf_read(&leaves[0]);
        let n = self.b.num(tag);
        Some((self.b.compare(t, op, n), Type::BOOL))
    }

    /// `Enum::Variant` naming a variant that carries nothing: the enum
    /// and the tag.
    fn unit_variant(&self, e: AstExpr) -> Option<(usize, f64)> {
        match &self.ast.expr(e).kind {
            ExprKind::Paren(x) => self.unit_variant(*x),
            ExprKind::Path(segs) => {
                // A path with one segment is a syntax error.
                let [en, var] = segs[..] else { return None };
                let si = self.enum_named(en)?;
                let v = self.structs[si]
                    .variants
                    .iter()
                    .find(|v| v.name == var.sym)?;
                v.fields.is_empty().then_some((si, v.tag))
            }
            _ => None,
        }
    }

    // ---------------------------------------------------------- patterns

    /// A variant named in a pattern.
    fn pat_variant(&mut self, si: usize, owner: Ident, var: Ident, span: Span) -> Option<usize> {
        if self.enum_named(owner) != Some(si) {
            let (a, b) = (
                self.name(owner.sym).to_string(),
                self.name(self.structs[si].name).to_string(),
            );
            self.err(
                "E0483",
                format!("pattern of type `{a}` cannot match `{b}`"),
                span,
            );
            return None;
        }
        self.variant_of(si, var)
    }

    /// The name a pattern binds a field to: `None` for `_`.
    fn binder(&mut self, e: AstExpr) -> Result<Option<Ident>, ()> {
        match &self.ast.expr(e).kind {
            ExprKind::Name(id) if self.name(id.sym) == "_" => Ok(None),
            ExprKind::Name(id) => Ok(Some(*id)),
            _ => {
                self.err(
                    "E0499",
                    "a field of a variant pattern is bound to a name or `_`",
                    self.span_of(e),
                )
                .with_help("compare it inside the arm: `State::Cooldown(t) => if t > 3 { .. }`");
                Err(())
            }
        }
    }

    /// A pattern of a `match` or `if let` on enum `si`.
    pub(crate) fn enum_pattern(&mut self, si: usize, p: AstExpr) -> Option<Pat> {
        let ast = self.ast;
        let span = self.span_of(p);
        match &ast.expr(p).kind {
            ExprKind::Paren(x) => self.enum_pattern(si, *x),
            ExprKind::Path(segs) if segs.len() == 2 => {
                let vi = self.pat_variant(si, segs[0], segs[1], span)?;
                if !self.structs[si].variants[vi].fields.is_empty() {
                    let name = self.variant_name(si, vi);
                    let named = self.structs[si].variants[vi].named;
                    let h = if named {
                        format!("write `{name} {{ .. }}` to match it whatever it holds")
                    } else {
                        format!("write `{name}(_)` to match it whatever it holds")
                    };
                    self.err("E0499", format!("`{name}` has fields"), span)
                        .with_help(h);
                    return None;
                }
                Some(Pat {
                    vi,
                    binds: Vec::new(),
                })
            }
            ExprKind::Call { callee, args } => {
                let ExprKind::Path(segs) = &ast.expr(*callee).kind else {
                    return self.bad_pattern(si, span);
                };
                let [owner, var] = segs[..] else {
                    return self.bad_pattern(si, span);
                };
                let vi = self.pat_variant(si, owner, var, span)?;
                let (n, named) = {
                    let v = &self.structs[si].variants[vi];
                    (v.fields.len(), v.named)
                };
                let name = self.variant_name(si, vi);
                if named || args.len() != n || args.iter().any(|a| a.name.is_some()) {
                    let msg = if named {
                        format!("`{name}` has named fields: write `{name} {{ .. }}`")
                    } else {
                        format!(
                            "`{name}` has {n} field(s), the pattern names {}",
                            args.len()
                        )
                    };
                    self.err("E0499", msg, span);
                    return None;
                }
                let mut binds = Vec::new();
                for (k, a) in args.iter().enumerate() {
                    match self.binder(a.value) {
                        Ok(Some(id)) => binds.push((id, k)),
                        Ok(None) => {}
                        Err(()) => return None,
                    }
                }
                Some(Pat { vi, binds })
            }
            ExprKind::Struct {
                owner: Some(owner),
                name: var,
                fields,
                rest,
                base: None,
            } => {
                let vi = self.pat_variant(si, *owner, *var, span)?;
                let vd = self.structs[si].variants[vi].clone();
                let vname = self.variant_name(si, vi);
                if !vd.named && !vd.fields.is_empty() {
                    self.err(
                        "E0499",
                        format!("`{vname}` has unnamed fields: write `{vname}(..)`"),
                        span,
                    );
                    return None;
                }
                let mut binds = Vec::new();
                let mut seen: Vec<usize> = Vec::new();
                for f in fields {
                    let Some(k) = vd.fields.iter().position(|d| d.name == Some(f.name.sym)) else {
                        let fname = self.name(f.name.sym).to_string();
                        self.err(
                            "E0420",
                            format!("no field `{fname}` on variant `{vname}`"),
                            f.name.span,
                        );
                        return None;
                    };
                    seen.push(k);
                    match self.binder(f.value) {
                        Ok(Some(id)) => binds.push((id, k)),
                        Ok(None) => {}
                        Err(()) => return None,
                    }
                }
                if !*rest && seen.len() != vd.fields.len() {
                    self.err(
                        "E0499",
                        format!("the pattern leaves out fields of `{vname}`"),
                        span,
                    )
                    .with_help("name every field, or end the pattern with `..`");
                    return None;
                }
                Some(Pat { vi, binds })
            }
            _ => self.bad_pattern(si, span),
        }
    }

    fn bad_pattern(&mut self, si: usize, span: Span) -> Option<Pat> {
        let n = self.name(self.structs[si].name).to_string();
        self.err(
            "E0499",
            format!("a pattern of a `match` on `{n}` is `{n}::Variant`, `{n}::Variant(a, ..)` or `{n}::Variant {{ a, .. }}`"),
            span,
        )
        .with_help("match the number inside a variant's arm");
        None
    }

    // ----------------------------------------------------------- scrutinee

    /// The leaves of a scrutinee, each one that does not keep its value
    /// (a call, a random pick, an element chosen by a changing index) read
    /// once into a local. The locals, to keep live to the end.
    fn stable_leaves(&mut self, leaves: Vec<Leaf>, may_copy: bool) -> (Vec<Leaf>, Vec<u32>) {
        let mut temps = Vec::new();
        let mut out = Vec::with_capacity(leaves.len());
        for l in leaves {
            let Leaf::P(p) = l else {
                out.push(l);
                continue;
            };
            let e = self.read_place(&p);
            let stable =
                crate::opt::is_stable_read(&self.b, e) || crate::opt::is_constant(&self.b, e);
            if stable || !may_copy || !self.may_copy_scrutinee(e) {
                out.push(l);
                continue;
            }
            let n = self.int.intern("_match");
            let t = self.new_local(n, p.ty);
            self.write_local(t, e);
            temps.push(t);
            out.push(Leaf::P(Place {
                base: super::stmt::PlaceBase::Local(t),
                index: None,
                ty: p.ty,
            }));
        }
        (out, temps)
    }

    // ---------------------------------------------------------- bindings

    fn field_leaves(&self, si: usize, pat: &Pat, k: usize, leaves: &[Leaf]) -> (Type, Vec<Leaf>) {
        let f = &self.structs[si].variants[pat.vi].fields[k];
        (
            f.ty,
            f.slots
                .iter()
                .filter_map(|&s| leaves.get(s).copied())
                .collect(),
        )
    }

    /// Binds the names of a pattern to copies of the fields, in the arm
    /// that follows: the arm may change the value it matched.
    fn bind_copies(&mut self, si: usize, pat: &Pat, leaves: &[Leaf], body: &Block) {
        for &(name, k) in &pat.binds {
            let (fty, src) = self.field_leaves(si, pat, k, leaves);
            if !scan::mentions(self.ast, body, name.sym) && !self.in_format_string(body, name.sym) {
                // Not copied; bound so that W0108 says it is never read.
                let null = self.b.null();
                self.bind_at(name, Binding::Value(null, fty), false);
                continue;
            }
            if fty.is_struct() {
                let paths = self.leaf_paths(fty);
                let mut out = Vec::with_capacity(src.len());
                for (l, (path, lt)) in src.iter().zip(paths) {
                    let n = self.leaf_local_name(name.sym, &path);
                    let id = self.new_local(n, lt);
                    let v = self.leaf_read(l);
                    self.write_local(id, v);
                    out.push(Leaf::P(Place {
                        base: super::stmt::PlaceBase::Local(id),
                        index: None,
                        ty: lt,
                    }));
                }
                let a = self.new_agg(fty, out, false);
                self.bind_at(name, Binding::Agg(a), false);
            } else if let Some(l) = src.first() {
                let v = self.leaf_read(l);
                let id = self.new_local(name.sym, fty);
                self.write_local(id, v);
                self.bind_at(name, Binding::Local(id), false);
            }
        }
    }

    /// Binds the names of a pattern to the fields themselves, where an
    /// expression's value is chosen (nothing can change them there).
    fn bind_reads(&mut self, si: usize, pat: &Pat, leaves: &[Leaf]) {
        for &(name, k) in &pat.binds {
            let (fty, src) = self.field_leaves(si, pat, k, leaves);
            if fty.is_struct() {
                let a = self.new_agg(fty, src, true);
                self.bind_at(name, Binding::Agg(a), false);
            } else if let Some(l) = src.first() {
                let v = self.leaf_read(l);
                self.bind_at(name, Binding::Value(v, fty), false);
            }
        }
    }

    /// `sub_block` with the pattern's names bound first.
    fn arm_block(&mut self, si: usize, pat: Option<&Pat>, leaves: &[Leaf], b: &Block) -> Vec<Stmt> {
        self.blocks.push(Vec::new());
        self.flow_frames.push(Vec::new());
        self.push_scope();
        if let Some(p) = pat {
            self.bind_copies(si, p, leaves, b);
        }
        self.block(b);
        self.pop_scope();
        let open = self.flow_frames.pop().unwrap_or_default();
        if let Some(f) = self.flow_frames.last_mut() {
            f.extend(open);
        }
        self.blocks.pop().unwrap_or_default()
    }

    /// `tag == t` for each variant of `pats`, joined by `||`.
    fn tag_test(&mut self, tag: ExprId, si: usize, pats: &[Pat]) -> ExprId {
        let mut cond: Option<ExprId> = None;
        for p in pats {
            let t = self.structs[si].variants[p.vi].tag;
            let n = self.b.num(t);
            let c = self.b.compare(tag, "Eq", n);
            cond = Some(match cond {
                None => c,
                Some(prev) => {
                    let or = self.sp.or;
                    self.b.value(or, &[prev, c])
                }
            });
        }
        cond.expect("a pattern")
    }

    /// The patterns of one arm, with their mistakes reported. `None` when
    /// the arm cannot be used.
    fn arm_patterns(&mut self, si: usize, patterns: &[AstExpr], span: Span) -> Option<Vec<Pat>> {
        let mut pats = Vec::new();
        for &p in patterns {
            pats.push(self.enum_pattern(si, p)?);
        }
        if pats.len() > 1 && pats.iter().any(|p| !p.binds.is_empty()) {
            self.err(
                "E0499",
                "patterns joined by `|` cannot bind fields",
                span,
            )
            .with_help("write one arm for each variant, or leave the fields out: `State::A(_) | State::B(_)`");
            return None;
        }
        (!pats.is_empty()).then_some(pats)
    }

    /// W0111: the variants not matched, when a `match` statement has no
    /// `_` arm.
    pub(crate) fn warn_unmatched(&mut self, missing: &[String], span: Span) {
        if missing.is_empty() {
            return;
        }
        let list = missing
            .iter()
            .map(|c| format!("`{c}`"))
            .collect::<Vec<_>>()
            .join(", ");
        self.warn("W0111", format!("this `match` does not cover {list}"), span)
            .with_help("add arms for them, or `_ => {}` to ignore them");
    }

    /// The variants of `si` not in `covered`, written `Enum::Variant`.
    fn unmatched(&self, si: usize, covered: &[bool]) -> Vec<String> {
        (0..self.structs[si].variants.len())
            .filter(|&vi| !covered[vi])
            .map(|vi| self.variant_name(si, vi))
            .collect()
    }

    // ------------------------------------------------------------- match

    /// `match` on an enum with payloads, as a statement.
    pub(crate) fn enum_match_stmt(
        &mut self,
        si: usize,
        scrutinee: AstExpr,
        arms: &[MatchArm],
        span: Span,
    ) {
        let Some((_, leaves)) = self.agg(scrutinee, None) else {
            return;
        };
        if !self.enum_leaves_ok(si, &leaves, span) {
            return;
        }
        let (leaves, temps) = self.stable_leaves(leaves, true);
        let tag = self.leaf_read(&leaves[0]);
        self.push_scope();
        let nv = self.structs[si].variants.len();
        let mut covered = vec![false; nv];
        let mut branches: Vec<(ExprId, Vec<Stmt>)> = Vec::new();
        let mut default: Option<Vec<Stmt>> = None;
        let (mut calls, mut ends) = (Vec::new(), Vec::new());
        // An arm that was refused is not a case left out.
        let mut broken = false;
        for (ai, arm) in arms.iter().enumerate() {
            if arm.wildcard {
                if ai + 1 != arms.len() {
                    self.warn("W0104", "unreachable match arms after `_`", arm.span);
                }
                calls.push(self.sub_calls.len());
                default = Some(self.sub_block(&arm.body));
                ends.push(self.sub_reads.len());
                break;
            }
            let Some(pats) = self.arm_patterns(si, &arm.patterns, arm.span) else {
                broken = true;
                continue;
            };
            if pats.iter().all(|p| covered[p.vi]) {
                self.warn(
                    "W0104",
                    "unreachable match arm: this case is matched above",
                    arm.span,
                );
                continue;
            }
            for p in &pats {
                covered[p.vi] = true;
            }
            let cond = self.tag_test(tag, si, &pats);
            self.note_cond_here(cond);
            calls.push(self.sub_calls.len());
            let body = self.arm_block(si, pats.first(), &leaves, &arm.body);
            ends.push(self.sub_reads.len());
            branches.push((cond, body));
        }
        self.skip_other_arms(&calls, &ends);
        if default.is_none() && !broken {
            let missing = self.unmatched(si, &covered);
            if missing.is_empty() {
                // Every variant is named: the last is taken when the
                // others are not.
                if branches.len() > 1 {
                    default = branches.pop().map(|b| b.1);
                }
            } else if !branches.is_empty() {
                self.warn_unmatched(&missing, span);
            }
        }
        if branches.is_empty() {
            match default {
                Some(d) => d.into_iter().for_each(|s| self.emit(s)),
                None if arms.is_empty() => {
                    self.warn("W0105", "empty match", span);
                }
                None => {}
            }
        } else {
            let (c, then) = branches.remove(0);
            self.emit(Stmt::If {
                cond: c,
                then,
                elifs: branches,
                els: default,
                src: Src::NONE,
            });
        }
        // The arm conditions read the temporaries without `read_local`.
        for t in temps {
            self.touch_local(t);
        }
        self.pop_scope();
    }

    /// The scrutinee of a `match` or `if let` used as a value: its leaves,
    /// copied into locals when they do not keep their value and a local
    /// can be written here.
    fn value_scrutinee(&mut self, e: AstExpr) -> Option<(usize, Vec<Leaf>, Vec<u32>)> {
        let (st, leaves) = self.agg(e, None)?;
        let si = self.enum_of_type(st)?;
        if !self.enum_leaves_ok(si, &leaves, self.span_of(e)) {
            return None;
        }
        let may_copy = !self.in_condition && self.lambda_depth == 0;
        let (leaves, temps) = self.stable_leaves(leaves, may_copy);
        if !may_copy {
            let unstable = leaves.iter().any(|l| match l {
                Leaf::P(p) => {
                    let e = self.read_place(p);
                    !crate::opt::is_stable_read(&self.b, e)
                        && crate::opt::nondeterministic(&self.b, e)
                }
                Leaf::V(..) => false,
            });
            if unstable {
                self.err(
                    "E0488",
                    "a `match` on a random value cannot be used here",
                    self.span_of(e),
                )
                .with_note("each arm would draw its own value")
                .with_help("store the value in a `let` first");
            }
        }
        Some((si, leaves, temps))
    }

    /// `match` on an enum with payloads, used as a value.
    pub(crate) fn enum_match_val(
        &mut self,
        scrutinee: AstExpr,
        arms: &[MatchExprArm],
        expected: Option<Type>,
        span: Span,
        agg: bool,
    ) -> Val {
        let Some((si, leaves, temps)) = self.value_scrutinee(scrutinee) else {
            return Val::S(self.b.null(), Type::ERROR);
        };
        if let Some(a) = arms.iter().find(|a| self.calls_sub(a.value)) {
            self.conditional_sub_call(self.span_of(a.value));
        }
        let tag = self.leaf_read(&leaves[0]);
        let nv = self.structs[si].variants.len();
        let mut covered = vec![false; nv];
        let mut branches: Vec<(ExprId, Vec<Stmt>, Val)> = Vec::new();
        let mut default = None;
        let m = self.mark();
        let mut ty: Option<Type> = None;
        for (ai, arm) in arms.iter().enumerate() {
            let pats = if arm.wildcard {
                Vec::new()
            } else {
                match self.arm_patterns(si, &arm.patterns, arm.span) {
                    Some(p) => p,
                    None => {
                        // Its value is still checked.
                        self.push_scope();
                        self.arm_val(arm.value, expected.or(ty), agg);
                        self.pop_scope();
                        self.take_since(&m);
                        continue;
                    }
                }
            };
            if !arm.wildcard && pats.iter().all(|p| covered[p.vi]) {
                self.warn(
                    "W0104",
                    "unreachable match arm: this case is matched above",
                    arm.span,
                );
                continue;
            }
            for p in &pats {
                covered[p.vi] = true;
            }
            self.push_scope();
            if let Some(p) = pats.first() {
                self.bind_reads(si, p, &leaves);
            }
            let v = self.arm_val(arm.value, expected.or(ty), agg);
            let vt = v.ty();
            self.pop_scope();
            let stmts = self.take_since(&m);
            ty = Some(match ty {
                None => vt,
                Some(t) => self.unify(t, vt, self.span_of(arm.value)),
            });
            if arm.wildcard {
                if ai + 1 != arms.len() {
                    self.warn("W0104", "unreachable match arms after `_`", arm.span);
                }
                default = Some((stmts, v));
                break;
            }
            let c = self.tag_test(tag, si, &pats);
            branches.push((c, stmts, v));
        }
        for t in temps {
            self.touch_local(t);
        }
        let default = match default {
            Some(d) => d,
            None => {
                let missing = self.unmatched(si, &covered);
                if missing.is_empty() && !branches.is_empty() {
                    let (_, stmts, v) = branches.pop().expect("not empty");
                    (stmts, v)
                } else {
                    let d = self.err("E0489", "a `match` used as a value needs a `_` arm", span);
                    if !missing.is_empty() {
                        d.help.push(format!(
                            "add {} for {}, or `_ => value` as the last arm",
                            if missing.len() == 1 { "an arm" } else { "arms" },
                            missing
                                .iter()
                                .map(|c| format!("`{c}`"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                    return Val::S(self.b.null(), Type::ERROR);
                }
            }
        };
        let ty = ty.unwrap_or(Type::ERROR);
        if branches.is_empty() {
            let (stmts, v) = default;
            self.restore(stmts);
            return v;
        }
        self.branch_val(m, branches, default, ty)
    }

    // ------------------------------------------------------------ if let

    /// `if let Enum::Variant { .. } = cond { then } else ...`.
    pub(crate) fn enum_if_let(
        &mut self,
        pat: AstExpr,
        cond: AstExpr,
        then: &Block,
        els: Option<&Else>,
    ) {
        let checked = self.agg(cond, None).and_then(|(t, l)| {
            let si = self.enum_of_type(t)?;
            Some((si, l))
        });
        let Some((si, leaves)) = checked else {
            self.if_let_unchecked(pat, then, els);
            return;
        };
        let Some(p) = self.enum_pattern(si, pat) else {
            self.if_let_unchecked(pat, then, els);
            return;
        };
        if !self.enum_leaves_ok(si, &leaves, self.span_of(cond)) {
            self.if_let_unchecked(pat, then, els);
            return;
        }
        let (leaves, temps) = self.stable_leaves(leaves, true);
        let tag = self.leaf_read(&leaves[0]);
        let tv = self.structs[si].variants[p.vi].tag;
        let n = self.b.num(tv);
        let c = self.b.compare(tag, "Eq", n);
        self.note_cond_here(c);
        let arms = [self.sub_calls.len(), 0];
        let then = self.arm_block(si, Some(&p), &leaves, then);
        let mut ends = [self.sub_reads.len(), 0];
        let mut arms = arms;
        arms[1] = self.sub_calls.len();
        let els = els.map(|e| self.else_block(e));
        ends[1] = self.sub_reads.len();
        let k = if els.is_some() { 2 } else { 1 };
        self.skip_other_arms(&arms[..k], &ends[..k]);
        for t in temps {
            self.touch_local(t);
        }
        self.emit(Stmt::If {
            cond: c,
            then,
            elifs: Vec::new(),
            els,
            src: Src::NONE,
        });
    }

    fn else_block(&mut self, e: &Else) -> Vec<Stmt> {
        match e {
            Else::Block(b) => self.sub_block(b),
            Else::If(s) => {
                self.blocks.push(Vec::new());
                self.push_scope();
                self.stmt(s);
                self.pop_scope();
                self.blocks.pop().unwrap_or_default()
            }
        }
    }

    /// The blocks of an `if let` that could not be checked, lowered for
    /// their own mistakes; nothing is emitted.
    fn if_let_unchecked(&mut self, pat: AstExpr, then: &Block, els: Option<&Else>) {
        let mut names = Vec::new();
        let mut es = Vec::new();
        scan::expr_tree(self.ast, pat, &mut es);
        for e in es {
            if let ExprKind::Name(id) = self.ast.expr(e).kind {
                names.push(id);
            }
        }
        self.push_scope();
        let null = self.b.null();
        for id in names {
            self.bind_at(id, Binding::Value(null, Type::ERROR), false);
        }
        self.sub_block(then);
        self.pop_scope();
        if let Some(e) = els {
            self.else_block(e);
        }
    }

    /// `if let Enum::Variant { .. } = cond { then } else { els }` used as
    /// a value.
    #[allow(clippy::too_many_arguments)] // the match's parts, and whether its arms are structs
    pub(crate) fn enum_if_let_val(
        &mut self,
        pat: AstExpr,
        cond: AstExpr,
        then: AstExpr,
        els: AstExpr,
        expected: Option<Type>,
        span: Span,
        agg: bool,
    ) -> Val {
        if self.calls_sub(then) || self.calls_sub(els) {
            self.conditional_sub_call(span);
        }
        let Some((si, leaves, temps)) = self.value_scrutinee(cond) else {
            self.arm_val(then, expected, agg);
            self.arm_val(els, expected, agg);
            return Val::S(self.b.null(), Type::ERROR);
        };
        let Some(p) = self.enum_pattern(si, pat) else {
            return Val::S(self.b.null(), Type::ERROR);
        };
        let tag = self.leaf_read(&leaves[0]);
        let tv = self.structs[si].variants[p.vi].tag;
        let n = self.b.num(tv);
        let c = self.b.compare(tag, "Eq", n);
        let m = self.mark();
        self.push_scope();
        self.bind_reads(si, &p, &leaves);
        let t = self.arm_val(then, expected, agg);
        let tt = t.ty();
        self.pop_scope();
        let then_stmts = self.take_since(&m);
        let f = self.arm_val(els, expected.or(Some(tt)), agg);
        let ft = f.ty();
        let else_stmts = self.take_since(&m);
        for t in temps {
            self.touch_local(t);
        }
        let ty = self.unify(tt, ft, self.span_of(els));
        self.branch_val(m, vec![(c, then_stmts, t)], (else_stmts, f), ty)
    }
}

/// Whether lowering a field's value failed (an error was reported and it
/// has no leaves, or an error type).
fn v_failed(ls: &[Leaf], ty: Type) -> bool {
    ls.is_empty() || ty.is_error()
}
