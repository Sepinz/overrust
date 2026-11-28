//! Workshop IR, emitter and element counting.

pub mod build;
pub mod count;
pub mod emit;
pub mod ir;
pub mod special;

pub use emit::{EmitOptions, emit};
pub use ir::*;
pub use special::Special;
