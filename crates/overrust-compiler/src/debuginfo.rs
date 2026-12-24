//! Debug information: what the debugger needs to show a program's
//! variables in source terms.
//!
//! Lowering records every name it binds (a `let`, a parameter, a loop
//! variable, an inlined function's parameter) in a persistent list, and
//! for each statement origin the binding on top of that list: the names in
//! scope at that statement are that binding and its parents. An inlined
//! function body starts a list of its own, as name resolution does, so a
//! frame shows only its own names. The allocator then gives each local a
//! Workshop variable. This module resolves both into plain data that
//! outlives the compiler's tables.
//!
//! It is built only when [`crate::Options::debug_info`] is set.

use crate::lower::stmt::PlaceBase;
use crate::lower::structs::Leaf;
use crate::lower::{Binding, Lowered, VIRTUAL_BASE};
use crate::temps::{Held, Moved, Shown, Start, shown};
use overrust_catalog::ValueId;
use overrust_syntax::ast::{Ast, Block, Else, ItemKind, Stmt, StmtKind};
use overrust_syntax::{FxHashMap, Interner, Span};
use overrust_workshop::ir::Src;
use overrust_workshop::{Expr, ExprId, Program, VarIdx, VarScope};

/// Debug information of one compilation.
#[derive(Clone, Debug, Default)]
pub struct DebugInfo {
    /// Every binding; `parent` links each to the one before it in scope.
    pub bindings: Vec<DebugBinding>,
    /// For each origin (by index into `Compilation::origins`): the top
    /// binding in scope at that statement.
    pub visible: Vec<Option<u32>>,
    /// For each origin: the first and last positions in its body it was
    /// lowered at (`(0, 0)` when unknown), to tell whether a local is live
    /// there.
    pub pos: Vec<(u32, u32)>,
    /// The program's enums: name, and each variant's name and value.
    pub enums: Vec<(String, Vec<(String, f64)>)>,
    /// Functions and rules of the source, with their spans, innermost
    /// lookup first: a position's frame is named after the smallest one
    /// containing it.
    pub items: Vec<(String, Span)>,
    /// Global and player variables of struct type, or arrays of one.
    pub struct_vars: Vec<DebugStructVar>,
    /// `continue` statements. OverRust never emits the game's `Continue`
    /// (it folds the statements after an `if` that continues into the
    /// branches that fall through), so these lines have no action.
    pub continues: Vec<Span>,
    /// The Workshop variables that hold state the source declares: every
    /// `global` and `player` variable, and each leaf field variable of one
    /// of struct type or an array of structs. Everything else (locals,
    /// parameters, results, hoisted and inlined temporaries) is the
    /// compiler's choice, so a comparison of two builds compares only these.
    pub state: Vec<(VarScope, String)>,
    /// Re-entering calls that save the caller's values on a stack (A3).
    /// An outer frame suspended at such a call keeps those values on the
    /// stack, not in their variables.
    pub spills: Vec<DebugSpill>,
    /// By origin: the body (an owner of locals) it is in.
    pub(crate) bodies: Vec<u32>,
    /// What each statement writes (`debugwrites.rs`).
    pub(crate) writes: FxHashMap<(u32, bool, u16), Vec<(u32, u32)>>,
}

/// A call back into its own recursion cycle that saves values (A3):
///
/// ```text
/// Modify Variable(stack, Append To Array, Array(v1, ..., vn))  // before the argument writes
/// ...argument writes...
/// Call Subroutine(callee)
/// v1 = Value In Array(stack, Count Of(stack) - n)               // exactly n + 1 actions
/// ...                                                           // after the call
/// stack = Array Slice(stack, 0, Count Of(stack) - n)
/// ```
///
/// The push and pop map to the call's origin. Frames nest, so an outer
/// frame's values are found from the top of the stack: walk the suspended
/// frames from the innermost outwards; each owns the `n` elements below
/// those of the frames inside it. A frame stopped after its push and
/// before its pop has its own values on top too.
#[derive(Clone, Debug)]
pub struct DebugSpill {
    /// The origin of the `Call Subroutine` action (index into
    /// `Compilation::origins`), and which call of that origin in the body
    /// it is, in emission order from 0 (an inlined function can make one
    /// origin call twice).
    pub origin: u32,
    pub nth: u32,
    /// The calling body (`fn fact`) and the subroutine called (`fn fact`).
    pub body: String,
    pub callee: String,
    /// The stack variable (for `Player`, of the event player).
    pub stack: (VarScope, u16),
    /// The values saved, in push order.
    pub values: Vec<DebugSpilled>,
}

/// One saved value: the binding it is (an index into
/// [`DebugInfo::bindings`]) and, for a struct, the leaf (`center.x`);
/// `None` for a compiler temporary, named by `path`.
///
/// A temporary that is an exact copy of a binding's value at the call
/// (`fact`'s `_t = n` before `n * fact(n - 1)`) has `copy_of`: that
/// binding, with `path` naming its leaf (`""` for a scalar), so the
/// debugger can show the saved value as the binding's in the caller's
/// frame. `copy_of` is `Some` only when `binding` is `None`.
#[derive(Clone, Debug)]
pub struct DebugSpilled {
    pub binding: Option<u32>,
    pub path: String,
    pub copy_of: Option<u32>,
}

/// A global or player variable of struct type (`zone: Zone`) or an array of
/// structs (`zones: Array<Zone>`): one Workshop variable per leaf field.
/// For an array, each field's variable holds that field of every element.
#[derive(Clone, Debug)]
pub struct DebugStructVar {
    pub name: String,
    pub scope: VarScope,
    /// `Zone`, or `[Zone]` for an array.
    pub ty: DebugTy,
    /// Leaf field path (`center`, `pos.x`), its type (of one element), and
    /// its Workshop variable; for a packed variable, its index in
    /// [`Self::packed`].
    pub fields: Vec<(String, DebugTy, u16)>,
    /// `#[packed]` (Phase II A5): the one Workshop variable that holds
    /// every field, field `k` at index `k`.
    pub packed: Option<u16>,
}

#[derive(Clone, Debug)]
pub struct DebugBinding {
    pub name: String,
    /// Where the source declares it; `None` for names the compiler makes.
    pub decl: Option<Span>,
    pub parent: Option<u32>,
    pub ty: DebugTy,
    pub value: DebugValue,
}

/// A source type, as far as showing a value needs it.
#[derive(Clone, Debug)]
pub struct DebugTy {
    /// `Number`, `Zone`, `[Player]`, ...
    pub name: String,
    /// The enum (an index into [`DebugInfo::enums`]) of an enum type or an
    /// array of one: its numbers are shown as variant names.
    pub enum_of: Option<u16>,
}

/// The variable a name stands for when the compiler put the variable's
/// reading in place of the name.
#[derive(Clone, Copy, Debug)]
pub enum Alias {
    /// A local (by its index in `Lowered::locals`).
    Local(u32),
    /// A declared variable (of the event player, for `Player`).
    Var(VarScope, u16),
    /// A declared variable that holds the local's value from the local's
    /// start to the copy that stood at this origin (`copy-coalesce`), and
    /// may be given another after it. The local's own end may be later: a
    /// read that was dropped still counts there.
    UntilCopy(VarScope, u16, Src),
}

/// No body: see [`DebugValue::Local`].
pub const NO_BODY: u32 = u32::MAX;

/// Where a binding's value is.
#[derive(Clone, Debug)]
pub enum DebugValue {
    /// In a Workshop variable: a global, or a player variable of the event
    /// player.
    Var(VarScope, u16),
    /// In a variable it shares with other locals of its body (and, between
    /// waits, of other rules): its value only at the positions
    /// `(start, until]` of its body, from its first assignment until the
    /// next local in the variable starts (its last use, when the variable
    /// is shared between rules). [`DebugInfo::at`] makes it a `Var` there
    /// and `NotLive` elsewhere. Last, the body of the local the variable is
    /// for ([`NO_BODY`] if not known): a subroutine's, for a name that
    /// stands for its result.
    Local(VarScope, u16, u32, u32, u32),
    /// A local whose variable may hold another local's value here (before
    /// its first assignment, or after its last use).
    NotLive,
    /// A struct: one value per leaf field (`centre`, `pos.x`, ...).
    Struct(Vec<(String, DebugTy, DebugValue)>),
    /// A constant the compiler put in place of the name.
    Const(String),
    /// Replaced by its value where it is used: there is no variable to read.
    Inlined,
    /// Element `index` of a Workshop variable: a value a re-entering call
    /// saved on its stack ([`DebugInfo::spills`]). The compiler never
    /// emits it; the debugger puts it in place of the binding's own value
    /// in a frame whose values are on the stack.
    Element(VarScope, u16, u32),
    /// Element `index` of a variable shared with other locals: a field of
    /// a packed struct local (A5). Like [`Self::Local`], only at the
    /// positions `(start, until]`; [`DebugInfo::at`] makes it an `Element`
    /// there and `NotLive` elsewhere.
    LocalElement(VarScope, u16, u32, u32, u32, u32),
}

/// `prog` is the finished program, and `moved` what `tmp-forward` took.
pub(crate) fn build(
    l: &Lowered,
    ast: &Ast,
    int: &Interner,
    prog: &Program,
    moved: &[Moved],
) -> DebugInfo {
    let vis = &l.vis;
    let origins = prog.origins.len();
    let slots = Slots {
        until: intact_until(l),
        shown: shown(l, prog, moved),
        first: first_positions(l),
        held: Held::new(l, prog),
        starts: node_starts(l),
    };
    let ty_of = |i: usize| DebugTy {
        name: vis.type_names[i].clone(),
        enum_of: vis.type_enums[i],
    };
    let bindings = vis
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| DebugBinding {
            name: int.resolve(n.name).to_string(),
            decl: n.decl,
            parent: n.parent,
            ty: ty_of(i),
            value: value_of(l, &slots, n.binding, i),
        })
        .collect();
    let mut visible = vec![None; origins];
    let mut pos = vec![(0, 0); origins];
    let mut bodies = vec![0; origins];
    for (&(src, top, at), &owner) in vis.at.iter().zip(&vis.at_owner) {
        if let Some(k) = src.index().filter(|&k| k < origins) {
            visible[k] = top;
            bodies[k] = owner;
            // A statement lowered more than once (a loop's condition):
            // a local is live there only if live at each.
            pos[k] = match pos[k] {
                (0, 0) => (at, at),
                (lo, hi) => (lo.min(at), hi.max(at)),
            };
        }
    }
    DebugInfo {
        bindings,
        visible,
        pos,
        bodies,
        writes: crate::debugwrites::writes(l, prog),
        enums: vis.enums.clone(),
        items: items(ast, int),
        struct_vars: vis.struct_vars.clone(),
        continues: continues(ast),
        state: declared_state(l, int),
        spills: spills(l, int),
    }
}

/// [`DebugInfo::spills`].
fn spills(l: &Lowered, int: &Interner) -> Vec<DebugSpill> {
    let vis = &l.vis;
    // Where each local is shown: a binding of its own, or a struct leaf.
    let shown = |id: u32| -> DebugSpilled {
        for (i, n) in vis.nodes.iter().enumerate() {
            match n.binding {
                Binding::Local(x) if x == id => {
                    return DebugSpilled {
                        binding: Some(i as u32),
                        path: String::new(),
                        copy_of: None,
                    };
                }
                Binding::Agg(a) => {
                    let Some(agg) = vis.agg_binds.get(a as usize) else {
                        continue;
                    };
                    for (k, leaf) in agg.leaves.iter().enumerate() {
                        if let Leaf::P(p) = leaf
                            && p.index.is_none()
                            && matches!(p.base, PlaceBase::Local(x) if x == id)
                        {
                            let path = (vis.leaf_names.get(i))
                                .and_then(|v| v.get(k))
                                .map_or_else(|| k.to_string(), |(n, _)| n.clone());
                            return DebugSpilled {
                                binding: Some(i as u32),
                                path,
                                copy_of: None,
                            };
                        }
                    }
                }
                _ => {}
            }
        }
        DebugSpilled {
            binding: None,
            path: int.resolve(l.locals[id as usize].name).to_string(),
            copy_of: None,
        }
    };
    // A temporary that copies a shown binding is shown as that binding.
    let saved = |id: u32, copy: Option<u32>| -> DebugSpilled {
        let own = shown(id);
        if own.binding.is_some() {
            return own;
        }
        match copy.map(&shown) {
            Some(DebugSpilled {
                binding: Some(b),
                path,
                ..
            }) => DebugSpilled {
                binding: None,
                path,
                copy_of: Some(b),
            },
            _ => own,
        }
    };
    let owner = |o: u32| (l.owners.get(&o)).map_or_else(String::new, |(n, _)| n.clone());
    (l.spills.iter())
        .filter_map(|s| {
            let stack = l.local_slots.get(s.stack as usize).copied().flatten()?;
            Some(DebugSpill {
                origin: s.src.index()? as u32,
                nth: s.nth,
                body: owner(s.owner),
                callee: owner(crate::lower::SUB_OWNER_BASE + s.callee as u32),
                stack: (l.locals[s.stack as usize].scope, stack),
                values: (s.locals.iter())
                    .enumerate()
                    .map(|(k, &id)| saved(id, s.copies.get(k).copied().flatten()))
                    .collect(),
            })
        })
        .collect()
}

/// [`DebugInfo::state`]: the declared variables, struct leaves included
/// (`lower` gives each leaf a variable of its own in the same lists).
fn declared_state(l: &Lowered, int: &Interner) -> Vec<(VarScope, String)> {
    let named =
        |scope: VarScope| move |v: &crate::lower::VarInfo| (scope, int.resolve(v.name).to_string());
    l.globals
        .iter()
        .map(named(VarScope::Global))
        .chain(l.players.iter().map(named(VarScope::Player)))
        .collect()
}

/// The spans of every `continue` statement of the source.
fn continues(ast: &Ast) -> Vec<Span> {
    fn block(b: &Block, out: &mut Vec<Span>) {
        for s in &b.stmts {
            stmt(s, out);
        }
    }
    fn stmt(s: &Stmt, out: &mut Vec<Span>) {
        match &s.kind {
            StmtKind::Continue => out.push(s.span),
            StmtKind::If { then, els, .. } => {
                block(then, out);
                match els {
                    Some(Else::Block(b)) => block(b, out),
                    Some(Else::If(s)) => stmt(s, out),
                    None => {}
                }
            }
            StmtKind::While { body, .. }
            | StmtKind::For { body, .. }
            | StmtKind::Loop { body }
            | StmtKind::LetElse { els: body, .. }
            | StmtKind::Block(body) => block(body, out),
            StmtKind::Match { arms, .. } => {
                for a in arms {
                    block(&a.body, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for item in &ast.items {
        match &item.kind {
            ItemKind::Fn(f) => block(&f.body, &mut out),
            ItemKind::Rule(r) => block(&r.body, &mut out),
            ItemKind::Impl { items, .. } => {
                for m in items {
                    if let ItemKind::Fn(f) = &m.kind {
                        block(&f.body, &mut out);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// For each local: the last position its variable still holds its value,
/// past its last use: until the next local of its body in the same
/// variable starts. A variable shared with other rules' locals (the pool of
/// those not live across a wait) may change at any wait: its last use.
fn intact_until(l: &Lowered) -> Vec<u32> {
    let mut by_slot: FxHashMap<(bool, u16), Vec<usize>> = FxHashMap::default();
    for (i, loc) in l.locals.iter().enumerate() {
        if loc.removed {
            continue;
        }
        if let Some(slot) = l.local_slots.get(i).copied().flatten() {
            by_slot
                .entry((loc.scope == VarScope::Global, slot))
                .or_default()
                .push(i);
        }
    }
    let mut until: Vec<u32> = l.locals.iter().map(|x| x.end).collect();
    for ids in by_slot.values() {
        for &i in ids {
            let me = &l.locals[i];
            if me.ephemeral && !me.pinned {
                continue;
            }
            let mut bound = u32::MAX;
            for &j in ids {
                let other = &l.locals[j];
                if j == i || other.start < me.end {
                    continue;
                }
                if other.owner != me.owner {
                    bound = me.end;
                    break;
                }
                bound = bound.min(other.start);
            }
            until[i] = bound.max(me.end);
        }
    }
    until
}

/// By local: how long its variable holds its value ([`intact_until`]), and
/// where the value is.
struct Slots {
    until: Vec<u32>,
    shown: Vec<Shown>,
    /// By origin: the first position of its statement.
    first: FxHashMap<usize, u32>,
    /// Until where a variable in a name's place holds its value.
    held: Held,
    /// By binding: where it starts.
    starts: Vec<Option<Start>>,
}

/// By binding: where the first statement that sees it is.
fn node_starts(l: &Lowered) -> Vec<Option<Start>> {
    let vis = &l.vis;
    let mut out: Vec<Option<Start>> = vec![None; vis.nodes.len()];
    let earlier = |x: &mut Option<Start>, y: Start| {
        if x.is_none_or(|x| y.at < x.at) {
            *x = Some(y);
        }
    };
    for (&(_, top, at), &owner) in vis.at.iter().zip(&vis.at_owner) {
        if let Some(x) = top.and_then(|t| out.get_mut(t as usize)) {
            earlier(
                x,
                Start {
                    owner,
                    at: at.saturating_sub(1),
                },
            );
        }
    }
    // A statement that sees a binding sees the ones made before it.
    for i in (0..out.len()).rev() {
        if let (Some(y), Some(p)) = (out[i], vis.nodes[i].parent) {
            earlier(&mut out[p as usize], y);
        }
    }
    out
}

/// `v`, another variable shown for the name `node`, for as long as it
/// holds the name's value.
fn while_held(slots: &Slots, v: DebugValue, node: usize) -> DebugValue {
    let Some(start) = slots.starts.get(node).copied().flatten() else {
        return v;
    };
    let (scope, var, from, to, of) = match v {
        DebugValue::Var(scope, var) => (scope, var, start.at, None, NO_BODY),
        DebugValue::Local(scope, var, from, to, of) => {
            (scope, var, from.max(start.at), Some(to), of)
        }
        v => return v,
    };
    let until = slots.held.until((scope, var), start);
    match (until, to) {
        (None, None) => DebugValue::Var(scope, var),
        (Some(x), None) | (None, Some(x)) => DebugValue::Local(scope, var, from, x, of),
        (Some(x), Some(y)) => DebugValue::Local(scope, var, from, x.min(y), of),
    }
}

fn first_positions(l: &Lowered) -> FxHashMap<usize, u32> {
    let mut out: FxHashMap<usize, u32> = FxHashMap::default();
    for &(src, _, at) in &l.vis.at {
        if let Some(k) = src.index() {
            out.entry(k).and_modify(|x| *x = at.min(*x)).or_insert(at);
        }
    }
    out
}

fn value_of(l: &Lowered, slots: &Slots, b: Binding, node: usize) -> DebugValue {
    match b {
        Binding::Local(id) => of_local(l, slots, id, node),
        Binding::Value(..) => match l.vis.aliases.get(node).copied().flatten() {
            _ if matches!(l.vis.consts.get(node), Some(Some(_))) => {
                constant(l.vis.consts.get(node))
            }
            Some(alias) => {
                let v = match alias {
                    Alias::Local(id) => local(l, slots, id),
                    Alias::Var(scope, v) | Alias::UntilCopy(scope, v, _) => {
                        DebugValue::Var(scope, v)
                    }
                };
                while_held(slots, v, node)
            }
            None => DebugValue::Inlined,
        },
        Binding::Agg(a) => {
            let Some(agg) = l.vis.agg_binds.get(a as usize) else {
                return DebugValue::Inlined;
            };
            let names = &l.vis.leaf_names[node];
            DebugValue::Struct(
                agg.leaves
                    .iter()
                    .enumerate()
                    .map(|(k, leaf)| {
                        let (name, ty) = names.get(k).cloned().unwrap_or_else(|| {
                            (
                                format!("{k}"),
                                DebugTy {
                                    name: String::new(),
                                    enum_of: None,
                                },
                            )
                        });
                        let v = match leaf {
                            Leaf::P(p) if p.index.is_none() => match p.base {
                                PlaceBase::Local(id) => of_local(l, slots, id, node),
                                PlaceBase::Global(v) => {
                                    let v = DebugValue::Var(VarScope::Global, v.0);
                                    while_held(slots, v, node)
                                }
                                PlaceBase::Player(_, v) => {
                                    let v = DebugValue::Var(VarScope::Player, v.0);
                                    while_held(slots, v, node)
                                }
                            },
                            // A field of a packed struct local (A5).
                            Leaf::P(p) => match (
                                p.base,
                                l.vis
                                    .leaf_index
                                    .get(node)
                                    .and_then(|v| v.get(k))
                                    .copied()
                                    .flatten(),
                            ) {
                                (PlaceBase::Local(id), Some(k)) => match local(l, slots, id) {
                                    DebugValue::Var(sc, slot) => DebugValue::Element(sc, slot, k),
                                    DebugValue::Local(sc, slot, start, to, of) => {
                                        DebugValue::LocalElement(sc, slot, k, start, to, of)
                                    }
                                    _ => DebugValue::Inlined,
                                },
                                _ => DebugValue::Inlined,
                            },
                            Leaf::V(..) => {
                                constant(l.vis.leaf_consts.get(node).and_then(|c| c.get(k)))
                            }
                        };
                        (name, ty, v)
                    })
                    .collect(),
            )
        }
        Binding::Lambda { .. } | Binding::Closure(_) => DebugValue::Inlined,
    }
}

/// The local `id` as the name `node` shows it.
fn of_local(l: &Lowered, slots: &Slots, id: u32, node: usize) -> DebugValue {
    let v = local(l, slots, id);
    match l.locals.get(id as usize) {
        // The writes of the variable a copy went to are the local's own.
        Some(x) if x.removed && !matches!(x.alias, Some(Alias::UntilCopy(..))) => {
            while_held(slots, v, node)
        }
        _ => v,
    }
}

fn local(l: &Lowered, slots: &Slots, id: u32) -> DebugValue {
    // A removed local stands for the variable put in its place, which may
    // itself be a removed local: follow a short chain.
    let mut id = id;
    for _ in 0..8 {
        let Some(loc) = l.locals.get(id as usize) else {
            return DebugValue::Inlined;
        };
        if !loc.removed {
            match slots.shown.get(id as usize) {
                Some(Shown::In((scope, v))) => {
                    return DebugValue::Local(*scope, *v, loc.start, loc.end, loc.owner);
                }
                Some(Shown::Lost) => return DebugValue::Inlined,
                _ => {}
            }
            return match l.local_slots.get(id as usize).copied().flatten() {
                // Pinned locals keep their variable for the whole rule.
                Some(slot) if loc.pinned => DebugValue::Var(loc.scope, slot),
                Some(slot) => {
                    let to = slots.until.get(id as usize).copied().unwrap_or(loc.end);
                    DebugValue::Local(loc.scope, slot, loc.start, to, loc.owner)
                }
                None => DebugValue::Inlined,
            };
        }
        match loc.alias {
            Some(Alias::Local(next)) => id = next,
            Some(Alias::Var(scope, v)) => return DebugValue::Var(scope, v),
            Some(Alias::UntilCopy(scope, v, src)) => {
                // Up to the statement after the copy, which has not run
                // yet when the debugger stops there; not even that far if
                // it is in a loop that changes the variable.
                let Some(&at) = src.index().and_then(|k| slots.first.get(&k)) else {
                    return DebugValue::Inlined;
                };
                let copied = Start {
                    owner: loc.owner,
                    at,
                };
                let until = slots.held.until((scope, v), copied).unwrap_or(at + 1);
                return DebugValue::Local(
                    scope,
                    v,
                    loc.start,
                    loc.end.min(at + 1).min(until),
                    NO_BODY,
                );
            }
            None => return DebugValue::Inlined,
        }
    }
    DebugValue::Inlined
}

/// The variable `e` reads, when it is a plain reading of one (a global, or
/// a variable of the event player).
pub(crate) fn alias_of(prog: &Program, event_player: ValueId, e: ExprId) -> Option<Alias> {
    let var = |v: VarIdx, scope| {
        if v.0 == u16::MAX {
            None
        } else if v.0 >= VIRTUAL_BASE {
            Some(Alias::Local(u32::from(v.0 - VIRTUAL_BASE)))
        } else {
            Some(Alias::Var(scope, v.0))
        }
    };
    match prog.expr(e) {
        Expr::Global(v) => var(*v, VarScope::Global),
        Expr::Player(p, v) => match prog.expr(*p) {
            Expr::Value(id, args) if *id == event_player && args.is_empty() => {
                var(*v, VarScope::Player)
            }
            _ => None,
        },
        _ => None,
    }
}

fn constant(text: Option<&Option<String>>) -> DebugValue {
    match text {
        Some(Some(t)) => DebugValue::Const(t.clone()),
        _ => DebugValue::Inlined,
    }
}

/// Rules and functions (methods included), with their spans.
fn items(ast: &Ast, int: &Interner) -> Vec<(String, Span)> {
    let mut out = Vec::new();
    for item in &ast.items {
        match &item.kind {
            ItemKind::Fn(f) => out.push((int.resolve(f.name.sym).to_string(), item.span)),
            ItemKind::Rule(r) => {
                let name = r
                    .name
                    .as_ref()
                    .map_or_else(|| "rule".to_string(), |(n, _)| format!("rule \"{n}\""));
                out.push((name, item.span));
            }
            ItemKind::Impl { ty, items, .. } => {
                for m in items {
                    if let ItemKind::Fn(f) = &m.kind {
                        let name = format!("{}::{}", int.resolve(ty.sym), int.resolve(f.name.sym));
                        out.push((name, m.span));
                    }
                }
            }
            _ => {}
        }
    }
    // Smallest first, so that the first containing a position is the
    // innermost.
    out.sort_by_key(|(_, s)| s.hi - s.lo);
    out
}

impl DebugInfo {
    /// The bindings in scope at an origin, innermost (most recent) first.
    /// A name declared twice shows only its innermost binding.
    pub fn in_scope(&self, origin: usize) -> Vec<&DebugBinding> {
        let mut out: Vec<&DebugBinding> = Vec::new();
        let mut at = self.visible.get(origin).copied().flatten();
        while let Some(i) = at {
            let Some(b) = self.bindings.get(i as usize) else {
                break;
            };
            if !out.iter().any(|o| o.name == b.name) {
                out.push(b);
            }
            at = b.parent;
        }
        out
    }

    /// A binding's value as seen at an origin: a local's variable where
    /// the local is live, [`DebugValue::NotLive`] where the variable may
    /// hold another local's value: by position, and by `writers`, the
    /// origins of the actions that gave a variable the value it has, where
    /// known. A stop may come after code that is later in the body: at the
    /// head of a loop, at the end of a block, in a call inlined into the
    /// statement.
    pub fn at<'w>(
        &self,
        origin: usize,
        writers: &dyn Fn(VarScope, u16) -> Option<&'w [u32]>,
        v: &DebugValue,
    ) -> DebugValue {
        let live = |(scope, slot): (VarScope, u16), start: u32, end: u32, of: u32| {
            let (lo, hi) = self.pos.get(origin).copied().unwrap_or((0, 0));
            (lo == 0 || (start < lo && hi <= end))
                && !writers(scope, slot).is_some_and(|w| {
                    let taken = |&w| self.taken(origin, w, (scope, slot), (start, end), of);
                    !w.is_empty() && w.iter().all(taken)
                })
        };
        match v {
            DebugValue::Local(scope, slot, start, end, of) => {
                if live((*scope, *slot), *start, *end, *of) {
                    DebugValue::Var(*scope, *slot)
                } else {
                    DebugValue::NotLive
                }
            }
            DebugValue::LocalElement(scope, slot, k, start, end, of) => {
                if live((*scope, *slot), *start, *end, *of) {
                    DebugValue::Element(*scope, *slot, *k)
                } else {
                    DebugValue::NotLive
                }
            }
            DebugValue::Struct(fields) => DebugValue::Struct(
                fields
                    .iter()
                    .map(|(n, t, f)| (n.clone(), t.clone(), self.at(origin, writers, f)))
                    .collect(),
            ),
            v => v.clone(),
        }
    }

    /// Did the statement at origin `writer` give `var` to another local than
    /// the one of the body `of` that is live at `(start, end]`: a later one,
    /// or one of another body (a subroutine's)? `false` when that is not
    /// known. A later one may start in the statement that reads it last.
    fn taken(
        &self,
        origin: usize,
        writer: u32,
        var: (VarScope, u16),
        (start, end): (u32, u32),
        of: u32,
    ) -> bool {
        let Some(&body) = self.bodies.get(origin) else {
            return false;
        };
        let later = |from| from > start && from + 1 >= end;
        self.writes
            .get(&(writer, var.0 == VarScope::Global, var.1))
            .is_some_and(|w| {
                w.iter().all(|&(owner, from)| {
                    if owner == of || of == NO_BODY {
                        // Positions of two bodies do not compare.
                        owner == body && later(from)
                    } else {
                        true
                    }
                })
            })
    }

    /// The rule or function a source position is in.
    pub fn item_at(&self, pos: u32) -> Option<&str> {
        self.items
            .iter()
            .find(|(_, s)| s.lo <= pos && pos < s.hi)
            .map(|(n, _)| n.as_str())
    }
}
