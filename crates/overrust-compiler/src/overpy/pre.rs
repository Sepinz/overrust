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

use super::lex::{K, Mode, Tok, lex};
use overrust_syntax::{Diagnostic, Diagnostics, FxHashMap, SourceMap, Span};
use std::path::{Path, PathBuf};

/// Reads a file to include. Returns its text, or why it cannot be read.
pub type Loader<'a> = dyn FnMut(&Path) -> Result<String, String> + 'a;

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
}

pub struct Output {
    pub tokens: Vec<Tok>,
    pub options: Options,
}

const MAX_DEPTH: u32 = 48;

struct Pre<'a, 'l> {
    sm: &'a mut SourceMap,
    load: &'a mut Loader<'l>,
    diags: &'a mut Diagnostics,
    root_dir: PathBuf,
    defines: FxHashMap<Box<str>, Define>,
    members: FxHashMap<Box<str>, Define>,
    out: Vec<Tok>,
    options: Options,
    /// Files being included, innermost last.
    stack: Vec<PathBuf>,
    /// Every file read so far: OverPy includes a file once (observed).
    seen: Vec<PathBuf>,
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
    out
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
    let root_dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut p = Pre {
        sm,
        load,
        diags,
        root_dir,
        defines: FxHashMap::default(),
        members: FxHashMap::default(),
        out: Vec::new(),
        options: Options::default(),
        stack: vec![path.to_path_buf()],
        seen: vec![normal(path)],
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

impl Pre<'_, '_> {
    fn error(&mut self, code: &'static str, msg: impl Into<String>, span: Span) {
        self.diags.push(Diagnostic::error(code, msg, span));
    }

    fn file(&mut self, toks: Vec<Tok>) {
        let mut i = 0;
        while i < toks.len() {
            let t = &toks[i];
            match &t.k {
                K::Eof => break,
                K::Directive {
                    name,
                    rest,
                    rest_lo,
                } => {
                    let (name, rest, rest_lo, span) =
                        (name.clone(), rest.clone(), *rest_lo, t.span);
                    self.directive(&name, &rest, rest_lo, span);
                    i += 1;
                }
                _ => i = self.expand_at(&toks, i, 0),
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
        if depth >= MAX_DEPTH {
            self.error(
                "E0910",
                format!("`{n}` expands into itself (too deeply nested defines)"),
                t.span,
            );
            return i + 1;
        }
        let mut next = i + 1;
        let body = match &def.params {
            None => def.body.clone(),
            Some(params) => {
                if !matches!(toks.get(next).map(|t| &t.k), Some(K::Op("("))) {
                    // A define with parameters used without arguments is
                    // left as a name (OverPy reports it at the use).
                    self.out.push(t.clone());
                    return i + 1;
                }
                let (args, after) = split_args(toks, next);
                next = after;
                if args.len() != params.len()
                    && !(params.is_empty() && args.len() == 1 && args[0].is_empty())
                {
                    self.error(
                        "E0911",
                        format!(
                            "`{n}` takes {} argument{}, but {} were given",
                            params.len(),
                            if params.len() == 1 { "" } else { "s" },
                            args.len()
                        ),
                        t.span,
                    );
                }
                substitute(&def.body, params, &args)
            }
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
            let saved = std::mem::take(&mut self.out);
            let mut j = 0;
            while j < toks.len() {
                j = self.expand_at(&toks, j, depth);
            }
            out.push(std::mem::replace(&mut self.out, saved));
        }
        out.into()
    }

    fn directive(&mut self, name: &str, rest: &str, rest_lo: u32, span: Span) {
        match name {
            "include" => self.include(rest, span),
            "define" | "defineMember" => self.define(name == "defineMember", rest, rest_lo, span),
            "extension" => {
                let e = rest.trim();
                if !e.is_empty() {
                    self.options.extensions.push(e.to_string());
                }
            }
            // Kept in place: a prefix applies to the rules after it.
            "rulePrefix" => self.out.push(Tok {
                k: K::Directive {
                    name: name.into(),
                    rest: rest.into(),
                    rest_lo,
                },
                span,
            }),
            "setupTags" => self.options.setup_tags = true,
            "mainFile" => {}
            _ => self.options.ignored.push((name.to_string(), span)),
        }
    }

    fn include(&mut self, rest: &str, span: Span) {
        let Some(rel) = string_arg(rest) else {
            self.error("E0912", "`#!include` needs a file name in quotes", span);
            return;
        };
        let here = self
            .stack
            .last()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let candidates = [self.root_dir.join(&rel), here.join(&rel)];
        let mut err = String::new();
        for path in candidates {
            let path = normal(&path);
            if self.seen.contains(&path) {
                // Observed: a file already included (or one including
                // itself) is not included again.
                self.diags.push(Diagnostic::warning(
                    "W0907",
                    format!("`{rel}` is already included: it is not included again"),
                    span,
                ));
                return;
            }
            match (self.load)(&path) {
                Ok(text) => {
                    self.seen.push(path.clone());
                    let id = self.sm.add(path.display().to_string(), text.clone());
                    let base = self.sm.file(id).base;
                    let toks = lex(&text, base, Mode::File, self.diags);
                    self.stack.push(path);
                    self.file(toks);
                    self.stack.pop();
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
        table.insert(name, Define { params, body: toks });
    }
}

/// Splits `(a, b(c, d), e)` starting at the `(` at `open` into argument
/// token lists; returns them and the index after the `)`.
fn split_args(toks: &[Tok], open: usize) -> (Vec<Vec<Tok>>, usize) {
    let mut args = vec![Vec::new()];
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
                    return (args, i + 1);
                }
                args.last_mut().unwrap().push(t.clone());
            }
            K::Op(",") if depth == 1 => args.push(Vec::new()),
            K::Eof => break,
            _ => args.last_mut().unwrap().push(t.clone()),
        }
        i += 1;
    }
    (args, i)
}

fn substitute(body: &[Tok], params: &[Box<str>], args: &[Vec<Tok>]) -> Vec<Tok> {
    let mut out = Vec::with_capacity(body.len());
    for t in body {
        if let K::Name(n) = &t.k
            && let Some(k) = params.iter().position(|p| p == n)
        {
            if let Some(a) = args.get(k) {
                out.extend(a.iter().cloned());
            }
            continue;
        }
        out.push(t.clone());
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
    fn self_reference_is_an_error_not_a_hang() {
        let (_, d) = run(&[("main.opy", "#!define X X + 1\ny = X\n")]);
        assert_eq!(d.error_count(), 1);
    }
}
