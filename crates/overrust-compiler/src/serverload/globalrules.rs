//! O4: `Each Player` rules that use no player value become one global rule, where proved (`--experimental global-rules`).

use overrust_workshop::ir::Program;

/// Rewrites `prog`; returns how many places changed.
pub fn run(prog: &mut Program) -> usize {
    let _ = prog;
    0
}
