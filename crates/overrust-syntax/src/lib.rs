//! OverRust front end: source management, diagnostics, lexing and parsing.

pub mod ast;
pub mod diag;
pub mod doc;
pub mod expand;
pub mod fix;
pub mod format;
pub mod intern;
pub mod lexer;
pub mod parser;
pub mod print;
pub mod source;

pub use diag::{DiagExt, Diagnostic, Diagnostics, Severity};
pub use intern::{FxHashMap, Interner, Sym};
pub use source::{FileId, SourceMap, Span};
