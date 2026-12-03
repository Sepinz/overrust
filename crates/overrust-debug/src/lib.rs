//! A source-level debugger for OverRust programs (and Workshop text),
//! built on the Workshop simulator.
//!
//! - [`map`]: where each simulated action comes from in the source.
//! - [`expr`]: the expressions of watches, conditions and `print`.
//! - [`engine`]: breakpoints, stepping, watchpoints, exception stops,
//!   reverse execution by replay, and the paused state's variables.
//! - [`session`]: the engine on a worker thread, driven by commands.
//! - [`prepare`]: compiling a file for debugging.
//! - [`dap`]: the Debug Adapter Protocol, for editors.
//! - [`repl`]: a command-line debugger (scriptable).
//! - [`trace`]: execution traces of whole runs.

pub mod dap;
pub mod engine;
pub mod expr;
pub mod map;
pub mod prepare;
pub mod repl;
pub mod session;
pub mod spill;
pub mod trace;
