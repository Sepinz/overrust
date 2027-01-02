//! Packages (v0.7): names across packages, and dropping what a dependency
//! declares but the program never reaches.
//!
//! Inside a package, every file shares one namespace, as before. Another
//! package's items are reached by path (`kit::countdown`) or brought in by
//! `use`, and only its `pub` items can be. This pass runs between parsing
//! and lowering. It checks every path and `use`, records what each name
//! stands for in [`Packages`] (lowering looks items up through it), and
//! removes the dependency variables, subroutines and rules nothing
//! reaches, so a dependency costs only what the program uses.
//!
//! The program's own package (0) is never changed: a program without
//! dependencies compiles exactly as it did.

use overrust_syntax::ast::{
    Ast, Block, Else, ExprKind, ForBind, Ident, Item, ItemKind, Packages, Stmt, StmtKind, UseKind,
};
use overrust_syntax::{Diagnostic, Diagnostics, FxHashMap, Interner, Span, Sym};

/// What a package can see besides its own items: its dependencies by the
/// name it gives them, and the standard library.
pub struct Visible {
    /// Per package: dependency name to package index.
    pub deps: Vec<FxHashMap<String, u16>>,
}

/// The index of `name` (`std::math`) in `names`.
fn index_of(names: &[String], name: &str) -> Option<u16> {
    names.iter().position(|n| n == name).map(|i| i as u16)
}

/// Where a path's leading segments lead: the package and the rest.
enum Lead<'a> {
    Package(u16, &'a [Ident]),
    /// `std::nothing`: a standard module that does not exist.
    NoStd(Ident),
    /// Not a package path.
    None,
}

struct Pass<'a> {
    int: &'a Interner,
    names: &'a [String],
    vis: &'a Visible,
    /// Declared top-level names: (package, name) -> public.
    declared: FxHashMap<(u16, Sym), bool>,
    /// What each declared name is (`struct`), for messages.
    kinds: FxHashMap<(u16, Sym), &'static str>,
    /// The files each package names with `mod`.
    modules: Vec<(u16, Sym)>,
    pk: Packages,
    /// Which packages each package mentions (by `use` or a path).
    mentions: Vec<Vec<u16>>,
    diags: &'a mut Diagnostics,
}

impl Pass<'_> {
    fn name(&self, s: Sym) -> &str {
        self.int.resolve(s)
    }

    fn lead<'s>(&self, from: u16, segs: &'s [Ident]) -> Lead<'s> {
        let first = self.name(segs[0].sym);
        if first == "std" {
            let Some(module) = segs.get(1) else {
                return Lead::None;
            };
            let full = format!("std::{}", self.name(module.sym));
            return match index_of(self.names, &full) {
                Some(p) => Lead::Package(p, &segs[2..]),
                None => Lead::NoStd(*module),
            };
        }
        // A package's own item of that name wins: `Mode::A` stays an enum.
        if self.declared.contains_key(&(from, segs[0].sym)) {
            return Lead::None;
        }
        match self.vis.deps[usize::from(from)].get(first) {
            Some(&p) => Lead::Package(p, &segs[1..]),
            None => Lead::None,
        }
    }

    /// Whether `head` names a package the program has but `from` does not
    /// depend on, and nothing else `from` can see; reports it if so.
    fn foreign(&mut self, from: u16, head: Ident) -> bool {
        let n = self.name(head.sym).to_string();
        let Some(owner) = self.names.iter().position(|m| *m == n) else {
            return false;
        };
        let f = usize::from(from);
        // An item of `from`'s own of that name wins (`lead`), whether or
        // not `from` depends on a package of the name.
        let seen = self.declared.contains_key(&(from, head.sym))
            || self.pk.imports[f].contains_key(&head.sym)
            || self.pk.globs[f]
                .iter()
                .any(|g| self.declared.get(&(*g, head.sym)) == Some(&true));
        if seen {
            return false;
        }
        let user = if from == 0 {
            "the program".to_string()
        } else {
            format!("`{}`", self.names[f])
        };
        let needs: Vec<&str> = (0..self.names.len())
            .filter(|&q| self.vis.deps[q].contains_key(n.as_str()) && q != owner)
            .map(|q| {
                if q == 0 {
                    "the program"
                } else {
                    self.names[q].as_str()
                }
            })
            .collect();
        let mut d = Diagnostic::error("E0510", format!("no package named `{n}`"), head.span);
        if !needs.is_empty() {
            d.notes.push(format!(
                "{user} does not depend on `{n}`; {} does",
                needs.join(", ")
            ));
        }
        if from == 0 {
            d.help.push(format!("add it to `overrust.toml` to use it here: `overrust add <git url or path> --name {n}`"));
        }
        self.diags.push(d);
        true
    }

    fn mention(&mut self, from: u16, to: u16) {
        let m = &mut self.mentions[usize::from(from)];
        if !m.contains(&to) {
            m.push(to);
        }
    }

    fn no_std(&mut self, module: Ident) {
        let n = self.name(module.sym).to_string();
        let mut d = Diagnostic::error(
            "E0511",
            format!("the standard library has no module `{n}`"),
            module.span,
        );
        let mods: Vec<&str> = crate::stdlib::MODULES.iter().map(|(m, _)| *m).collect();
        if let Some(s) = overrust_syntax::diag::suggest(&n, mods.iter().copied()) {
            d.help.push(format!("did you mean `std::{s}`?"));
        } else {
            d.help.push(format!("the modules are {}", mods.join(", ")));
        }
        self.diags.push(d);
    }

    /// Checks that `id` names a public item of `p`, seen from `from`.
    fn check_item(&mut self, from: u16, p: u16, id: Ident) -> bool {
        let n = self.name(id.sym).to_string();
        let pkg = self.names[usize::from(p)].clone();
        match self.declared.get(&(p, id.sym)) {
            Some(true) => true,
            Some(false) if from == p => true,
            Some(false) => {
                self.diags.push(
                    Diagnostic::error("E0512", format!("`{n}` is private to `{pkg}`"), id.span)
                        .with_note(format!(
                            "only items marked `pub` can be used from outside `{pkg}`"
                        )),
                );
                false
            }
            None => {
                let cands: Vec<&str> = self
                    .declared
                    .iter()
                    .filter(|((q, _), public)| *q == p && **public)
                    .map(|((_, s), _)| self.int.resolve(*s))
                    .collect();
                let mut d =
                    Diagnostic::error("E0513", format!("`{pkg}` has no item `{n}`"), id.span);
                if let Some(s) = overrust_syntax::diag::suggest(&n, cands.iter().copied()) {
                    d.help.push(format!("did you mean `{pkg}::{s}`?"));
                }
                self.diags.push(d);
                false
            }
        }
    }

    fn import(&mut self, from: u16, alias: Ident, p: u16, name: Sym) {
        let imports = &mut self.pk.imports[usize::from(from)];
        if let Some(&prev) = imports.get(&alias.sym) {
            if prev != (p, name) {
                let n = self.int.resolve(alias.sym).to_string();
                self.diags.push(Diagnostic::error(
                    "E0514",
                    format!("`{n}` is imported twice"),
                    alias.span,
                ));
            }
            return;
        }
        if self.declared.contains_key(&(from, alias.sym)) {
            let n = self.int.resolve(alias.sym).to_string();
            self.diags.push(
                Diagnostic::error(
                    "E0514",
                    format!("`{n}` is imported and also defined in this package"),
                    alias.span,
                )
                .with_help(format!("import it under another name: `as other_{n}`")),
            );
            return;
        }
        imports.insert(alias.sym, (p, name));
    }

    fn use_item(&mut self, from: u16, it: &Item) {
        let ItemKind::Use(u) = &it.kind else {
            return;
        };
        let (p, rest) = match self.lead(from, &u.path) {
            Lead::Package(p, rest) => (p, rest),
            Lead::NoStd(m) => return self.no_std(m),
            Lead::None => {
                let n = self.name(u.path[0].sym).to_string();
                if let Some(what) = self.kinds.get(&(from, u.path[0].sym)).copied()
                    && self.vis.deps[usize::from(from)].contains_key(n.as_str())
                {
                    self.diags.push(
                        Diagnostic::error(
                            "E0510",
                            format!("`{n}` here is the {what} `{n}`, not the package `{n}`"),
                            u.path[0].span,
                        )
                        .with_note(format!(
                            "an item named as a package hides that package in paths (`{n}::...`) where the item is declared"
                        ))
                        .with_help(format!(
                            "rename the {what}, or give the package another name in `overrust.toml`"
                        )),
                    );
                    return;
                }
                let mut d =
                    Diagnostic::error("E0510", format!("no package named `{n}`"), u.path[0].span);
                if self.modules.contains(&(from, u.path[0].sym)) {
                    d.notes.push(format!(
                        "`{n}` is a file of this package (`mod {n};`), and its items are used by their names alone"
                    ));
                    d.help.push("remove this `use`".to_string());
                } else {
                    d.help.push(format!(
                        "add it to `overrust.toml` with `overrust add <git url or path> --name {n}`"
                    ));
                }
                self.diags.push(d);
                return;
            }
        };
        self.mention(from, p);
        match (&u.kind, rest) {
            // `use kit;`: the package's rules run; its items by path.
            (UseKind::Single { alias: None }, []) => {}
            (UseKind::Single { alias }, [name]) => {
                if self.check_item(from, p, *name) {
                    self.import(from, alias.unwrap_or(*name), p, name.sym);
                }
            }
            (UseKind::Group(names), []) => {
                for (name, alias) in names {
                    if self.check_item(from, p, *name) {
                        self.import(from, alias.unwrap_or(*name), p, name.sym);
                    }
                }
            }
            (UseKind::Glob, []) => self.pk.globs[usize::from(from)].push(p),
            (_, rest) => {
                let span = rest.first().map_or(it.span, |r| r.span);
                self.diags.push(
                    Diagnostic::error("E0515", "a package has no modules inside it", span)
                        .with_help("name the item right after the package: `use kit::name;`"),
                );
            }
        }
    }

    /// `kit::countdown` becomes `countdown` resolved in `kit`;
    /// `kit::Mode::A` becomes `Mode::A` with `Mode` resolved in `kit`.
    fn paths(&mut self, ast: &mut Ast) {
        for i in 0..ast.exprs.len() {
            let ExprKind::Path(segs) = &ast.exprs[i].kind else {
                continue;
            };
            let span = ast.exprs[i].span;
            let from = self.pk.of(span);
            let segs = segs.clone();
            let (p, rest) = match self.lead(from, &segs) {
                Lead::Package(p, rest) => (p, rest.to_vec()),
                Lead::NoStd(m) => {
                    self.no_std(m);
                    continue;
                }
                Lead::None => {
                    if self.foreign(from, segs[0]) {
                        ast.exprs[i].kind = ExprKind::Error;
                    }
                    continue;
                }
            };
            self.mention(from, p);
            let Some(&first) = rest.first() else {
                self.diags.push(
                    Diagnostic::error("E0515", "a path must name an item of the package", span)
                        .with_help("write `package::name`"),
                );
                continue;
            };
            if !self.check_item(from, p, first) {
                ast.exprs[i].kind = ExprKind::Error;
                continue;
            }
            self.pk.qualified.insert(first.span.lo, p);
            ast.exprs[i].kind = if rest.len() == 1 {
                ExprKind::Name(first)
            } else {
                ExprKind::Path(rest)
            };
        }
    }
}

/// Whether an item costs something in the game when it is kept: a
/// variable, a rule or a subroutine. Everything else is free (functions
/// are inlined, constants folded, types erased).
fn costly(it: &Item, subroutine: Sym) -> bool {
    match &it.kind {
        ItemKind::Global(_) | ItemKind::Player(_) | ItemKind::Rule(_) => true,
        ItemKind::Fn(_) => it.attr(subroutine).is_some(),
        _ => false,
    }
}

/// What an item [`declared_name`] names is, in a message's words.
fn item_kind(it: &Item) -> &'static str {
    match &it.kind {
        ItemKind::Global(_) => "global variable",
        ItemKind::Player(_) => "player variable",
        ItemKind::Const { .. } => "constant",
        ItemKind::Enum { .. } => "enum",
        ItemKind::Struct { .. } => "struct",
        ItemKind::Trait { .. } => "trait",
        _ => "function",
    }
}

fn declared_name(it: &Item) -> Option<Ident> {
    match &it.kind {
        ItemKind::Global(d) | ItemKind::Player(d) => Some(d.name),
        ItemKind::Const { name, .. }
        | ItemKind::Enum { name, .. }
        | ItemKind::Struct { name, .. }
        | ItemKind::Trait { name, .. } => Some(*name),
        ItemKind::Fn(f) => Some(f.name),
        _ => None,
    }
}

/// Identifiers a statement binds as a global loop counter (`for global i`):
/// a reference to that variable that is not an expression.
fn loop_globals(b: &Block, out: &mut Vec<Ident>) {
    for s in &b.stmts {
        loop_globals_stmt(s, out);
    }
}

fn loop_globals_stmt(s: &Stmt, out: &mut Vec<Ident>) {
    match &s.kind {
        StmtKind::For {
            var, bind, body, ..
        } => {
            if *bind == ForBind::Global {
                out.push(*var);
            }
            loop_globals(body, out);
        }
        StmtKind::If { then, els, .. } => {
            loop_globals(then, out);
            match els {
                Some(Else::Block(b)) => loop_globals(b, out),
                Some(Else::If(s)) => loop_globals_stmt(s, out),
                None => {}
            }
        }
        StmtKind::While { body, .. }
        | StmtKind::Loop { body }
        | StmtKind::LetElse { els: body, .. }
        | StmtKind::Block(body) => loop_globals(body, out),
        StmtKind::Match { arms, .. } => arms.iter().for_each(|a| loop_globals(&a.body, out)),
        _ => {}
    }
}

fn item_blocks(it: &Item) -> Vec<&Block> {
    match &it.kind {
        ItemKind::Fn(f) => vec![&f.body],
        ItemKind::Rule(r) => vec![&r.body],
        ItemKind::Impl { items, .. } => items.iter().flat_map(item_blocks).collect(),
        _ => Vec::new(),
    }
}

/// Resolves names across packages and drops what dependencies declare but
/// the program never reaches. `names[0]` is the program's own package.
/// Returns the packages the program uses (whose rules it keeps).
pub fn isolate(
    ast: &mut Ast,
    int: &mut Interner,
    names: &[String],
    vis: &Visible,
    diags: &mut Diagnostics,
) {
    let n = names.len();
    let pk = std::mem::take(&mut ast.packages);
    let mut declared = FxHashMap::default();
    let mut kinds = FxHashMap::default();
    for it in &ast.items {
        if let Some(id) = declared_name(it) {
            declared
                .entry((pk.of(it.span), id.sym))
                .or_insert(it.is_pub);
            kinds
                .entry((pk.of(it.span), id.sym))
                .or_insert(item_kind(it));
        }
    }
    let modules = (ast.items.iter())
        .filter_map(|it| match &it.kind {
            ItemKind::Mod { name } => Some((pk.of(it.span), name.sym)),
            _ => None,
        })
        .collect();
    let private = (declared.iter())
        .filter(|(_, public)| !**public)
        .map(|(k, _)| (*k, ()))
        .collect();
    let mut pass = Pass {
        int,
        names,
        vis,
        declared,
        kinds,
        modules,
        pk: Packages {
            names: names.to_vec(),
            deps: vis
                .deps
                .iter()
                .map(|d| d.keys().cloned().collect())
                .collect(),
            imports: vec![FxHashMap::default(); n],
            globs: vec![Vec::new(); n],
            private,
            ..pk
        },
        mentions: vec![Vec::new(); n],
        diags,
    };
    for it in &ast.items {
        let from = pass.pk.of(it.span);
        pass.use_item(from, it);
        if from != 0 {
            restrict(&mut pass, it);
        }
    }
    settle_globs(&mut pass);
    pass.paths(ast);
    let Pass {
        pk,
        mentions,
        declared,
        ..
    } = pass;
    ast.packages = pk;

    // Packages the program uses: its own, and every package one it uses
    // mentions. Their rules run.
    let mut used = vec![false; n];
    let mut stack = vec![0u16];
    while let Some(p) = stack.pop() {
        if std::mem::replace(&mut used[usize::from(p)], true) {
            continue;
        }
        stack.extend(mentions[usize::from(p)].iter().copied());
    }
    prune(ast, int, &used, &declared);
    name_for_workshop(ast, int, names);
}

/// Of two packages brought in by `use p::*` that have one name, neither is
/// meant without a word: a later version of either may be what brought the
/// name ([`Packages::clashes`]). Only the standard library gives way, so
/// what it gains changes no program. The program's own items and those it
/// imports by name win over both.
fn settle_globs(pass: &mut Pass) {
    let names = pass.names;
    let is_std = |p: u16| names[usize::from(p)].starts_with("std::");
    for from in 0..pass.pk.globs.len() {
        let globs = &mut pass.pk.globs[from];
        let mut seen = Vec::new();
        globs.retain(|p| {
            !seen.contains(p) && {
                seen.push(*p);
                true
            }
        });
        globs.sort_by_key(|p| is_std(*p));
        if globs.len() < 2 {
            continue;
        }
        let f = from as u16;
        let mut first: FxHashMap<Sym, u16> = FxHashMap::default();
        for &p in &pass.pk.globs[from] {
            let public = (pass.declared.iter()).filter(|((q, _), public)| *q == p && **public);
            for (&(_, sym), _) in public {
                if pass.declared.contains_key(&(f, sym)) || pass.pk.imports[from].contains_key(&sym)
                {
                    continue;
                }
                let q = *first.entry(sym).or_insert(p);
                if q != p && is_std(q) == is_std(p) {
                    pass.pk.clashes.entry((f, sym)).or_insert((q, p));
                }
            }
        }
    }
}

/// What a dependency may not declare: its own settings, or a pinned slot
/// that would collide with the program using it.
fn restrict(pass: &mut Pass, it: &Item) {
    let pkg = pass.names[usize::from(pass.pk.of(it.span))].clone();
    if matches!(it.kind, ItemKind::Settings { .. }) {
        pass.diags.push(
            Diagnostic::error(
                "E0516",
                format!("`{pkg}` has a `settings` block, which only a program may have"),
                it.span,
            )
            .with_note("lobby settings belong to the mode, not to a package it uses"),
        );
    }
    if let Some(a) = it
        .attrs
        .iter()
        .find(|a| pass.int.resolve(a.name.sym) == "index")
    {
        pass.diags.push(
            Diagnostic::error("E0517", format!("`{pkg}` pins a variable to a Workshop slot"), a.span)
                .with_help("only the program may use `#[index]`: a package's slots would collide with its users'"),
        );
    }
}

/// Keeps every item of the program's own package, the rules of packages it
/// uses, and what those reach; drops the other dependency variables,
/// rules and subroutines, and everything of a package it does not use.
fn prune(ast: &mut Ast, int: &mut Interner, used: &[bool], declared: &FxHashMap<(u16, Sym), bool>) {
    if ast.packages.names.len() <= 1 {
        return;
    }
    let subroutine = int.intern("subroutine");
    let pk = &ast.packages;
    // The item each top-level name is declared by.
    let mut by_name: FxHashMap<(u16, Sym), usize> = FxHashMap::default();
    for (i, it) in ast.items.iter().enumerate() {
        if let Some(id) = declared_name(it) {
            by_name.entry((pk.of(it.span), id.sym)).or_insert(i);
        }
    }
    // Items by span, to find the item an expression belongs to.
    let mut spans: Vec<(u32, u32, usize)> = ast
        .items
        .iter()
        .enumerate()
        .map(|(i, it)| (it.span.lo, it.span.hi, i))
        .collect();
    spans.sort_unstable();
    let owner = |s: Span| -> Option<usize> {
        let k = spans.partition_point(|x| x.0 <= s.lo).checked_sub(1)?;
        let (lo, hi, i) = spans[k];
        (s.lo >= lo && s.hi <= hi).then_some(i)
    };
    let mut refs: Vec<Vec<usize>> = vec![Vec::new(); ast.items.len()];
    let resolve = |id: Ident| -> Option<usize> {
        let (p, s) = pk.resolve(id.sym, id.span, |p, s| declared.contains_key(&(p, s)))?;
        by_name.get(&(p, s)).copied()
    };
    for e in &ast.exprs {
        let ids: Vec<Ident> = match &e.kind {
            ExprKind::Name(id) => vec![*id],
            ExprKind::Path(segs) => vec![segs[0]],
            ExprKind::Field { field, .. } => vec![*field],
            ExprKind::MethodCall { method, .. } => vec![*method],
            ExprKind::Struct { name, owner, .. } => vec![owner.unwrap_or(*name)],
            _ => continue,
        };
        let Some(from) = owner(e.span) else { continue };
        refs[from].extend(ids.into_iter().filter_map(resolve));
    }
    for (i, it) in ast.items.iter().enumerate() {
        let mut ids = Vec::new();
        for b in item_blocks(it) {
            loop_globals(b, &mut ids);
        }
        refs[i].extend(ids.into_iter().filter_map(resolve));
    }
    let mut keep = vec![false; ast.items.len()];
    let mut stack: Vec<usize> = ast
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| {
            let p = usize::from(pk.of(it.span));
            p == 0 || (used[p] && matches!(it.kind, ItemKind::Rule(_)))
        })
        .map(|(i, _)| i)
        .collect();
    // An `impl Trait for T` of a type the package does not declare
    // (`Number`, a std type, another package's) can be called by method
    // syntax without naming the package: kept, with its trait and the
    // functions they name, even when the package is not used. They are
    // visible, not shipped: what they name of variables, subroutines and
    // rules is kept only if the mode reaches it otherwise, as in
    // 1.0.0-rc.4 (round 9: a dependency used by nothing shipped them).
    let mut visible: Vec<usize> = Vec::new();
    for (i, it) in ast.items.iter().enumerate() {
        let p = pk.of(it.span);
        if let ItemKind::Impl {
            ty,
            trait_: Some(tr),
            ..
        } = &it.kind
            && p != 0
            && !used[usize::from(p)]
            && !by_name.contains_key(&(p, ty.sym))
        {
            // Only for a type the build can have: a built-in one (`Number`,
            // `Vector`), or one of a package the build uses, std modules
            // included. A type of an unused package or std module is not
            // kept, and an impl for it would not compile (round 10).
            let item = pk.resolve(ty.sym, ty.span, |q, s| by_name.contains_key(&(q, s)));
            let can_have = match item.and_then(|k| by_name.get(&k)) {
                Some(&t) => {
                    let q = usize::from(pk.of(ast.items[t].span));
                    q == 0 || used[q]
                }
                None => crate::types::builtin_type(int.resolve(ty.sym)).is_some(),
            };
            if !can_have {
                continue;
            }
            visible.push(i);
            visible.extend(resolve(*tr));
        }
    }
    while let Some(i) = stack.pop() {
        if std::mem::replace(&mut keep[i], true) {
            continue;
        }
        stack.extend(refs[i].iter().copied());
    }
    while let Some(i) = visible.pop() {
        if keep[i] || costly(&ast.items[i], subroutine) {
            continue;
        }
        keep[i] = true;
        visible.extend(refs[i].iter().copied());
    }
    // A package the build does not use keeps nothing, functions and
    // `impl`s included: nothing can name them, and decisions made over
    // every body (a method matched by its name) must not see them (N8: a
    // dependency only tests use changed how the mode compiles).
    let keep: Vec<bool> = (ast.items.iter().zip(&keep))
        .map(|(it, &k)| {
            let p = usize::from(pk.of(it.span));
            k || p == 0 || (used[p] && !costly(it, subroutine))
        })
        .collect();
    crate::untested::retain_items(ast, &keep);
}

/// Workshop names for what a dependency keeps: `kit_timer` for `timer` of
/// `kit`, `math_x` for `x` of `std::math`, unique against every other name
/// and within the Workshop's 32 characters.
fn name_for_workshop(ast: &mut Ast, int: &mut Interner, names: &[String]) {
    if names.len() <= 1 {
        return;
    }
    let subroutine = int.intern("subroutine");
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut wanted = Vec::new();
    for it in &ast.items {
        let p = ast.packages.of(it.span);
        let id = match &it.kind {
            ItemKind::Global(d) | ItemKind::Player(d) => d.name,
            ItemKind::Fn(f) if it.attr(subroutine).is_some() => f.name,
            _ => continue,
        };
        if p == 0 {
            taken.insert(int.resolve(id.sym).to_string());
        } else {
            wanted.push((p, id.sym));
        }
    }
    for (p, sym) in wanted {
        let pkg = names[usize::from(p)]
            .strip_prefix("std::")
            .unwrap_or(&names[usize::from(p)]);
        // Cut at a character: a name that is not ASCII is refused (E0302)
        // only after this.
        let mut base = format!("{pkg}_{}", int.resolve(sym));
        crate::names::cut(&mut base, crate::lower::MAX_NAME_LEN);
        let mut name = base.clone();
        let mut k = 2;
        while taken.contains(&name) {
            let suffix = format!("_{k}");
            let mut kept = base.clone();
            crate::names::cut(&mut kept, crate::lower::MAX_NAME_LEN - suffix.len());
            name = format!("{kept}{suffix}");
            k += 1;
        }
        taken.insert(name.clone());
        let s = int.intern(&name);
        ast.packages.workshop_names.insert((p, sym), s);
    }
}
