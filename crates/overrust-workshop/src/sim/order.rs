//! Does an outcome depend on the order of global and player rules?
//!
//! Each tick the simulator resumes the waits that end in it, then checks
//! the global rules and then the player rules, each in list order and
//! each player rule for one player after another (`Order::ResumedFirst`,
//! from schedule.ow Q2 with one player in game). The game's order of
//! global rules is measured (check E9: list order), and so is the first
//! tick's: the global rules' first pass runs before any player is present
//! (`s1-init-order`). The rest is derived from one observation. When a global rule and a player rule use the
//! same variable in one tick after the first, and one of them writes it,
//! the result may change with that order: the run records it as
//! `sched.order-mixed`.
//!
//! The players join about a second after the first pass, at a tick that
//! varies from run to run (49 to 84 ticks measured); the simulator picks
//! one (`Join`). A tick earlier or later, the first player's rules run
//! before or after the global rules' pass of the tick they join in. A
//! variable a player rule used in the tick the first player joined and a
//! global rule used in that tick (tick 1 when they join in tick 0), one of
//! them writing it, may change with the join tick: the run records it as
//! `sched.join-tick` (the join window).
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
    /// The same for the join window, all stamped tick 0.
    window: Cells,
}

/// Stamps per variable: the tick and who touched it.
#[derive(Clone, Debug, Default)]
struct Cells {
    globals: Vec<(u32, u8)>,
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
        let cell = cell(&mut self.globals, &mut self.players, var);
        mark(cell, player, write, tick)
    }

    /// Records a use for the join window: a player rule's in tick `joined`
    /// (the tick the first player joined in), a global rule's in the same
    /// tick, or in tick 1 when they joined in tick 0. True
    /// when it is the first use that makes the variable depend on the tick
    /// the players joined in.
    pub fn touch_join(&mut self, var: Var, write: bool, tick: u32, joined: u32) -> bool {
        let Some(player) = self.running else {
            return false;
        };
        let due = if player {
            tick == joined
        } else {
            tick == joined.max(1)
        };
        if !due {
            return false;
        }
        let w = &mut self.window;
        let cell = cell(&mut w.globals, &mut w.players, var);
        mark(cell, player, write, 0)
    }
}

/// The stamp of a variable.
fn cell<'a>(
    globals: &'a mut Vec<(u32, u8)>,
    players: &'a mut Vec<Vec<(u32, u8)>>,
    var: Var,
) -> &'a mut (u32, u8) {
    match var {
        Var::Global(i) => slot(globals, usize::from(i)),
        Var::Player(p, i) => {
            let p = usize::from(p);
            if players.len() <= p {
                players.resize(p + 1, Vec::new());
            }
            slot(&mut players[p], usize::from(i))
        }
    }
}

/// Stamps a use by a player rule (`player`) or a global rule; true when it
/// is the first use this tick that makes the variable order-dependent.
fn mark(cell: &mut (u32, u8), player: bool, write: bool, tick: u32) -> bool {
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

    #[test]
    fn the_join_window_pairs_the_join_tick_with_the_globals_tick_1() {
        // Players joined in tick 0: a player write then, a global read in
        // tick 1.
        let mut o = Order {
            running: Some(true),
            ..Order::default()
        };
        assert!(!o.touch_join(Var::Global(0), true, 0, 0));
        o.running = Some(false);
        assert!(o.touch_join(Var::Global(0), false, 1, 0));
        // The globals' first pass (tick 0) is outside the window.
        assert!(!o.touch_join(Var::Global(1), true, 0, 0));
        o.running = Some(true);
        assert!(!o.touch_join(Var::Global(1), false, 0, 0));
        // Later ticks are outside it too.
        assert!(!o.touch_join(Var::Global(2), true, 2, 0));
        o.running = Some(false);
        assert!(!o.touch_join(Var::Global(2), false, 2, 0));
        // Players joining in tick 1: both in tick 1.
        let mut o = Order {
            running: Some(false),
            ..Order::default()
        };
        assert!(!o.touch_join(Var::Player(0, 0), true, 1, 1));
        o.running = Some(true);
        assert!(!o.touch_join(Var::Player(0, 0), true, 0, 1));
        assert!(o.touch_join(Var::Player(0, 0), false, 1, 1));
    }
}
