//! Workshop IR, emitter and element counting.

pub mod build;
pub mod count;
pub mod emit;
pub mod ir;
pub mod parse;
pub mod special;

pub use emit::{EmitOptions, emit};
pub use ir::*;
pub use parse::parse_workshop;
pub use special::Special;
