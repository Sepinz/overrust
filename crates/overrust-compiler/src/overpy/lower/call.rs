//! Calls: catalog functions by their OverPy names, macros, and the sugar
//! OverPy documents (`hudHeader`, `chase`, `async`, `raycast(...).x()`,
//! `.format`, lambdas, `createWorkshopSetting`, ...). Each sugar form was
//! observed with `bench/opy_eval.js`.

use super::*;
use crate::overpy::names::{Elem, FnName, Slot};

/// Substitutes names in a macro body.
fn subst_expr(e: &ast::Expr, map: &[(Box<str>, ast::Expr)]) -> ast::Expr {
    let k = match &e.k {
        E::Name(n) => {
            if let Some((_, v)) = map.iter().find(|(p, _)| p == n) {
                return v.clone();
            }
            E::Name(n.clone())
        }
        E::Num(_) | E::Error => return e.clone(),
        E::Str {
            prefix,
            text,
            fargs,
        } => E::Str {
            prefix: prefix.clone(),
            text: text.clone(),
            fargs: fargs.iter().map(|x| subst_expr(x, map)).collect(),
        },
        E::Member(o, n) => E::Member(Box::new(subst_expr(o, map)), n.clone()),
        E::Call(f, args) => E::Call(
            Box::new(subst_expr(f, map)),
            args.iter()
                .map(|a| ast::Arg {
                    name: a.name.clone(),
                    value: subst_expr(&a.value, map),
                })
                .collect(),
        ),
        E::Index(a, i) => E::Index(Box::new(subst_expr(a, map)), Box::new(subst_expr(i, map))),
        E::Unary(o, x) => E::Unary(o, Box::new(subst_expr(x, map))),
        E::Binary(o, l, r) => E::Binary(
            o,
            Box::new(subst_expr(l, map)),
            Box::new(subst_expr(r, map)),
        ),
        E::IfElse { cond, then, els } => E::IfElse {
            cond: Box::new(subst_expr(cond, map)),
            then: Box::new(subst_expr(then, map)),
            els: Box::new(subst_expr(els, map)),
        },
        E::List(xs) => E::List(xs.iter().map(|x| subst_expr(x, map)).collect()),
        E::Dict(xs) => E::Dict(
            xs.iter()
                .map(|(k, v)| (k.as_ref().map(|k| subst_expr(k, map)), subst_expr(v, map)))
                .collect(),
        ),
        E::Comp {
            elem,
            var,
            index,
            iter,
            cond,
        } => E::Comp {
            elem: Box::new(subst_expr(elem, map)),
            var: var.clone(),
            index: index.clone(),
            iter: Box::new(subst_expr(iter, map)),
            cond: cond.as_ref().map(|c| Box::new(subst_expr(c, map))),
        },
        E::Lambda(ps, body) => E::Lambda(ps.clone(), Box::new(subst_expr(body, map))),
        E::SettingType(n, xs) => {
            E::SettingType(n.clone(), xs.iter().map(|x| subst_expr(x, map)).collect())
        }
    };
    ast::Expr { k, span: e.span }
}

fn subst_stmts(b: &[ast::Stmt], map: &[(Box<str>, ast::Expr)]) -> Vec<ast::Stmt> {
    b.iter().map(|s| subst_stmt(s, map)).collect()
}

fn subst_stmt(s: &ast::Stmt, map: &[(Box<str>, ast::Expr)]) -> ast::Stmt {
    let e = |x: &ast::Expr| subst_expr(x, map);
    let k = match &s.k {
        S::Expr(x) => S::Expr(e(x)),
        S::Optimizations(on) => S::Optimizations(*on),
        S::Assign { target, op, value } => S::Assign {
            target: e(target),
            op,
            value: e(value),
        },
        S::If {
            cond,
            then,
            elifs,
            els,
        } => S::If {
            cond: e(cond),
            then: subst_stmts(then, map),
            elifs: elifs
                .iter()
                .map(|(c, b)| (e(c), subst_stmts(b, map)))
                .collect(),
            els: els.as_ref().map(|b| subst_stmts(b, map)),
        },
        S::While(c, b) => S::While(e(c), subst_stmts(b, map)),
        S::DoWhile(b, c) => S::DoWhile(subst_stmts(b, map), e(c)),
        S::For { var, iter, body } => S::For {
            var: e(var),
            iter: e(iter),
            body: subst_stmts(body, map),
        },
        S::Switch { value, cases } => S::Switch {
            value: e(value),
            cases: cases
                .iter()
                .map(|(v, b, sp)| (v.as_ref().map(e), subst_stmts(b, map), *sp))
                .collect(),
        },
        S::Goto(x) => S::Goto(e(x)),
        S::Del(x) => S::Del(e(x)),
        S::Annotation(n, v) => S::Annotation(n.clone(), v.as_ref().map(e)),
        other => other.clone(),
    };
    ast::Stmt { k, span: s.span }
}

const MAX_MACRO_DEPTH: u32 = 32;

/// A translated string (`_("...")`, `t"..."`) without `#!translations`:
/// OverPy refuses it (observed); or `_` given something other than one
/// string.
pub(super) const TRANSLATION: &str = "a translated string (`_(\"...\")`, `t\"...\"`) needs \
     `#!translations` listing the languages, and `_` takes one string literal";

impl Lower<'_> {
    pub(super) fn find_macro(
        &self,
        name: &str,
        member: bool,
        _hint: Option<&str>,
    ) -> Option<Macro> {
        self.macros
            .get(name)?
            .iter()
            .find(|m| m.receiver.is_some() == member)
            .cloned()
    }

    fn macro_map(
        &mut self,
        m: &Macro,
        recv: Option<&ast::Expr>,
        args: &[ast::Arg],
        span: Span,
    ) -> Option<Vec<(Box<str>, ast::Expr)>> {
        let params = m.params.clone().unwrap_or_default();
        let bound = self.bind_macro_args(m, &params, args, span)?;
        if self.depth >= MAX_MACRO_DEPTH {
            self.err(
                "E0951",
                "macros nested too deeply (does a macro use itself?)",
                m.span,
            );
            return None;
        }
        let mut map: Vec<(Box<str>, ast::Expr)> = params.into_iter().zip(bound).collect();
        if let Some(r) = recv {
            map.push(("self".into(), r.clone()));
        }
        Some(map)
    }

    /// The value of each parameter of `m`: positional arguments in order,
    /// then keyword arguments (`dealt=3`) by name, then the defaults.
    fn bind_macro_args(
        &mut self,
        m: &Macro,
        params: &[Box<str>],
        args: &[ast::Arg],
        span: Span,
    ) -> Option<Vec<ast::Expr>> {
        let mut bound: Vec<Option<ast::Expr>> = vec![None; params.len()];
        let mut next = 0;
        for a in args {
            let k = match &a.name {
                None => {
                    let k = next;
                    next += 1;
                    k
                }
                Some(n) => match params.iter().position(|p| p == n) {
                    Some(k) => k,
                    None => {
                        self.err(
                            "E0950",
                            format!("this macro has no parameter `{n}`"),
                            a.value.span,
                        );
                        return None;
                    }
                },
            };
            if k >= params.len() {
                self.err(
                    "E0950",
                    format!(
                        "this macro takes {} argument{}, but {} were given",
                        params.len(),
                        if params.len() == 1 { "" } else { "s" },
                        args.len()
                    ),
                    span,
                );
                return None;
            }
            if bound[k].replace(a.value.clone()).is_some() {
                self.err(
                    "E0950",
                    format!("the parameter `{}` is given twice", params[k]),
                    a.value.span,
                );
                return None;
            }
        }
        let mut out = Vec::with_capacity(params.len());
        for (k, v) in bound.into_iter().enumerate() {
            match v.or_else(|| m.defaults.get(k).cloned().flatten()) {
                Some(v) => out.push(v),
                None => {
                    self.err(
                        "E0950",
                        format!("this macro needs a value for its parameter `{}`", params[k]),
                        span,
                    );
                    return None;
                }
            }
        }
        Some(out)
    }

    /// E0954, or E0973 for a translated string.
    fn unknown_function(&mut self, n: &str, span: Span) {
        if n == "_" && self.translating {
            self.err(
                "E0973",
                "`_` of something other than a string literal (or a macro that is one) \
                 translates a value at run time, which OverRust does not do: it translates \
                 literal text when it compiles",
                span,
            );
            return;
        }
        if n == "_" {
            self.err("E0973", TRANSLATION, span);
            return;
        }
        self.err("E0954", format!("unknown function `{n}`"), span);
    }

    pub(super) fn expand_macro_expr(
        &mut self,
        m: &Macro,
        recv: Option<&ast::Expr>,
        args: &[ast::Arg],
        span: Span,
    ) -> Option<ExprId> {
        let Some(body) = m.body.value() else {
            self.err(
                "E0952",
                "this macro is a block of statements, not a value",
                span,
            );
            return Some(self.b.null());
        };
        let map = self.macro_map(m, recv, args, span)?;
        let e = subst_expr(body, &map);
        self.depth += 1;
        let r = self.expr(&e, Ty::ANY);
        self.depth -= 1;
        Some(r)
    }

    /// The expression a macro use stands for, if `e` is one (for
    /// assignment targets and constant arguments).
    pub(super) fn macro_target(&mut self, e: &ast::Expr) -> Option<ast::Expr> {
        let (m, recv, args) = match &e.k {
            E::Name(n) => (self.find_macro(n, false, None)?, None, &[][..]),
            E::Member(o, n) => (self.find_macro(n, true, None)?, Some(&**o), &[][..]),
            E::Call(f, args) => match &f.k {
                E::Name(n) => (self.find_macro(n, false, None)?, None, &args[..]),
                E::Member(o, n) => (self.find_macro(n, true, None)?, Some(&**o), &args[..]),
                _ => return None,
            },
            _ => return None,
        };
        let body = m.body.value()?;
        if m.params.as_ref().map_or(0, Vec::len) != args.len() {
            return None;
        }
        let map = self.macro_map(&m, recv, args, e.span)?;
        Some(subst_expr(body, &map))
    }

    // ----- statements -----

    pub(super) fn expr_stmt(&mut self, e: &ast::Expr, out: &mut Vec<Stmt>) {
        match &e.k {
            E::Call(callee, args) => self.call_stmt(callee, args, e.span, out),
            E::Name(n) => {
                if let Some(m) = self.find_macro(n, false, None) {
                    return self.macro_stmt(&m, None, &[], e.span, out);
                }
                if let Some(f) = self.action_named(n) {
                    let args = self.apply(&f, None, &[], e.span);
                    if let Elem::Action(a) = f.elem {
                        out.push(self.action(a, args));
                    }
                    return;
                }
                self.err("E0953", format!("`{n}` alone does nothing"), e.span);
            }
            _ => self.err("E0953", "this expression alone does nothing", e.span),
        }
    }

    fn action_named(&self, n: &str) -> Option<FnName> {
        self.n
            .free
            .get(n)?
            .iter()
            .find(|f| matches!(f.elem, Elem::Action(_)))
            .cloned()
    }

    fn macro_stmt(
        &mut self,
        m: &Macro,
        recv: Option<&ast::Expr>,
        args: &[ast::Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        let Some(map) = self.macro_map(m, recv, args, span) else {
            return;
        };
        self.depth += 1;
        match &m.body {
            MacroBody::Block(b) => {
                let mut leading = self.nested > 1;
                for s in subst_stmts(b, &map) {
                    match s.k {
                        // Observed: used in a block of a rule, not in the
                        // rule itself, a directive before the macro's first
                        // statement changes nothing there; after a `do` or
                        // `switch` it holds.
                        S::Optimizations(on) if leading => self.directive = Some(on),
                        _ => {
                            leading &= s.is_directive();
                            self.stmt(&s, out, false);
                        }
                    }
                }
            }
            MacroBody::Expr(x) => {
                let x = subst_expr(x, &map);
                self.expr_stmt(&x, out);
            }
        }
        self.depth -= 1;
    }

    fn call_stmt(
        &mut self,
        callee: &ast::Expr,
        args: &[ast::Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        match &callee.k {
            E::Name(n) => {
                if let Some(m) = self.find_macro(n, false, None) {
                    return self.macro_stmt(&m, None, args, span, out);
                }
                if let Some(&s) = self.subs.get(&**n) {
                    let r = self.b.add(Expr::SubRef(s));
                    let a = self.sp.call_subroutine;
                    out.push(self.action(a, vec![r]));
                    return;
                }
                if self.sugar_stmt(n, args, span, out) {
                    return;
                }
                if let Some(f) = self.action_named(n) {
                    let xs = self.apply(&f, None, args, span);
                    if let Elem::Action(a) = f.elem {
                        self.push_action(a, xs, span, out);
                    }
                    return;
                }
                if let Some(id) = internal(n, true) {
                    let xs = self.positional(id, args);
                    self.push_action(ActionId(id.0), xs, span, out);
                    return;
                }
                if self.n.free.contains_key(&**n) {
                    self.err(
                        "E0953",
                        format!("`{n}` is a value: its result is unused"),
                        span,
                    );
                } else {
                    self.unknown_function(n, callee.span);
                }
            }
            E::Member(obj, name) => {
                match &**name {
                    "append" | "remove" if args.len() == 1 => {
                        let v = self.expr(&args[0].value, Ty::ANY);
                        let op = if &**name == "append" {
                            "AppendToArray"
                        } else {
                            "RemoveFromArrayByValue"
                        };
                        return self.write(obj, Some(op), v, span, out);
                    }
                    _ => {}
                }
                if let Some(m) = self.find_macro(name, true, None) {
                    return self.macro_stmt(&m, Some(obj), args, span, out);
                }
                if let Some(f) = self.member_named(name, true) {
                    let xs = self.apply(&f, Some(obj), args, span);
                    if let Elem::Action(a) = f.elem {
                        self.push_action(a, xs, span, out);
                    }
                    return;
                }
                if let E::Name(m) = &obj.k
                    && let Some(f) = self.action_named(&format!("{m}.{name}"))
                {
                    let xs = self.apply(&f, None, args, span);
                    if let Elem::Action(a) = f.elem {
                        self.push_action(a, xs, span, out);
                    }
                    return;
                }
                if self.member_named(name, false).is_some() {
                    self.err(
                        "E0953",
                        format!("`.{name}()` is a value: its result is unused"),
                        span,
                    );
                } else {
                    self.err(
                        "E0954",
                        format!("unknown member function `{name}`"),
                        callee.span,
                    );
                }
            }
            _ => self.err("E0954", "this cannot be called", callee.span),
        }
    }

    fn member_named(&self, n: &str, action: bool) -> Option<FnName> {
        self.n
            .member
            .get(n)?
            .iter()
            .find(|f| matches!(f.elem, Elem::Action(_)) == action)
            .cloned()
    }

    fn var_args(&mut self, var: &ast::Expr, span: Span) -> Option<(bool, Vec<ExprId>)> {
        let (p, idx) = self.var_target(var, span)?;
        let vr = self.var_ref(p.is_some(), idx);
        Some(match p {
            Some(p) => (true, vec![p, vr]),
            None => (false, vec![vr]),
        })
    }

    /// Statement sugar. Returns false if `n` is not one.
    fn sugar_stmt(&mut self, n: &str, args: &[ast::Arg], span: Span, out: &mut Vec<Stmt>) -> bool {
        match n {
            "hudHeader" | "hudSubheader" | "hudSubtext" => {
                self.hud(n, args, span, out);
                true
            }
            "debug" => {
                self.debug_stmt(args, span, out);
                true
            }
            "createCasedProgressBarIwt" => {
                self.cased_bar(args, span, out);
                true
            }
            "chase" | "chaseAtRate" | "chaseOverTime" => {
                self.chase(n, args, span, out);
                true
            }
            "stopChasingVariable" | "stopChasing" => {
                let Some(a) = args.first() else {
                    self.err("E0955", "expected the variable to stop chasing", span);
                    return true;
                };
                if let Some((player, xs)) = self.var_args(&a.value, span) {
                    let id = if player {
                        self.act("stop_chasing_player_var")
                    } else {
                        self.act("stop_chasing_global_var")
                    };
                    out.push(self.action(id, xs));
                }
                true
            }
            "async" | "startRule" => {
                // `async(sub, …)` or `async(sub(), …)` (observed: the same).
                let target = args.first().map(|a| match &a.value.k {
                    E::Call(f, xs) if xs.is_empty() => &f.k,
                    k => k,
                });
                let sub = match target {
                    Some(E::Name(s)) if self.subs.contains_key(&**s) => self.subs[&**s],
                    _ => {
                        self.err("E0955", "`async` takes a subroutine", span);
                        return true;
                    }
                };
                let r = self.b.add(Expr::SubRef(sub));
                let sr = self.sp.start_rule;
                let pty = catalog().action(sr).params[1].ty;
                let behaviour = match args.get(1) {
                    Some(a) => self.expr(&a.value, pty),
                    None => self.lit("StartRuleBehavior", "RestartRule"),
                };
                out.push(self.action(sr, vec![r, behaviour]));
                true
            }
            "splitDictArray" if args.len() == 2 => {
                self.split_dict_array(&args[0].value, &args[1].value, span, out);
                true
            }
            "tabular" if (2..=3).contains(&args.len()) => {
                self.tabular(args, span, out);
                true
            }
            "__assignTo__" if args.len() == 2 => {
                let v = self.expr(&args[1].value, Ty::ANY);
                self.write(&args[0].value, None, v, span, out);
                true
            }
            _ => false,
        }
    }

    /// `splitDictArray({key: var, ...}, [{key: value, ...}, ...])`: each
    /// `var` gets the array of its key's values, null where a dictionary
    /// lacks the key.
    fn split_dict_array(
        &mut self,
        targets: &ast::Expr,
        rows: &ast::Expr,
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        let (E::Dict(targets), E::List(rows)) = (&targets.k, &rows.k) else {
            self.err(
                "E0955",
                "`splitDictArray` takes a dictionary of variables and a list of dictionaries",
                span,
            );
            return;
        };
        let key = |k: &Option<ast::Expr>| match k.as_ref().map(|k| &k.k) {
            Some(E::Name(n)) => Some(n.clone()),
            _ => None,
        };
        for (k, target) in targets {
            let Some(name) = key(k) else {
                self.err("E0955", "`splitDictArray` keys are names", span);
                return;
            };
            let mut xs = Vec::with_capacity(rows.len());
            for row in rows {
                let E::Dict(entries) = &row.k else {
                    self.err("E0955", "`splitDictArray` rows are dictionaries", row.span);
                    return;
                };
                let x = match entries.iter().find(|(k, _)| key(k).as_ref() == Some(&name)) {
                    Some((_, v)) => self.expr(v, Ty::ANY),
                    None => self.b.null(),
                };
                xs.push(x);
            }
            let arr = self.array_of(xs);
            self.write(target, None, arr, span, out);
        }
    }

    /// `tabular([a, b], [a0, b0, a1, b1, ...])`: the flat list read as rows,
    /// each variable getting its column.
    fn tabular(&mut self, args: &[ast::Arg], span: Span, out: &mut Vec<Stmt>) {
        let (E::List(targets), E::List(cells)) = (&args[0].value.k, &args[1].value.k) else {
            self.err(
                "E0955",
                "`tabular` takes a list of variables and a list of values",
                span,
            );
            return;
        };
        if targets.is_empty() || cells.len() % targets.len() != 0 {
            self.err(
                "E0955",
                format!(
                    "`tabular`: {} values do not make rows of {}",
                    cells.len(),
                    targets.len()
                ),
                span,
            );
            return;
        }
        if args.len() == 3 && !matches!(&args[2].value.k, E::Name(n) if &**n == "false") {
            self.warn(
                "W0906",
                "`tabular` compression is not supported yet: the columns are written as plain arrays (same values, more elements)",
                span,
            );
        }
        let n = targets.len();
        for (col, target) in targets.iter().enumerate() {
            let xs: Vec<ExprId> = cells
                .iter()
                .skip(col)
                .step_by(n)
                .map(|c| self.expr(c, Ty::ANY))
                .collect();
            let arr = self.array_of(xs);
            self.write(target, None, arr, span, out);
        }
    }

    fn array_of(&mut self, xs: Vec<ExprId>) -> ExprId {
        if xs.is_empty() {
            let v = self.sp.empty_array;
            return self.b.value0(v);
        }
        let v = self.sp.array;
        self.b.value(v, &xs)
    }

    fn hud(&mut self, n: &str, args: &[ast::Arg], span: Span, out: &mut Vec<Stmt>) {
        let id = self.act("create_hud_text");
        let params = catalog().action(id).params.clone();
        // OverPy's order: visible to, text, position, sort order, color,
        // reevaluation, spectator visibility.
        let slot = match n {
            "hudHeader" => 1,
            "hudSubheader" => 2,
            _ => 3,
        };
        let targets = [0usize, slot, 4, 5, 5 + slot, 9, 10];
        // OverPy's names for them, as keyword arguments (observed).
        const NAMES: [&str; 7] = [
            "visibleTo",
            "text",
            "location",
            "sortOrder",
            "color",
            "reevaluation",
            "specVisibility",
        ];
        if args.len() > targets.len() {
            self.err("E0955", format!("`{n}` takes at most 7 arguments"), span);
            return;
        }
        let mut xs: Vec<Option<ExprId>> = vec![None; params.len()];
        let mut positional = 0;
        for a in args {
            let at = match &a.name {
                None => {
                    positional += 1;
                    positional - 1
                }
                Some(name) => match NAMES.iter().position(|k| *k == &**name) {
                    Some(at) => at,
                    None => {
                        self.err(
                            "E0955",
                            format!(
                                "`{n}` has no argument `{name}` (it has {})",
                                NAMES.join(", ")
                            ),
                            a.value.span,
                        );
                        return;
                    }
                },
            };
            let k = targets[at];
            if xs[k].is_some() {
                self.err(
                    "E0955",
                    format!("`{}` of `{n}` is given twice", NAMES[at]),
                    a.value.span,
                );
                return;
            }
            xs[k] = Some(self.expr(&a.value, params[k].ty));
        }
        if xs[slot].is_none() {
            self.err("E0955", format!("`{n}` needs its text"), span);
            return;
        }
        let null = self.b.null();
        // OverPy's own defaults (those of `hudText`), not the editor's.
        let opy: Vec<(u8, &'static str)> = self
            .n
            .free
            .get("hudText")
            .and_then(|f| f.first())
            .map(|f| f.defaults.clone())
            .unwrap_or_default();
        for (k, x) in xs.iter_mut().enumerate() {
            if x.is_none() {
                let text = match k {
                    1..=3 | 6..=8 => None,
                    _ => opy
                        .iter()
                        .find(|(i, _)| *i as usize == k)
                        .map(|(_, t)| *t)
                        .or(params[k].default),
                };
                *x = Some(match text {
                    Some(t) => {
                        crate::defaults::lower_default(&mut self.b, t, params[k].ty).unwrap_or(null)
                    }
                    None if k == 5 + slot => {
                        let w = self.val("color");
                        let white = self.lit("Color", "White");
                        self.b.value(w, &[white])
                    }
                    None => null,
                });
            }
        }
        let xs = xs.into_iter().map(|x| x.unwrap_or(null)).collect();
        self.push_action(id, xs, span, out);
    }

    /// Pushes an action, writing `Create HUD Text` as OverPy writes it
    /// (observed): a text that is `""` becomes null, and a HUD left with no
    /// text is not written at all.
    pub(super) fn push_action(
        &mut self,
        id: ActionId,
        mut xs: Vec<ExprId>,
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        if id == self.act("create_hud_text") && xs.len() > 3 {
            let null = self.b.null();
            for x in &mut xs[1..=3] {
                if self.empty_text(*x) {
                    *x = null;
                }
            }
            if std::mem::take(&mut self.actually_left) {
                xs[3] = self.left_padding(xs[3]);
            }
            if xs[1..=3].iter().all(|&x| self.is_null(x)) {
                self.warn(
                    "W0914",
                    "this HUD has no text, so it is left out, as OverPy leaves it out",
                    span,
                );
                return;
            }
        }
        out.push(self.action(id, xs));
    }

    /// The subtext of a HUD at `HudPosition.ACTUALLY_LEFT`: the text and
    /// 170 em spaces after it, as OverPy 9.7 writes them (observed).
    fn left_padding(&mut self, sub: ExprId) -> ExprId {
        let em = |k: usize| "\u{2003}".repeat(k);
        let cs = self.sp.custom_string;
        let null = self.b.null();
        let inner_t = self.b.text(&em(45));
        let inner = self.b.value(cs, &[inner_t, null, null, null]);
        let outer_t = self.b.text(&format!("{}{{0}}", em(125)));
        let pad = self.b.value(cs, &[outer_t, inner, null, null]);
        if self.is_null(sub) {
            return pad;
        }
        let t = self.b.text("{0}{1}");
        self.b.value(cs, &[t, sub, pad, null])
    }

    fn is_null(&self, x: ExprId) -> bool {
        matches!(self.b.get(x), Expr::Value(v, _) if *v == self.sp.null)
    }

    /// `Custom String("")` with no arguments.
    fn empty_text(&self, x: ExprId) -> bool {
        match self.b.get(x) {
            Expr::Value(v, args) if *v == self.sp.custom_string => {
                matches!(args.first().map(|&t| self.b.get(t)), Some(Expr::Text(t)) if t.is_empty())
                    && args[1..].iter().all(|&a| self.is_null(a))
            }
            _ => false,
        }
    }

    fn chase(&mut self, n: &str, args: &[ast::Arg], span: Span, out: &mut Vec<Stmt>) {
        let Some(var) = args.first() else {
            self.err("E0955", "expected the variable to chase", span);
            return;
        };
        let rate = args.iter().find(|a| a.name.as_deref() == Some("rate"));
        let duration = args.iter().find(|a| a.name.as_deref() == Some("duration"));
        let positional: Vec<&ast::Arg> = args[1..].iter().filter(|a| a.name.is_none()).collect();
        let (over_time, amount, reeval) = match n {
            "chaseAtRate" => (
                false,
                positional.get(1).copied(),
                positional.get(2).copied(),
            ),
            "chaseOverTime" => (true, positional.get(1).copied(), positional.get(2).copied()),
            _ => match (rate, duration) {
                (Some(r), None) => (false, Some(r), positional.get(1).copied()),
                (None, Some(d)) => (true, Some(d), positional.get(1).copied()),
                _ => {
                    self.err("E0955", "`chase` takes `rate=` or `duration=`", span);
                    return;
                }
            },
        };
        let Some(dest) = positional.first() else {
            self.err("E0955", "expected the destination", span);
            return;
        };
        let Some((player, mut xs)) = self.var_args(&var.value, span) else {
            return;
        };
        let ident = match (player, over_time) {
            (false, false) => "chase_global_var_at_rate",
            (false, true) => "chase_global_var_over_time",
            (true, false) => "chase_player_var_at_rate",
            (true, true) => "chase_player_var_over_time",
        };
        let id = self.act(ident);
        let params = catalog().action(id).params.clone();
        let k = xs.len();
        xs.push(self.expr(&dest.value, params[k].ty));
        let amount = match amount {
            Some(a) => self.expr(&a.value, Ty::NUMBER),
            None => self.b.num(0.0),
        };
        xs.push(amount);
        let rty = params[k + 2].ty;
        let reeval = match reeval {
            Some(r) => self.expr(&r.value, rty),
            None => crate::defaults::lower_default(
                &mut self.b,
                params[k + 2].default.unwrap_or(""),
                rty,
            )
            .unwrap_or_else(|| self.b.null()),
        };
        xs.push(reeval);
        out.push(self.action(id, xs));
    }

    // ----- values -----

    pub(super) fn call_value(
        &mut self,
        callee: &ast::Expr,
        args: &[ast::Arg],
        span: Span,
    ) -> ExprId {
        match &callee.k {
            E::Name(n) => self.free_call(n, args, span, callee.span),
            E::Member(obj, name) => self.member_call(obj, name, args, span),
            _ => {
                self.err("E0954", "this cannot be called", callee.span);
                self.b.null()
            }
        }
    }

    fn free_call(&mut self, n: &str, args: &[ast::Arg], span: Span, name_span: Span) -> ExprId {
        if let Some(m) = self.find_macro(n, false, None)
            && let Some(e) = self.expand_macro_expr(&m, None, args, span)
        {
            return e;
        }
        let arg = |l: &mut Self, k: usize, ty: Ty| -> ExprId {
            match args.get(k) {
                Some(a) => l.expr(&a.value, ty),
                None => {
                    l.err("E0955", format!("`{n}` needs more arguments"), span);
                    l.b.null()
                }
            }
        };
        // `len(E)` of a user enum: how many members it has.
        if n == "len"
            && let [a] = args
            && let E::Name(en) = &a.value.k
            && let Some(members) = self.enums.get(en)
        {
            let k = members.len() as f64;
            return self.b.num(k);
        }
        match n {
            "round" | "floor" | "ceil" if args.len() == 1 => {
                let x = arg(self, 0, Ty::NUMBER);
                let mode = match n {
                    "round" => "ToNearest",
                    "floor" => "Down",
                    _ => "Up",
                };
                let l = self.lit("Rounding", mode);
                let f = self.val("round_to_integer");
                return self.b.value(f, &[x, l]);
            }
            "sorted" | "all" | "any" => {
                let f = match n {
                    "sorted" => self.sp.sorted_array,
                    "all" => self.sp.is_true_for_all,
                    _ => self.sp.is_true_for_any,
                };
                let arr = arg(self, 0, Ty::ANY.array_of());
                return self.lambda_call(f, arr, args.get(1), span);
            }
            "createWorkshopSetting" => return self.workshop_setting(args, span),
            "arrayToString" => return self.array_to_string(args, span),
            "buttonToString" => return self.button_to_string(args, span),
            "debug" => {
                self.err(
                    "E0957",
                    "`debug` is an action: it shows a HUD text and has no value",
                    span,
                );
                return self.b.null();
            }
            // OverPy packs the array into strings to save elements; so
            // does OverRust, in an encoding of its own (`compressed.rs`),
            // and writes the plain array only where that saves nothing.
            "compressed" if args.len() == 1 => {
                return self.compressed(&args[0].value, span, "compressed");
            }
            // `compress` gives the array as it is (W0906), so decompressing
            // it gives it back unchanged: the two always come as a pair.
            // Written together, `decompressNumbers(compress([...]))` is
            // `compressed([...])`.
            "compress" if args.len() == 1 => {
                self.warn(
                    "W0906",
                    "`compress(...)` is written as the plain array (same values, more elements);                      `decompressNumbers`/`decompressVectors` then give it back as it is.                      Written inside `decompressNumbers(...)` or `decompressVectors(...)`, it is compressed",
                    span,
                );
                return self.expr(&args[0].value, Ty::ANY);
            }
            "decompressNumbers" | "decompressVectors" if args.len() == 1 => {
                if let E::Call(callee, inner) = &args[0].value.k
                    && matches!(&callee.k, E::Name(c) if &**c == "compress")
                    && inner.len() == 1
                    && self.find_macro("compress", false, None).is_none()
                {
                    return self.compressed(&inner[0].value, span, n);
                }
                return self.expr(&args[0].value, Ty::ANY);
            }
            "strVisualLength" | "spacesForString" | "spacesForLength" => {
                return self.width_value(n, args, span);
            }
            "createCasedProgressBarIwt" => {
                self.err(
                    "E0957",
                    "`createCasedProgressBarIwt` is an action: it creates text and has no value",
                    span,
                );
                return self.b.null();
            }
            "__script__" => {
                let d = if self.scripts {
                    // Observed: OverPy runs it only as a whole macro body.
                    Diagnostic::error(
                        "E0970",
                        "`__script__` is run only as the whole body of a `#!define`, as in OverPy",
                        span,
                    )
                    .with_help(
                        "write `#!define name(args) __script__(\"file.js\")` and use `name(...)`",
                    )
                } else {
                    Diagnostic::error(
                        "E0970",
                        "`__script__` runs JavaScript while compiling, and scripts are not allowed",
                        span,
                    )
                    .with_help(
                        "compile with `--allow-scripts` to run it with Node.js, \
                         or generate its output once and include that",
                    )
                };
                self.diags.push(d);
                return self.b.null();
            }
            "range" => {
                self.err(
                    "E0956",
                    "`range` is only the iterable of a `for` loop",
                    span,
                );
                return self.b.null();
            }
            _ => {}
        }
        if let Some(fs) = self.n.free.get(n)
            && let Some(f) = fs
                .iter()
                .find(|f| matches!(f.elem, Elem::Value(_)))
                .cloned()
        {
            let xs = self.apply(&f, None, args, span);
            if let Elem::Value(v) = f.elem {
                return self.b.value(v, &xs);
            }
        }
        if let Some(id) = internal(n, false) {
            let xs = self.positional(id, args);
            return self.b.value(ValueId(id.0), &xs);
        }
        if self.subs.contains_key(n) {
            self.err("E0957", format!("the subroutine `{n}` has no value"), span);
        } else if self.action_named(n).is_some() {
            self.err(
                "E0957",
                format!("`{n}` is an action: it has no value"),
                span,
            );
        } else {
            self.unknown_function(n, name_span);
        }
        self.b.null()
    }

    fn member_call(
        &mut self,
        obj: &ast::Expr,
        name: &str,
        args: &[ast::Arg],
        span: Span,
    ) -> ExprId {
        // `E.toArray()` of a user enum: its members' values, in order.
        if name == "toArray"
            && args.is_empty()
            && let E::Name(en) = &obj.k
            && let Some(members) = self.enums.get(en).cloned()
        {
            if members.is_empty() {
                let v = self.sp.empty_array;
                return self.b.value0(v);
            }
            let xs: Vec<ExprId> = members
                .iter()
                .map(|(m, _)| {
                    self.enum_member(en, m, span)
                        .unwrap_or_else(|| self.b.null())
                })
                .collect();
            let v = self.sp.array;
            return self.b.value(v, &xs);
        }
        // `"...".format(...)`
        if name == "format"
            && let E::Str {
                prefix,
                text,
                fargs,
            } = &obj.k
            && fargs.is_empty()
            && !prefix.contains('l')
        {
            let xs: Vec<ExprId> = args.iter().map(|a| self.expr(&a.value, Ty::ANY)).collect();
            let t = self.prefixed_text(prefix, text, span);
            let written = self.template(&t, &xs, span);
            if !prefix.contains('t') {
                return written;
            }
            return self.per_viewer(written, |l| {
                let t = l.prefixed_text(prefix, text, span);
                l.template(&t, &xs, span)
            });
        }
        // `_("...").format(...)`: the translation, formatted.
        if name == "format"
            && self
                .underscore_parts(obj)
                .is_some_and(|(_, _, _, fargs)| fargs.is_empty())
            && let Some(u) = self.underscore_string(obj)
        {
            let xs: Vec<ExprId> = args.iter().map(|a| self.expr(&a.value, Ty::ANY)).collect();
            let t = self.prefixed_text(&u.prefix, &u.text, span);
            let written = self.template(&t, &xs, span);
            return self.per_viewer(written, |l| match l.underscore_string(obj) {
                Some(u) => {
                    let t = l.prefixed_text(&u.prefix, &u.text, span);
                    l.template(&t, &xs, span)
                }
                None => written,
            });
        }
        // `l"{0}: {1}".format(a, b)`: the game's string with its arguments.
        if name == "format"
            && let E::Str { prefix, text, .. } = &obj.k
            && prefix.contains('l')
        {
            if args.len() > 3 {
                self.err("E0955", "a game string takes at most 3 arguments", span);
            }
            let t = self.b.text(text);
            let mut xs = vec![t];
            for k in 0..3 {
                let x = match args.get(k) {
                    Some(a) => self.expr(&a.value, Ty::ANY),
                    None => self.b.null(),
                };
                xs.push(x);
            }
            let s = self.sp.string;
            return self.b.value(s, &xs);
        }
        let lam = match name {
            "filter" => Some(self.sp.filtered_array),
            "map" => Some(self.sp.mapped_array),
            "all" => Some(self.sp.is_true_for_all),
            "any" => Some(self.sp.is_true_for_any),
            _ => None,
        };
        if let Some(f) = lam {
            let arr = self.expr(obj, Ty::ANY.array_of());
            return self.lambda_call(f, arr, args.first(), span);
        }
        // `raycast(a, b, c, d, e).getHitPosition()`
        if let E::Call(rc, rargs) = &obj.k
            && matches!(&rc.k, E::Name(n) if &**n == "raycast")
        {
            let ident = match name {
                "getHitPosition" => Some("ray_cast_hit_position"),
                "getPlayerHit" => Some("ray_cast_hit_player"),
                "getNormal" => Some("ray_cast_hit_normal"),
                _ => None,
            };
            if let Some(ident) = ident {
                let v = self.val(ident);
                let params = catalog().value(v).params.clone();
                if rargs.len() != params.len() {
                    self.err(
                        "E0955",
                        format!("`raycast` takes {} arguments", params.len()),
                        span,
                    );
                    return self.b.null();
                }
                let xs: Vec<ExprId> = rargs
                    .iter()
                    .zip(&params)
                    .map(|(a, p)| self.expr(&a.value, p.ty))
                    .collect();
                return self.b.value(v, &xs);
            }
        }
        if let Some(m) = self.find_macro(name, true, None)
            && let Some(e) = self.expand_macro_expr(&m, Some(obj), args, span)
        {
            return e;
        }
        if let E::Name(m) = &obj.k {
            let dotted = format!("{m}.{name}");
            if let Some(fs) = self.n.free.get(dotted.as_str())
                && let Some(f) = fs
                    .iter()
                    .find(|f| matches!(f.elem, Elem::Value(_)))
                    .cloned()
            {
                let xs = self.apply(&f, None, args, span);
                if let Elem::Value(v) = f.elem {
                    return self.b.value(v, &xs);
                }
            }
        }
        if let Some(f) = self.member_named(name, false) {
            let xs = self.apply(&f, Some(obj), args, span);
            if let Elem::Value(v) = f.elem {
                return self.b.value(v, &xs);
            }
        }
        if self.member_named(name, true).is_some() {
            self.err(
                "E0957",
                format!("`.{name}()` is an action: it has no value"),
                span,
            );
        } else {
            self.err("E0954", format!("unknown member function `{name}`"), span);
        }
        self.b.null()
    }

    /// `f(arr, lambda x: body)`; without a lambda the body is the element.
    fn lambda_call(
        &mut self,
        f: ValueId,
        arr: ExprId,
        lam: Option<&ast::Arg>,
        span: Span,
    ) -> ExprId {
        match lam.map(|a| &a.value.k) {
            Some(E::Lambda(ps, body)) => {
                let Some(p) = ps.first() else {
                    self.err("E0958", "the lambda needs a parameter", span);
                    return self.b.null();
                };
                let ix = ps.get(1).map(|s| &**s);
                let body = body.clone();
                self.with_lambda(p, ix, |l| (f, l.expr(&body, Ty::ANY)), arr)
            }
            Some(_) => {
                let a = lam.expect("checked");
                let e = self.expr(&a.value, Ty::ANY);
                self.b.value(f, &[arr, e])
            }
            None => {
                let cae = self.sp.current_array_element;
                let e = self.b.value0(cae);
                self.b.value(f, &[arr, e])
            }
        }
    }

    fn workshop_setting(&mut self, args: &[ast::Arg], span: Span) -> ExprId {
        if args.len() < 4 {
            self.err(
                "E0955",
                "`createWorkshopSetting` takes a type, a category, a name and a default",
                span,
            );
            return self.b.null();
        }
        let cat = self.expr(&args[1].value, Ty::STRING);
        let name = self.expr(&args[2].value, Ty::STRING);
        let sort = match args.get(4) {
            Some(a) => self.expr(&a.value, Ty::NUMBER),
            None => self.b.num(0.0),
        };
        let ty = &args[0].value;
        match &ty.k {
            E::SettingType(t, parts) if &**t == "int" || &**t == "float" => {
                let def = self.expr(&args[3].value, Ty::NUMBER);
                self.setting_default(def, "a number", args[3].value.span);
                let (lo, hi) = match parts.as_slice() {
                    [lo, hi] => (self.expr(lo, Ty::NUMBER), self.expr(hi, Ty::NUMBER)),
                    _ => {
                        self.err("E0959", "expected `int[min:max]`", ty.span);
                        return self.b.null();
                    }
                };
                let f = if &**t == "int" {
                    self.val("workshop_setting_integer")
                } else {
                    self.val("workshop_setting_real")
                };
                self.b.value(f, &[cat, name, def, lo, hi, sort])
            }
            E::SettingType(t, opts) if &**t == "enum" => {
                let def = self.expr(&args[3].value, Ty::NUMBER);
                self.setting_default(def, "the index of an option (a number)", args[3].value.span);
                let xs: Vec<ExprId> = opts.iter().map(|o| self.expr(o, Ty::STRING)).collect();
                let arr = self.sp.array;
                let arr = self.b.value(arr, &xs);
                let f = self.val("workshop_setting_combo");
                self.b.value(f, &[cat, name, def, arr, sort])
            }
            E::Name(t) if &**t == "bool" => {
                let def = self.expr(&args[3].value, Ty::BOOL);
                if !matches!(self.b.get(def), Expr::Value(v, _) if *v == self.sp.r#true || *v == self.sp.r#false)
                {
                    self.setting_default_error("`true` or `false`", args[3].value.span);
                }
                let f = self.val("workshop_setting_toggle");
                self.b.value(f, &[cat, name, def, sort])
            }
            E::Name(t) if &**t == "Hero" => {
                let f = self.val("workshop_setting_hero");
                let pty = catalog().value(f).params[2].ty;
                let def = self.expr(&args[3].value, pty);
                self.b.value(f, &[cat, name, def, sort])
            }
            _ => {
                self.err("E0959", "unknown workshop setting type", ty.span);
                self.b.null()
            }
        }
    }

    /// A Workshop Setting's default is written as a literal (OverPy
    /// refuses anything else).
    fn setting_default(&mut self, def: ExprId, what: &str, span: Span) {
        if !matches!(self.b.get(def), Expr::Num(_)) {
            self.setting_default_error(what, span);
        }
    }

    fn setting_default_error(&mut self, what: &str, span: Span) {
        self.err(
            "E0972",
            format!("the default of a workshop setting must be written as {what}"),
            span,
        );
    }

    /// Maps OverPy arguments onto the catalog parameters of `f`.
    fn apply(
        &mut self,
        f: &FnName,
        recv: Option<&ast::Expr>,
        args: &[ast::Arg],
        span: Span,
    ) -> Vec<ExprId> {
        let c = catalog();
        let func = match f.elem {
            Elem::Action(a) => c.action(a),
            Elem::Value(v) => c.value(v),
        };
        let params = &func.params;
        // OverPy refuses a call without its required arguments
        // (`max([1, 5])`): filling in the Workshop's default would give
        // another value silently.
        if let Some(req) = f.required
            && args.len() < req
        {
            self.err(
                "E0955",
                format!(
                    "`{}` needs {req} argument{}, but {} {} given",
                    func.ident,
                    if req == 1 { "" } else { "s" },
                    args.len(),
                    if args.len() == 1 { "was" } else { "were" }
                ),
                span,
            );
        }
        let mut xs: Vec<Option<ExprId>> = vec![None; params.len()];
        if let (Some(k), Some(r)) = (f.recv, recv) {
            let k = k as usize;
            if k < params.len() {
                xs[k] = Some(self.expr(r, params[k].ty));
            }
        }
        let mut pos = 0usize;
        for a in args {
            let k = match &a.name {
                Some(name) => f
                    .order
                    .iter()
                    .find_map(|s| match s {
                        Slot::Kw(n, k) if *n == &**name => Some(*k as usize),
                        _ => None,
                    })
                    .or_else(|| params.iter().position(|p| p.name == &**name)),
                None => {
                    let k = f.order.get(pos).map(|s| match s {
                        Slot::Pos(k) | Slot::Kw(_, k) => *k as usize,
                    });
                    pos += 1;
                    // Past the observed order (which leaves out parameters
                    // whose default OverPy never writes differently), the
                    // next free catalog parameter.
                    k.or_else(|| {
                        (0..params.len()).find(|&i| {
                            xs[i].is_none()
                                && f.recv.map(usize::from) != Some(i)
                                && !f.order.iter().any(|s| matches!(s, Slot::Pos(j) | Slot::Kw(_, j) if usize::from(*j) == i))
                        })
                    })
                }
            };
            match k {
                Some(k) if k < params.len() => {
                    if params[k].ty.base == BaseTy::Var {
                        self.err("E0960", "this argument must be a variable", a.value.span);
                        continue;
                    }
                    xs[k] = Some(self.expr(&a.value, params[k].ty));
                }
                _ => {
                    self.err(
                        "E0955",
                        format!("`{}` takes fewer arguments", func.ident),
                        a.value.span,
                    );
                }
            }
        }
        let given: Vec<bool> = xs.iter().map(Option::is_some).collect();
        let mut out = Vec::with_capacity(params.len());
        for (k, x) in xs.into_iter().enumerate() {
            let x = match x {
                Some(x) => x,
                None => {
                    let text = f
                        .defaults
                        .iter()
                        .find(|(i, _)| *i as usize == k)
                        .map(|(_, t)| *t)
                        .or(params[k].default);
                    match text
                        .and_then(|t| crate::defaults::lower_default(&mut self.b, t, params[k].ty))
                    {
                        Some(x) => x,
                        None => {
                            self.err(
                                "E0955",
                                format!("missing argument `{}`", params[k].name),
                                span,
                            );
                            self.b.null()
                        }
                    }
                }
            };
            out.push(x);
        }
        if let Some(d) = crate::refused::refused(
            c,
            &self.b,
            func,
            crate::refused::Args {
                exprs: &out,
                given: &given,
            },
            span,
        ) {
            self.diags.push(d);
        }
        out
    }

    /// Arguments of an `__internal__` element, in catalog order.
    fn positional(&mut self, id: (u16, bool), args: &[ast::Arg]) -> Vec<ExprId> {
        let c = catalog();
        let func = if id.1 {
            c.action(ActionId(id.0))
        } else {
            c.value(ValueId(id.0))
        };
        let params = func.params.clone();
        let mut out = Vec::new();
        for (k, p) in params.iter().enumerate() {
            let x = match args.get(k) {
                Some(a) => self.expr(&a.value, p.ty),
                None => p
                    .default
                    .and_then(|t| crate::defaults::lower_default(&mut self.b, t, p.ty))
                    .unwrap_or_else(|| self.b.null()),
            };
            out.push(x);
        }
        out
    }
}

/// `__loopIfConditionIsTrue__` → the catalog element `loop_if_condition_is_true`.
fn internal(n: &str, action: bool) -> Option<(u16, bool)> {
    let inner = n.strip_prefix("__")?.strip_suffix("__")?;
    let mut ident = String::new();
    for ch in inner.chars() {
        if ch.is_ascii_uppercase() {
            ident.push('_');
            ident.push(ch.to_ascii_lowercase());
        } else {
            ident.push(ch);
        }
    }
    let c = catalog();
    if action {
        c.action_by_ident(&ident).map(|a| (a.0, true))
    } else {
        c.value_by_ident(&ident).map(|v| (v.0, false))
    }
}
