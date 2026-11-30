//! Package manager core for OverRust (v0.7): the `overrust.toml` manifest, versions, minimal
//! version selection, the `overrust.lock` file, content hashes and a Git-backed cache.
//!
//! Everything here is `std` only (design decision D1). Git is the user's `git` executable,
//! run as a child process with fixed arguments.

pub mod cache;
pub mod git;
pub mod hash;
pub mod lock;
pub mod manifest;
pub mod resolve;
pub mod semver;
pub mod sha256;
pub mod toml;
pub mod url;

#[cfg(test)]
mod testutil;
