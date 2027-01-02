//! The semantic index: what each name in the source refers to.
//!
//! Lowering resolves every name anyway (locals, variables, constants,
//! functions, catalog actions and values, enum variants, events); when an
//! index is requested it also records each resolution here, with the
//! declaration and the type the checker found. The language server reads
//! it for hover, go-to-definition, references and highlights, so what the
//! editor shows is what the compiler decided, not a second resolver's
//! guess.

use crate::lower::call::Callee;
use crate::lower::{Binding, ItemRef, Lowerer};
use crate::types::Type;
use overrust_catalog::EnumId;
use overrust_catalog::{ActionId, Func, Ty, ValueId};
use overrust_syntax::DiagExt;
use overrust_syntax::Span;
use overrust_syntax::ast::Ident;
use overrust_syntax::ast::ItemKind;
use overrust_syntax::intern::FxHashMap;

/// What a name is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    Action,
    Value,
    Global,
    Player,
    Const,
    Enum,
    Variant,
    Function,
    Subroutine,
    Struct,
    Trait,
    Local,
    Param,
    Event,
}

/// One resolved name.
#[derive(Clone, Debug, PartialEq)]
pub struct Ref {
    pub span: Span,
    /// Where it is declared, for names declared in the source.
    pub decl: Option<Span>,
    pub kind: RefKind,
    /// Code shown on hover: a signature or a typed declaration.
    pub detail: String,
    /// Documentation: the item's doc comment, or the Workshop name.
    pub doc: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Index {
    pub refs: Vec<Ref>,
    /// Whether the local declared at an offset is a parameter.
    params: FxHashMap<u32, bool>,
}

impl Index {
    /// Sorts the references and drops duplicates (inlined functions are
    /// lowered once per call).
    pub fn finish(&mut self) {
        self.refs
            .sort_by_key(|r| (r.span.lo, std::cmp::Reverse(r.span.hi)));
        self.refs.dedup_by(|a, b| a.span == b.span);
    }

    /// The innermost reference at global offset `pos`.
    pub fn at(&self, pos: u32) -> Option<&Ref> {
        self.refs
            .iter()
            .filter(|r| r.span.lo <= pos && pos <= r.span.hi)
            .min_by_key(|r| r.span.hi - r.span.lo)
    }

    /// Every reference to the declaration at `decl`, the declaration
    /// included.
    pub fn uses(&self, decl: Span) -> impl Iterator<Item = &Ref> {
        self.refs.iter().filter(move |r| r.decl == Some(decl))
    }
}

/// Signature of a catalog function in OverRust terms.
pub fn catalog_signature(f: &Func, ty: impl Fn(Type) -> String) -> String {
    let ps: Vec<String> = f
        .params
        .iter()
        .map(|p| {
            let t = ty(Type::from_catalog(p.ty));
            match p.default {
                Some(d) => format!("{}: {t} = {d}", p.name),
                None => format!("{}: {t}", p.name),
            }
        })
        .collect();
    let ret = if f.ret == Ty::VOID {
        String::new()
    } else {
        format!(" -> {}", ty(Type::from_catalog(f.ret)))
    };
    format!("fn {}({}){ret}", f.ident, ps.join(", "))
}

impl Lowerer<'_> {
    fn push_ref(&mut self, r: Ref) {
        if let Some(ix) = self.index.as_mut() {
            ix.refs.push(r);
        }
    }

    fn indexing(&self) -> bool {
        self.index.is_some()
    }

    /// A catalog action or value named at `span`.
    pub(crate) fn note_catalog(
        &mut self,
        span: Span,
        action: Option<ActionId>,
        value: Option<ValueId>,
    ) {
        if !self.indexing() {
            return;
        }
        let (f, kind) = match (action, value) {
            (Some(a), _) => (self.cat.action(a), RefKind::Action),
            (None, Some(v)) => (self.cat.value(v), RefKind::Value),
            _ => return,
        };
        let detail = catalog_signature(f, |t| self.ty_str(t));
        let doc = Some(format!("Workshop: `{}`", f.wname));
        self.push_ref(Ref {
            span,
            decl: None,
            kind,
            detail,
            doc,
        });
    }

    /// E0551 where the item named at `span` may be one of two packages'.
    fn check_clash(&mut self, span: Span) {
        let n = self.sm.snippet(span);
        let Some((a, b)) = (self.int.get(n)).and_then(|s| self.ast.packages.clash(s, span)) else {
            return;
        };
        let said = |d: &overrust_syntax::Diagnostic| d.code == "E0551" && d.span == span;
        if self.diags.list.iter().any(said) {
            return;
        }
        let msg = format!("`{n}` may be `{a}::{n}` or `{b}::{n}`");
        let note = format!("`use {a}::*` and `use {b}::*` both bring in a `{n}`");
        let help = format!("name the one you mean: `use {a}::{n};`, or `use {b}::{n};`");
        self.err("E0551", msg, span).with_note(note).with_help(help);
    }

    /// A declared item named at `span`.
    pub(crate) fn note_item(&mut self, span: Span, item: ItemRef) {
        self.check_clash(span);
        if !self.indexing() {
            return;
        }
        let (kind, decl, detail, doc) = match item {
            ItemRef::Global(i) | ItemRef::Player(i) => {
                let global = matches!(item, ItemRef::Global(_));
                let v = if global {
                    &self.globals[i as usize]
                } else {
                    &self.players[i as usize]
                };
                let (name, ty, decl, slot) = (v.name, v.ty, v.span, v.idx.0);
                let kw = if global { "global" } else { "player" };
                let detail = format!("{kw} {}: {}", self.name(name), self.ty_str(ty));
                let kind = if global {
                    RefKind::Global
                } else {
                    RefKind::Player
                };
                let doc = self.doc_of(decl).map_or(format!("variable {slot}"), |d| {
                    format!("{d}\n\nvariable {slot}")
                });
                (kind, decl, detail, Some(doc))
            }
            ItemRef::Const(c) => {
                let Some((decl, detail)) = self.const_detail(c) else {
                    return;
                };
                (RefKind::Const, decl, detail, self.doc_of(decl))
            }
            ItemRef::Enum(e) => {
                let ue = &self.enums[e as usize];
                let name = ue.name;
                let vs: Vec<String> = ue
                    .variants
                    .iter()
                    .map(|(s, v)| format!("{} = {v}", self.name(*s)))
                    .collect();
                let decl = self.item_name_span(name).unwrap_or(span);
                let detail = format!("enum {} {{ {} }}", self.name(name), vs.join(", "));
                (RefKind::Enum, decl, detail, self.doc_of(decl))
            }
            ItemRef::Fn(f) => {
                let info = &self.fns[f as usize];
                let sub = info.sub.is_some();
                let it = self.fn_item(f as usize);
                let ItemKind::Fn(d) = &it.kind else {
                    return;
                };
                let ps: Vec<String> = d
                    .params
                    .iter()
                    .map(|p| match &p.ty {
                        Some(t) => {
                            format!("{}: {}", self.name(p.name.sym), self.sm.snippet(t.span))
                        }
                        None => self.name(p.name.sym).to_string(),
                    })
                    .collect();
                let ret = d
                    .ret
                    .as_ref()
                    .map(|t| format!(" -> {}", self.sm.snippet(t.span)))
                    .unwrap_or_default();
                let attr = if sub { "#[subroutine]\n" } else { "" };
                let gens = if d.generics.is_empty() {
                    String::new()
                } else {
                    let gs: Vec<String> = d
                        .generics
                        .iter()
                        .map(|g| {
                            let bs: Vec<&str> = g.bounds.iter().map(|b| self.name(b.sym)).collect();
                            if bs.is_empty() {
                                self.name(g.name.sym).to_string()
                            } else {
                                format!("{}: {}", self.name(g.name.sym), bs.join(" + "))
                            }
                        })
                        .collect();
                    format!("<{}>", gs.join(", "))
                };
                let detail = format!(
                    "{attr}fn {}{gens}({}){ret}",
                    self.name(d.name.sym),
                    ps.join(", ")
                );
                let kind = if sub {
                    RefKind::Subroutine
                } else {
                    RefKind::Function
                };
                (kind, d.name.span, detail, it.doc.clone())
            }
            ItemRef::Struct(k) => {
                let sd = &self.structs[k as usize];
                let item = &self.ast.items[sd.item];
                let fs: Vec<String> = sd
                    .fields
                    .iter()
                    .map(|f| format!("{}: {}", self.name(f.name), self.ty_str(f.ty)))
                    .collect();
                let detail = format!("struct {} {{ {} }}", self.name(sd.name), fs.join(", "));
                (RefKind::Struct, sd.span, detail, item.doc.clone())
            }
            ItemRef::Trait(t) => {
                let td = &self.traits[t as usize];
                let item = &self.ast.items[td.item];
                let ItemKind::Trait { name, items } = &item.kind else {
                    return;
                };
                let sigs: Vec<String> = items
                    .iter()
                    .filter_map(|m| match &m.kind {
                        ItemKind::Fn(f) => Some(format!("fn {}", self.name(f.name.sym))),
                        _ => None,
                    })
                    .collect();
                let detail = format!("trait {} {{ {} }}", self.name(td.name), sigs.join("; "));
                (RefKind::Trait, name.span, detail, item.doc.clone())
            }
            ItemRef::StructVar(k) => {
                let v = &self.struct_vars[k as usize];
                let kw = if v.global { "global" } else { "player" };
                let (decl, global) = (v.span, v.global);
                let slots: Vec<String> = v.leaves.iter().map(|i| i.0.to_string()).collect();
                let detail = format!("{kw} {}: {}", self.name(v.name), self.ty_str(v.ty));
                let doc = self
                    .doc_of(decl)
                    .map_or(format!("variables {}", slots.join(", ")), |d| {
                        format!("{d}\n\nvariables {}", slots.join(", "))
                    });
                let kind = if global {
                    RefKind::Global
                } else {
                    RefKind::Player
                };
                (kind, decl, detail, Some(doc))
            }
        };
        self.push_ref(Ref {
            span,
            decl: Some(decl),
            kind,
            detail,
            doc,
        });
    }

    /// A local, parameter or loop variable named at `span`, declared at
    /// `decl` (the declaration itself when `span == decl`).
    pub(crate) fn note_local(
        &mut self,
        span: Span,
        name: &str,
        ty: Type,
        decl: Option<Span>,
        param: bool,
    ) {
        if !self.indexing() {
            return;
        }
        if decl == Some(span)
            && let Some(ix) = self.index.as_mut()
        {
            ix.params.insert(span.lo, param);
        }
        let kw = if param { "" } else { "let " };
        let detail = format!("{kw}{name}: {}", self.ty_str(ty));
        self.push_ref(Ref {
            span,
            decl,
            kind: if param {
                RefKind::Param
            } else {
                RefKind::Local
            },
            detail,
            doc: None,
        });
    }

    /// An enum variant named at `span`.
    pub(crate) fn note_variant(
        &mut self,
        span: Span,
        en: &str,
        var: &str,
        decl: Option<Span>,
        value: Option<f64>,
    ) {
        if !self.indexing() {
            return;
        }
        let detail = match value {
            Some(v) => format!("{en}::{var} = {v}"),
            None => format!("{en}::{var}"),
        };
        self.push_ref(Ref {
            span,
            decl,
            kind: RefKind::Variant,
            detail,
            doc: None,
        });
    }

    /// A rule's event named at `span`.
    pub(crate) fn note_event(&mut self, span: Span, ident: &str) {
        if !self.indexing() {
            return;
        }
        let Some(e) = self.cat.event_by_ident(ident) else {
            return;
        };
        let ev = self.cat.event(e);
        let detail = format!("event {}", ev.ident);
        self.push_ref(Ref {
            span,
            decl: None,
            kind: RefKind::Event,
            detail,
            doc: Some(format!("Workshop: `{}`", ev.wname)),
        });
    }

    /// A name bound in a scope.
    pub(crate) fn note_binding(&mut self, ident: Ident, b: Binding, decl: Option<Span>) {
        if !self.indexing() {
            return;
        }
        let param = decl
            .and_then(|d| self.index.as_ref()?.params.get(&d.lo).copied())
            .unwrap_or(false);
        let ty = self.binding_type(b);
        let n = self.name(ident.sym).to_string();
        self.note_local(ident.span, &n, ty, decl, param);
    }

    /// A catalog action or value chosen for a call.
    pub(crate) fn note_callee(&mut self, span: Span, c: Callee) {
        match c {
            Callee::Action(a) => self.note_catalog(span, Some(a), None),
            Callee::Value(v) => self.note_catalog(span, None, Some(v)),
        }
    }

    /// A variant of a catalog enum.
    pub(crate) fn note_catalog_variant(&mut self, span: Span, e: EnumId, v: u16) {
        if !self.indexing() {
            return;
        }
        let en = self.cat.enum_(e);
        let Some(var) = en.variants.get(usize::from(v)) else {
            return;
        };
        self.push_ref(Ref {
            span,
            decl: None,
            kind: RefKind::Variant,
            detail: format!("{}::{}", en.name, var.ident),
            doc: Some(format!("Workshop: `{}`", var.wname)),
        });
    }

    /// A named argument `name: value` of a user function, naming the
    /// parameter declared at `decl`.
    pub(crate) fn note_named_arg(&mut self, name: Ident, decl: Span) {
        if !self.indexing() {
            return;
        }
        let n = self.name(name.sym).to_string();
        self.push_ref(Ref {
            span: name.span,
            decl: Some(decl),
            kind: RefKind::Param,
            detail: format!("parameter {n}"),
            doc: None,
        });
    }

    /// Lowers every inlined function once more, on its own, for the index
    /// alone: a function is otherwise lowered only where it is called, so
    /// the names in one that nothing calls yet would be missing, and
    /// renaming a variable would leave them behind. The code and the
    /// diagnostics of this pass are thrown away; missing arguments read
    /// as their defaults or as errors, which only affects hover types.
    pub(crate) fn index_functions(&mut self) {
        let diags = self.diags.list.len();
        for fi in 0..self.fns.len() {
            if self.fns[fi].sub.is_some() {
                continue;
            }
            let name = self.fn_decl(fi).name.span;
            // A player context, so that bare player variables resolve as
            // they do in the player rules that call most functions.
            self.begin_body(crate::lower::Context::Player);
            let _ = self.user_call(fi, None, &[], name, true);
            let _ = self.end_body();
        }
        self.diags.list.truncate(diags);
    }

    fn doc_of(&self, name_span: Span) -> Option<String> {
        self.ast
            .items
            .iter()
            .find(|it| it.span.lo <= name_span.lo && name_span.hi <= it.span.hi)
            .and_then(|it| it.doc.clone())
    }

    fn item_name_span(&self, name: overrust_syntax::intern::Sym) -> Option<Span> {
        self.ast.items.iter().find_map(|it| match &it.kind {
            ItemKind::Enum { name: n, .. } if n.sym == name => Some(n.span),
            _ => None,
        })
    }

    /// Variant declaration span of a user enum.
    pub(crate) fn variant_span(
        &self,
        en: overrust_syntax::intern::Sym,
        var: overrust_syntax::intern::Sym,
    ) -> Option<Span> {
        self.ast.items.iter().find_map(|it| match &it.kind {
            ItemKind::Enum { name, variants } if name.sym == en => variants
                .iter()
                .find(|v| v.name.sym == var)
                .map(|v| v.name.span),
            _ => None,
        })
    }
}

/// Signature of a catalog function on its own (catalog types only).
pub fn catalog_detail(f: &Func) -> String {
    let cat = overrust_catalog::catalog();
    let names = |_: u16| String::from("enum");
    catalog_signature(f, |t| t.display(&names, cat).to_string())
}
