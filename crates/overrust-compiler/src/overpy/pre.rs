//! The OverPy preprocessor, on tokens: `#!include` splices a file's
//! tokens in place, `#!define NAME[(params)] body` replaces a name
//! everywhere after it, `#!defineMember NAME ...` only after a `.`, and the
//! other directives set options.
//!
//! A define body spanning several lines (continued with `\`) is several
//! statements: its line breaks are kept as `Newline` tokens. Arguments are
//! token lists split at top-level commas; a body is expanded again after
//! substitution, up to a fixed depth (a define that uses itself is an
//! error, not a hang).

use super::lex::{K, Mode, Tok, lex, lex_pasted};
use super::script::{Scripting, Scripts, source_text};
use overrust_syntax::{Diagnostic, Diagnostics, FxHashMap, SourceMap, Span};
use std::path::{Path, PathBuf};

/// Reads the files a program includes. Any `FnMut(&Path) -> Result<String,
/// String>` (a file's text, or why it cannot be read) is one; its folders
/// are listed from the file system.
pub trait Includes {
    fn read(&mut self, path: &Path) -> Result<String, String>;

    /// The files directly in a folder, for `#!include "dir/"`.
    fn list(&mut self, dir: &Path) -> Result<Vec<PathBuf>, String> {
        let entries = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
        Ok(entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect())
    }
}

impl<F: FnMut(&Path) -> Result<String, String>> Includes for F {
    fn read(&mut self, path: &Path) -> Result<String, String> {
        self(path)
    }
}

pub type Loader<'a> = dyn Includes + 'a;

#[derive(Clone, Debug)]
struct Define {
    params: Option<Vec<Box<str>>>,
    body: Vec<Tok>,
}

#[derive(Default, Debug)]
pub struct Options {
    /// `#!extension name`, in order.
    pub extensions: Vec<String>,
    /// `#!setupTags`: text tags in strings are written with a setup rule.
    pub setup_tags: bool,
    /// Directives that change only OverPy's own output and that the
    /// OverRust pipeline replaces (`#!optimizeForSize`, ...).
    pub ignored: Vec<(String, Span)>,
    /// `#!define`s given a second time: OverPy refuses them unless the
    /// program has `#!allowMacroRedeclaration` (observed).
    pub redefined: Vec<(Box<str>, Span)>,
    /// `#!translations en fr ...`: the languages, the source's first.
    pub translations: Option<(Vec<String>, Span)>,
    /// `#!rulePrefixTemplate`: its text, where that starts, and the
    /// directive's span.
    pub rule_template: Option<(String, u32, Span)>,
    /// The main file's folder (`$path` in a rule prefix template is
    /// relative to it).
    pub root_dir: PathBuf,
    /// `#!debugElementCount`: the output says what each rule, condition
    /// and action costs.
    pub debug_element_count: bool,
    /// `#!postCompileHook "file"`, when hooks are allowed: the file (from
    /// the main file's folder) and the directive.
    pub post_compile_hook: Option<(PathBuf, Span)>,
    /// `__script__` macros are run (a runner was given).
    pub scripts: bool,
}

/// `#!disableOptimizations` (false) or `#!enableOptimizations`, before
/// token `at` of the output. `inner`: see [`K::Directive`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switch {
    pub at: usize,
    pub on: bool,
    pub inner: bool,
}

pub struct Output {
    pub tokens: Vec<Tok>,
    /// In the order they were read. Beside the tokens, not among them: a
    /// directive line can stand in the middle of a statement.
    pub switches: Vec<Switch>,
    pub options: Options,
}

const MAX_DEPTH: u32 = 48;
/// How many defines one program may expand. The largest corpus programs
/// expand far fewer; past this, a program is growing exponentially.
const MAX_EXPANSIONS: u32 = 2_000_000;
/// How many tokens the expanded defines may copy in all: a define whose
/// argument is used twice doubles its text at each level of nesting.
const MAX_COPIED: usize = 20_000_000;
/// How many `__script__` macros one program may run (each starts a
/// script); the corpus's largest runs about a hundred.
const MAX_SCRIPT_RUNS: u32 = 10_000;

/// Directives that change only how OverPy writes its output (its
/// optimiser, element count, rule and variable naming, warnings, where
/// the output goes): the program does the same without them, and the
/// OverRust pipeline makes those choices itself. The one exception is
/// followed (see [`Switch`]): an update at an array index, which OverPy
/// writes as a Set and not a Modify under `#!disableOptimizations`, does
/// something else at index -1.
const OUTPUT_ONLY: &[&str] = &[
    "allowMacroRedeclaration",
    "disableInspector",
    "disableOptimizations",
    "disableOptimizeForSize",
    "disableOptimizeStrict",
    "disableTranslationSourceLines",
    "enableOptimizations",
    "excludeVariablesInCompilation",
    // Without `#!translations` (refused) it changes nothing (observed).
    "keepUnusedTranslations",
    "optimizeForSize",
    "optimizeForSizeAggressive",
    "optimizeStrict",
    "playervarInitRuleName",
    "replace0ByCapturePercentage",
    "replace0ByIsMatchComplete",
    "replace0ByPayloadProgressPercentage",
    "replace1ByMatchRound",
    "replaceEmptyStringByEmptyArray",
    "replaceEmptyStringByVariable",
    "replaceTeam1ByControlScoringTeam",
    "suppressWarnings",
    "useVariableForCompressionAlphabet",
    "writeToOutputFile",
];

/// Directives that change what the program does and that OverRust cannot
/// honour: compiling without them would silently change the program.
const UNSUPPORTED: &[(&str, &str)] = &[(
    "translateWithPlayerVar",
    "OverRust keeps no player variable for the language: it writes translated \
         strings in one language, or chooses each player's table where a text is \
         shown, from the game's own strings (`--per-player-language`)",
)];

struct Pre<'a, 'l, 's> {
    sm: &'a mut SourceMap,
    load: &'a mut Loader<'l>,
    diags: &'a mut Diagnostics,
    /// Runs `__script__` macros (`None`: they are left for the lowerer to
    /// refuse).
    scripts: Option<&'s mut (dyn Scripts + 's)>,
    /// `#!postCompileHook` is accepted.
    hooks: bool,
    /// `__script__` macros run so far.
    script_runs: u32,
    /// How far [`Pre::open_brackets`] has read `out`, and the brackets
    /// open on its last line there: each token is read once.
    scan: (usize, i64),
    root_dir: PathBuf,
    defines: FxHashMap<Box<str>, Define>,
    members: FxHashMap<Box<str>, Define>,
    out: Vec<Tok>,
    switches: Vec<Switch>,
    options: Options,
    /// Files being included, innermost last.
    stack: Vec<PathBuf>,
    /// Every file read so far: OverPy includes a file once (observed).
    seen: Vec<PathBuf>,
    /// The `#!rulePrefix` in force (its text after the directive): a prefix
    /// set in an included file ends with that file (observed).
    prefix: Box<str>,
    /// Defines expanded so far: a define that doubles at each level
    /// grows exponentially, and this stops it.
    expansions: u32,
    /// Tokens copied by expansions so far (see [`MAX_COPIED`]).
    copied: usize,
}

/// `a/./b/../c` as `a/c`, so that one file has one name.
pub(super) fn normal(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir if out.file_name().is_some() => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    // `#!include "./"` in a file given without a folder.
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

/// Do two normal paths name the same file? Windows file names ignore case,
/// so `Lib.opy` and `lib.opy` are one file there (and included once).
fn same_file(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}

/// Preprocesses the file `path`, already added to `sm` with `text`.
pub fn preprocess(
    sm: &mut SourceMap,
    path: &Path,
    base: u32,
    text: &str,
    load: &mut Loader<'_>,
    diags: &mut Diagnostics,
) -> Output {
    preprocess_with(sm, path, base, text, load, Scripting::default(), diags)
}

/// [`preprocess`], running `__script__` macros and accepting
/// `#!postCompileHook` as `scripting` allows.
pub fn preprocess_with(
    sm: &mut SourceMap,
    path: &Path,
    base: u32,
    text: &str,
    load: &mut Loader<'_>,
    scripting: Scripting<'_>,
    diags: &mut Diagnostics,
) -> Output {
    let root_dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let scripts_on = scripting.scripts.is_some();
    let mut p = Pre {
        sm,
        load,
        diags,
        scripts: scripting.scripts,
        hooks: scripting.hooks,
        script_runs: 0,
        scan: (0, 0),
        root_dir: root_dir.clone(),
        defines: FxHashMap::default(),
        members: FxHashMap::default(),
        out: Vec::new(),
        switches: Vec::new(),
        options: Options {
            root_dir,
            scripts: scripts_on,
            ..Options::default()
        },
        stack: vec![path.to_path_buf()],
        seen: vec![normal(path)],
        prefix: "".into(),
        expansions: 0,
        copied: 0,
    };
    let toks = lex(text, base, Mode::File, p.diags);
    p.file(toks);
    let end = p.out.last().map(|t| t.span.hi).unwrap_or(base);
    p.out.push(Tok {
        k: K::Eof,
        span: Span::new(end, end),
    });
    Output {
        tokens: p.out,
        switches: p.switches,
        options: p.options,
    }
}

pub(super) fn string_arg(rest: &str) -> Option<String> {
    let r = rest.trim();
    let q = r.chars().next()?;
    if q != '"' && q != '\'' {
        return None;
    }
    let end = r[1..].find(q)? + 1;
    Some(r[1..end].to_string())
}

impl Pre<'_, '_, '_> {
    fn error(&mut self, code: &'static str, msg: impl Into<String>, span: Span) {
        self.diags.push(Diagnostic::error(code, msg, span));
    }

    fn file(&mut self, toks: Vec<Tok>) {
        self.tokens(&toks, 0);
    }

    /// Reads `toks` (a file's, or a script's result) at `depth`.
    fn tokens(&mut self, toks: &[Tok], depth: u32) {
        let mut i = 0;
        while i < toks.len() {
            let t = &toks[i];
            match &t.k {
                K::Eof => break,
                K::Directive {
                    name,
                    rest,
                    rest_lo,
                    inner,
                } => {
                    let (name, rest, rest_lo, span) =
                        (name.clone(), rest.clone(), *rest_lo, t.span);
                    self.switch(&name, *inner);
                    self.directive(&name, &rest, rest_lo, span);
                    i += 1;
                }
                _ => i = self.expand_at(toks, i, depth),
            }
        }
    }

    /// Writes token `i` of `toks` (expanded if it names a define) and
    /// returns the index of the next token to read.
    fn expand_at(&mut self, toks: &[Tok], i: usize, depth: u32) -> usize {
        let t = &toks[i];
        if let K::Str {
            prefix,
            raw,
            raw_lo,
            fields: None,
            ..
        } = &t.k
            && prefix.contains(['f', 'F'])
        {
            let fields = self.fstring_fields(raw, *raw_lo, depth);
            let mut t = t.clone();
            if let K::Str { fields: f, .. } = &mut t.k {
                *f = Some(fields);
            }
            self.out.push(t);
            return i + 1;
        }
        // An f-string from a define's body: its fields, substituted, are
        // expanded now.
        if let K::Str {
            prefix,
            fields: Some(fields),
            ..
        } = &t.k
            && prefix.contains(['f', 'F'])
        {
            let mut expanded = Vec::with_capacity(fields.len());
            for f in fields.iter() {
                let saved_scan = std::mem::take(&mut self.scan);
                let saved = std::mem::take(&mut self.out);
                let known = self.switches.len();
                let mut j = 0;
                while j < f.len() {
                    j = self.expand_at(f, j, depth + 1);
                }
                let field = self.end_field(saved, known);
                self.scan = saved_scan;
                self.one_line_field(&field, t.span);
                expanded.push(field);
            }
            let mut t = t.clone();
            if let K::Str { fields: f, .. } = &mut t.k {
                *f = Some(expanded.into());
            }
            self.out.push(t);
            return i + 1;
        }
        let K::Name(n) = &t.k else {
            self.out.push(t.clone());
            return i + 1;
        };
        let after_dot = matches!(self.out.last().map(|t| &t.k), Some(K::Op(".")));
        // Defines are textual: a member define also expands bare and a
        // plain define after a `.` (`p.name` with `#!define name pvar[2]`);
        // the corpus relies on both. Each kind is preferred in its place.
        let def = if after_dot {
            self.members.get(n).or_else(|| self.defines.get(n))
        } else {
            self.defines.get(n).or_else(|| self.members.get(n))
        };
        let Some(def) = def.cloned() else {
            self.out.push(t.clone());
            return i + 1;
        };
        if self.expansions >= MAX_EXPANSIONS {
            // Already reported: expand nothing more.
            return i + 1;
        }
        if depth >= MAX_DEPTH {
            self.error(
                "E0910",
                format!("`{n}` expands into itself (too deeply nested defines)"),
                t.span,
            );
            // One report, then no more expansion: a define that uses itself
            // twice would otherwise report millions of times.
            self.expansions = MAX_EXPANSIONS;
            return i + 1;
        }
        self.expansions += 1;
        if self.expansions == MAX_EXPANSIONS {
            self.error(
                "E0910",
                format!("`{n}`: the defines expand into too much text (does each level use the one below more than once?)"),
                t.span,
            );
        }
        if self.expansions >= MAX_EXPANSIONS {
            return i + 1;
        }
        let mut next = i + 1;
        let script = script_of(&def.body).filter(|_| self.scripts.is_some());
        let body = match &def.params {
            None => {
                if let Some((file, file_span)) = script {
                    self.run_script(n, t.span, &file, file_span, &[], &[], depth);
                    return next;
                }
                def.body.clone()
            }
            Some(params) => {
                if !matches!(toks.get(next).map(|t| &t.k), Some(K::Op("("))) {
                    // OverPy 9.7 silently drops the statement (observed);
                    // left as a name it would read as a variable.
                    self.error(
                        "E0913",
                        format!("`{n}` is a define with parameters, used here without arguments"),
                        t.span,
                    );
                    self.out.push(t.clone());
                    return i + 1;
                }
                let (args, after, directives) = split_args(toks, next);
                next = after;
                // Directive lines among the arguments are read as
                // directives, not passed on.
                for d in directives {
                    if let K::Directive {
                        name,
                        rest,
                        rest_lo,
                        inner,
                    } = &d.k
                    {
                        self.switch(name, *inner);
                        self.directive(name, rest, *rest_lo, d.span);
                    }
                }
                if args.len() != params.len()
                    && !(params.is_empty() && args.len() == 1 && args[0].is_empty())
                {
                    self.error(
                        "E0911",
                        format!(
                            "`{n}` takes {} argument{}, but {} {} given",
                            params.len(),
                            if params.len() == 1 { "" } else { "s" },
                            args.len(),
                            if args.len() == 1 { "was" } else { "were" }
                        ),
                        t.span,
                    );
                    // A placeholder value, so the use reports nothing more.
                    self.out.push(Tok {
                        k: K::Num(0.0),
                        span: t.span,
                    });
                    return next;
                }
                if let Some((file, file_span)) = script {
                    let end = toks[next - 1].span;
                    let one_file = self.sm.lookup(end.lo) == self.sm.lookup(t.span.lo);
                    let use_span = if one_file && end.hi >= t.span.lo {
                        t.span.to(end)
                    } else {
                        t.span
                    };
                    self.run_script(n, use_span, &file, file_span, params, &args, depth);
                    return next;
                }
                substitute(&def.body, params, &args, self.diags)
            }
        };
        self.copied += body.len();
        if self.copied > MAX_COPIED {
            self.error(
                "E0910",
                format!("`{n}`: the defines expand into too much text (does each level use the one below more than once?)"),
                t.span,
            );
            self.expansions = MAX_EXPANSIONS;
            return next;
        }
        // Used inside brackets, a body continued over lines is one line
        // (observed: OverPy joins `"a" \` and `"b"` into "ab" there).
        let body: Vec<Tok> =
            if body.iter().any(|t| matches!(t.k, K::Newline)) && self.open_brackets() > 0 {
                body.into_iter()
                    .filter(|t| !matches!(t.k, K::Newline))
                    .collect()
            } else {
                body
            };
        // Expand the body again (it may use other defines).
        let mut j = 0;
        while j < body.len() {
            j = self.expand_at(&body, j, depth + 1);
        }
        next
    }

    /// The fields of an f-string, lexed and expanded: OverPy expands
    /// defines inside them too (`f"v{VERSION}"`).
    fn fstring_fields(&mut self, raw: &str, raw_lo: u32, depth: u32) -> Box<[Vec<Tok>]> {
        let mut out = Vec::new();
        for (start, end) in super::lex::fstring_fields(raw) {
            let toks = lex(
                &raw[start..end],
                raw_lo + start as u32,
                Mode::Define,
                self.diags,
            );
            let saved_scan = std::mem::take(&mut self.scan);
            let saved = std::mem::take(&mut self.out);
            let known = self.switches.len();
            let mut j = 0;
            while j < toks.len() {
                j = self.expand_at(&toks, j, depth);
            }
            let field = self.end_field(saved, known);
            self.scan = saved_scan;
            self.one_line_field(
                &field,
                Span::new(raw_lo + start as u32, raw_lo + end as u32),
            );
            out.push(field);
        }
        out.into()
    }

    /// Observed: OverPy refuses a format string field a define makes
    /// several lines ("should only have one line"), written in the program
    /// or in a define's body; read on, the lines after the first would be
    /// lost. Inside brackets the lines are already one (`f"{g(S)}"`), as
    /// OverPy joins them.
    fn one_line_field(&mut self, field: &[Tok], span: Span) {
        if field.iter().any(|t| matches!(t.k, K::Newline)) {
            self.error(
                "E0947",
                "this format string field is several lines (a define continued over lines?)",
                span,
            );
        }
    }

    /// Runs the script `file` of the macro `name` (used at `use_span`,
    /// with `args`) and reads its result where the macro is used, as
    /// OverPy pastes it there (observed: it can define macros and write
    /// rules or several statements).
    #[allow(clippy::too_many_arguments)]
    fn run_script(
        &mut self,
        name: &str,
        use_span: Span,
        file: &str,
        file_span: Span,
        params: &[Box<str>],
        args: &[Vec<Tok>],
        depth: u32,
    ) {
        if self.script_runs >= MAX_SCRIPT_RUNS {
            self.placeholder(use_span);
            return;
        }
        self.script_runs += 1;
        if self.script_runs == MAX_SCRIPT_RUNS {
            self.error(
                "E0910",
                format!("`{name}`: the program runs more than {MAX_SCRIPT_RUNS} scripts"),
                use_span,
            );
            self.placeholder(use_span);
            return;
        }
        // Observed: from the folder of the file the macro is defined in.
        let dir = self
            .sm
            .lookup(file_span.lo)
            .map(|f| PathBuf::from(&self.sm.file(f).name))
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        let path = normal(&dir.join(file));
        let code = match self.load.read(&path) {
            Ok(c) => c,
            Err(e) => {
                self.diags.push(
                    Diagnostic::error(
                        "E0981",
                        format!("`{name}`: cannot read its script `{file}`: {e}"),
                        use_span,
                    )
                    .with_secondary(file_span, "the script"),
                );
                self.placeholder(use_span);
                return;
            }
        };
        let vars: Vec<(Box<str>, String)> = params
            .iter()
            .cloned()
            .zip(args.iter().map(|a| source_text(self.sm, a)))
            .collect();
        let Some(scripts) = self.scripts.as_deref_mut() else {
            return;
        };
        let text = match scripts.macro_result(&path, &code, &vars) {
            Ok(t) => t,
            Err(e) => {
                self.diags.push(
                    Diagnostic::error(
                        "E0981",
                        format!("`{name}`: its script `{file}` failed: {e}"),
                        use_span,
                    )
                    .with_secondary(file_span, "the script"),
                );
                self.placeholder(use_span);
                return;
            }
        };
        let width = self.indent_at(use_span.lo);
        let depth_in = self.open_brackets();
        let id = self.sm.add(
            format!("{} (result of `{name}`)", path.display()),
            text.clone(),
        );
        let base = self.sm.file(id).base;
        let mut toks = lex_pasted(&text, base, width, depth_in, self.diags);
        toks.pop(); // Eof
        // The line it is pasted in ends it.
        if matches!(toks.last().map(|t| &t.k), Some(K::Newline)) {
            toks.pop();
        }
        self.tokens(&toks, depth + 1);
    }

    /// Stands for a macro whose script failed, so that the use reports
    /// nothing more: a value in an expression, nothing as a statement,
    /// `pass` as the statement of `if a: f()`.
    fn placeholder(&mut self, span: Span) {
        let colon = match self.out.last().map(|t| &t.k) {
            None | Some(K::Newline | K::Indent | K::Dedent) => return,
            Some(K::Op(":")) => true,
            _ => false,
        };
        let k = if colon && self.open_brackets() == 0 {
            K::Name("pass".into())
        } else {
            K::Num(0.0)
        };
        self.out.push(Tok { k, span });
    }

    /// How many brackets are open where the output ends: those since its
    /// last line end, as the lexer writes line ends only outside them.
    /// Reads only what was written since it last ran (`out` only grows,
    /// and is put aside with `scan` where it is swapped).
    fn open_brackets(&mut self) -> u32 {
        let (mut from, mut depth) = self.scan;
        if from > self.out.len() {
            (from, depth) = (0, 0);
        }
        for t in &self.out[from..] {
            match &t.k {
                K::Newline | K::Indent | K::Dedent => depth = 0,
                K::Op("(" | "[" | "{") => depth += 1,
                K::Op(")" | "]" | "}") => depth -= 1,
                _ => {}
            }
        }
        self.scan = (self.out.len(), depth);
        u32::try_from(depth.max(0)).unwrap_or(0)
    }

    /// The indentation of the line holding `pos` (a tab is 4, as the
    /// lexer counts it).
    fn indent_at(&self, pos: u32) -> usize {
        let Some(id) = self.sm.lookup(pos) else {
            return 0;
        };
        let f = self.sm.file(id);
        let (line, _) = f.line_col(pos - f.base);
        f.line_text(line)
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum()
    }

    /// `#!postCompileHook "file"`: kept for the caller to run when hooks
    /// are allowed.
    fn post_compile_hook(&mut self, rest: &str, span: Span) {
        if !self.hooks {
            self.diags.push(
                Diagnostic::error(
                    "E0973",
                    "`#!postCompileHook` runs a JavaScript file over the output, and hooks are not allowed",
                    span,
                )
                .with_help("compile with `--allow-hooks` to run it with Node.js"),
            );
            return;
        }
        let Some(rel) = string_arg(rest) else {
            self.error(
                "E0982",
                "`#!postCompileHook` needs a file name in quotes",
                span,
            );
            return;
        };
        if let Some((_, first)) = &self.options.post_compile_hook {
            let first = *first;
            self.diags.push(
                Diagnostic::error(
                    "E0982",
                    "a program has one `#!postCompileHook`, as in OverPy",
                    span,
                )
                .with_secondary(first, "the first"),
            );
            return;
        }
        // Observed: from the main file's folder, wherever the directive is.
        let path = normal(&self.root_dir.join(rel));
        self.options.post_compile_hook = Some((path, span));
    }

    /// Notes a directive the parser follows (see [`Switch`]).
    fn switch(&mut self, name: &str, inner: bool) {
        let on = match name {
            "disableOptimizations" => false,
            "enableOptimizations" => true,
            _ => return,
        };
        self.switches.push(Switch {
            at: self.out.len(),
            on,
            inner,
        });
    }

    /// The tokens written since `out` was put aside for a format string's
    /// field, with `saved` back in its place. Directives read in the field
    /// (`known` were read before it) stand where the string does.
    fn end_field(&mut self, saved: Vec<Tok>, known: usize) -> Vec<Tok> {
        for s in &mut self.switches[known..] {
            s.at = saved.len();
        }
        std::mem::replace(&mut self.out, saved)
    }

    fn directive(&mut self, name: &str, rest: &str, rest_lo: u32, span: Span) {
        match name {
            "postCompileHook" => self.post_compile_hook(rest, span),
            "include" => self.include(rest, span),
            "define" | "defineMember" => self.define(name == "defineMember", rest, rest_lo, span),
            "extension" => {
                let e = rest.trim();
                if !e.is_empty() {
                    self.options.extensions.push(e.to_string());
                }
            }
            // Kept in place: a prefix applies to the rules after it.
            "rulePrefix" => {
                self.prefix = rest.into();
                self.set_prefix(rest_lo, span);
            }
            // Observed: one template names every rule, those before it too,
            // and a second one is refused.
            "rulePrefixTemplate" => {
                if let Some((_, _, first)) = &self.options.rule_template {
                    let first = *first;
                    self.diags.push(
                        Diagnostic::error(
                            "E0979",
                            "a program has one `#!rulePrefixTemplate`, as in OverPy",
                            span,
                        )
                        .with_secondary(first, "the first"),
                    );
                } else {
                    self.options.rule_template = Some((rest.to_string(), rest_lo, span));
                }
            }
            "debugElementCount" => self.options.debug_element_count = true,
            // Observed: `setupTx` writes exactly what `setupTags` does.
            "setupTags" | "setupTx" => self.options.setup_tags = true,
            "mainFile" => {}
            "translations" => {
                let langs: Vec<String> = rest.split_whitespace().map(str::to_string).collect();
                if langs.is_empty() {
                    self.error("E0978", "`#!translations` lists no language", span);
                } else {
                    self.options.translations = Some((langs, span));
                }
            }
            _ if OUTPUT_ONLY.contains(&name) => {
                self.options.ignored.push((name.to_string(), span));
            }
            _ => match UNSUPPORTED.iter().find(|(n, _)| *n == name) {
                Some((_, why)) => {
                    self.error("E0973", format!("`#!{name}` is not supported: {why}"), span)
                }
                None => self.diags.push(Diagnostic::warning(
                    "W0911",
                    format!("unknown directive `#!{name}` (OverPy refuses it): ignored"),
                    span,
                )),
            },
        }
    }

    fn include(&mut self, rest: &str, span: Span) {
        let Some(rel) = string_arg(rest) else {
            self.error("E0912", "`#!include` needs a file name in quotes", span);
            return;
        };
        if rel.ends_with(['/', '\\']) {
            self.include_dir(&rel, span);
        } else {
            self.include_file(&rel, span);
        }
    }

    /// `#!include "dir/"`: every `.opy` file directly in `dir`, by name
    /// (observed: OverPy's own test includes `include2.opy`,
    /// `include4.opy`, `test prefix.opy` in that order, and not the
    /// `.js` and `.json` files beside them).
    fn include_dir(&mut self, rel: &str, span: Span) {
        let here = self.here();
        let mut err = String::new();
        for dir in [self.root_dir.join(rel), here.join(rel)] {
            match self.load.list(&normal(&dir)) {
                Ok(mut files) => {
                    files.retain(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("opy")));
                    files.sort();
                    for f in files {
                        let name = f.display().to_string();
                        self.include_first(&name, [f], span);
                    }
                    return;
                }
                Err(e) if err.is_empty() => err = e,
                Err(_) => {}
            }
        }
        self.error(
            "E0914",
            format!("cannot include the folder `{rel}`: {err}"),
            span,
        );
    }

    /// Writes the prefix in force where the parser sees it.
    fn set_prefix(&mut self, rest_lo: u32, span: Span) {
        // `#!rulePrefix` with nothing after it ends any prefix.
        let rest = if self.prefix.trim().is_empty() {
            "\"\"".into()
        } else {
            self.prefix.clone()
        };
        self.out.push(Tok {
            k: K::Directive {
                name: "rulePrefix".into(),
                rest,
                rest_lo,
                inner: false,
            },
            span,
        });
    }

    /// The folder of the file being read.
    fn here(&self) -> PathBuf {
        self.stack
            .last()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }

    fn include_file(&mut self, rel: &str, span: Span) {
        let here = self.here();
        let candidates = [self.root_dir.join(rel), here.join(rel)];
        self.include_first(rel, candidates, span);
    }

    /// Includes the first of `candidates` that can be read.
    fn include_first(
        &mut self,
        rel: &str,
        candidates: impl IntoIterator<Item = PathBuf>,
        span: Span,
    ) {
        let mut err = String::new();
        for path in candidates {
            let path = normal(&path);
            if self.seen.iter().any(|s| same_file(s, &path)) {
                // Observed: a file already included (or one including
                // itself) is not included again.
                self.diags.push(Diagnostic::warning(
                    "W0907",
                    format!("`{rel}` is already included: it is not included again"),
                    span,
                ));
                return;
            }
            match self.load.read(&path) {
                Ok(text) => {
                    self.seen.push(path.clone());
                    let id = self.sm.add(path.display().to_string(), text.clone());
                    let base = self.sm.file(id).base;
                    let toks = lex(&text, base, Mode::File, self.diags);
                    self.stack.push(path);
                    let outer = self.prefix.clone();
                    self.file(toks);
                    self.stack.pop();
                    if self.prefix != outer {
                        self.prefix = outer;
                        self.set_prefix(span.lo, span);
                    }
                    // An included file ends its last line.
                    if !matches!(self.out.last().map(|t| &t.k), Some(K::Newline) | None) {
                        self.out.push(Tok {
                            k: K::Newline,
                            span,
                        });
                    }
                    return;
                }
                Err(e) => {
                    if err.is_empty() {
                        err = e;
                    }
                }
            }
        }
        self.error("E0914", format!("cannot include `{rel}`: {err}"), span);
    }

    fn define(&mut self, member: bool, rest: &str, rest_lo: u32, span: Span) {
        let b = rest.as_bytes();
        let mut i = 0;
        while i < b.len() && (b[i] == b'_' || b[i].is_ascii_alphanumeric() || b[i] >= 0x80) {
            i += 1;
        }
        while !rest.is_char_boundary(i) {
            i += 1;
        }
        if i == 0 {
            self.error("E0915", "expected a name after `#!define`", span);
            return;
        }
        let name: Box<str> = rest[..i].into();
        let mut params = None;
        let mut body_at = i;
        if b.get(i) == Some(&b'(') {
            let Some(close) = rest[i..].find(')') else {
                self.error("E0915", "unclosed `(` in `#!define`", span);
                return;
            };
            let ps: Vec<Box<str>> = rest[i + 1..i + close]
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(Into::into)
                .collect();
            params = Some(ps);
            body_at = i + close + 1;
        }
        let body_src = &rest[body_at..];
        let mut toks = lex(body_src, rest_lo + body_at as u32, Mode::Define, self.diags);
        toks.pop(); // Eof
        // Trailing line breaks would end the statement of the use site.
        while matches!(toks.last().map(|t| &t.k), Some(K::Newline)) {
            toks.pop();
        }
        let table = if member {
            &mut self.members
        } else {
            &mut self.defines
        };
        if table.contains_key(&name) {
            self.options.redefined.push((name.clone(), span));
        }
        table.insert(name, Define { params, body: toks });
    }
}

/// `__script__("file")` as the whole body of a define: the file and the
/// span of its name.
fn script_of(body: &[Tok]) -> Option<(String, Span)> {
    match body {
        [
            Tok { k: K::Name(n), .. },
            Tok { k: K::Op("("), .. },
            Tok {
                k: K::Str { prefix, text, .. },
                span,
            },
            Tok { k: K::Op(")"), .. },
        ] if &**n == "__script__" && prefix.is_empty() => Some((text.to_string(), *span)),
        _ => None,
    }
}

/// Splits `(a, b(c, d), e)` starting at the `(` at `open` into argument
/// token lists; returns them, the index after the `)` and the directive
/// lines among them.
fn split_args(toks: &[Tok], open: usize) -> (Vec<Vec<Tok>>, usize, Vec<Tok>) {
    let mut args = vec![Vec::new()];
    let mut directives = Vec::new();
    let mut depth = 0i32;
    let mut i = open;
    while i < toks.len() {
        let t = &toks[i];
        match &t.k {
            K::Op("(" | "[" | "{") => {
                depth += 1;
                if depth > 1 {
                    args.last_mut().unwrap().push(t.clone());
                }
            }
            K::Op(")" | "]" | "}") => {
                depth -= 1;
                if depth == 0 {
                    return (args, i + 1, directives);
                }
                args.last_mut().unwrap().push(t.clone());
            }
            K::Op(",") if depth == 1 => args.push(Vec::new()),
            K::Directive { .. } => directives.push(t.clone()),
            K::Eof => break,
            _ => args.last_mut().unwrap().push(t.clone()),
        }
        i += 1;
    }
    (args, i, directives)
}

/// The body of a define with its parameters replaced by the arguments,
/// in f-string fields too (`#!define G(a) f"v{a}"`, as OverPy does,
/// observed). Those fields are lexed here; `expand_at` expands them.
fn substitute(
    body: &[Tok],
    params: &[Box<str>],
    args: &[Vec<Tok>],
    diags: &mut Diagnostics,
) -> Vec<Tok> {
    let mut out = Vec::with_capacity(body.len());
    for t in body {
        match &t.k {
            K::Name(n) if params.iter().any(|p| p == n) => {
                let k = params.iter().position(|p| p == n).unwrap_or(0);
                if let Some(a) = args.get(k) {
                    out.extend(a.iter().cloned());
                }
            }
            K::Str {
                prefix,
                text,
                raw,
                raw_lo,
                fields: None,
            } if prefix.contains(['f', 'F']) => {
                let fields: Box<[Vec<Tok>]> = super::lex::fstring_fields(raw)
                    .into_iter()
                    .map(|(a, b)| {
                        let toks = lex(&raw[a..b], raw_lo + a as u32, Mode::Define, diags);
                        substitute(&toks, params, args, diags)
                    })
                    .collect();
                out.push(Tok {
                    k: K::Str {
                        prefix: prefix.clone(),
                        text: text.clone(),
                        raw: raw.clone(),
                        raw_lo: *raw_lo,
                        fields: Some(fields),
                    },
                    span: t.span,
                });
            }
            _ => out.push(t.clone()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(files: &[(&str, &str)]) -> (String, Diagnostics) {
        let mut sm = SourceMap::new();
        let mut d = Diagnostics::new();
        let root = Path::new("/p/main.opy");
        let id = sm.add("/p/main.opy", files[0].1);
        let base = sm.file(id).base;
        let map: Vec<(PathBuf, String)> = files[1..]
            .iter()
            .map(|(n, t)| (Path::new("/p").join(n), t.to_string()))
            .collect();
        let mut load = |p: &Path| {
            map.iter()
                .find(|(n, _)| n == p)
                .map(|(_, t)| t.clone())
                .ok_or_else(|| "not found".to_string())
        };
        let out = preprocess(&mut sm, root, base, files[0].1, &mut load, &mut d);
        let s: Vec<String> = out
            .tokens
            .iter()
            .map(|t| match &t.k {
                K::Name(n) => n.to_string(),
                K::Num(n) => n.to_string(),
                K::Op(o) => o.to_string(),
                K::Newline => ";".into(),
                K::Indent => "{".into(),
                K::Dedent => "}".into(),
                K::Str { text, .. } => format!("{text:?}"),
                K::Directive { .. } => "#!".into(),
                K::Eof => "$".into(),
            })
            .collect();
        (s.join(" "), d)
    }

    #[test]
    fn defines_with_arguments_and_members() {
        // Observed: a member define also expands bare (OverPy is textual).
        let (s, d) = run(&[(
            "main.opy",
            "#!define SQ(a) (a) * (a)\n#!define TWO 2\n#!defineMember hp getHealth()\nx = SQ(TWO + f(1, 2)) + p.hp + hp\n",
        )]);
        assert!(!d.has_errors());
        assert_eq!(
            s,
            "x = ( 2 + f ( 1 , 2 ) ) * ( 2 + f ( 1 , 2 ) ) + p . getHealth ( ) + getHealth ( ) ; $"
        );
    }

    #[test]
    fn multi_line_defines_are_statements() {
        let (s, _) = run(&[(
            "main.opy",
            "#!define TWICE(s) s\\\n    s\nif a:\n    TWICE(b())\n",
        )]);
        assert_eq!(s, "if a : ; { b ( ) ; b ( ) ; } $");
    }

    #[test]
    fn includes_splice_once_each() {
        // A file is included once: a cycle or a second include is skipped
        // with a warning (observed).
        let (s, d) = run(&[
            (
                "main.opy",
                "#!include \"lib/a.opy\"\nx = A\n#!include \"lib/./a.opy\"\n",
            ),
            ("lib/a.opy", "#!define A 1\ny = 2\n#!include \"lib/a.opy\""),
        ]);
        assert_eq!(s, "y = 2 ; x = 1 ; $");
        assert_eq!(d.error_count(), 0);
        assert_eq!(d.list.iter().filter(|x| x.code == "W0907").count(), 2);
    }

    #[test]
    fn a_directive_inside_brackets_is_read() {
        // Observed: OverPy defines `K` here (OverRust read the line as a
        // comment before).
        let (s, d) = run(&[(
            "main.opy",
            "x = [\n    1,\n    #!define K 7\n    K\n]\ny = K\n",
        )]);
        assert!(!d.has_errors(), "{:?}", d.list);
        assert_eq!(s, "x = [ 1 , 7 ] ; y = 7 ; $");
    }

    #[test]
    fn a_continued_define_used_inside_brackets_is_one_line() {
        // Observed: OverPy joins the strings (`"a" \` then `"b"` gives
        // "ab") and reads `1 + \` then `2` as 3 inside brackets; used as
        // statements, the lines stay statements.
        let (s, d) = run(&[(
            "main.opy",
            "#!define S \"a\" \\\n    \"b\"\n#!define N 1 + \\\n    2\n#!define T g = 1 \\\n    g = 2\nx = f(S, N)\nT\n",
        )]);
        assert!(!d.has_errors(), "{:?}", d.list);
        assert_eq!(s, "x = f ( \"a\" \"b\" , 1 + 2 ) ; g = 1 ; g = 2 ; $");
    }

    #[test]
    fn continued_defines_inside_brackets_nest_and_take_arguments() {
        let (s, d) = run(&[(
            "main.opy",
            "#!define B \"b\" \\\n    \"c\"\n#!define A \"a\" \\\n    B\n#!define P(v) v + \\\n    1\nx = f(A, P(2))\n",
        )]);
        assert!(!d.has_errors(), "{:?}", d.list);
        assert_eq!(s, "x = f ( \"a\" \"b\" \"c\" , 2 + 1 ) ; $");
    }

    #[test]
    fn a_continued_define_in_a_format_field_is_an_error() {
        // Observed: OverPy refuses it ("should only have one line"); the
        // second line was lost before.
        let (_, d) = run(&[(
            "main.opy",
            "#!define S \"a\" \\\n    \"b\"\nx = f\"x{S}y\"\n",
        )]);
        assert_eq!(
            d.list.iter().map(|x| x.code).collect::<Vec<_>>(),
            ["E0947"],
            "{:?}",
            d.list
        );
    }

    #[test]
    fn a_continued_define_in_a_format_field_of_a_define_is_an_error() {
        // Observed: OverPy refuses `#!define M f"x{S}y"` too.
        let (_, d) = run(&[(
            "main.opy",
            "#!define S \"a\" \\\n    \"b\"\n#!define M f\"x{S}y\"\nx = M\n",
        )]);
        assert_eq!(
            d.list.iter().map(|x| x.code).collect::<Vec<_>>(),
            ["E0947"],
            "{:?}",
            d.list
        );
    }

    #[test]
    fn a_continued_define_inside_brackets_in_a_format_field_is_one_line() {
        // Observed: OverPy reads `f"x{strLen(S)}y"` as "x2y".
        let (_, d) = run(&[(
            "main.opy",
            "#!define S \"a\" \\\n    \"b\"\nx = f\"x{g(S)}y\"\n",
        )]);
        assert!(!d.has_errors(), "{:?}", d.list);
    }

    #[test]
    fn many_continued_defines_on_one_bracketed_line_are_linear() {
        // Each use once scanned the whole line back: quadratic in uses.
        let mut src = String::from("#!define D 1 + \\\n    1\nx = [\n");
        for _ in 0..20_000 {
            src += "    D,\n";
        }
        src += "]\n";
        let start = std::time::Instant::now();
        let (_, d) = run(&[("main.opy", src.as_str())]);
        assert!(!d.has_errors(), "{:?}", d.list.first());
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }

    #[test]
    fn self_reference_is_an_error_not_a_hang() {
        let (_, d) = run(&[("main.opy", "#!define X X + 1\ny = X\n")]);
        assert_eq!(d.error_count(), 1);
    }

    #[test]
    fn directives_that_change_the_program_are_refused() {
        let codes = |src: &str| -> Vec<&'static str> {
            let (_, d) = run(&[("main.opy", src)]);
            d.list.iter().map(|x| x.code).collect()
        };
        assert!(codes("#!optimizeStrict\n#!suppressWarnings w1\n").is_empty());
        assert_eq!(codes("#!postCompileHook \"a.js\"\n"), ["E0973"]);
        assert!(codes("#!translations en fr\n").is_empty());
        assert_eq!(codes("#!translations\n"), ["E0978"]);
        assert_eq!(codes("#!translateWithPlayerVar\n"), ["E0973"]);
        assert_eq!(codes("#!notADirective\n"), ["W0911"]);
    }

    /// Files in memory, listed by folder.
    struct Mem(Vec<(PathBuf, String)>);

    impl Includes for Mem {
        fn read(&mut self, path: &Path) -> Result<String, String> {
            let f = self.0.iter().find(|(n, _)| n == path);
            f.map(|(_, t)| t.clone())
                .ok_or_else(|| "no such file".into())
        }

        fn list(&mut self, dir: &Path) -> Result<Vec<PathBuf>, String> {
            let names = self.0.iter().map(|(n, _)| n);
            Ok(names.filter(|n| n.parent() == Some(dir)).cloned().collect())
        }
    }

    #[test]
    fn a_folder_includes_its_opy_files_by_name_and_a_prefix_ends_with_its_file() {
        let mut sm = SourceMap::new();
        let mut d = Diagnostics::new();
        let main = "a\n#!include \"lib/\"\nd\n";
        let id = sm.add("/p/main.opy", main);
        let base = sm.file(id).base;
        let files = [
            ("lib/b.opy", "#!rulePrefix \"pp\"\nb\n"),
            ("lib/a.opy", "c\n"),
            ("lib/notes.json", "x\n"),
        ];
        let mut load = Mem(files
            .iter()
            .map(|(n, t)| (Path::new("/p").join(n), t.to_string()))
            .collect());
        let out = preprocess(
            &mut sm,
            Path::new("/p/main.opy"),
            base,
            main,
            &mut load,
            &mut d,
        );
        assert!(!d.has_errors(), "{:?}", d.list);
        let s: Vec<String> = out
            .tokens
            .iter()
            .filter_map(|t| match &t.k {
                K::Name(n) => Some(n.to_string()),
                K::Directive { rest, .. } => Some(format!("#!{rest}")),
                _ => None,
            })
            .collect();
        assert_eq!(s, ["a", "c", "#!\"pp\"", "b", "#!\"\"", "d"]);
    }

    #[test]
    fn the_current_folder_and_upper_case_names_include() {
        let mut sm = SourceMap::new();
        let mut d = Diagnostics::new();
        // A file given without a folder: `./` is the current folder.
        let main = "#!include \"./\"\n";
        let id = sm.add("main.opy", main);
        let base = sm.file(id).base;
        // Reads by file name, as the paths come back without the `./`.
        struct Dot(Mem);
        impl Includes for Dot {
            fn read(&mut self, p: &Path) -> Result<String, String> {
                self.0
                    .read(&Path::new(".").join(p.file_name().unwrap_or_default()))
            }
            fn list(&mut self, dir: &Path) -> Result<Vec<PathBuf>, String> {
                assert_eq!(dir, Path::new("."), "an empty folder is `.`");
                self.0.list(dir)
            }
        }
        let mut load = Dot(Mem(vec![(PathBuf::from("./X.OPY"), "x\n".into())]));
        let out = preprocess(
            &mut sm,
            Path::new("main.opy"),
            base,
            main,
            &mut load,
            &mut d,
        );
        assert!(!d.has_errors(), "{:?}", d.list);
        assert!(
            out.tokens
                .iter()
                .any(|t| matches!(&t.k, K::Name(n) if &**n == "x")),
            "`.OPY` counts as an OverPy file"
        );
    }

    #[test]
    fn file_names_differing_in_case_are_one_file_on_windows() {
        assert_eq!(
            same_file(Path::new("a/Lib.opy"), Path::new("a/lib.opy")),
            cfg!(windows)
        );
        assert!(same_file(Path::new("a/lib.opy"), Path::new("a/lib.opy")));
    }
}
