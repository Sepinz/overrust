//! Values a re-entering call saved on its stack (Phase II A3).
//!
//! A call back into its own recursion cycle pushes the caller's live
//! values on a stack before writing the callee's arguments, and pops them
//! after the call (`DebugInfo::spills`). While the callee runs, those
//! values are not in their variables, which the callee reuses: they are
//! elements of the stack. Frames nest, so each suspended frame's values
//! are found from the top of the stack: walking the frames from the
//! innermost outwards, each owns the `n` elements below those of the
//! frames inside it. Counting from the top keeps this right when a rule
//! cut off mid-recursion left stale frames at the bottom.

use crate::map::{At, DebugMap, Hand};
use overrust_compiler::debuginfo::{DebugInfo, DebugSpill};
use overrust_workshop::VarScope;
use overrust_workshop::sim::debug::EntryKind;
use std::collections::HashMap;

/// Where one frame's saved values are: `values[k]` of the spill is element
/// `base + k` of its stack variable.
#[derive(Clone, Copy, Debug)]
pub struct Placed<'a> {
    pub spill: &'a DebugSpill,
    pub base: usize,
}

/// For each physical frame of a thread (`(list, pc)`, outermost first, as
/// the simulator keeps them), the values it has on a stack, if any. `len`
/// gives a stack variable's current length.
pub fn place<'a>(
    map: &DebugMap,
    debug: &'a DebugInfo,
    frames: &[(usize, usize)],
    len: impl Fn((VarScope, u16)) -> usize,
) -> Vec<Option<Placed<'a>>> {
    let mut out = vec![None; frames.len()];
    if debug.spills.is_empty() {
        return out;
    }
    let mut taken: HashMap<(VarScope, u16), usize> = HashMap::new();
    for (k, &(list, pc)) in frames.iter().enumerate().rev() {
        let innermost = k + 1 == frames.len();
        let spill = if innermost {
            pending(map, debug, list, pc)
        } else {
            // An outer frame points past its call.
            pc.checked_sub(1)
                .filter(|&c| is_call(map, list, c))
                .and_then(|c| spill_of(map, debug, list, c))
        };
        let Some(spill) = spill else { continue };
        let n = spill.values.len();
        let used = taken.entry(spill.stack).or_insert(0);
        // A stack shorter than the frames claim: not this layout; show
        // nothing rather than another frame's values.
        let Some(base) = len(spill.stack).checked_sub(*used + n) else {
            break;
        };
        *used += n;
        out[k] = Some(Placed { spill, base });
    }
    out
}

fn is_call(map: &DebugMap, list: usize, entry: usize) -> bool {
    matches!(
        map.kind(list, entry),
        Some(EntryKind::Action { call: true, .. })
    )
}

/// The compiler's origin an action maps to (its innermost source frame).
fn origin(map: &DebugMap, list: usize, entry: usize) -> Option<u32> {
    map.chain(list, entry)
        .first()
        .map(|l| l.origin)
        .filter(|&o| o != u32::MAX)
}

/// The spill of the `Call Subroutine` at `entry`: matched on its origin
/// and on which push of that origin in the list is its.
fn spill_of<'a>(
    map: &DebugMap,
    debug: &'a DebugInfo,
    list: usize,
    entry: usize,
) -> Option<&'a DebugSpill> {
    let o = origin(map, list, entry)?;
    let push = push_of(map, debug, list, entry, o)?;
    let nth = (0..push)
        .filter(|&j| origin(map, list, j) == Some(o) && is_push(map, debug, list, j))
        .count() as u32;
    debug.spills.iter().find(|s| s.origin == o && s.nth == nth)
}

/// The innermost frame, about to run `entry`: the spill whose values it
/// has on the stack, when it is past its push (on the argument writes, the
/// call or the pop) and has not yet run the slice that ends the pop.
fn pending<'a>(
    map: &DebugMap,
    debug: &'a DebugInfo,
    list: usize,
    entry: usize,
) -> Option<&'a DebugSpill> {
    let o = origin(map, list, entry)?;
    let entries = map.lists.get(list)?.kinds.len();
    for c in (0..entries).filter(|&c| is_call(map, list, c) && origin(map, list, c) == Some(o)) {
        let Some(spill) = spill_of(map, debug, list, c) else {
            continue;
        };
        let pushed = push_of(map, debug, list, c, o).is_some_and(|p| p < entry);
        // The pop is the `n` reads and the slice right after the call.
        if pushed && entry <= c + spill.values.len() + 1 {
            return Some(spill);
        }
    }
    None
}

/// The push of the call at `call`, if it has one: the last write of a
/// stack before it, with the same origin and no other call between (only
/// argument writes come between). After a pop, that write is not a push.
fn push_of(map: &DebugMap, debug: &DebugInfo, list: usize, call: usize, o: u32) -> Option<usize> {
    (0..call)
        .rev()
        .take_while(|&j| origin(map, list, j) == Some(o) && !is_call(map, list, j))
        .find(|&j| writes_stack(map, debug, list, j))
        .filter(|&j| is_push(map, debug, list, j))
}

/// Whether the action at `entry` puts a call's values on a stack.
fn is_push(map: &DebugMap, debug: &DebugInfo, list: usize, entry: usize) -> bool {
    let cat = overrust_catalog::catalog();
    let modify = ["modify_global_var", "modify_player_var"].map(|a| cat.action_by_ident(a));
    matches!(map.kind(list, entry), Some(EntryKind::Action { id, .. }) if modify.contains(&Some(id)))
        && writes_stack(map, debug, list, entry)
}

fn writes_stack(map: &DebugMap, debug: &DebugInfo, list: usize, entry: usize) -> bool {
    let write = map.lists.get(list).and_then(|l| *l.writes.get(entry)?);
    write.is_some_and(|(global, slot)| {
        let scope = if global {
            VarScope::Global
        } else {
            VarScope::Player
        };
        debug.spills.iter().any(|s| s.stack == (scope, slot))
    })
}

/// The actions that write a parameter for the call (or the started rule)
/// after them: between them there are only actions of the same statement.
/// The pop of an earlier call of the statement is not one.
pub fn hands(map: &DebugMap) -> Vec<Vec<(usize, Hand)>> {
    let Some(debug) = &map.debug else {
        return Vec::new();
    };
    let start = overrust_catalog::catalog().action_by_ident("start_rule");
    let to = |at: At, o: u32| {
        std::iter::successors(map.after(at), |&j| map.after(j))
            .take_while(|&j| map.origin_at(j) == Some(o))
            .find_map(|(_, list, j)| match map.kind(list, j) {
                Some(EntryKind::Action { call: true, .. }) => Some(Hand::Call),
                Some(EntryKind::Action { id, .. }) if Some(id) == start => Some(Hand::Start),
                _ => None,
            })
    };
    // Shared statements are never of a rule that saves values.
    let popped = |(copy, list, entry): At, o: u32| {
        if debug.spills.is_empty() || copy != 0 {
            return false;
        }
        (0..entry)
            .rev()
            .take_while(|&j| origin(map, list, j) == Some(o))
            .find(|&j| is_call(map, list, j))
            .and_then(|c| Some((c, spill_of(map, debug, list, c)?)))
            .is_some_and(|(c, s)| entry <= c + s.values.len() + 1)
    };
    let hand = |at: At| {
        let (global, slot) = (*map.lists[at.1].writes.get(at.2)?)?;
        let scope = if global {
            VarScope::Global
        } else {
            VarScope::Player
        };
        let o = map.origin_at(at).filter(|_| debug.is_handed(scope, slot))?;
        to(at, o).filter(|_| !popped(at, o))
    };
    let mut rows = Vec::new();
    for (copy, list) in map.copies() {
        let row = map.row_of((copy, list, 0));
        rows.resize(rows.len().max(row + 1), Vec::new());
        rows[row] = (0..map.lists[list].kinds.len())
            .filter_map(|e| Some((e, hand((copy, list, e))?)))
            .collect();
    }
    rows
}
