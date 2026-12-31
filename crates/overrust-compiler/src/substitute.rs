//! Single-use local substitution.
//!
//! `let d = distance_between(a, b); if d < 5 { ... }` lowers to a
//! `Set Global Variable(T, Distance Between(a, b))` followed by a read of
//! `T`. When `T` is written once and read once, the value can be written
//! where it is read and the variable dropped. That saves the `Set` action,
//! its variable reference and the read: fewer elements, and less work
//! every time the code runs.
//!
//! Moving an evaluation later is safe only if nothing between the two
//! points can change its result. The effect model is deliberately small:
//!
//! * the read must be in the same block, in the arguments of a later
//!   action or the condition of a later `If`, not inside a loop, a lambda
//!   (`Filtered Array` and friends evaluate their body once per element)
//!   or an action that keeps re-evaluating its arguments;
//! * every statement in between must be an assignment (`Set`/`Modify`
//!   variable) to a variable the value does not read. Assignments do not
//!   change the world, and no other rule runs between two actions without
//!   a wait (verified in game, check A1);
//! * the value must not draw random numbers;
//! * the receiving statement must not write a variable the value reads to
//!   several players: they would not all get one value (`crate::groups`).
//!
//! Anything else keeps the variable.

use crate::lower::{Local, Lowered, VIRTUAL_BASE};
use overrust_catalog::{ActionId, ValueId, catalog};
use overrust_syntax::FxHashMap;
use overrust_workshop::build::Builder;
use overrust_workshop::graph::Memo;
use overrust_workshop::{Expr, ExprId, Stmt, VarScope};
use std::rc::Rc;
use std::sync::OnceLock;

/// Actions and values the pass needs to recognise.
struct Ids {
    assigns: [ActionId; 8],
    sets: [ActionId; 2],
    wait_until: ActionId,
    lambdas: [ValueId; 5],
    random: [ValueId; 4],
}

fn ids() -> &'static Ids {
    static I: OnceLock<Ids> = OnceLock::new();
    I.get_or_init(|| {
        let c = catalog();
        let a = |n| c.action_by_ident(n).unwrap_or_else(|| panic!("action {n}"));
        let v = |n| c.must_value(n);
        Ids {
            assigns: [
                "set_global_var",
                "set_player_var",
                "set_global_var_at_index",
                "set_player_var_at_index",
                "modify_global_var",
                "modify_player_var",
                "modify_global_var_at_index",
                "modify_player_var_at_index",
            ]
            .map(a),
            sets: ["set_global_var", "set_player_var"].map(a),
            wait_until: a("wait_until"),
            lambdas: [
                "filtered_array",
                "mapped_array",
                "sorted_array",
                "is_true_for_all",
                "is_true_for_any",
            ]
            .map(v),
            random: [
                "random_integer",
                "random_real",
                "random_value_in_array",
                "randomized_array",
            ]
            .map(v),
        }
    })
}

/// The local a virtual variable index stands for.
fn local_of(idx: u16) -> Option<usize> {
    (idx >= VIRTUAL_BASE && idx != u16::MAX).then(|| usize::from(idx - VIRTUAL_BASE))
}

/// How often each local is used, as far as it matters: never, once, or more.
struct Counted<'a> {
    uses: &'a mut [Uses],
    /// How often each expression was entered. After two, every local in it
    /// is known to be used more than once.
    entered: Vec<u8>,
}

#[derive(Default, Clone, Copy)]
struct Uses {
    /// Variable references: the target of a `Set`, `Modify`, `For`, ...
    refs: u32,
    reads: u32,
}

fn count_expr(b: &Builder, e: ExprId, c: &mut Counted) {
    let times = &mut c.entered[e.0 as usize];
    if *times == 2 {
        return;
    }
    *times += 1;
    let uses = &mut *c.uses;
    match b.get(e) {
        Expr::Global(v) => {
            if let Some(l) = local_of(v.0) {
                uses[l].reads += 1;
            }
        }
        Expr::Player(p, v) => {
            if let Some(l) = local_of(v.0) {
                uses[l].reads += 1;
            }
            count_expr(b, *p, c);
        }
        Expr::VarRef(_, v) => {
            if let Some(l) = local_of(v.0) {
                uses[l].refs += 1;
            }
        }
        Expr::Value(_, args) => args.iter().for_each(|&a| count_expr(b, a, c)),
        _ => {}
    }
}

fn count_block(b: &Builder, stmts: &[Stmt], n: &mut Counted) {
    for s in stmts {
        match s {
            Stmt::Action { args, .. } => args.iter().for_each(|&a| count_expr(b, a, n)),
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                count_expr(b, *cond, n);
                count_block(b, then, n);
                for (c, body) in elifs {
                    count_expr(b, *c, n);
                    count_block(b, body, n);
                }
                if let Some(e) = els {
                    count_block(b, e, n);
                }
            }
            Stmt::While { cond, body, .. } => {
                count_expr(b, *cond, n);
                count_block(b, body, n);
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
                if let Some(l) = local_of(var.0) {
                    n.uses[l].refs += 1;
                }
                for &e in player.iter().chain([start, stop, step]) {
                    count_expr(b, e, n);
                }
                count_block(b, body, n);
            }
        }
    }
}

/// The variables an expression reads, each once in the order a walk of it
/// first meets them (the first pooled result it reads decides whose it is:
/// see `pooled_result`), and whether it draws random numbers.
type Reads = (Rc<[(VarScope, u16)]>, bool);

/// [`Reads`] of `e`, kept in `memo` by node. Nodes are hash-consed and
/// never change, so a value built from substituted ones (a chain of
/// `let`s) is read once per node, not once per substitution.
fn reads_of(b: &Builder, e: ExprId, memo: &mut FxHashMap<ExprId, Reads>) -> Reads {
    if let Some(r) = memo.get(&e) {
        return r.clone();
    }
    let mut out = Vec::new();
    let mut random = false;
    match b.get(e) {
        Expr::Global(v) => out.push((VarScope::Global, v.0)),
        Expr::Player(p, v) => {
            out.push((VarScope::Player, v.0));
            let (inner, r) = reads_of(b, *p, memo);
            out.extend_from_slice(&inner);
            random = r;
        }
        Expr::Value(v, args) => {
            random = ids().random.contains(v);
            // `Global Variable(x)` and `Player Variable(p, x)` read `x`
            // through a reference.
            for &a in args.iter() {
                if let Expr::VarRef(s, x) = b.get(a) {
                    out.push((*s, x.0));
                }
                let (inner, r) = reads_of(b, a, memo);
                out.extend_from_slice(&inner);
                random |= r;
            }
        }
        _ => {}
    }
    // Keep each variable's first occurrence, as the walk met it.
    if out.len() > 1 {
        let mut seen = FxHashMap::default();
        out.retain(|v| seen.insert(*v, ()).is_none());
    }
    let r: Reads = (out.into(), random);
    memo.insert(e, r.clone());
    r
}

/// Where a read of `target` sits in an expression.
enum Found {
    No,
    /// Evaluated once each time the expression is.
    Once,
    /// Inside a lambda body: evaluated once per element.
    Repeated,
}

fn find(b: &Builder, e: ExprId, target: &Expr) -> Found {
    find_in(b, e, target, &mut Memo::default())
}

/// `without`: nodes known not to hold the target.
fn find_in(b: &Builder, e: ExprId, target: &Expr, without: &mut Memo<ExprId>) -> Found {
    let here = b.get(e);
    if here == target {
        return Found::Once;
    }
    if without.get(e).is_some() {
        return Found::No;
    }
    let found = match here {
        Expr::Player(p, _) => find_in(b, *p, target, without),
        Expr::Value(v, args) => {
            let lambda = ids().lambdas.contains(v);
            let mut found = Found::No;
            for (i, &a) in args.iter().enumerate() {
                match find_in(b, a, target, without) {
                    Found::No => {}
                    _ if lambda && i > 0 => return Found::Repeated,
                    f => found = f,
                }
            }
            found
        }
        _ => Found::No,
    };
    if matches!(found, Found::No) {
        without.keep(e, ());
    }
    found
}

fn replace(
    b: &mut Builder,
    e: ExprId,
    target: &Expr,
    with: ExprId,
    done: &mut Memo<ExprId, ExprId>,
) -> ExprId {
    let here = b.get(e).clone();
    if &here == target {
        return with;
    }
    if let Some(x) = done.get(e) {
        return x;
    }
    let new = match here {
        Expr::Player(p, v) => {
            let p = replace(b, p, target, with, done);
            b.add(Expr::Player(p, v))
        }
        Expr::Value(v, args) => {
            let new: Vec<ExprId> = args
                .iter()
                .map(|&a| replace(b, a, target, with, done))
                .collect();
            if new[..] == args[..] {
                e
            } else {
                b.add(Expr::Value(v, new.into()))
            }
        }
        _ => e,
    };
    done.keep(e, new)
}

fn reevaluates(id: ActionId) -> bool {
    id == ids().wait_until || catalog().action(id).reevaluates()
}

/// If `s` is `Set Variable(T, e)` for a local `T`, returns `(T, e)` and
/// the expression that reads `T`.
fn single_set(b: &Builder, s: &Stmt) -> Option<(usize, ExprId, Expr)> {
    let Stmt::Action {
        id,
        args,
        disabled: false,
        ..
    } = s
    else {
        return None;
    };
    let ids = ids();
    let (target, value, read) = if *id == ids.sets[0] {
        let Expr::VarRef(VarScope::Global, v) = b.get(args[0]) else {
            return None;
        };
        (v.0, args[1], Expr::Global(*v))
    } else if *id == ids.sets[1] {
        // A player-scope local always lives on the event player.
        let Expr::VarRef(VarScope::Player, v) = b.get(args[1]) else {
            return None;
        };
        (v.0, args[2], Expr::Player(args[0], *v))
    } else {
        return None;
    };
    Some((local_of(target)?, value, read))
}

/// A statement that cannot change the value of an expression reading
/// `reads`: an assignment to some other variable.
/// The local an assignment statement writes, if it writes one.
fn assigned_local(b: &Builder, s: &Stmt) -> Option<usize> {
    let Stmt::Action { id, args, .. } = s else {
        return None;
    };
    let k = ids().assigns.iter().position(|a| a == id)?;
    match b.get(*args.get(k % 2)?) {
        Expr::VarRef(_, v) => local_of(v.0),
        _ => None,
    }
}

fn transparent(b: &Builder, s: &Stmt, reads: &[(VarScope, u16)]) -> bool {
    let Stmt::Action { id, args, .. } = s else {
        return false;
    };
    let ids = ids();
    let Some(k) = ids.assigns.iter().position(|a| a == id) else {
        return false;
    };
    // Global assignments name the variable first, player ones second.
    let var = args[k % 2];
    let Expr::VarRef(scope, v) = b.get(var) else {
        return false;
    };
    !reads.contains(&(*scope, v.0))
}

/// The read's statement, if it may receive the value: the read is in its
/// own arguments or condition, evaluated once.
fn receives(b: &Builder, s: &Stmt, read: &Expr) -> Option<bool> {
    match s {
        Stmt::Action { id, args, .. } => {
            let mut found = false;
            for &a in args.iter() {
                match find(b, a, read) {
                    Found::No => {}
                    Found::Once => found = true,
                    Found::Repeated => return Some(false),
                }
            }
            found.then(|| !reevaluates(*id))
        }
        Stmt::If { cond, .. } => match find(b, *cond, read) {
            Found::No => None,
            Found::Once => Some(true),
            Found::Repeated => Some(false),
        },
        _ => None,
    }
}

fn substitute_into(b: &mut Builder, s: &mut Stmt, read: &Expr, with: ExprId) {
    match s {
        Stmt::Action { args, .. } => {
            for a in args.iter_mut() {
                *a = replace(b, *a, read, with, &mut Memo::default());
            }
        }
        Stmt::If { cond, .. } => {
            *cond = replace(b, *cond, read, with, &mut Memo::default());
        }
        _ => unreachable!("receives() accepts only actions and Ifs"),
    }
}

struct Pass<'a> {
    uses: Vec<Uses>,
    locals: &'a mut [Local],
    /// [`Lowered::calls`].
    calls: &'a mut [(u32, u32, u32, u32)],
    done: u32,
    /// [`reads_of`]'s results, by node.
    reads: FxHashMap<ExprId, Reads>,
    shapes: crate::groups::Shapes,
}

impl Pass<'_> {
    /// The callee whose pooled result slot (`lower::settle_calls`)
    /// `reads` contains, if any.
    fn pooled_result(&self, l: usize, reads: &[(VarScope, u16)]) -> Option<u32> {
        let owner = self.locals[l].owner;
        reads.iter().find_map(|&(_, idx)| {
            let x = local_of(idx).and_then(|x| self.locals.get(x))?;
            (x.conv && !x.pinned && x.owner != owner).then_some(x.owner)
        })
    }

    /// Whether `s` writes a pooled parameter of a subroutine other than
    /// `callee`. Each callee's slots are kept clear of its caller's locals,
    /// not of another callee's: in `pair(x, f())`, `pair`'s parameters may
    /// share a slot with `f`'s result, so the result must not be read
    /// after one of them is written. Checked only for the statements
    /// passed over, not the one receiving the read: an action evaluates
    /// its arguments before it writes.
    fn writes_other_param(&self, b: &Builder, s: &Stmt, callee: u32) -> bool {
        let Some(x) = assigned_local(b, s).and_then(|x| self.locals.get(x)) else {
            return false;
        };
        x.conv && !x.pinned && x.owner != callee
    }

    fn block(&mut self, b: &mut Builder, stmts: &mut Vec<Stmt>) {
        // Substituted assignments are dropped together at the end: removing
        // each in place shifted the rest of the block, quadratic in its
        // length. `try_at` only looks forward, so they can wait.
        let mut gone = vec![false; stmts.len()];
        for i in 0..stmts.len() {
            if self.try_at(b, stmts, i) {
                gone[i] = true;
                self.done += 1;
                continue;
            }
            match &mut stmts[i] {
                Stmt::Action { .. } => {}
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    self.block(b, then);
                    for (_, body) in elifs.iter_mut() {
                        self.block(b, body);
                    }
                    if let Some(e) = els {
                        self.block(b, e);
                    }
                }
                Stmt::While { body, .. } | Stmt::For { body, .. } => self.block(b, body),
            }
        }
        if gone.contains(&true) {
            let mut i = 0;
            stmts.retain(|_| {
                i += 1;
                !gone[i - 1]
            });
        }
    }

    /// Substitutes the local set by `stmts[i]` into its only read, if that
    /// is safe. The caller removes `stmts[i]`.
    fn try_at(&mut self, b: &mut Builder, stmts: &mut [Stmt], i: usize) -> bool {
        let Some((l, value, read)) = single_set(b, &stmts[i]) else {
            return false;
        };
        let (Some(u), Some(local)) = (self.uses.get(l), self.locals.get(l)) else {
            return false;
        };
        if u.refs != 1 || local.pinned || local.removed {
            return false;
        }
        if u.reads == 0 {
            // A dead store (W0108): Workshop values have no side effects,
            // so the assignment can go whatever it computes.
            self.locals[l].removed = true;
            return true;
        }
        if u.reads != 1 {
            return false;
        }
        let (reads, random) = reads_of(b, value, &mut self.reads);
        if random {
            return false;
        }
        let pooled = self.pooled_result(l, &reads);
        for s in &mut stmts[i + 1..] {
            // The receiving statement reads its arguments before it writes,
            // so only the statements passed over can clobber the result.
            let receiving = receives(b, s, &read).is_some();
            if !receiving && pooled.is_some_and(|c| self.writes_other_param(b, s, c)) {
                return false;
            }
            match receives(b, s, &read) {
                Some(true) => {
                    let group = self.shapes.rereads(&b.prog, s);
                    if group.is_some_and(|v| reads.contains(&(VarScope::Player, v))) {
                        return false;
                    }
                    substitute_into(b, s, &read, value);
                    self.locals[l].removed = true;
                    // The value's variables do not change before the read
                    // (`transparent`), so one that is the whole value holds
                    // the local's value for the debugger.
                    self.locals[l].alias = crate::debuginfo::alias_of(
                        &b.prog,
                        overrust_workshop::special::Special::get().event_player,
                        value,
                    );
                    // The value's own locals are now read where `l` was:
                    // they must stay live, and keep their slots, until
                    // then. Otherwise a local that starts in between may
                    // share a slot with one and overwrite it.
                    let (end, ephemeral) = (self.locals[l].end, self.locals[l].ephemeral);
                    let (owner, start) = (self.locals[l].owner, self.locals[l].start);
                    for &(_, idx) in reads.iter() {
                        if let Some(x) = local_of(idx)
                            && let Some(x) = self.locals.get_mut(x)
                        {
                            x.end = x.end.max(end);
                            x.ephemeral &= ephemeral;
                            // A pooled result slot (`lower::settle_calls`),
                            // now read where `l` was: the call it is the
                            // result of lasts until then.
                            if x.conv && !x.pinned && x.owner != owner {
                                let callee = x.owner;
                                for c in self.calls.iter_mut() {
                                    if c.0 == owner && c.3 == callee && c.1 <= start && start < c.2
                                    {
                                        c.2 = c.2.max(end);
                                    }
                                }
                            }
                        }
                    }
                    return true;
                }
                Some(false) => return false,
                None if transparent(b, s, &reads) => {}
                None => return false,
            }
        }
        false
    }
}

/// Substitutes every safe single-use local. Returns how many it removed.
pub fn substitute_single_use(l: &mut Lowered) -> u32 {
    let mut uses = vec![Uses::default(); l.locals.len()];
    let mut counted = Counted {
        uses: &mut uses,
        entered: vec![0; l.b.prog.exprs.len()],
    };
    for r in &l.rules {
        r.conditions
            .iter()
            .for_each(|&c| count_expr(&l.b, c, &mut counted));
        count_block(&l.b, &r.actions, &mut counted);
    }
    let mut pass = Pass {
        uses,
        locals: &mut l.locals,
        calls: &mut l.calls,
        done: 0,
        reads: FxHashMap::default(),
        shapes: crate::groups::Shapes::of(&l.b.prog, &l.rules),
    };
    for r in l.rules.iter_mut() {
        // Removing an assignment would move where a `Skip` lands.
        if l.b.sp.counted_jumps(&r.actions) {
            continue;
        }
        pass.block(&mut l.b, &mut r.actions);
    }
    pass.done
}

#[cfg(test)]
mod tests {
    use crate::{Options, compile_str};

    /// The actions of the compiled program (rule headers stripped), made
    /// without the passes of `crate::temps`, which take locals away too.
    fn compile(body: &str) -> String {
        let passes = ["dead-temp", "copy-coalesce", "tmp-forward"]
            .into_iter()
            .fold(Options::default().passes, |p, name| p.without(name));
        let src =
            format!("global a: Number = 0;\nglobal b: Number = 0;\nrule \"r\" {{\n{body}\n}}\n");
        let c = compile_str(
            "t.ovr",
            &src,
            Options {
                passes,
                ..Options::default()
            },
        )
        .0;
        let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags));
        let start = out.find("actions").expect("actions");
        out[start..].to_string()
    }

    /// `pooled_result` takes the first pooled read, so the reads keep the
    /// order a walk meets them (as before they were memoised), each once.
    #[test]
    fn reads_keep_first_occurrence_order() {
        use overrust_workshop::build::Builder;
        use overrust_workshop::{Expr, VarIdx, VarScope};
        let mut b = Builder::new();
        let add = overrust_catalog::catalog()
            .value_by_wname("Add")
            .expect("Add");
        let g9 = b.add(Expr::Global(VarIdx(9)));
        let g2 = b.add(Expr::Global(VarIdx(2)));
        let inner = b.value(add, &[g9, g2]);
        let e = b.value(add, &[inner, g9]);
        let mut memo = Default::default();
        let (reads, random) = super::reads_of(&b, e, &mut memo);
        assert_eq!(&*reads, &[(VarScope::Global, 9), (VarScope::Global, 2)]);
        assert!(!random);
        // A memoised node gives the same answer.
        assert_eq!(&*super::reads_of(&b, e, &mut memo).0, &*reads);
    }

    #[test]
    fn single_use_local_is_written_where_it_is_read() {
        let out = compile("let d = distance_between(host_player(), vector(1, 2, 3));\na = d * 2;");
        assert!(out.contains("Global.a = Distance Between("), "{out}");
        assert!(!out.contains("_tmp") && !out.contains("Global.d"), "{out}");
    }

    #[test]
    fn substitution_moves_past_unrelated_assignments_only() {
        let out = compile("let d = a + 1;\nb = 5;\na = d;");
        assert!(out.contains("Global.a = Global.a + 1;"), "{out}");
        // `a` changes between the definition and the read: keep the local.
        let out = compile("let d = a + 1;\na = 5;\nb = d;");
        assert!(!out.contains("Global.b = Global.a + 1;"), "{out}");
    }

    #[test]
    fn substitution_stops_at_waits_randomness_and_loops() {
        let out =
            compile("let d = distance_between(host_player(), vector(1, 2, 3));\nwait(1);\na = d;");
        assert!(!out.contains("Global.a = Distance Between("), "{out}");
        let out = compile("let d = random_integer(1, 6);\nb = 5;\na = d;");
        assert!(!out.contains("Global.a = Random Integer("), "{out}");
        let out = compile(
            "let d = distance_between(host_player(), vector(1, 2, 3));\nwhile a < d { a += 1; }",
        );
        assert!(!out.contains("While(Global.a < Distance Between("), "{out}");
    }

    #[test]
    fn a_local_never_read_is_not_stored() {
        let out = compile("let d = distance_between(host_player(), vector(1, 2, 3));\na = 1;");
        assert!(!out.contains("Distance Between("), "{out}");
        assert!(out.contains("Global.a = 1;"), "{out}");
    }
}
