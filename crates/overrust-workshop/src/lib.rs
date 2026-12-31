//! Workshop IR, emitter and element counting.

// `sim/fidelity.rs` numbers its registry with one macro step per entry.
#![recursion_limit = "256"]

pub mod analysis;
pub mod build;
pub mod check;
pub mod count;
pub mod emit;
pub mod graph;
pub mod ir;
pub mod numbers;
pub mod parse;
pub mod read;
pub mod read_slots;
pub mod rule_size;
pub mod sim;
pub mod special;
pub mod written;

pub use emit::{EmitOptions, emit};
pub use ir::*;
pub use parse::{parse_workshop, parse_workshop_in};
pub use read::Reader;
pub use sim::simulate;
pub use special::Special;
