//! The OverPy front end: compiles OverPy source into the Workshop IR, so
//! that existing OverPy projects go through the OverRust optimiser,
//! simulator and profiler unchanged.
//!
//! The pipeline is our own implementation of OverPy's documented and
//! observed behaviour (see `docs/research/overpy.md`): `lex` (Python-style
//! tokens) → `pre` (includes and defines) → `parse` (syntax tree) →
//! `lower` (names, sugar and control flow to IR). Element names come from
//! `catalog/overpy.tsv` (`names`).

pub mod ast;
pub mod lex;
pub mod lower;
pub mod names;
pub mod parse;
pub mod pre;
pub mod prelude;
pub mod script;
pub mod widths;

use overrust_syntax::{Diagnostic, Diagnostics, FileId, SourceMap, Span};
use std::path::{Path, PathBuf};

pub use pre::Loader;
pub use script::{Scripting, Scripts};

/// A parsed OverPy program.
pub struct Parsed {
    pub items: Vec<ast::Item>,
    pub options: pre::Options,
    /// The file compiled: the one named by `#!mainFile` if the file given
    /// has one.
    pub main: PathBuf,
}

/// The `#!mainFile "path"` of a file, if it has one.
pub fn main_file_of(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let r = l.trim_start().strip_prefix("#!mainFile")?.trim();
        let q = r.chars().next()?;
        let rest = &r[q.len_utf8()..];
        let end = rest.find(q)?;
        Some(rest[..end].to_string())
    })
}

/// Reads the file `root` of `sm` (at `path`) and everything it includes.
pub fn read(
    sm: &mut SourceMap,
    root: FileId,
    path: &Path,
    load: &mut Loader<'_>,
    diags: &mut Diagnostics,
) -> Parsed {
    read_with(sm, root, path, load, Scripting::default(), diags)
}

/// [`read`], running scripts and accepting a post-compile hook as
/// `scripting` allows.
pub fn read_with(
    sm: &mut SourceMap,
    root: FileId,
    path: &Path,
    load: &mut Loader<'_>,
    scripting: Scripting<'_>,
    diags: &mut Diagnostics,
) -> Parsed {
    let mut main = path.to_path_buf();
    let mut text = sm.file(root).text.clone();
    let mut base = sm.file(root).base;
    // A file of a larger project names its main file: compile that.
    if let Some(rel) = main_file_of(&text) {
        let target = pre::normal(&path.parent().unwrap_or(Path::new("")).join(&rel));
        match load.read(&target) {
            Ok(t) => {
                let id = sm.add(target.display().to_string(), t.clone());
                base = sm.file(id).base;
                text = t;
                main = target;
            }
            Err(e) => diags.push(Diagnostic::error(
                "E0914",
                format!("cannot read the main file `{rel}`: {e}"),
                Span::new(base, base),
            )),
        }
    }
    let out = pre::preprocess_with(sm, &main, base, &text, load, scripting, diags);
    let mut items = parse::parse_with(&out.tokens, &out.switches, diags);
    for item in &mut items {
        if let ast::Item::Settings(body @ ast::SettingsBody::File(_), span) = item
            && let Some(e) = settings_file(sm, &main, body, *span, load, diags)
        {
            *body = ast::SettingsBody::Inline(e);
        }
    }
    Parsed {
        items,
        options: out.options,
        main,
    }
}

/// Reads `settings "file.json"`: the path is relative to the file that
/// names it.
fn settings_file(
    sm: &mut SourceMap,
    main: &Path,
    body: &ast::SettingsBody,
    span: Span,
    load: &mut Loader<'_>,
    diags: &mut Diagnostics,
) -> Option<ast::Expr> {
    let ast::SettingsBody::File(rel) = body else {
        return None;
    };
    let from = sm
        .lookup(span.lo)
        .map(|f| PathBuf::from(&sm.file(f).name))
        .unwrap_or_else(|| main.to_path_buf());
    let target = pre::normal(&from.parent().unwrap_or(Path::new("")).join(&**rel));
    let text = match load.read(&target) {
        Ok(t) => t,
        Err(e) => {
            diags.push(Diagnostic::error(
                "E0974",
                format!("cannot read the settings file `{rel}`: {e}"),
                span,
            ));
            return None;
        }
    };
    let id = sm.add(target.display().to_string(), text.clone());
    let tokens = lex::lex(&text, sm.file(id).base, lex::Mode::File, diags);
    let first = tokens
        .iter()
        .position(|t| !matches!(t.k, lex::K::Newline | lex::K::Indent | lex::K::Dedent));
    parse::parse_expr(&tokens[first.unwrap_or(0)..], diags)
}

/// Compiles the OverPy file `root` of `sm` into Workshop IR.
pub fn compile(
    sm: &mut SourceMap,
    root: FileId,
    path: &Path,
    load: &mut Loader<'_>,
    diags: &mut Diagnostics,
) -> overrust_workshop::Program {
    compile_in(sm, root, path, load, crate::viewer::Tables::None, diags)
}

/// [`compile`], writing translated strings (`_("...")`, `t"..."`) with
/// the tables whose languages `#!translations` lists: in one language, or
/// chosen for each player.
pub fn compile_in(
    sm: &mut SourceMap,
    root: FileId,
    path: &Path,
    load: &mut Loader<'_>,
    translation: crate::viewer::Tables<'_>,
    diags: &mut Diagnostics,
) -> overrust_workshop::Program {
    let scripting = Scripting::default();
    compile_with(sm, root, path, load, translation, scripting, diags).program
}

/// A compiled OverPy program.
pub struct Compiled {
    pub program: overrust_workshop::Program,
    /// Its `#!postCompileHook` (allowed by [`Scripting::hooks`]): the
    /// script, which the caller runs over the Workshop text, and the
    /// directive.
    pub post_compile_hook: Option<(PathBuf, Span)>,
}

/// [`compile_in`], running `__script__` macros and accepting a
/// `#!postCompileHook` as `scripting` allows.
pub fn compile_with(
    sm: &mut SourceMap,
    root: FileId,
    path: &Path,
    load: &mut Loader<'_>,
    translation: crate::viewer::Tables<'_>,
    scripting: Scripting<'_>,
    diags: &mut Diagnostics,
) -> Compiled {
    let first = diags.list.len();
    let p = read_with(sm, root, path, load, scripting, diags);
    let program = lower::lower(&p.items, &p.options, translation, sm, diags);
    fold_script_cascade(diags, first);
    Compiled {
        program,
        post_compile_hook: p.options.post_compile_hook,
    }
}

/// After a refused `__script__` (E0970), the names its output would have
/// defined are unknown: those errors are folded into a note on the first
/// E0970 instead of burying it.
fn fold_script_cascade(diags: &mut Diagnostics, first: usize) {
    let new = &diags.list[first..];
    let Some(at) = new.iter().position(|d| d.code == "E0970") else {
        return;
    };
    let cascade = |d: &Diagnostic| matches!(d.code, "E0942" | "E0954");
    let n = new.iter().filter(|d| cascade(d)).count();
    if n == 0 {
        return;
    }
    let mut kept: Vec<Diagnostic> = diags.list.drain(first..).collect();
    kept[at].notes.push(format!(
        "{n} unknown-name error(s) left out: the names are likely ones the script defines"
    ));
    kept.retain(|d| !cascade(d));
    diags.list.extend(kept);
}

/// The loader that reads files from disk.
pub fn disk_loader() -> impl FnMut(&Path) -> Result<String, String> {
    |p: &Path| std::fs::read_to_string(p).map_err(|e| e.to_string())
}
