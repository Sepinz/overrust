//! The decompiler: Workshop IR back to OverRust source.
//!
//! Workshop text is read by [`overrust_workshop::parse_workshop`], turned
//! into an OverRust syntax tree here, and printed by the shared printer.
//! Each Workshop action becomes one statement, so the program compiles
//! back to the same actions (`Skip` counts stay right). The exception is
//! OverPy's `switch` (a computed `Skip` in `If(True)`), written as a
//! `match` when its shape is exact (see `switch`). Readable forms are
//! used where they compile to exactly the same thing: `x += 1` for
//! `Modify Global Variable(x, Add, 1)`, `a.push(v)`, infix operators,
//! `if`/`while`/`for`, `format!` for `Custom String`, `Hero::Ana`.
//!
//! Variables keep their slots (`#[index(n)]`) and are typed `Any`: the
//! Workshop is untyped, so the decompiler does not guess. Names that clash
//! with keywords, catalog functions or each other get a `_` suffix.
//!
//! Not representable, so reported and left out: disabled actions, action
//! comments, and disabled conditions (dropped by the parser).

use overrust_catalog::{BaseTy, Catalog, EnumId, Func, Tags, Ty, catalog};
use overrust_syntax::ast as a;
use overrust_syntax::print::{Printer, Source};
use overrust_syntax::{Diagnostic, Diagnostics, Interner, Span, Sym};
use overrust_workshop::emit::{EmitOptions, emit_expr};
use overrust_workshop::ir::*;
use overrust_workshop::{Reader, Special, parse_workshop_in};
use std::collections::HashSet;

mod switch;

/// Decompiled source and what could not be carried over.
pub struct Decompiled {
    pub source: String,
    pub diags: Diagnostics,
}

/// Parses Workshop text and decompiles it.
pub fn decompile_workshop(text: &str) -> Decompiled {
    decompile_workshop_in(text, &[])
}

/// Parses Workshop text written in English or in one of `readers`'
/// languages (whichever it shows) and decompiles it. The source is the
/// same whatever the language the text was written in.
pub fn decompile_workshop_in(text: &str, readers: &[&Reader]) -> Decompiled {
    let mut diags = Diagnostics::new();
    let (prog, _) = parse_workshop_in(text, 0, readers, &mut diags);
    if diags.has_errors() {
        return Decompiled {
            source: String::new(),
            diags,
        };
    }
    let d = decompile(&prog);
    diags.extend(d.diags);
    Decompiled {
        source: d.source,
        diags,
    }
}

/// Decompiles a program.
pub fn decompile(prog: &Program) -> Decompiled {
    let mut d = Decomp {
        prog,
        cat: catalog(),
        sp: Special::get(),
        ast: a::Ast::default(),
        int: Interner::new(),
        diags: Diagnostics::new(),
        globals: Vec::new(),
        players: Vec::new(),
        subs: Vec::new(),
        used: HashSet::new(),
        player_ctx: false,
        in_sub: false,
        loops: 0,
        g_used: HashSet::new(),
        p_used: HashSet::new(),
    };
    d.names();
    d.ast.items = d.items();
    d.add_casts();
    let settings = prog.settings.clone().unwrap_or_default();
    let src = Source {
        text: &settings,
        base: 0,
    };
    let source = Printer::new(&d.ast, &d.int, Some(src)).file(&d.ast.items);
    Decompiled {
        source,
        diags: d.diags,
    }
}

/// Longest Workshop variable name.
const MAX_NAME: usize = 32;

/// Expression spans while type checking: expression `k` gets
/// `CAST_BASE + k`, so a diagnostic names the expression it is about.
const CAST_BASE: u32 = 0x4000_0000;

/// Rounds of type checking: each round casts the outermost mismatches.
const CAST_ROUNDS: usize = 16;

struct Decomp<'p> {
    prog: &'p Program,
    cat: &'static Catalog,
    sp: &'static Special,
    ast: a::Ast,
    int: Interner,
    diags: Diagnostics,
    globals: Vec<Sym>,
    players: Vec<Sym>,
    subs: Vec<Sym>,
    /// Names taken by items and reserved words.
    used: HashSet<String>,
    /// In a rule with an event player (bare player variables).
    player_ctx: bool,
    in_sub: bool,
    /// Enclosing Workshop loops (for `break` and `continue`).
    loops: u32,
    /// Variable slots the program reads or writes.
    g_used: HashSet<usize>,
    p_used: HashSet<usize>,
}

const D: Span = Span::DUMMY;

impl Decomp<'_> {
    // ---------------------------------------------------------------- names

    fn names(&mut self) {
        let reserved = reserved_names(self.cat, self.sp);
        self.used = reserved;
        let slots = |names: &[Option<String>], max: usize| names.len().max(max);
        let s_max = self.referenced_slots();
        let g_max = self.g_used.iter().max().map_or(0, |m| m + 1);
        let p_max = self.p_used.iter().max().map_or(0, |m| m + 1);
        let globals = self.prog.global_names.clone();
        let players = self.prog.player_names.clone();
        let subs = self.prog.subroutine_names.clone();
        self.globals = (0..slots(&globals, g_max))
            .map(|i| {
                let n = globals.get(i).cloned().flatten();
                self.fresh(n.as_deref(), &format!("g{i}"))
            })
            .collect();
        self.players = (0..slots(&players, p_max))
            .map(|i| {
                let n = players.get(i).cloned().flatten();
                self.fresh(n.as_deref(), &format!("p{i}"))
            })
            .collect();
        self.subs = (0..slots(&subs, s_max))
            .map(|i| {
                let n = subs.get(i).cloned().flatten();
                self.fresh(n.as_deref(), &format!("sub{i}"))
            })
            .collect();
    }

    /// Records the variable slots in use; returns one past the highest
    /// subroutine referenced.
    fn referenced_slots(&mut self) -> usize {
        let mut s = 0;
        for e in &self.prog.exprs {
            match e {
                Expr::Global(v) | Expr::VarRef(VarScope::Global, v) => {
                    self.g_used.insert(v.0 as usize);
                }
                Expr::Player(_, v) | Expr::VarRef(VarScope::Player, v) => {
                    self.p_used.insert(v.0 as usize);
                }
                Expr::SubRef(x) => s = s.max(x.0 as usize + 1),
                _ => {}
            }
        }
        let (g, p) = (&mut self.g_used, &mut self.p_used);
        for r in &self.prog.rules {
            if let EventHeader::Subroutine(x) = r.event {
                s = s.max(x.0 as usize + 1);
            }
            for_each_for(&r.actions, &mut |player, var| {
                if player.is_some() {
                    p.insert(var.0 as usize);
                } else {
                    g.insert(var.0 as usize);
                }
            });
        }
        s
    }

    /// A name not yet used: `want` if possible, with `_` added on a clash.
    fn fresh(&mut self, want: Option<&str>, fallback: &str) -> Sym {
        let base = match want {
            Some(w) if is_ident(w) => w.to_string(),
            _ => fallback.to_string(),
        };
        let mut n = base.clone();
        let mut k = 1;
        while self.used.contains(&n) {
            let suffix = if k == 1 {
                "_".to_string()
            } else {
                format!("_{k}")
            };
            let keep = MAX_NAME.saturating_sub(suffix.len()).min(base.len());
            n = format!("{}{suffix}", &base[..keep]);
            k += 1;
        }
        self.used.insert(n.clone());
        self.int.intern(&n)
    }

    fn ident(&mut self, s: &str) -> a::Ident {
        a::Ident {
            sym: self.int.intern(s),
            span: D,
        }
    }

    fn sym_ident(sym: Sym) -> a::Ident {
        a::Ident { sym, span: D }
    }

    // ---------------------------------------------------------------- items

    fn items(&mut self) -> Vec<a::Item> {
        let mut items = Vec::new();
        if let Some(s) = &self.prog.settings {
            items.push(item(
                a::ItemKind::Settings {
                    raw: Span::new(0, s.len() as u32),
                },
                Vec::new(),
            ));
        }
        for i in 0..self.globals.len() {
            if self.prog.global_names.get(i).is_some_and(Option::is_some)
                || self.g_used.contains(&i)
            {
                let decl = self.var_decl(self.globals[i]);
                let attrs = vec![self.index_attr(i)];
                items.push(item(a::ItemKind::Global(decl), attrs));
            }
        }
        for i in 0..self.players.len() {
            if self.prog.player_names.get(i).is_some_and(Option::is_some)
                || self.p_used.contains(&i)
            {
                let decl = self.var_decl(self.players[i]);
                let attrs = vec![self.index_attr(i)];
                items.push(item(a::ItemKind::Player(decl), attrs));
            }
        }
        let mut defined = vec![false; self.subs.len()];
        for r in &self.prog.rules {
            let it = match r.event {
                EventHeader::Subroutine(s) => {
                    if defined[s.0 as usize]
                        && r.disabled
                        && let Some(each) = self.cat.event_by_ident("ongoing_each_player")
                    {
                        // A disabled rule never runs, so its event does not
                        // matter: keep its code in a disabled player rule
                        // (which may read the event player, as the
                        // subroutine could).
                        self.warn(format!(
                            "a second, disabled rule of subroutine `{}` is kept as a disabled `each_player` rule",
                            self.int.resolve(self.subs[s.0 as usize])
                        ));
                        let mut kept = r.clone();
                        kept.event = EventHeader::Player {
                            event: each,
                            team: "All".into(),
                            player: "All".into(),
                        };
                        let it = self.rule(&kept);
                        items.push(it);
                        continue;
                    }
                    if defined[s.0 as usize] {
                        self.warn(format!(
                            "subroutine `{}` has more than one rule; only the first is kept",
                            self.int.resolve(self.subs[s.0 as usize])
                        ));
                        continue;
                    }
                    defined[s.0 as usize] = true;
                    self.subroutine(r, s)
                }
                _ => self.rule(r),
            };
            items.push(it);
        }
        // Subroutines that are declared but have no rule.
        for (i, done) in defined.iter().enumerate() {
            if !done {
                let name = Self::sym_ident(self.subs[i]);
                let body = block(Vec::new());
                let attrs = vec![self.attr("subroutine", Vec::new())];
                items.push(item(
                    a::ItemKind::Fn(a::FnDecl {
                        name,
                        generics: Vec::new(),
                        params: Vec::new(),
                        ret: None,
                        body,
                        required: false,
                    }),
                    attrs,
                ));
            }
        }
        items
    }

    fn var_decl(&mut self, sym: Sym) -> a::VarDecl {
        let any = self.ident("Any");
        a::VarDecl {
            name: Self::sym_ident(sym),
            ty: Some(a::Type {
                kind: a::TypeKind::Named(any),
                span: D,
            }),
            init: None,
        }
    }

    fn index_attr(&mut self, i: usize) -> a::Attr {
        let n = self.ast.alloc(a::ExprKind::Num(i as f64), D);
        self.attr(
            "index",
            vec![a::Arg {
                name: None,
                value: n,
            }],
        )
    }

    fn attr(&mut self, name: &str, args: Vec<a::Arg>) -> a::Attr {
        a::Attr {
            name: self.ident(name),
            args,
            span: D,
            each: Vec::new(),
        }
    }

    fn subroutine(&mut self, r: &Rule, s: SubIdx) -> a::Item {
        if !r.conditions.is_empty() {
            self.warn(format!(
                "subroutine rule `{}` has conditions, which OverRust subroutines cannot have; they are dropped",
                r.name
            ));
        }
        self.player_ctx = false;
        self.in_sub = true;
        let body = self.block(&r.actions);
        self.in_sub = false;
        let mut attrs = vec![self.attr("subroutine", Vec::new())];
        if r.disabled {
            attrs.push(self.attr("disabled", Vec::new()));
        }
        item(
            a::ItemKind::Fn(a::FnDecl {
                name: Self::sym_ident(self.subs[s.0 as usize]),
                generics: Vec::new(),
                params: Vec::new(),
                ret: None,
                body,
                required: false,
            }),
            attrs,
        )
    }

    fn rule(&mut self, r: &Rule) -> a::Item {
        let event = match &r.event {
            EventHeader::Global(e) => {
                self.player_ctx = false;
                let ev = self.cat.event(*e);
                (ev.ident != "ongoing_global").then(|| a::EventSpec {
                    name: self.ident(ev.ident),
                    args: Vec::new(),
                    span: D,
                })
            }
            EventHeader::Player {
                event,
                team,
                player,
            } => {
                self.player_ctx = true;
                let ev = self.cat.event(*event);
                let mut args = Vec::new();
                if &**team != "All" {
                    let v = self.event_filter(team, &["EventTeam"]);
                    let name = Some(self.ident("team"));
                    args.push(a::Arg { name, value: v });
                }
                if &**player != "All" {
                    let v = self.event_filter(player, &["PlayerSlot", "Hero"]);
                    let name = Some(self.ident("player"));
                    args.push(a::Arg { name, value: v });
                }
                Some(a::EventSpec {
                    name: self.ident(ev.ident),
                    args,
                    span: D,
                })
            }
            EventHeader::Subroutine(_) => unreachable!("handled by `subroutine`"),
        };
        let mut cond: Option<a::ExprId> = None;
        for &c in &r.conditions {
            let mut e = self.expr(c, Some(Ty::BOOL));
            if matches!(
                self.ast.expr(e).kind,
                a::ExprKind::Binary {
                    op: a::BinOp::And | a::BinOp::Or,
                    ..
                }
            ) {
                e = self.ast.alloc(a::ExprKind::Paren(e), D);
            }
            cond = Some(match cond {
                None => e,
                Some(prev) => self.ast.alloc(
                    a::ExprKind::Binary {
                        op: a::BinOp::And,
                        lhs: prev,
                        rhs: e,
                    },
                    D,
                ),
            });
        }
        let body = self.block(&r.actions);
        let attrs = if r.disabled {
            vec![self.attr("disabled", Vec::new())]
        } else {
            Vec::new()
        };
        // OverRust refuses names the Workshop cannot hold (E0326): a longer
        // one is cut, and kept whole in the rule's documentation.
        let (name, doc) = if r.name.chars().count() > crate::lower::MAX_RULE_NAME_LEN {
            self.warn(format!(
                "rule name cut to {} characters: `{}`",
                crate::lower::MAX_RULE_NAME_LEN,
                r.name
            ));
            let cut: String = r
                .name
                .chars()
                .take(crate::lower::MAX_RULE_NAME_LEN)
                .collect();
            (cut, Some(format!("Full name: {}", r.name)))
        } else {
            (r.name.clone(), None)
        };
        let mut it = item(
            a::ItemKind::Rule(a::RuleDecl {
                name: Some((name, D)),
                event,
                cond,
                body,
            }),
            attrs,
        );
        it.doc = doc;
        it
    }

    /// An event filter as written in Workshop text (`Team 1`, `Slot 3`,
    /// `Ana`), as the matching variant name.
    fn event_filter(&mut self, raw: &str, enums: &[&str]) -> a::ExprId {
        for en in enums {
            let Some(eid) = self.cat.enum_by_name(en) else {
                continue;
            };
            if let Some(v) = self.cat.enum_(eid).variant_by_wname(raw) {
                let ident = self.cat.enum_(eid).variants[v as usize].ident;
                return if *en == "Hero" {
                    let segs = vec![self.ident("Hero"), self.ident(ident)];
                    self.ast.alloc(a::ExprKind::Path(segs), D)
                } else {
                    let id = self.ident(ident);
                    self.ast.alloc(a::ExprKind::Name(id), D)
                };
            }
        }
        self.warn(format!("unknown event filter `{raw}`; using `All`"));
        let id = self.ident("All");
        self.ast.alloc(a::ExprKind::Name(id), D)
    }

    // ----------------------------------------------------------- statements

    fn block(&mut self, stmts: &[Stmt]) -> a::Block {
        let mut out = Vec::with_capacity(stmts.len());
        for s in stmts {
            if let Some(s) = self.stmt(s) {
                out.push(s);
            }
        }
        block(out)
    }

    fn stmt(&mut self, s: &Stmt) -> Option<a::Stmt> {
        let kind = match s {
            Stmt::Action {
                id,
                args,
                disabled,
                comment,
                ..
            } => {
                let kind = self.action(*id, args);
                return Some(a::Stmt {
                    kind,
                    span: D,
                    doc: comment.as_ref().map(|c| c.to_string()),
                    disabled: *disabled,
                });
            }
            s if self.switch_block(s).is_some() => {
                let sw = self.switch_block(s).expect("checked above");
                self.match_stmt(sw)
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                let mut tail: Option<a::Else> = els.as_ref().map(|b| a::Else::Block(self.block(b)));
                for (c, b) in elifs.iter().rev() {
                    let cond = self.expr(*c, Some(Ty::BOOL));
                    let then = self.block(b);
                    let s = a::Stmt {
                        kind: a::StmtKind::If {
                            cond,
                            then,
                            els: tail.take(),
                            bind: None,
                            pat: None,
                        },
                        span: D,
                        doc: None,
                        disabled: false,
                    };
                    tail = Some(a::Else::If(Box::new(s)));
                }
                let cond = self.expr(*cond, Some(Ty::BOOL));
                let then = self.block(then);
                a::StmtKind::If {
                    cond,
                    then,
                    els: tail,
                    bind: None,
                    pat: None,
                }
            }
            Stmt::While { cond, body, .. } => {
                let cond = self.expr(*cond, Some(Ty::BOOL));
                self.loops += 1;
                let body = self.block(body);
                self.loops -= 1;
                a::StmtKind::While { cond, body }
            }
            Stmt::For {
                player,
                var,
                start,
                stop,
                step,
                body,
                ..
            } => {
                let (bind, name) = match player {
                    None => (a::ForBind::Global, self.globals[var.0 as usize]),
                    Some(p) => {
                        let p = self.expr(*p, Some(Ty::PLAYER));
                        (a::ForBind::Player(p), self.players[var.0 as usize])
                    }
                };
                let lo = self.expr(*start, Some(Ty::NUMBER));
                let hi = self.expr(*stop, Some(Ty::NUMBER));
                let iter = self.ast.alloc(
                    a::ExprKind::Range {
                        lo,
                        hi,
                        inclusive: false,
                    },
                    D,
                );
                let step = (!matches!(self.prog.expr(*step), Expr::Num(n) if *n == 1.0))
                    .then(|| self.expr(*step, Some(Ty::NUMBER)));
                self.loops += 1;
                let body = self.block(body);
                self.loops -= 1;
                a::StmtKind::For {
                    var: Self::sym_ident(name),
                    bind,
                    iter,
                    step,
                    body,
                }
            }
        };
        Some(a::Stmt {
            kind,
            span: D,
            doc: None,
            disabled: false,
        })
    }

    fn action(&mut self, id: overrust_catalog::ActionId, args: &[ExprId]) -> a::StmtKind {
        let sp = self.sp;
        if let Some(k) = self.assignment(id, args) {
            return k;
        }
        if id == sp.call_subroutine
            && let Expr::SubRef(s) = self.prog.expr(args[0])
        {
            let callee = self.ast.alloc(
                a::ExprKind::Name(Self::sym_ident(self.subs[s.0 as usize])),
                D,
            );
            let call = self.ast.alloc(
                a::ExprKind::Call {
                    callee,
                    args: Vec::new(),
                },
                D,
            );
            return a::StmtKind::Expr(call);
        }
        if self.loops > 0 && id == sp.r#break {
            return a::StmtKind::Break;
        }
        if self.loops > 0 && id == sp.r#continue {
            return a::StmtKind::Continue;
        }
        if id == sp.abort && !self.in_sub {
            return a::StmtKind::Return(None);
        }
        let f = self.cat.action(id);
        let call = self.call(f, args);
        a::StmtKind::Expr(call)
    }

    /// `Set`/`Modify` variable actions as assignments, where the sugar
    /// compiles to the same action.
    fn assignment(
        &mut self,
        id: overrust_catalog::ActionId,
        args: &[ExprId],
    ) -> Option<a::StmtKind> {
        let sp = self.sp;
        let (player, rest, set, indexed) = match id {
            x if x == sp.set_global_var => (None, args, true, false),
            x if x == sp.set_global_var_at_index => (None, args, true, true),
            x if x == sp.modify_global_var => (None, args, false, false),
            x if x == sp.modify_global_var_at_index => (None, args, false, true),
            x if x == sp.set_player_var => (Some(args[0]), &args[1..], true, false),
            x if x == sp.set_player_var_at_index => (Some(args[0]), &args[1..], true, true),
            x if x == sp.modify_player_var => (Some(args[0]), &args[1..], false, false),
            x if x == sp.modify_player_var_at_index => (Some(args[0]), &args[1..], false, true),
            _ => return None,
        };
        let Expr::VarRef(_, var) = *self.prog.expr(rest[0]) else {
            return None;
        };
        let (index, rest) = if indexed {
            (Some(rest[1]), &rest[2..])
        } else {
            (None, &rest[1..])
        };
        let (op, value) = if set {
            (None, rest[0])
        } else {
            let Expr::Literal(e, v) = *self.prog.expr(rest[0]) else {
                return None;
            };
            if e != sp.operation {
                return None;
            }
            (Some(self.cat.enum_(e).variants[v as usize].ident), rest[1])
        };
        let assign = match op {
            None => Some(a::AssignOp::Set),
            Some("Add") => Some(a::AssignOp::Add),
            Some("Subtract") => Some(a::AssignOp::Sub),
            Some("Multiply") => Some(a::AssignOp::Mul),
            Some("Divide") => Some(a::AssignOp::Div),
            Some("Modulo") => Some(a::AssignOp::Mod),
            Some("RaiseToPower") => Some(a::AssignOp::Pow),
            _ => None,
        };
        let method = match op {
            Some("AppendToArray") => Some("push"),
            Some("RemoveFromArrayByValue") => Some("remove"),
            Some("RemoveFromArrayByIndex") => Some("remove_at"),
            _ => None,
        };
        let place = self.place(player, var);
        if let Some(op) = assign {
            let target = match index {
                Some(i) => {
                    let index = self.expr(i, Some(Ty::NUMBER));
                    self.ast.alloc(a::ExprKind::Index { base: place, index }, D)
                }
                None => place,
            };
            let string = op == a::AssignOp::Add && self.may_be_string(value);
            let value = self.expr(value, None);
            if string {
                self.cast_any(value);
            }
            return Some(a::StmtKind::Assign { op, target, value });
        }
        // Array methods work on whole variables only.
        let method = method.filter(|_| index.is_none())?;
        let v = self.expr(value, None);
        let m = self.ident(method);
        let call = self.ast.alloc(
            a::ExprKind::MethodCall {
                recv: place,
                method: m,
                args: vec![a::Arg {
                    name: None,
                    value: v,
                }],
            },
            D,
        );
        Some(a::StmtKind::Expr(call))
    }

    /// A variable as an expression: `x`, or `p.x` for a player variable.
    fn place(&mut self, player: Option<ExprId>, var: VarIdx) -> a::ExprId {
        match player {
            None => {
                let n = Self::sym_ident(self.globals[var.0 as usize]);
                self.ast.alloc(a::ExprKind::Name(n), D)
            }
            Some(p) => self.player_var(p, var),
        }
    }

    fn player_var(&mut self, p: ExprId, var: VarIdx) -> a::ExprId {
        let field = Self::sym_ident(self.players[var.0 as usize]);
        if self.player_ctx && self.is_event_player(p) {
            return self.ast.alloc(a::ExprKind::Name(field), D);
        }
        let base = self.expr(p, Some(Ty::PLAYER));
        self.ast.alloc(a::ExprKind::Field { base, field }, D)
    }

    fn is_event_player(&self, p: ExprId) -> bool {
        matches!(self.prog.expr(p), Expr::Value(v, a) if *v == self.sp.event_player && a.is_empty())
    }

    // ---------------------------------------------------------- expressions

    /// A call of a catalog function, leaving out trailing default arguments.
    fn call(&mut self, f: &'static Func, args: &[ExprId]) -> a::ExprId {
        let callee_ident = self.ident(f.ident);
        let callee = self.ast.alloc(a::ExprKind::Name(callee_ident), D);
        let mut keep = args.len();
        if !f.tags.has(Tags::VARIADIC) || args.len() <= f.params.len() {
            while keep > 0 {
                let Some(p) = f.params.get(keep - 1) else {
                    break;
                };
                let is_default = p.default.is_some_and(|d| {
                    emit_expr(self.prog, args[keep - 1], EmitOptions::default()) == d
                });
                if !is_default {
                    break;
                }
                keep -= 1;
            }
        }
        let mut out = Vec::with_capacity(keep);
        for (i, &x) in args[..keep].iter().enumerate() {
            let p = f.params.get(i).or(f.params.last());
            let ty = p.map(|p| p.ty);
            let value = if p.is_some_and(|p| p.ty.base == BaseTy::Var) {
                self.var_name(x)
            } else {
                self.expr(x, ty)
            };
            out.push(a::Arg { name: None, value });
        }
        self.ast.alloc(a::ExprKind::Call { callee, args: out }, D)
    }

    /// A bare variable or subroutine name (`Var` parameter).
    fn var_name(&mut self, x: ExprId) -> a::ExprId {
        let sym = match *self.prog.expr(x) {
            Expr::VarRef(VarScope::Global, v) => self.globals[v.0 as usize],
            Expr::VarRef(VarScope::Player, v) => self.players[v.0 as usize],
            Expr::SubRef(s) => self.subs[s.0 as usize],
            _ => return self.expr(x, None),
        };
        self.ast.alloc(a::ExprKind::Name(Self::sym_ident(sym)), D)
    }

    fn expr(&mut self, id: ExprId, ty: Option<Ty>) -> a::ExprId {
        let kind = match self.prog.expr(id).clone() {
            Expr::Num(n) => a::ExprKind::Num(n),
            Expr::Text(t) => a::ExprKind::Str(self.int.intern(&t)),
            Expr::Global(v) => a::ExprKind::Name(Self::sym_ident(self.globals[v.0 as usize])),
            Expr::Player(p, v) => return self.player_var(p, v),
            Expr::VarRef(..) | Expr::SubRef(_) => return self.var_name(id),
            Expr::Literal(e, v) => return self.literal(e, v, ty),
            Expr::Value(v, args) => return self.value(v, &args),
        };
        self.ast.alloc(kind, D)
    }

    /// A constant: bare (`IgnoreCondition`) where its enum is expected,
    /// else a path (`Operation::Add`).
    fn literal(&mut self, e: EnumId, v: u16, ty: Option<Ty>) -> a::ExprId {
        let en = self.cat.enum_(e);
        let vi = en.variants[v as usize].ident;
        let expected = ty.is_some_and(|t| t.base == BaseTy::Literal(e) && t.depth == 0);
        if expected && !self.used.contains(vi) {
            let id = self.ident(vi);
            return self.ast.alloc(a::ExprKind::Name(id), D);
        }
        let segs = vec![self.ident(en.name), self.ident(vi)];
        self.ast.alloc(a::ExprKind::Path(segs), D)
    }

    fn value(&mut self, v: overrust_catalog::ValueId, args: &[ExprId]) -> a::ExprId {
        let sp = self.sp;
        let bin = |x: overrust_catalog::ValueId| -> Option<a::BinOp> {
            Some(match x {
                x if x == sp.add => a::BinOp::Add,
                x if x == sp.subtract => a::BinOp::Sub,
                x if x == sp.multiply => a::BinOp::Mul,
                x if x == sp.divide => a::BinOp::Div,
                x if x == sp.modulo => a::BinOp::Mod,
                x if x == sp.raise_to_power => a::BinOp::Pow,
                x if x == sp.and => a::BinOp::And,
                x if x == sp.or => a::BinOp::Or,
                _ => return None,
            })
        };
        if let Some(op) = bin(v)
            && args.len() == 2
        {
            let want = matches!(op, a::BinOp::And | a::BinOp::Or).then_some(Ty::BOOL);
            let lhs = self.expr(args[0], want);
            let rhs = self.expr(args[1], want);
            // OverRust's `+` joins strings, the Workshop's `Add` does not
            // (`Null + "a"` is 0): a string operand is written `as Any`.
            if op == a::BinOp::Add {
                for (&x, t) in args.iter().zip([lhs, rhs]) {
                    if self.may_be_string(x) {
                        self.cast_any(t);
                    }
                }
            }
            return self.ast.alloc(a::ExprKind::Binary { op, lhs, rhs }, D);
        }
        if v == sp.compare
            && args.len() == 3
            && let Expr::Literal(e, o) = *self.prog.expr(args[1])
            && e == sp.operator
        {
            let op = match self.cat.enum_(e).variants[o as usize].ident {
                "Eq" => a::BinOp::Eq,
                "Ne" => a::BinOp::Ne,
                "Lt" => a::BinOp::Lt,
                "Le" => a::BinOp::Le,
                "Gt" => a::BinOp::Gt,
                _ => a::BinOp::Ge,
            };
            let lhs = self.expr(args[0], None);
            let rhs = self.expr(args[2], None);
            return self.ast.alloc(a::ExprKind::Binary { op, lhs, rhs }, D);
        }
        if v == sp.not && args.len() == 1 {
            let x = self.expr(args[0], Some(Ty::BOOL));
            return self.ast.alloc(
                a::ExprKind::Unary {
                    op: a::UnOp::Not,
                    expr: x,
                },
                D,
            );
        }
        if v == sp.value_in_array && args.len() == 2 {
            let base = self.expr(args[0], None);
            let index = self.expr(args[1], Some(Ty::NUMBER));
            return self.ast.alloc(a::ExprKind::Index { base, index }, D);
        }
        if v == sp.if_then_else && args.len() == 3 {
            let cond = self.expr(args[0], Some(Ty::BOOL));
            let then = self.expr(args[1], None);
            let els = self.expr(args[2], None);
            return self.ast.alloc(
                a::ExprKind::If {
                    cond,
                    then,
                    els,
                    bind: None,
                    pat: None,
                },
                D,
            );
        }
        if v == sp.array {
            let elems = args.iter().map(|&x| self.expr(x, None)).collect();
            return self.ast.alloc(a::ExprKind::Array(elems), D);
        }
        if v == sp.empty_array {
            return self.ast.alloc(a::ExprKind::Array(Vec::new()), D);
        }
        if v == sp.r#true || v == sp.r#false {
            return self.ast.alloc(a::ExprKind::Bool(v == sp.r#true), D);
        }
        if v == sp.null {
            return self.ast.alloc(a::ExprKind::Null, D);
        }
        if v == sp.custom_string
            && let Some(e) = self.custom_string(args)
        {
            return e;
        }
        // `Hero(Ana)` is `Hero::Ana`.
        let wraps = [sp.hero, sp.color, sp.button, sp.team, sp.map, sp.game_mode];
        if wraps.contains(&v)
            && args.len() == 1
            && let Expr::Literal(e, x) = *self.prog.expr(args[0])
        {
            let en = self.cat.enum_(e);
            let segs = vec![
                self.ident(en.name),
                self.ident(en.variants[x as usize].ident),
            ];
            return self.ast.alloc(a::ExprKind::Path(segs), D);
        }
        let f = self.cat.value(v);
        self.call(f, args)
    }

    /// `Custom String("{0} of {1}", a, b)` as `format!("{} of {}", a, b)`,
    /// or a plain string literal when it has no arguments.
    fn custom_string(&mut self, args: &[ExprId]) -> Option<a::ExprId> {
        let Expr::Text(t) = self.prog.expr(*args.first()?) else {
            return None;
        };
        let t = t.to_string();
        // The pieces: text, and references to arguments 0 to 2.
        let mut fmt = String::new();
        let mut order: Vec<usize> = Vec::new();
        let mut chars = t.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '{' {
                let mut look = chars.clone();
                if let (Some(d @ '0'..='2'), Some('}')) = (look.next(), look.next()) {
                    chars.next();
                    chars.next();
                    order.push((d as u8 - b'0') as usize);
                    fmt.push_str("{}");
                    continue;
                }
            }
            match c {
                '{' => fmt.push_str("{{"),
                '}' => fmt.push_str("}}"),
                c => fmt.push(c),
            }
        }
        if order.is_empty() {
            // Arguments the text never shows have no effect.
            return Some(self.ast.alloc(a::ExprKind::Str(self.int.intern(&t)), D));
        }
        // Each argument once and in order prints as `{}`; otherwise the
        // placeholders are numbered.
        let mut distinct: Vec<usize> = order.clone();
        distinct.sort_unstable();
        distinct.dedup();
        let in_order = order == distinct;
        if !in_order {
            fmt.clear();
            let mut it = order.iter();
            let mut chars = t.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '{' {
                    let mut look = chars.clone();
                    if let (Some('0'..='2'), Some('}')) = (look.next(), look.next()) {
                        chars.next();
                        chars.next();
                        let k = *it.next().expect("placeholder");
                        let pos = distinct.iter().position(|&d| d == k).expect("listed");
                        fmt.push_str(&format!("{{{pos}}}"));
                        continue;
                    }
                }
                match c {
                    '{' => fmt.push_str("{{"),
                    '}' => fmt.push_str("}}"),
                    c => fmt.push(c),
                }
            }
        }
        let mut margs = vec![a::Arg {
            name: None,
            value: self.ast.alloc(a::ExprKind::Str(self.int.intern(&fmt)), D),
        }];
        for k in distinct {
            let value = match args.get(k + 1) {
                Some(&x) => self.expr(x, None),
                None => self.ast.alloc(a::ExprKind::Null, D),
            };
            margs.push(a::Arg { name: None, value });
        }
        let name = self.ident("format");
        Some(self.ast.alloc(a::ExprKind::Macro { name, args: margs }, D))
    }

    // ---------------------------------------------------------------- types

    /// The Workshop is untyped; OverRust is not. Type checks the tree with
    /// the compiler's own lowering and writes `as Any` where a value is
    /// used as a type it does not have, until the program checks.
    fn add_casts(&mut self) {
        let n = self.ast.exprs.len() as u32;
        for k in 0..n {
            self.ast.exprs[k as usize].span = Span::new(CAST_BASE + k, CAST_BASE + k + 1);
        }
        let sm = overrust_syntax::SourceMap::new();
        for _ in 0..CAST_ROUNDS {
            let mut diags = Diagnostics::new();
            let _ = crate::lower::lower(&self.ast, &mut self.int, &sm, &mut diags);
            let mut targets: Vec<a::ExprId> = Vec::new();
            for d in diags
                .list
                .iter()
                .filter(|d| d.severity == overrust_syntax::Severity::Error)
            {
                let Some(k) = d.span.lo.checked_sub(CAST_BASE) else {
                    continue;
                };
                let Some(e) = self.ast.exprs.get(k as usize) else {
                    continue;
                };
                let id = a::ExprId(k);
                match (d.code, &e.kind) {
                    // An operator: its operands do not fit.
                    ("E0416" | "E0417" | "E0418", a::ExprKind::Binary { lhs, rhs, .. }) => {
                        targets.extend([*lhs, *rhs]);
                    }
                    ("E0480", a::ExprKind::Range { lo, hi, .. }) => targets.extend([*lo, *hi]),
                    // A player variable of a value that is not one player
                    // (the Workshop reads it from the first).
                    ("E0419", a::ExprKind::Field { base, .. }) => targets.push(*base),
                    ("E0327" | "E0401" | "E0402" | "E0405" | "E0415" | "E0419" | "E0451", _) => {
                        targets.push(id);
                    }
                    _ => {}
                }
            }
            let before = targets.len();
            targets.retain(|&t| !matches!(self.ast.expr(t).kind, a::ExprKind::Cast { .. }));
            targets.sort_unstable_by_key(|t| t.0);
            targets.dedup();
            if targets.is_empty() {
                if before > 0 {
                    self.warn("some values could not be given a type; the program may not compile");
                }
                break;
            }
            for t in targets {
                self.cast_any(t);
            }
        }
        for e in &mut self.ast.exprs {
            e.span = D;
        }
    }

    /// Whether OverRust would type `e` as a string.
    fn may_be_string(&self, e: ExprId) -> bool {
        match self.prog.expr(e) {
            Expr::Text(_) => true,
            Expr::Value(v, args) if *v == self.sp.if_then_else && args.len() == 3 => {
                self.may_be_string(args[1]) || self.may_be_string(args[2])
            }
            Expr::Value(v, _) => {
                let ret = self.cat.value(*v).ret;
                ret.base == BaseTy::String && ret.depth == 0
            }
            _ => false,
        }
    }

    /// Rewrites expression `t` in place as `(old) as Any`.
    fn cast_any(&mut self, t: a::ExprId) {
        let old = self.ast.expr(t).clone();
        let k = self.ast.exprs.len() as u32;
        let inner = self
            .ast
            .alloc(old.kind, Span::new(CAST_BASE + k, CAST_BASE + k + 1));
        let any = self.ident("Any");
        self.ast.exprs[t.0 as usize].kind = a::ExprKind::Cast {
            expr: inner,
            ty: a::Type {
                kind: a::TypeKind::Named(any),
                span: D,
            },
        };
    }

    fn warn(&mut self, msg: impl Into<String>) {
        self.diags.push(Diagnostic::warning("W0703", msg, D));
    }
}

fn item(kind: a::ItemKind, attrs: Vec<a::Attr>) -> a::Item {
    a::Item {
        kind,
        attrs,
        doc: None,
        is_pub: false,
        span: D,
    }
}

fn block(stmts: Vec<a::Stmt>) -> a::Block {
    a::Block { stmts, span: D }
}

fn is_ident(s: &str) -> bool {
    let mut b = s.bytes();
    b.next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && b.all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && s.len() <= MAX_NAME
        && s != "_"
}

/// Calls `f` for every `For` loop counter in `stmts`.
fn for_each_for(stmts: &[Stmt], f: &mut dyn FnMut(Option<ExprId>, VarIdx)) {
    for s in stmts {
        match s {
            Stmt::Action { .. } => {}
            Stmt::If {
                then, elifs, els, ..
            } => {
                for_each_for(then, f);
                for (_, b) in elifs {
                    for_each_for(b, f);
                }
                if let Some(b) = els {
                    for_each_for(b, f);
                }
            }
            Stmt::While { body, .. } => for_each_for(body, f),
            Stmt::For {
                player, var, body, ..
            } => {
                f(*player, *var);
                for_each_for(body, f);
            }
        }
    }
}

/// Names a variable cannot have: keywords, catalog functions (a variable
/// would hide them), and the constants of enums written bare.
fn reserved_names(cat: &Catalog, sp: &Special) -> HashSet<String> {
    let mut r: HashSet<String> = [
        "rule",
        "on",
        "when",
        "fn",
        "let",
        "const",
        "global",
        "player",
        "enum",
        "if",
        "else",
        "while",
        "for",
        "in",
        "loop",
        "break",
        "continue",
        "return",
        "true",
        "false",
        "null",
        "mod",
        "use",
        "pub",
        "settings",
        "match",
        "as",
        "mut",
        "struct",
        "self",
        "step",
        "Any",
        "format",
        "element_count",
        "index",
        "subroutine",
        "disabled",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for f in cat.actions.iter().chain(cat.values.iter()) {
        r.insert(f.ident.to_string());
    }
    for e in [
        sp.hero_enum,
        sp.color_enum,
        sp.button_enum,
        sp.team_enum,
        sp.map_enum,
        sp.game_mode_enum,
    ] {
        for v in &cat.enum_(e).variants {
            r.insert(v.ident.to_string());
        }
    }
    for e in &cat.enums {
        r.insert(e.name.to_string());
    }
    r
}
