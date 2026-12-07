//! O4: `Each Player` rules that use no player value as one global rule
//! (`--experimental global-rules`). Left a no-op: no case was found that
//! the compiler can prove does what the original did, at the same moments.
//!
//! An `Ongoing - Each Player` rule has one instance per player, each with
//! its own rising edge and its own run. A global rule runs once. The two
//! differ in three ways the compiler would have to rule out:
//!
//! * **Repetition.** N instances run the actions N times in the tick the
//!   conditions turn true. `g += 1`, creating a HUD or an effect, a
//!   message, `Start Rule`: each counts. Only actions whose second run in
//!   the same tick changes nothing are candidates (setting a variable to a
//!   value that does not read it, `Start Scaling` with the same arguments).
//! * **Late joiners.** A player who joins while the conditions hold gets an
//!   instance that runs the actions again, at the moment they join. A
//!   global rule does not. The rerun is harmless only if the actions leave
//!   nothing to redo at that moment, which depends on every other rule that
//!   writes the same state in between: setting `x = 5` again undoes a
//!   change another rule made since.
//! * **No players.** With nobody in the match an `Each Player` rule never
//!   runs; a global rule does, at the start. The first instance runs only
//!   when the first player arrives, and anything that reads the state in
//!   between (a global rule, the variable's final value) sees the
//!   difference. In game the global rules' first pass runs before any
//!   player is present (`s1-init-order`, 2026-12-07), so a global rule's
//!   first run always comes before the first player's, never with it.
//!
//! A case that survives all three is an `Each Player` rule whose only
//! effect is a state no other rule writes or reads before a player exists,
//! set to a constant: rare enough in real programs
//! that a proof of it is not worth the risk of a wrong one. The
//! rules the pattern usually covers (a HUD per player made for all
//! players, a counter per player) are exactly the ones that are not
//! idempotent. See `docs/optimisation.md`.

use overrust_workshop::ir::Program;

/// Rewrites `prog`; returns how many places changed (always 0).
pub fn run(prog: &mut Program) -> usize {
    let _ = prog;
    0
}
