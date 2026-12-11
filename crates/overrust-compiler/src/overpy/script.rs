//! JavaScript in OverPy programs: a `#!define f(a) __script__("f.js")`
//! macro, whose result is source text, and `#!postCompileHook "h.js"`,
//! run over the output. OverRust has no JavaScript engine. The caller
//! gives a [`Scripts`] to run macros (the command line runs Node.js with
//! `--allow-scripts`) and returns hooks to the caller to run; without that
//! consent both are refused.

use super::lex::Tok;
use overrust_syntax::SourceMap;
use std::path::Path;

/// Runs the scripts of `__script__` macros.
pub trait Scripts {
    /// Runs the script `path`, whose text is `code`, with each `(name,
    /// source)` of `args` defined as the value of that JavaScript
    /// expression (OverPy evaluates a macro's arguments as written,
    /// observed). Returns the string the script ends with (its last
    /// expression), or why it failed.
    fn macro_result(
        &mut self,
        path: &Path,
        code: &str,
        args: &[(Box<str>, String)],
    ) -> Result<String, String>;
}

/// What a compile may run (see the module documentation).
#[derive(Default)]
pub struct Scripting<'a> {
    /// Runs `__script__` macros; without one they are refused (E0970).
    pub scripts: Option<&'a mut dyn Scripts>,
    /// `#!postCompileHook` is accepted: its file is returned to the
    /// caller, to run over the output. Otherwise it is refused (E0973).
    pub hooks: bool,
}

/// The text of `toks` as written: from the source between the first and
/// the last when they are in one file in order, else each token's text
/// with a space between (a macro argument made of another macro's
/// substituted tokens).
pub(super) fn source_text(sm: &SourceMap, toks: &[Tok]) -> String {
    let (Some(first), Some(last)) = (toks.first(), toks.last()) else {
        return String::new();
    };
    let span = first.span.to(last.span);
    let one_file = sm.lookup(first.span.lo).is_some()
        && sm.lookup(first.span.lo) == sm.lookup(last.span.hi.saturating_sub(1).max(last.span.lo))
        && first.span.lo <= last.span.lo
        && toks.windows(2).all(|w| w[0].span.hi <= w[1].span.lo);
    if one_file {
        return sm.snippet(span).to_string();
    }
    toks.iter()
        .map(|t| sm.snippet(t.span))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests;
