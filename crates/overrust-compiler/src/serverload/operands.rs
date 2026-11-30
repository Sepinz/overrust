//! O2: the operands of pure `And` and `Or` values, cheapest and most
//! decisive first, by profile (`--experimental operand-order`).

use overrust_workshop::ir::Program;
use overrust_workshop::sim::Profile;

/// Rewrites `prog` with the profile `profile` of it; returns how many
/// places changed.
pub fn run(prog: &mut Program, profile: &Profile) -> usize {
    let _ = (prog, profile);
    0
}
