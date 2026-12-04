//! Does an outcome depend on the order of global and player rules?
//!
//! The simulator runs a tick's rules in list order, with each player rule
//! running for one player after another. The game's order of global rules
//! is measured (check E9: list order). How player rules fall among global
//! rules is not (check A23 is pending). When a global rule and a player
//! rule use the same variable in one tick, and one of them writes it, the
//! result may change with that order: the run records it, as
//! `sched.first-tick-order` in the first tick (where the first player's
//! arrival is also unknown) and `sched.order-mixed` after.
//!
//! Reads and writes are stamped per variable with the tick, so a check is
//! a few instructions and needs no clearing between ticks. The tracker
//! exists only for programs with both kinds of rule.

/// Who touched a variable this tick.
const GLOBAL_READ: u8 = 1;
const GLOBAL_WRITE: u8 = 2;
const PLAYER_READ: u8 = 4;
const PLAYER_WRITE: u8 = 8;
/// Already recorded this tick.
const REPORTED: u8 = 16;

#[derive(Clone, Debug, Default)]
pub(crate) struct Order {
    /// The kind of rule running: `Some(true)` a player rule (or code it
    /// runs), `Some(false)` a global rule, `None` the simulator itself.
    pub running: Option<bool>,
    /// Per global variable: the tick of the stamp and its flags.
    globals: Vec<(u32, u8)>,
    /// Per player variable, by player then slot.
    players: Vec<Vec<(u32, u8)>>,
}

/// A variable a rule used.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Var {
    Global(u16),
    Player(u8, u16),
}

impl Order {
    /// Records a use. True when it is the first use this tick that makes
    /// the variable order-dependent.
    pub fn touch(&mut self, var: Var, write: bool, tick: u32) -> bool {
        let Some(player) = self.running else {
            return false;
        };
        let cell = match var {
            Var::Global(i) => slot(&mut self.globals, usize::from(i)),
            Var::Player(p, i) => {
                let p = usize::from(p);
                if self.players.len() <= p {
                    self.players.resize(p + 1, Vec::new());
                }
                slot(&mut self.players[p], usize::from(i))
            }
        };
        if cell.0 != tick {
            *cell = (tick, 0);
        }
        cell.1 |= match (player, write) {
            (false, false) => GLOBAL_READ,
            (false, true) => GLOBAL_WRITE,
            (true, false) => PLAYER_READ,
            (true, true) => PLAYER_WRITE,
        };
        let f = cell.1;
        let mixed = (f & GLOBAL_WRITE != 0 && f & (PLAYER_READ | PLAYER_WRITE) != 0)
            || (f & PLAYER_WRITE != 0 && f & (GLOBAL_READ | GLOBAL_WRITE) != 0);
        if mixed && f & REPORTED == 0 {
            cell.1 |= REPORTED;
            return true;
        }
        false
    }
}

fn slot(v: &mut Vec<(u32, u8)>, i: usize) -> &mut (u32, u8) {
    if v.len() <= i {
        // Tick u32::MAX never runs: a fresh cell is stale.
        v.resize(i + 1, (u32::MAX, 0));
    }
    &mut v[i]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_write_against_the_other_kind_is_order_dependent() {
        let mut o = Order {
            running: Some(false),
            ..Order::default()
        };
        assert!(!o.touch(Var::Global(0), true, 0));
        assert!(!o.touch(Var::Global(1), false, 0));
        o.running = Some(true);
        // Both read: no order.
        assert!(!o.touch(Var::Global(1), false, 0));
        // The global rule wrote it: order matters, reported once.
        assert!(o.touch(Var::Global(0), false, 0));
        assert!(!o.touch(Var::Global(0), true, 0));
        // A new tick starts clean.
        assert!(!o.touch(Var::Global(0), false, 1));
        // A player writes what a global rule read.
        o.running = Some(false);
        assert!(!o.touch(Var::Player(3, 2), false, 1));
        o.running = Some(true);
        assert!(o.touch(Var::Player(3, 2), true, 1));
        // The simulator's own writes (chases) are nobody's.
        o.running = None;
        assert!(!o.touch(Var::Global(5), true, 1));
    }
}
