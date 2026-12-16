//! Variable allocation for locals.
//!
//! The Workshop has no local variables: every `let` must live in one of 128
//! global or 128 player variables. We minimise slot usage with two facts:
//!
//! 1. Within one rule, locals whose lexical live ranges do not overlap can
//!    share a slot (interval colouring).
//! 2. Actions between two waits run atomically (no other rule interleaves),
//!    so a local whose live range contains no yield point (`wait`,
//!    `wait_until`, a call of a subroutine that may wait) is *ephemeral*:
//!    its slot may be shared with ephemeral locals of every other rule. All
//!    ephemeral locals of a scope draw from one small shared pool.
//!
//! Locals that are live across a yield are *persistent* and get slots that
//! no other rule touches.
//!
//! A subroutine that never waits runs inside its caller's atomic stretch,
//! so the caller's ephemeral locals live during the call must keep their
//! slots: the callee's ephemeral locals, parameters and results are
//! coloured from an offset in the pool above them ([`call_offsets`]).

use crate::lower::{Local, Lowered, MAX_VARS, VIRTUAL_BASE};
use overrust_syntax::{Diagnostic, Diagnostics, FxHashMap, Interner, Span};
use overrust_workshop::{Expr, Stmt, VarIdx, VarScope};

#[derive(Default, Debug, Clone, Copy)]
pub struct AllocStats {
    pub global_slots: u32,
    pub player_slots: u32,
    pub shared_global: u32,
    pub shared_player: u32,
    /// Global variables the finished program declares, and how many of
    /// them are `_hoist` temporaries the optimiser added.
    pub declared_global: u32,
    pub hoisted_global: u32,
    /// Where each scope's variables go (`overrust stats --variables`).
    pub global: VarSplit,
    pub player: VarSplit,
}

/// Where one scope's Workshop variables go, before the optimiser adds its
/// temporaries: the categories add up to the scope's variables
/// ([`AllocStats::global_slots`], [`AllocStats::player_slots`]). Report
/// only: nothing here decides anything.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct VarSplit {
    /// Declared by the author (or a library) as one variable each.
    pub declared: u32,
    /// Variables the leaves of struct variables take (one per field).
    pub struct_fields: u32,
    /// Packed struct variables (`#[packed]`): one variable holds all the
    /// fields of each, so they are not in `struct_fields`.
    pub packed: u32,
    /// Slots shared by every rule's locals that live across no wait.
    pub pooled: u32,
    /// Slots of locals that live across a wait or are shown by a HUD: the
    /// rules' own.
    pub rule_locals: u32,
    /// Slots of a subroutine's parameters, results and locals that are not
    /// in the shared pool.
    pub subroutine: u32,
    /// Struct variables declared (each takes one variable per field).
    pub struct_vars: u32,
    /// Locals that went to the shared pool, to a slot of their own, and
    /// that needed no slot (their only read took the value).
    pub locals_pooled: u32,
    pub locals_exclusive: u32,
    pub locals_removed: u32,
}

impl VarSplit {
    /// The variables the categories add up to.
    #[must_use]
    pub fn total(&self) -> u32 {
        self.declared
            + self.struct_fields
            + self.packed
            + self.pooled
            + self.rule_locals
            + self.subroutine
    }
}

impl AllocStats {
    /// The counts of `prog`'s global variables, given its names before the
    /// optimiser ran.
    #[must_use]
    pub fn with_global_use(
        mut self,
        prog: &overrust_workshop::Program,
        before: &[Option<String>],
    ) -> Self {
        let named = |names: &[Option<String>], i: usize| names.get(i).is_some_and(Option::is_some);
        let mut declared = 0;
        let mut hoisted = 0;
        for (i, n) in prog.global_names.iter().enumerate() {
            let Some(n) = n else { continue };
            declared += 1;
            if !named(before, i) && n.starts_with("_hoist") {
                hoisted += 1;
            }
        }
        self.declared_global = declared;
        self.hoisted_global = hoisted;
        self
    }
}

/// Greedy interval colouring; returns a colour per input (in input order).
fn colour(intervals: &[(u32, u32)]) -> (Vec<u32>, u32) {
    let mut order: Vec<usize> = (0..intervals.len()).collect();
    order.sort_by_key(|&i| intervals[i]);
    let mut slot_end: Vec<u32> = Vec::new();
    let mut out = vec![0; intervals.len()];
    for i in order {
        let (s, e) = intervals[i];
        match slot_end.iter().position(|&end| end <= s) {
            Some(k) => {
                slot_end[k] = e;
                out[i] = k as u32;
            }
            None => {
                slot_end.push(e);
                out[i] = slot_end.len() as u32 - 1;
            }
        }
    }
    (out, slot_end.len() as u32)
}

fn sanitize(name: &str) -> String {
    let mut s: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if s.is_empty() || s.as_bytes()[0].is_ascii_digit() {
        s.insert(0, '_');
    }
    s.truncate(24);
    s
}

/// The pool offset of each owner's ephemeral colours: 0 for rules and
/// for subroutines that may wait; for one that never waits, above every
/// colour live across a call of it, transitively. `calls` holds no cycle
/// (a recursive subroutine counts as waiting), so the longest path is
/// found by relaxing the edges at most once per owner.
fn call_offsets(
    calls: &[(u32, u32, u32, u32)],
    locals: &[Local],
    by_owner: &FxHashMap<u32, Vec<usize>>,
    eph_colour: &FxHashMap<usize, u32>,
) -> FxHashMap<u32, u32> {
    // (caller, callee, colours the caller holds during the call).
    let edges: Vec<(u32, u32, u32)> = calls
        .iter()
        .map(|&(caller, lo, hi, callee)| {
            let held = (by_owner.get(&caller).into_iter().flatten())
                .filter(|&&i| locals[i].start < hi && lo < locals[i].end)
                .map(|i| eph_colour[i] + 1)
                .max()
                .unwrap_or(0);
            (caller, callee, held)
        })
        .collect();
    let mut off: FxHashMap<u32, u32> = FxHashMap::default();
    for _ in 0..=edges.len() {
        let mut changed = false;
        for &(caller, callee, held) in &edges {
            let want = off.get(&caller).copied().unwrap_or(0) + held;
            let cur = off.entry(callee).or_insert(0);
            if want > *cur {
                *cur = want;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    off
}

/// Assigns Workshop variables to locals. Ephemeral locals (not live across
/// a wait) of different rules share a pool: no action runs another rule's
/// actions mid-rule (verified in game, check A1, 2026-11-28). Other locals
/// get slots exclusive to their rule, shared only with non-overlapping
/// locals of the same rule.
/// With `isolate`, every local gets a slot of its own (see
/// `Options::isolate_locals`).
pub fn allocate(
    l: &mut Lowered,
    int: &Interner,
    isolate: bool,
    diags: &mut Diagnostics,
) -> AllocStats {
    let mut stats = AllocStats::default();
    let mut global_names: Vec<Option<String>> = vec![None; MAX_VARS];
    let mut player_names: Vec<Option<String>> = vec![None; MAX_VARS];
    for g in &l.globals {
        global_names[g.idx.0 as usize] = Some(int.resolve(g.name).to_string());
    }
    for p in &l.players {
        player_names[p.idx.0 as usize] = Some(int.resolve(p.name).to_string());
    }
    let mut mapping: FxHashMap<u16, u16> = FxHashMap::default();

    for scope in [VarScope::Global, VarScope::Player] {
        let names = if scope == VarScope::Global {
            &mut global_names
        } else {
            &mut player_names
        };
        let locals: Vec<(usize, &Local)> = l
            .locals
            .iter()
            .enumerate()
            .filter(|(_, x)| x.scope == scope && !x.removed)
            .collect();
        let mut assigned: Vec<(usize, String, bool, u32)> = Vec::new(); // (local, name, ephemeral, slot-key)

        // Ephemeral pool: colour per owner, pool size = max colours.
        let mut by_owner: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
        let mut pers_owner: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
        for &(i, loc) in &locals {
            if loc.ephemeral && !loc.pinned && !isolate && !loc.apart {
                by_owner.entry(loc.owner).or_default().push(i);
            } else {
                pers_owner.entry(loc.owner).or_default().push(i);
            }
        }
        let mut eph_colour: FxHashMap<usize, u32> = FxHashMap::default();
        let mut counts: FxHashMap<u32, u32> = FxHashMap::default();
        for (&o, list) in &by_owner {
            let iv: Vec<(u32, u32)> = list
                .iter()
                .map(|&i| (l.locals[i].start, l.locals[i].end))
                .collect();
            let (c, n) = colour(&iv);
            counts.insert(o, n);
            for (k, &i) in list.iter().enumerate() {
                eph_colour.insert(i, c[k]);
            }
        }
        // Callees of non-waiting calls above what their callers hold.
        let off = call_offsets(&l.calls, &l.locals, &by_owner, &eph_colour);
        for (&o, list) in &by_owner {
            if let Some(&d) = off.get(&o).filter(|&&d| d > 0) {
                for i in list {
                    *eph_colour.get_mut(i).unwrap() += d;
                }
            }
        }
        let pool = (counts.iter())
            .map(|(o, n)| off.get(o).copied().unwrap_or(0) + n)
            .max()
            .unwrap_or(0);
        // Persistent: per-owner colouring, exclusive slots.
        let mut pers_slot: FxHashMap<usize, u32> = FxHashMap::default();
        let mut next_pers = pool;
        let (mut rule_slots, mut sub_slots) = (0, 0);
        let mut owners: Vec<_> = pers_owner.keys().copied().collect();
        // The test's own come last: the mode's slots stay where they are.
        let apart = |o: &u32| pers_owner[o].iter().any(|&i| l.locals[i].apart);
        owners.sort_unstable_by_key(|o| (apart(o), *o));
        for o in owners {
            let list = &pers_owner[&o];
            // Pinned locals occupy their slot for the whole rule.
            let iv: Vec<(u32, u32)> = list
                .iter()
                .map(|&i| {
                    let x = &l.locals[i];
                    if x.pinned {
                        (0, u32::MAX)
                    } else {
                        (x.start, x.end)
                    }
                })
                .collect();
            let (c, n) = if isolate {
                ((0..iv.len() as u32).collect(), iv.len() as u32)
            } else {
                colour(&iv)
            };
            for (k, &i) in list.iter().enumerate() {
                pers_slot.insert(i, next_pers + c[k]);
            }
            next_pers += n;
            if o >= crate::lower::subcall::SUB_OWNER_BASE {
                sub_slots += n;
            } else {
                rule_slots += n;
            }
        }
        let total = next_pers;
        // Map logical slots to free Workshop indices.
        let free: Vec<u16> = (0..MAX_VARS as u16)
            .filter(|&i| names[i as usize].is_none())
            .collect();
        if total as usize > free.len() {
            let what = if scope == VarScope::Global {
                "global"
            } else {
                "player"
            };
            let used = Usage {
                what,
                total,
                free: free.len(),
                pool,
            };
            diags.push(out_of_variables(l, int, &used, &pers_owner));
            return stats;
        }
        let mut slot_name: Vec<Option<String>> = vec![None; total as usize];
        for &(i, loc) in &locals {
            let (slot, eph) = match eph_colour.get(&i) {
                Some(&c) => (c, true),
                None => (pers_slot[&i], false),
            };
            // A pooled parameter or result keeps its name (`f_x`): it is
            // what a reader of the output looks for at a call.
            let named = !eph || loc.conv;
            let nm = if named {
                sanitize(int.resolve(loc.name))
            } else {
                format!("_tmp{slot}")
            };
            // A slot shared by several locals is named after all of them
            // (`i_p`), as far as the Workshop's name length allows.
            match &mut slot_name[slot as usize] {
                None => slot_name[slot as usize] = Some(nm.clone()),
                Some(existing) if named && existing.starts_with("_tmp") => *existing = nm.clone(),
                Some(existing) => {
                    let joined = format!("{existing}_{nm}");
                    if named && !existing.split('_').any(|part| part == nm) && joined.len() <= 24 {
                        *existing = joined;
                    }
                }
            }
            assigned.push((i, nm, eph, slot));
        }
        // Commit names (ensuring uniqueness) and the virtual -> real mapping.
        let mut used: Vec<String> = names.iter().flatten().cloned().collect();
        for (slot, nm) in slot_name.iter().enumerate() {
            let real = free[slot];
            let mut nm = nm.clone().unwrap_or_else(|| format!("_v{slot}"));
            if used.contains(&nm) {
                let base = nm.clone();
                let mut k = 2;
                while used.contains(&nm) {
                    nm = format!("{base}_{k}");
                    k += 1;
                }
            }
            used.push(nm.clone());
            names[real as usize] = Some(nm);
        }
        for (i, _, _, slot) in &assigned {
            mapping.insert(VIRTUAL_BASE + *i as u16, free[*slot as usize]);
        }
        let shared = pool;
        let (declared_all, leaves, struct_vars, packed) = match scope {
            VarScope::Global => (
                l.globals.len() as u32,
                l.struct_leaves[0],
                l.struct_vars[0],
                l.struct_packed[0],
            ),
            VarScope::Player => (
                l.players.len() as u32,
                l.struct_leaves[1],
                l.struct_vars[1],
                l.struct_packed[1],
            ),
        };
        let split = VarSplit {
            declared: declared_all.saturating_sub(leaves),
            struct_fields: leaves.saturating_sub(packed),
            packed,
            pooled: pool,
            rule_locals: rule_slots,
            subroutine: sub_slots,
            struct_vars,
            locals_pooled: by_owner.values().map(|v| v.len() as u32).sum(),
            locals_exclusive: pers_owner.values().map(|v| v.len() as u32).sum(),
            locals_removed: l
                .locals
                .iter()
                .filter(|x| x.scope == scope && x.removed)
                .count() as u32,
        };
        match scope {
            VarScope::Global => {
                stats.global_slots = declared_all + total;
                stats.shared_global = shared;
                stats.global = split;
            }
            VarScope::Player => {
                stats.player_slots = declared_all + total;
                stats.shared_player = shared;
                stats.player = split;
            }
        }
    }

    l.local_slots = (0..l.locals.len())
        .map(|i| mapping.get(&(VIRTUAL_BASE + i as u16)).copied())
        .collect();

    // Rewrite virtual indices in the arena and in `For` statements.
    let remap = |v: &mut VarIdx| {
        if v.0 >= VIRTUAL_BASE
            && let Some(&r) = mapping.get(&v.0)
        {
            v.0 = r;
        }
    };
    for e in l.b.prog.exprs.iter_mut() {
        match e {
            Expr::Global(v) | Expr::Player(_, v) | Expr::VarRef(_, v) => remap(v),
            _ => {}
        }
    }
    fn walk(stmts: &mut [Stmt], f: &dyn Fn(&mut VarIdx)) {
        for s in stmts {
            match s {
                Stmt::For { var, body, .. } => {
                    f(var);
                    walk(body, f);
                }
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    walk(then, f);
                    for (_, b) in elifs {
                        walk(b, f);
                    }
                    if let Some(b) = els {
                        walk(b, f);
                    }
                }
                Stmt::While { body, .. } => walk(body, f),
                Stmt::Action { .. } => {}
            }
        }
    }
    for r in &mut l.rules {
        walk(&mut r.actions, &remap);
    }
    // Trim trailing unused name slots.
    while global_names.last().is_some_and(Option::is_none) {
        global_names.pop();
    }
    while player_names.last().is_some_and(Option::is_none) {
        player_names.pop();
    }
    l.b.prog.global_names = global_names;
    l.b.prog.player_names = player_names;
    stats
}

/// What one scope's locals need, for [`out_of_variables`].
struct Usage {
    what: &'static str,
    /// Slots the locals need: the pool and every persistent slot.
    total: u32,
    /// Workshop variables the declarations leave free.
    free: usize,
    /// Slots of the pool shared by locals that live across no wait.
    pool: u32,
}

/// E0500, naming where the variables go: what the declarations take, the
/// shared pool, and the bodies whose locals live across a wait (or are
/// shown by an action that keeps re-evaluating), most slots first. The
/// error points at the body that holds the most.
fn out_of_variables(
    l: &Lowered,
    int: &Interner,
    u: &Usage,
    pers_owner: &FxHashMap<u32, Vec<usize>>,
) -> Diagnostic {
    let mut holders: Vec<(u32, u32, &Vec<usize>)> = pers_owner
        .iter()
        .map(|(&o, list)| {
            let iv: Vec<(u32, u32)> = list
                .iter()
                .map(|&i| {
                    let x = &l.locals[i];
                    if x.pinned {
                        (0, u32::MAX)
                    } else {
                        (x.start, x.end)
                    }
                })
                .collect();
            (colour(&iv).1, o, list)
        })
        .collect();
    holders.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let span = holders
        .first()
        .and_then(|h| l.owners.get(&h.1))
        .map_or(Span::DUMMY, |o| o.1);
    let what = u.what;
    let mut d = Diagnostic::error(
        "E0500",
        format!(
            "out of {what} variables: locals need {} slots but only {} of {MAX_VARS} are free",
            u.total, u.free
        ),
        span,
    )
    .with_note(format!(
        "declared {what} variables take {}; locals that live across no wait share {} slots",
        MAX_VARS - u.free,
        u.pool
    ));
    for &(n, o, list) in holders.iter().take(3) {
        let body = l
            .owners
            .get(&o)
            .map_or_else(|| "generated code".to_string(), |o| o.0.clone());
        let mut names: Vec<String> = Vec::new();
        let mut temps = 0;
        for &i in list {
            let x = &l.locals[i];
            let nm = int.resolve(x.name).to_string();
            if nm.starts_with('_') {
                temps += 1;
                continue;
            }
            let nm = if x.reeval {
                format!("{nm} (shown)")
            } else {
                nm
            };
            if !names.contains(&nm) {
                names.push(nm);
            }
        }
        let more = names.len().saturating_sub(8);
        names.truncate(8);
        let mut tail = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        if temps > 0 {
            let s = if temps == 1 { "y" } else { "ies" };
            tail.push_str(&format!(", and {temps} compiler temporar{s}"));
        }
        d = d.with_note(format!(
            "{body} keeps {n} slots of its own: {}{tail}",
            names.join(", ")
        ));
    }
    let copies: Vec<String> = (l.left_copies.iter())
        .filter(|(o, _)| pers_owner.contains_key(o))
        .map(|(_, n)| format!("`{n}`"))
        .collect();
    if !copies.is_empty() {
        d = d.with_note(format!(
            "copies of {} keep their locals in global variables, for calls where there is no player to keep them on (a `left` rule, the initial value of a global, a test)",
            copies.join(", ")
        ));
    }
    d.with_help(
        "end locals before a `wait()`, read values again after it, or declare fewer variables; \
         a local marked (shown) is read by an action that keeps re-evaluating, such as HUD text",
    )
}

#[cfg(test)]
mod tests {
    use super::colour;

    #[test]
    fn interval_colouring_reuses_slots() {
        // [0,5) and [5,9) can share; [2,7) overlaps both.
        let (c, n) = colour(&[(0, 5), (5, 9), (2, 7)]);
        assert_eq!(n, 2);
        assert_eq!(c[0], c[1]);
        assert_ne!(c[0], c[2]);
    }
}
