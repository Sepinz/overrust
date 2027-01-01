//! The OverRust language server.
//!
//! JSON-RPC over stdio with the protocol's `Content-Length` framing, written
//! without dependencies like the rest of the toolchain (decision D24).
//! Diagnostics come from a full compile, so the editor reports exactly what
//! `overrust build` reports; navigation, hover and completion read the
//! compiler's semantic index. Results are cached while the files they came
//! from are unchanged ([`cache`]); messages are read on a thread, diagnostics
//! wait for the typing to pause (except for the first change after a pause,
//! which is checked at once), and a panic in one request fails that
//! request only (see `session.rs`).

pub mod cache;
mod calls;
mod dependents;
pub mod features;
mod hints;
mod outline;
mod semantic;
pub mod server;
mod session;
pub mod text;
mod walk;

pub use server::{Config, run, run_configured, run_stdio, run_with};
