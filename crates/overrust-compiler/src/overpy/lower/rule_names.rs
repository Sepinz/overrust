//! Rule names: `#!rulePrefix` and `#!rulePrefixTemplate`.
//!
//! OverPy names each rule with a template evaluated when the program is
//! compiled. Everything here was observed by running OverPy 9.7 on probe
//! programs (black box):
//!
//! * Without a template a rule is `[prefix] name`, except a rule without
//!   a name, a `@Delimiter` rule, or when no prefix is in force: then
//!   the name alone.
//! * `#!rulePrefixTemplate EXPR` names every rule of the program, before
//!   the directive too, with `EXPR` evaluated for that rule. A program
//!   has at most one.
//! * `#!rulePrefixTemplate` with nothing after it names a rule
//!   `[{$pathTitle}] name`, with the same exceptions as the default, and
//!   whatever the prefix.
//! * The variables: `$rule` (the name), `$prefix`, `$file` (the rule's
//!   file name without `.opy`), `$path` (its path from the main file's
//!   folder, `/` between folders, without `.opy`), each also as
//!   `…Upper`, `…Lower` and `…Title`, and `$isDelimiter` (a boolean).
//! * The template is a constant expression: strings and f-strings,
//!   numbers, `true`/`false`/`null`, `x if c else y`, `and`/`or` (giving
//!   one of their operands, as in Python), `not`, `==`, `!=`, arithmetic
//!   on numbers and `"…".format(…)`. It must give a string; a boolean in
//!   an f-string field, a comparison of strings by order or `"a" + "b"`
//!   is refused. Defines are not expanded in it.

use super::super::ast::{Arg, E, Expr};
use super::super::pre::normal;
use super::super::{lex, parse};
use overrust_syntax::{Diagnostic, Diagnostics, Span};
use std::path::Path;

/// How the program names its rules.
#[derive(Debug, Default)]
pub(super) enum Template {
    /// `[prefix] name` (no `#!rulePrefixTemplate`).
    #[default]
    Default,
    /// `#!rulePrefixTemplate` with nothing after it: `[{$pathTitle}] name`.
    Path,
    /// `#!rulePrefixTemplate EXPR`.
    Expr(Expr),
}

impl Template {
    /// Reads the template `rest` (the text after the directive, at
    /// `rest_lo`); `None`: no template given.
    pub(super) fn read(given: Option<&(String, u32, Span)>, diags: &mut Diagnostics) -> Template {
        let Some((rest, rest_lo, span)) = given else {
            return Template::Default;
        };
        if rest.trim().is_empty() {
            return Template::Path;
        }
        let tokens = lex::lex(rest, *rest_lo, lex::Mode::Define, diags);
        match parse::parse_expr(&tokens, diags) {
            Some(e) if !matches!(e.k, E::Error) => {
                if let Some(t) = tokens.iter().find(|t| {
                    t.span.lo >= e.span.hi && !matches!(t.k, lex::K::Eof | lex::K::Newline)
                }) {
                    diags.push(Diagnostic::error(
                        "E0980",
                        "the rule prefix template is one expression: this is after its end",
                        t.span,
                    ));
                    return Template::Default;
                }
                Template::Expr(e)
            }
            _ => {
                diags.push(Diagnostic::error(
                    "E0980",
                    "the rule prefix template is not an expression",
                    *span,
                ));
                Template::Default
            }
        }
    }
}

/// What a template is evaluated with, for one rule.
pub(super) struct Rule<'a> {
    pub name: &'a str,
    pub prefix: Option<&'a str>,
    pub delimiter: bool,
    /// The rule's file as the source map names it.
    pub file: &'a str,
}

/// Names rules with a template.
pub(super) struct Namer<'a> {
    template: Template,
    /// The main file's folder: `$path` is relative to it.
    root_dir: &'a Path,
    /// A template that failed once is not reported again: its rules get
    /// the default name.
    failed: bool,
}

impl<'a> Namer<'a> {
    pub(super) fn new(template: Template, root_dir: &'a Path) -> Self {
        Namer {
            template,
            root_dir,
            failed: false,
        }
    }

    /// The name of `r`.
    pub(super) fn name(&mut self, r: &Rule, diags: &mut Diagnostics) -> String {
        let plain = || r.name.to_string();
        let bracketed = |p: &str| {
            if r.name.is_empty() || r.delimiter {
                plain()
            } else {
                format!("[{p}] {}", r.name)
            }
        };
        match &self.template {
            Template::Default => match r.prefix {
                Some(p) if !p.is_empty() => bracketed(p),
                _ => plain(),
            },
            Template::Path => bracketed(&title(&self.path(r.file))),
            Template::Expr(_) if self.failed => Namer::default_name(r),
            Template::Expr(e) => {
                let vars = Vars {
                    rule: r,
                    path: self.path(r.file),
                };
                match eval(e, &vars) {
                    Ok(V::Str(s)) => s,
                    Ok(_) => self.fail(e.span, "it gives a value that is not a string", diags, r),
                    Err(Fail::NotPlain(span)) => {
                        self.fail(span, "this is not a constant string", diags, r)
                    }
                    Err(Fail::Unknown(name, span)) => {
                        let msg = format!(
                            "`{name}` is not a template variable (they are $rule, $prefix, \
                             $file, $path, each also …Upper, …Lower and …Title, and \
                             $isDelimiter)"
                        );
                        self.fail(span, &msg, diags, r)
                    }
                }
            }
        }
    }

    fn default_name(r: &Rule) -> String {
        match r.prefix {
            Some(p) if !p.is_empty() && !r.name.is_empty() && !r.delimiter => {
                format!("[{p}] {}", r.name)
            }
            _ => r.name.to_string(),
        }
    }

    fn fail(&mut self, span: Span, why: &str, diags: &mut Diagnostics, r: &Rule) -> String {
        self.failed = true;
        diags.push(
            Diagnostic::error(
                "E0980",
                format!("the rule prefix template does not give a rule name: {why}"),
                span,
            )
            .with_note(
                "it is evaluated when the program is compiled, as OverPy evaluates it: strings, \
                 f-strings, numbers, `x if c else y`, `and`, `or`, `not`, `==` and `!=`",
            ),
        );
        Namer::default_name(r)
    }

    /// The path of `file` from the main file's folder, `/` between
    /// folders, without `.opy` (observed: only `.opy`, in any case).
    fn path(&self, file: &str) -> String {
        let p = Path::new(file);
        // Included files are named from the main file's folder, as
        // written (`normal`): the main file as it was given.
        let rel = if self.root_dir.as_os_str().is_empty() {
            p
        } else {
            p.strip_prefix(normal(self.root_dir))
                .or_else(|_| p.strip_prefix(self.root_dir))
                .unwrap_or(p)
        };
        let mut s = rel.to_string_lossy().replace('\\', "/");
        if s.len() >= 4 && s[s.len() - 4..].eq_ignore_ascii_case(".opy") {
            s.truncate(s.len() - 4);
        }
        s
    }
}

/// Upper-cases each letter that starts a word: one after a character that
/// is not a letter or an apostrophe (observed: `a1b` is `A1B`, `a'b` is
/// `A'b`, `a’b` is `A’B`, `aéb` is `Aéb`); the other letters are kept.
pub(super) fn title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if prev.is_none_or(|p| !p.is_alphabetic() && p != '\'') {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        prev = Some(c);
    }
    out
}

struct Vars<'a> {
    rule: &'a Rule<'a>,
    path: String,
}

impl Vars<'_> {
    fn get(&self, name: &str) -> Option<V> {
        let (base, case) = ["Upper", "Lower", "Title"]
            .iter()
            .find_map(|c| name.strip_suffix(c).map(|b| (b, Some(*c))))
            .filter(|(b, _)| matches!(*b, "prefix" | "file" | "path"))
            .unwrap_or((name, None));
        let text = match base {
            "rule" => self.rule.name.to_string(),
            "prefix" => self.rule.prefix.unwrap_or("").to_string(),
            "path" => self.path.clone(),
            "file" => self.path.rsplit('/').next().unwrap_or("").to_string(),
            "isDelimiter" => return Some(V::Bool(self.rule.delimiter)),
            _ => return None,
        };
        Some(V::Str(match case {
            Some("Upper") => text.to_uppercase(),
            Some("Lower") => text.to_lowercase(),
            Some(_) => title(&text),
            None => text,
        }))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum V {
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
}

impl V {
    fn truthy(&self) -> bool {
        match self {
            V::Str(s) => !s.is_empty(),
            V::Num(n) => *n != 0.0,
            V::Bool(b) => *b,
            V::Null => false,
        }
    }
}

enum Fail {
    /// Not a constant the template can use.
    NotPlain(Span),
    /// `$name` that is not a template variable.
    Unknown(String, Span),
}

fn eval(e: &Expr, vars: &Vars) -> Result<V, Fail> {
    let not_plain = || Fail::NotPlain(e.span);
    match &e.k {
        E::Num(n) => Ok(V::Num(*n)),
        E::Str {
            prefix,
            text,
            fargs,
        } => match &**prefix {
            "" => Ok(V::Str(text.to_string())),
            "f" | "F" => {
                let args = fargs
                    .iter()
                    .map(|a| field(a, vars))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(V::Str(fill(text, &args, |_| None).ok_or_else(not_plain)?))
            }
            _ => Err(not_plain()),
        },
        E::Name(n) => match &**n {
            "true" | "True" => Ok(V::Bool(true)),
            "false" | "False" => Ok(V::Bool(false)),
            "null" | "None" => Ok(V::Null),
            n => match n.strip_prefix('$') {
                Some(v) => vars
                    .get(v)
                    .ok_or_else(|| Fail::Unknown(n.to_string(), e.span)),
                None => Err(not_plain()),
            },
        },
        E::Unary("not", x) => Ok(V::Bool(!eval(x, vars)?.truthy())),
        E::Unary("-", x) => match eval(x, vars)? {
            V::Num(n) => Ok(V::Num(-n)),
            _ => Err(not_plain()),
        },
        E::Binary("and", a, b) => {
            let a = eval(a, vars)?;
            if a.truthy() { eval(b, vars) } else { Ok(a) }
        }
        E::Binary("or", a, b) => {
            let a = eval(a, vars)?;
            if a.truthy() { Ok(a) } else { eval(b, vars) }
        }
        E::Binary(op @ ("==" | "!="), a, b) => {
            let (a, b) = (eval(a, vars)?, eval(b, vars)?);
            let same = std::mem::discriminant(&a) == std::mem::discriminant(&b);
            if !same && a != V::Null && b != V::Null {
                return Err(not_plain());
            }
            Ok(V::Bool((a == b) == (*op == "==")))
        }
        E::Binary(op @ ("+" | "-" | "*" | "/"), a, b) => match (eval(a, vars)?, eval(b, vars)?) {
            (V::Num(a), V::Num(b)) => Ok(V::Num(match *op {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                _ if b == 0.0 => return Err(not_plain()),
                _ => a / b,
            })),
            _ => Err(not_plain()),
        },
        E::IfElse { cond, then, els } => {
            if eval(cond, vars)?.truthy() {
                eval(then, vars)
            } else {
                eval(els, vars)
            }
        }
        E::Call(f, args) => format_call(f, args, vars).unwrap_or_else(|| Err(not_plain())),
        _ => Err(not_plain()),
    }
}

/// `"…".format(args)`; `None`: not a `.format` of a string.
fn format_call(f: &Expr, args: &[Arg], vars: &Vars) -> Option<Result<V, Fail>> {
    let E::Member(recv, name) = &f.k else {
        return None;
    };
    if &**name != "format" || args.iter().any(|a| a.name.is_some()) {
        return None;
    }
    let text = match eval(recv, vars) {
        Ok(V::Str(s)) => s,
        Ok(_) => return None,
        Err(e) => return Some(Err(e)),
    };
    let args = match args
        .iter()
        .map(|a| field(&a.value, vars))
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(a) => a,
        Err(e) => return Some(Err(e)),
    };
    let filled = fill(&text, &args, |n| n.parse().ok()).map(V::Str);
    Some(filled.ok_or(Fail::NotPlain(f.span)))
}

/// The text of a value in an f-string field: a boolean is refused
/// (observed), `null` is `0`.
fn field(e: &Expr, vars: &Vars) -> Result<String, Fail> {
    match eval(e, vars)? {
        V::Str(s) => Ok(s),
        V::Num(n) => {
            let mut s = String::new();
            overrust_workshop::emit::write_num(&mut s, n);
            Ok(s)
        }
        V::Null => Ok("0".into()),
        V::Bool(_) => Err(Fail::NotPlain(e.span)),
    }
}

/// Fills the `{}` (in order) and, where `index` reads one, `{n}` fields of
/// `text` with `args`; `{{` and `}}` are kept as written (observed).
/// `None`: a field without an argument, or an unknown field.
fn fill(text: &str, args: &[String], index: impl Fn(&str) -> Option<usize>) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut next = 0;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("{{") || rest.starts_with("}}") {
            out.push_str(&rest[..2]);
            rest = &rest[2..];
        } else if c == '{' {
            let end = rest.find('}')?;
            let inner = &rest[1..end];
            let i = if inner.is_empty() {
                next += 1;
                next - 1
            } else {
                index(inner)?
            };
            out.push_str(args.get(i)?);
            rest = &rest[end + 1..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(
        template: &str,
        rule: &str,
        prefix: Option<&str>,
        delimiter: bool,
        file: &str,
    ) -> String {
        let mut d = Diagnostics::new();
        let given = (!template.is_empty()).then(|| (template.to_string(), 0u32, Span::new(0, 0)));
        let t = Template::read(given.as_ref(), &mut d);
        let mut n = Namer::new(t, Path::new("/p"));
        let out = n.name(
            &Rule {
                name: rule,
                prefix,
                delimiter,
                file,
            },
            &mut d,
        );
        if d.has_errors() {
            return format!("ERR {}", d.list[0].message);
        }
        out
    }

    fn opy(template: &str, rule: &str, prefix: Option<&str>) -> String {
        named(template, rule, prefix, false, "/p/t.opy")
    }

    #[test]
    fn the_default_names_as_overpy_does() {
        assert_eq!(named("", "a", None, false, "/p/t.opy"), "a");
        assert_eq!(named("", "a", Some("P"), false, "/p/t.opy"), "[P] a");
        assert_eq!(named("", "", Some("P"), false, "/p/t.opy"), "");
        assert_eq!(named("", "a", Some("P"), true, "/p/t.opy"), "a");
    }

    #[test]
    fn an_empty_template_names_rules_by_their_path() {
        let t = " ";
        assert_eq!(
            named(t, "a", Some("p q"), false, "/p/Main File.opy"),
            "[Main File] a"
        );
        assert_eq!(
            named(t, "i", None, false, "/p/sub dir/Inc-file.x.opy"),
            "[Sub Dir/Inc-File.X] i"
        );
        assert_eq!(named(t, "", None, false, "/p/t.opy"), "");
        assert_eq!(named(t, "d", None, true, "/p/t.opy"), "d");
    }

    #[test]
    fn variables_and_their_cases() {
        let f = "/p/sub dir/Inc-file.x.OPY";
        let t = r#"f"<{$prefix}/{$file}/{$path}/{$pathUpper}/{$fileTitle}/{$pathTitle}/{$prefixLower}>""#;
        assert_eq!(
            named(t, "j", Some("P q"), false, f),
            "<P q/Inc-file.x/sub dir/Inc-file.x/SUB DIR/INC-FILE.X/Inc-File.X/Sub Dir/Inc-File.X/p q>"
        );
        assert_eq!(named("$path", "j", None, false, "/p/x.txt"), "x.txt");
        assert_eq!(
            opy(r#"f"{$prefixTitle}""#, "a", Some("my pRe-fix_a")),
            "My PRe-Fix_A"
        );
        assert_eq!(
            opy(r#"f"{$prefixUpper}""#, "a", Some("aéb cßd")),
            "AÉB CSSD"
        );
    }

    #[test]
    fn title_case_as_observed() {
        assert_eq!(title("abc dEF"), "Abc DEF");
        assert_eq!(title("a1b c2d"), "A1B C2D");
        assert_eq!(title("x.y z"), "X.Y Z");
        assert_eq!(title("élan été"), "Élan Été");
        assert_eq!(title("_a -b"), "_A -B");
        assert_eq!(title("'a b"), "'a B");
        assert_eq!(title("a’b c"), "A’B C");
        assert_eq!(title("aéb"), "Aéb");
    }

    #[test]
    fn the_bastion_template_is_the_default() {
        let t = r#"f"[{$prefix}] {$rule}" if $prefix and $rule and not $isDelimiter else $rule"#;
        for (rule, prefix, delim) in [
            ("a", None, false),
            ("a", Some("P"), false),
            ("", Some("P"), false),
            ("a", Some("P"), true),
        ] {
            assert_eq!(
                named(t, rule, prefix, delim, "/p/t.opy"),
                named("", rule, prefix, delim, "/p/t.opy")
            );
        }
    }

    #[test]
    fn expressions_as_observed() {
        assert_eq!(opy(r#""a" if $prefix == "" else "b""#, "b", None), "a");
        assert_eq!(opy(r#""y" if $rule != "a" else "n""#, "a", None), "n");
        assert_eq!(opy(r#""y" if 0 else "n""#, "a", None), "n");
        assert_eq!(opy(r#""y" if "" else "n""#, "a", None), "n");
        assert_eq!(opy(r#""y" if not not $rule else "n""#, "a", None), "y");
        assert_eq!(opy(r#"("y" if $rule else "n")"#, "a", None), "y");
        assert_eq!(opy(r#"$rule or "e""#, "", None), "e");
        assert_eq!(opy(r#"$prefix and "e""#, "", None), "");
        assert_eq!(opy(r#"$prefix and "e""#, "", Some("p")), "e");
        assert_eq!(opy(r#"f"{$prefix or 0}""#, "", None), "0");
        assert_eq!(opy(r#"f"{null}""#, "a", None), "0");
        assert_eq!(opy(r#"f"{1+2}""#, "a", None), "3");
        assert_eq!(opy(r#"f"{'q'}""#, "a", None), "q");
        assert_eq!(opy(r#"f"{$rule}" "x" 'y'"#, "b", None), "bxy");
        assert_eq!(opy(r#""{{x}}""#, "a", None), "{{x}}");
        assert_eq!(opy(r#"f"{{x}}""#, "a", None), "{{x}}");
        assert_eq!(opy(r#""{0}".format($rule)"#, "a", None), "a");
        assert_eq!(
            opy(r#""a" if $isDelimiter == false else "b""#, "b", None),
            "a"
        );
        assert_eq!(opy("$rule # a comment", "b", None), "b");
    }

    #[test]
    fn refusals_as_observed() {
        for t in [
            r#"f"<{$isDelimiter}>""#,
            r#"f"{true}""#,
            r#""a" + "b""#,
            "5",
            "true",
            r#"$prefix != "" and $rule == "a""#,
            r#""y" if $rule > "a" else "n""#,
            r#"f"{len($rule)}""#,
            "$rule.upper()",
        ] {
            assert!(opy(t, "a", None).starts_with("ERR"), "{t}");
        }
        // Observed for a rule without a name, which takes the number.
        assert!(opy(r#"f"{$rule}" if $rule else 5"#, "", None).starts_with("ERR"));
        assert!(opy("f\"{$undefinedVar}\"", "a", None).contains("not a template variable"));
        assert!(opy("$rule $rule", "a", None).starts_with("ERR"));
    }
}
