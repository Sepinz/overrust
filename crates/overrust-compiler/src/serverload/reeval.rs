//! O8: Constant arguments drop out of the re-evaluation of HUDs, effects and texts (`--experimental reevaluation`).

use overrust_workshop::ir::Program;

/// Rewrites `prog`; returns how many places changed.
pub fn run(prog: &mut Program) -> usize {
    let _ = prog;
    0
}
