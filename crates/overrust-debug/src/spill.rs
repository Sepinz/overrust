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

use crate::map::DebugMap;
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
/// and on which call of that origin in the list it is.
fn spill_of<'a>(
    map: &DebugMap,
    debug: &'a DebugInfo,
    list: usize,
    entry: usize,
) -> Option<&'a DebugSpill> {
    let o = origin(map, list, entry)?;
    let nth = (0..entry)
        .filter(|&j| is_call(map, list, j) && origin(map, list, j) == Some(o))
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
        let pushed = push_of(map, list, c, o).is_some_and(|p| p < entry);
        // The pop is the `n` reads and the slice right after the call.
        if pushed && entry <= c + spill.values.len() + 1 {
            return Some(spill);
        }
    }
    None
}

/// The push of the call at `call`: the nearest `Modify Variable` before
/// it with the same origin (only argument writes come between).
fn push_of(map: &DebugMap, list: usize, call: usize, o: u32) -> Option<usize> {
    let cat = overrust_catalog::catalog();
    let modify = [
        cat.action_by_ident("modify_global_var"),
        cat.action_by_ident("modify_player_var"),
    ];
    (0..call).rev().take_while(|&j| origin(map, list, j) == Some(o)).find(|&j| {
        matches!(map.kind(list, j), Some(EntryKind::Action { id, .. }) if modify.contains(&Some(id)))
    })
}
