//! `goto`, labels and `switch`: jumps that count actions.
//!
//! A label is a marker statement and a jump a placeholder `Skip`; once a
//! rule is lowered, `patch_jumps` lays its actions out as the Workshop
//! does (one slot per action, `If`/`Else If`/`Else`/`End`/`While`/`For`
//! included), turns each placeholder into the number of actions to skip,
//! and removes the markers.
//!
//! `switch` is OverPy's computed jump: inside `If(True)`, one `Skip` by
//! `[default, case 0, case 1, ...][1 + index of value in [values]]`; a
//! `break` that ends a case is a bare `Else` (it jumps to the `End`), and
//! a case without one falls through into the next.

use super::*;

const MARK: char = '\u{1}';

#[derive(Default)]
pub(super) struct Jumps {
    pub(super) labels: FxHashMap<Box<str>, u32>,
    next: u32,
    /// Switches being lowered: the label after each one's `End`.
    switches: Vec<u32>,
    /// Computed switch jumps: (case labels, default label or end, values,
    /// scrutinee).
    tables: Vec<(Vec<u32>, u32, Vec<ExprId>, ExprId)>,
    /// Where each label was first jumped to, for E0933.
    used_at: FxHashMap<u32, Span>,
}

impl Jumps {
    fn fresh(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    fn named(&mut self, name: &str) -> u32 {
        if let Some(&i) = self.labels.get(name) {
            return i;
        }
        let i = self.fresh();
        self.labels.insert(name.into(), i);
        i
    }

    fn marker(id: u32) -> Stmt {
        Self::marker_of('L', id)
    }

    /// `pass`: in a rule that skips, OverPy's disabled placeholder, which
    /// takes an action's place in the count (see [`Lower::finish_pass`]).
    pub fn pass() -> Stmt {
        Self::marker_of('P', 0)
    }

    fn marker_of(kind: char, id: u32) -> Stmt {
        Stmt::Action {
            id: Special::get().abort,
            args: Box::new([]),
            disabled: true,
            comment: Some(format!("{MARK}{kind}{id}").into()),
            src: Src::NONE,
        }
    }

    pub fn label(&mut self, name: &str) -> Stmt {
        let id = self.named(name);
        Self::marker(id)
    }

    pub fn in_switch(&self) -> bool {
        !self.switches.is_empty()
    }
}

fn mark_of(s: &Stmt) -> Option<(char, u32)> {
    let Stmt::Action {
        comment: Some(c), ..
    } = s
    else {
        return None;
    };
    let mut ch = c.chars();
    if ch.next()? != MARK {
        return None;
    }
    let kind = ch.next()?;
    Some((kind, ch.as_str().parse().ok()?))
}

impl Lower<'_> {
    fn placeholder(&mut self, kind: char, id: u32) -> Stmt {
        let z = self.b.num(0.0);
        Stmt::Action {
            id: self.sp.skip,
            args: Box::new([z]),
            disabled: false,
            comment: Some(format!("{MARK}{kind}{id}").into()),
            src: Src::NONE,
        }
    }

    /// `if c: goto label` (or `goto loc + n`) as one `Skip If(c, n)`, as
    /// OverPy writes it (observed). False if `target` is not such a jump.
    pub(super) fn goto_if(
        &mut self,
        cond: &ast::Expr,
        target: &ast::Expr,
        out: &mut Vec<Stmt>,
    ) -> bool {
        let skip_if = catalog()
            .action_by_ident("skip_if")
            .expect("catalog action");
        match &target.k {
            E::Name(n) if &**n == "RULE_START" && !self.jumps.labels.contains_key(n) => false,
            E::Name(n) => {
                let c = self.expr(cond, Ty::BOOL);
                let id = self.jumps.named(n);
                self.jumps.used_at.entry(id).or_insert(target.span);
                let z = self.b.num(0.0);
                out.push(Stmt::Action {
                    id: skip_if,
                    args: Box::new([c, z]),
                    disabled: false,
                    comment: Some(format!("{MARK}C{id}").into()),
                    src: Src::NONE,
                });
                true
            }
            E::Binary("+", l, r) if matches!(&l.k, E::Name(n) if &**n == "loc") => {
                let c = self.expr(cond, Ty::BOOL);
                let n = self.expr(r, Ty::NUMBER);
                out.push(self.action(skip_if, vec![c, n]));
                true
            }
            _ => false,
        }
    }

    pub(super) fn goto(&mut self, target: &ast::Expr, out: &mut Vec<Stmt>) {
        match &target.k {
            // Observed: OverPy writes `goto RULE_START` as `Loop`.
            E::Name(n) if &**n == "RULE_START" && !self.jumps.labels.contains_key(n) => {
                out.push(self.named_action("loop", vec![]));
            }
            E::Name(n) => {
                let id = self.jumps.named(n);
                self.jumps.used_at.entry(id).or_insert(target.span);
                out.push(self.placeholder('G', id));
            }
            // `goto loc + n` (or `loc + a - b`): skip that many actions,
            // the terms combined left to right (observed).
            E::Binary("+" | "-", ..) if loc_terms(target).is_some() => {
                let terms = loc_terms(target).unwrap_or_default();
                let mut n: Option<ExprId> = None;
                for (minus, t) in terms {
                    let v = self.expr(t, Ty::NUMBER);
                    let f = if minus { self.sp.subtract } else { self.sp.add };
                    n = Some(match n {
                        None => v,
                        Some(acc) => self.b.value(f, &[acc, v]),
                    });
                }
                let n = n.unwrap_or_else(|| self.b.num(0.0));
                let skip = self.sp.skip;
                out.push(self.action(skip, vec![n]));
            }
            _ => self.err("E0931", "`goto` takes a label or `loc + n`", target.span),
        }
    }

    /// `break` inside a case, below its top level. OverPy writes it as a
    /// bare `Else` too (observed), which ends only the innermost `If`, so
    /// it is written the same, with a warning.
    pub(super) fn switch_break(&mut self, span: Span, out: &mut Vec<Stmt>) {
        let els = self.sp.r#else;
        out.push(self.action(els, vec![]));
        let d = Diagnostic::warning(
            "W0909",
            "this `break` does not leave the `switch`: OverPy writes it as `Else`, which ends only the innermost `if`, and makes the rest of that block its else branch",
            span,
        )
        .with_help("move the `break` to the top level of the case, or `goto` a label after the switch");
        self.diags.push(d);
    }

    pub(super) fn switch(
        &mut self,
        value: &ast::Expr,
        cases: &[(Option<ast::Expr>, Vec<ast::Stmt>, Span)],
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        // A switch whose cases are all empty does nothing (OverPy writes
        // nothing for it): evaluating its values has no effect.
        if !cases.is_empty() && cases.iter().all(|(_, b, _)| b.iter().all(does_nothing)) {
            for (_, b, _) in cases {
                self.directives(b, out);
            }
            return;
        }
        let x = self.expr(value, Ty::ANY);
        let end = self.jumps.fresh();
        let mut labels = Vec::new();
        let mut values = Vec::new();
        let mut default = None;
        let mut body = Vec::new();
        let table = self.jumps.tables.len() as u32;
        self.jumps.tables.push((vec![], end, vec![], x));
        body.push(self.placeholder('S', table));
        self.jumps.switches.push(end);
        let loops = std::mem::replace(&mut self.in_loop, 0);
        // Observed: each case starts with the setting before the switch, and
        // after it the last directive of all the cases holds.
        let before = (self.optimizations, self.directive.take());
        self.nested += 1;
        for (v, stmts, cspan) in cases {
            self.optimizations = before.0;
            let l = self.jumps.fresh();
            body.push(Jumps::marker(l));
            match v {
                Some(v) => {
                    labels.push(l);
                    values.push(self.expr(v, Ty::ANY));
                }
                None if default.is_none() => default = Some(l),
                None => self.err("E0932", "a `switch` has one `default`", *cspan),
            }
            for (i, s) in stmts.iter().enumerate() {
                if matches!(s.k, S::Break) {
                    // A bare `Else` jumps to the `End` of `If(True)`.
                    let els = self.sp.r#else;
                    body.push(self.action(els, vec![]));
                    if let Some(next) = stmts[i + 1..].iter().find(|s| !s.is_directive()) {
                        self.warn("W0904", "unreachable code after `break`", next.span);
                    }
                    self.directives(&stmts[i + 1..], &mut body);
                    break;
                }
                self.stmt(s, &mut body, false);
            }
        }
        self.nested -= 1;
        self.after_body(before);
        // Without a default, a value with no case skips to the `End`, as
        // OverPy's table does (observed).
        let inner_end = self.jumps.fresh();
        body.push(Jumps::marker(inner_end));
        self.in_loop = loops;
        self.jumps.switches.pop();
        if values.is_empty() && default.is_none() {
            self.warn("W0905", "a `switch` without cases does nothing", span);
        }
        let t = &mut self.jumps.tables[table as usize];
        t.0 = labels;
        t.1 = default.unwrap_or(inner_end);
        t.2 = values;
        let tr = self.b.bool(true);
        out.push(Stmt::If {
            cond: tr,
            then: body,
            elifs: vec![],
            els: None,
            src: Src::NONE,
        });
        out.push(Jumps::marker(end));
    }

    /// Reads only the directives of `body`, whose other lines are not
    /// written.
    fn directives(&mut self, body: &[ast::Stmt], out: &mut Vec<Stmt>) {
        for s in body {
            match &s.k {
                S::Switch { cases, .. } if does_nothing(s) => {
                    for (_, b, _) in cases {
                        self.directives(b, out);
                    }
                }
                _ if s.is_directive() => self.stmt(s, out, false),
                _ => {}
            }
        }
    }

    /// Lays the rule out, replaces jump placeholders by action counts and
    /// removes label markers.
    pub(super) fn patch_jumps(&mut self, actions: &mut Vec<Stmt>) {
        self.patch_labels(actions);
        let skip_if = catalog().action_by_ident("skip_if");
        let skips = contains(actions, &|id| id == self.sp.skip || Some(id) == skip_if);
        finish_pass(actions, skips);
    }

    fn patch_labels(&mut self, actions: &mut Vec<Stmt>) {
        if self.jumps.next == 0 {
            return;
        }
        let mut pos = FxHashMap::default();
        let mut at = 0u32;
        layout(actions, &mut at, &mut pos);
        let mut at = 0u32;
        let mut missing = Vec::new();
        self.rewrite(actions, &mut at, &pos, &mut missing);
        let names: Vec<(Box<str>, u32)> = self
            .jumps
            .labels
            .iter()
            .map(|(n, &i)| (n.clone(), i))
            .collect();
        for id in missing {
            let n = names
                .iter()
                .find(|(_, i)| *i == id)
                .map(|(n, _)| n.to_string())
                .unwrap_or_default();
            self.err(
                "E0933",
                format!("`goto {n}`: no label `{n}` after it in this rule"),
                self.jumps.used_at.get(&id).copied().unwrap_or(Span::DUMMY),
            );
        }
    }

    fn rewrite(
        &mut self,
        list: &mut Vec<Stmt>,
        at: &mut u32,
        pos: &FxHashMap<u32, u32>,
        missing: &mut Vec<u32>,
    ) {
        let mut out = Vec::with_capacity(list.len());
        for mut s in std::mem::take(list) {
            match mark_of(&s) {
                Some(('L', _)) => continue,
                // Counted as an action, and kept as one by `finish_pass`.
                Some(('P', _)) => *at += 1,
                Some((kind, id)) => {
                    let here = *at;
                    let offset = |q: u32| q.checked_sub(here + 1);
                    let arg = if kind == 'G' || kind == 'C' {
                        match pos.get(&id).and_then(|&q| offset(q)) {
                            Some(n) => self.b.num(n as f64),
                            None => {
                                missing.push(id);
                                self.b.num(0.0)
                            }
                        }
                    } else {
                        let (labels, default, values, x) = self.jumps.tables[id as usize].clone();
                        let mut offs = Vec::with_capacity(labels.len() + 1);
                        for l in std::iter::once(default).chain(labels) {
                            let n = pos.get(&l).and_then(|&q| offset(q)).unwrap_or(0);
                            offs.push(self.b.num(n as f64));
                        }
                        let arr = self.sp.array;
                        let offs = self.b.value(arr, &offs);
                        let vals = self.b.value(arr, &values);
                        let index_of = self.val("index_of_array_value");
                        let ix = self.b.value(index_of, &[vals, x]);
                        let one = self.b.num(1.0);
                        let add = self.sp.add;
                        let k = self.b.value(add, &[one, ix]);
                        let via = self.sp.value_in_array;
                        self.b.value(via, &[offs, k])
                    };
                    s = match s {
                        // `Skip If(c, n)`: the condition is kept.
                        Stmt::Action { id, args, .. } if kind == 'C' => {
                            self.action(id, vec![args[0], arg])
                        }
                        _ => {
                            let skip = self.sp.skip;
                            self.action(skip, vec![arg])
                        }
                    };
                    *at += 1;
                }
                None => {
                    *at += 1;
                    match &mut s {
                        Stmt::If {
                            then, elifs, els, ..
                        } => {
                            self.rewrite(then, at, pos, missing);
                            for (_, b) in elifs.iter_mut() {
                                *at += 1;
                                self.rewrite(b, at, pos, missing);
                            }
                            if let Some(b) = els {
                                *at += 1;
                                self.rewrite(b, at, pos, missing);
                            }
                            *at += 1;
                        }
                        Stmt::While { body, .. } | Stmt::For { body, .. } => {
                            self.rewrite(body, at, pos, missing);
                            *at += 1;
                        }
                        Stmt::Action { .. } => {}
                    }
                }
            }
            out.push(s);
        }
        *list = out;
    }
}

/// Whether an action in `list` (at any depth) has an id `is`.
fn contains(list: &[Stmt], is: &dyn Fn(overrust_catalog::ActionId) -> bool) -> bool {
    list.iter().any(|s| match s {
        Stmt::Action { id, .. } => is(*id),
        Stmt::If {
            then, elifs, els, ..
        } => {
            contains(then, is)
                || elifs.iter().any(|(_, b)| contains(b, is))
                || els.as_ref().is_some_and(|b| contains(b, is))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => contains(body, is),
    })
}

/// `pass` markers become OverPy's `"pass"` disabled `Abort` in a rule
/// that skips, where it takes a slot in the count of a `Skip` (as in
/// OverPy's output, whether or not the game counts disabled actions);
/// elsewhere they are dropped.
fn finish_pass(list: &mut Vec<Stmt>, keep: bool) {
    list.retain_mut(|s| {
        if let Some(('P', _)) = mark_of(s) {
            if let Stmt::Action { comment, .. } = s {
                *comment = Some("pass".into());
            }
            return keep;
        }
        match s {
            Stmt::If {
                then, elifs, els, ..
            } => {
                finish_pass(then, keep);
                for (_, b) in elifs.iter_mut() {
                    finish_pass(b, keep);
                }
                if let Some(b) = els {
                    finish_pass(b, keep);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => finish_pass(body, keep),
            Stmt::Action { .. } => {}
        }
        true
    });
}

/// A statement of an empty switch case: `pass`, `break`, a comment, or a
/// switch whose cases are all such.
fn does_nothing(s: &ast::Stmt) -> bool {
    match &s.k {
        S::Pass | S::Break | S::Comment(_) | S::Optimizations(_) => true,
        S::Switch { cases, .. } => cases.iter().all(|(_, b, _)| b.iter().all(does_nothing)),
        _ => false,
    }
}

/// Positions of the label markers: the slot of the action after each.
fn layout(list: &[Stmt], at: &mut u32, pos: &mut FxHashMap<u32, u32>) {
    for s in list {
        if let Some((kind, id)) = mark_of(s) {
            if kind == 'L' {
                pos.insert(id, *at);
            } else {
                *at += 1;
            }
            continue;
        }
        *at += 1;
        match s {
            Stmt::If {
                then, elifs, els, ..
            } => {
                layout(then, at, pos);
                for (_, b) in elifs {
                    *at += 1;
                    layout(b, at, pos);
                }
                if let Some(b) = els {
                    *at += 1;
                    layout(b, at, pos);
                }
                *at += 1;
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => {
                layout(body, at, pos);
                *at += 1;
            }
            Stmt::Action { .. } => {}
        }
    }
}

/// The terms after `loc` in `loc + a - b + ...` (left-associative), each
/// with whether it is subtracted, or None if `e` is not such a sum
/// (`loc - a` is refused, as OverPy refuses it).
fn loc_terms(e: &ast::Expr) -> Option<Vec<(bool, &ast::Expr)>> {
    match &e.k {
        E::Binary(op @ ("+" | "-"), l, r) => {
            let minus = *op == "-";
            if matches!(&l.k, E::Name(n) if &**n == "loc") {
                return (!minus).then(|| vec![(false, &**r)]);
            }
            let mut v = loc_terms(l)?;
            v.push((minus, r));
            Some(v)
        }
        _ => None,
    }
}
