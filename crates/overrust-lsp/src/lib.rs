//! The OverRust language server.
//!
//! JSON-RPC over stdio with the protocol's `Content-Length` framing, written
//! without dependencies like the rest of the toolchain (decision D24).
//! Diagnostics come from a full compile, so the editor reports exactly what
//! `overrust build` reports; navigation, hover and completion read the
//! compiler's semantic index.

pub mod features;
pub mod json;
pub mod server;
pub mod text;

pub use server::{run, run_with};
