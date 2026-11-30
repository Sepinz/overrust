//! O10: `Disable Inspector Recording` at the start of a mode that never enables it (`--experimental inspector-off`).

use overrust_workshop::ir::Program;

/// Rewrites `prog`; returns how many places changed.
pub fn run(prog: &mut Program) -> usize {
    let _ = prog;
    0
}
