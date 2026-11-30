//! v0.9's server-load optimisations: passes on the final IR that make
//! the game do less work for the same behaviour.
//!
//! Each is an experimental flag (`crate::experimental`) until its game
//! assumption passes in game and the load harness (`verify/load/`) shows
//! the saving on the game's own reading. Every pass must leave the
//! simulated behaviour unchanged: the differential tests run each flag.
//! None changes when anything happens.

pub mod churn;
pub mod filters;
pub mod globalrules;
pub mod inspector;
pub mod living;
pub mod loops;
pub mod operands;
pub mod reeval;

use crate::experimental::Experimental;
use overrust_workshop::ir::Program;

/// The passes that need no profile, in the order they run: before
/// profiling and hoisting, so that both see their result.
pub fn rewrite(prog: &mut Program, x: &Experimental) {
    if x.living_players {
        living::run(prog);
    }
    if x.loop_builtins {
        loops::run(prog);
    }
    if x.event_filter {
        filters::run(prog);
    }
    if x.global_rules {
        globalrules::run(prog);
    }
    if x.no_churn {
        churn::run(prog);
    }
    if x.reevaluation {
        reeval::run(prog);
    }
    if x.inspector_off {
        inspector::run(prog);
    }
}
