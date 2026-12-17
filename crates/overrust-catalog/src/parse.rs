//! Parser for the `.def` catalog format (see `catalog/FORMAT.md`).

use crate::ty::Ty;
use crate::{Catalog, Enum, EnumId, Event, Func, Param, Tags, Variant};
use std::fmt;

#[derive(Debug, Clone)]
pub struct CatalogError {
    pub file: &'static str,
    pub line: u32,
    pub message: String,
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.file.is_empty() {
            write!(f, "{}", self.message)
        } else {
            write!(f, "{}:{}: {}", self.file, self.line, self.message)
        }
    }
}

impl std::error::Error for CatalogError {}

struct Decl {
    file: &'static str,
    line: u32,
    /// Declaration text with comments removed (continuation lines joined).
    text: String,
}

/// Removes a trailing `#` comment, ignoring `#` inside quotes.
fn strip_comment(line: &str) -> &str {
    let mut in_str = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_str = !in_str,
            '#' if !in_str => return &line[..i],
            _ => {}
        }
    }
    line
}

fn split_decls(file: &'static str, src: &'static str) -> Vec<Decl> {
    let mut out: Vec<Decl> = Vec::new();
    for (i, raw) in src.lines().enumerate() {
        let line = strip_comment(raw);
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let first = t.split_whitespace().next().unwrap_or("");
        let starts = !line.starts_with([' ', '\t'])
            && matches!(first, "action" | "value" | "event" | "enum");
        if starts {
            out.push(Decl {
                file,
                line: i as u32 + 1,
                text: t.to_string(),
            });
        } else if let Some(d) = out.last_mut() {
            // `|` marks a continuation line. In enums it also separates
            // variants, so it is kept there; elsewhere it is dropped.
            let is_enum = d.text.starts_with("enum");
            let t = if is_enum {
                t
            } else {
                t.strip_prefix('|').map_or(t, str::trim_start)
            };
            d.text.push('\n');
            d.text.push_str(t);
        } else {
            // Content before any declaration: ignore stray lines? No: be strict.
            out.push(Decl {
                file,
                line: i as u32 + 1,
                text: t.to_string(),
            });
        }
    }
    out
}

/// A tiny cursor over a declaration's text.
struct Cur<'a> {
    s: &'a str,
    i: usize,
}

impl<'a> Cur<'a> {
    fn ws(&mut self) {
        while let Some(c) = self.s[self.i..].chars().next() {
            if c.is_whitespace() {
                self.i += c.len_utf8();
            } else {
                break;
            }
        }
    }
    fn peek(&mut self) -> Option<char> {
        self.ws();
        self.s[self.i..].chars().next()
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += c.len_utf8();
            true
        } else {
            false
        }
    }
    fn eat_str(&mut self, p: &str) -> bool {
        self.ws();
        if self.s[self.i..].starts_with(p) {
            self.i += p.len();
            true
        } else {
            false
        }
    }
    fn word(&mut self) -> Option<&'a str> {
        self.ws();
        let start = self.i;
        for (off, c) in self.s[start..].char_indices() {
            if !(c.is_alphanumeric() || c == '_') {
                self.i = start + off;
                return (self.i > start).then(|| &self.s[start..self.i]);
            }
        }
        self.i = self.s.len();
        (self.i > start).then(|| &self.s[start..])
    }
    fn quoted(&mut self) -> Option<&'a str> {
        self.ws();
        if !self.s[self.i..].starts_with('"') {
            return None;
        }
        let start = self.i + 1;
        let end = self.s[start..].find('"')? + start;
        self.i = end + 1;
        Some(&self.s[start..end])
    }
    /// Text up to (not including) the matching `)` for an already-consumed `(`.
    fn balanced(&mut self) -> Option<&'a str> {
        let start = self.i;
        let mut depth = 1;
        let mut in_str = false;
        for (off, c) in self.s[start..].char_indices() {
            match c {
                '"' => in_str = !in_str,
                '(' if !in_str => depth += 1,
                ')' if !in_str => {
                    depth -= 1;
                    if depth == 0 {
                        self.i = start + off + 1;
                        return Some(&self.s[start..start + off]);
                    }
                }
                _ => {}
            }
        }
        None
    }
    fn rest(&mut self) -> &'a str {
        self.ws();
        &self.s[self.i..]
    }
}

/// Splits on commas at paren depth 0, outside quotes.
fn split_top(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut in_str, mut start) = (0i32, false, 0);
    for (i, c) in s.char_indices() {
        match c {
            '"' => in_str = !in_str,
            '(' | '<' if !in_str => depth += 1,
            ')' | '>' if !in_str => depth -= 1,
            ',' if !in_str && depth == 0 => {
                out.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    let last = s[start..].trim();
    if !last.is_empty() {
        out.push(last);
    }
    out
}

/// Parses and indexes a full catalog from `(file name, contents)` pairs.
pub fn parse_catalog(sources: &[(&'static str, &'static str)]) -> Result<Catalog, CatalogError> {
    // Declarations must be leaked-'static slices of the sources so `Func`
    // can hold `&'static str`. We parse from the original source text by
    // re-locating names inside it, which keeps everything zero-copy.
    let mut decls = Vec::new();
    for &(file, src) in sources {
        decls.extend(split_decls(file, src));
    }

    let mut cat = Catalog::default();
    let err = |d: &Decl, m: String| CatalogError {
        file: d.file,
        line: d.line,
        message: m,
    };

    // Pass 1: enums (so `@Enum` references can resolve in any order).
    for d in &decls {
        if !d.text.starts_with("enum") {
            continue;
        }
        let text: &'static str = intern_static(&d.text);
        let mut c = Cur { s: text, i: 4 };
        let name = c
            .word()
            .ok_or_else(|| err(d, "expected enum name".into()))?;
        if !c.eat('{') {
            return Err(err(d, format!("expected `{{` after enum {name}")));
        }
        let mut variants = Vec::new();
        loop {
            while matches!(c.peek(), Some('|' | ',')) {
                c.i += 1;
            }
            if c.eat('}') {
                break;
            }
            let ident = c.word().ok_or_else(|| {
                err(
                    d,
                    format!(
                        "expected variant in enum {name}, found `{}`",
                        c.rest().lines().next().unwrap_or("")
                    ),
                )
            })?;
            let wname = c
                .quoted()
                .ok_or_else(|| err(d, format!("expected quoted name for {name}::{ident}")))?;
            let same = if c.eat('=') {
                Some(c.word().ok_or_else(|| {
                    err(
                        d,
                        format!("expected a variant after `=` for {name}::{ident}"),
                    )
                })?)
            } else {
                None
            };
            variants.push(Variant { ident, wname, same });
        }
        if let Some(existing) = cat.enums.iter_mut().find(|e| e.name == name) {
            // Merge duplicate declarations (enums are shared between files).
            for v in variants {
                match existing.variants.iter().find(|x| x.ident == v.ident) {
                    Some(x) if x.wname != v.wname || x.same != v.same => {
                        return Err(err(
                            d,
                            format!(
                                "conflicting definitions of {name}::{}: `{}` vs `{}`",
                                v.ident, x.wname, v.wname
                            ),
                        ));
                    }
                    Some(_) => {}
                    None => existing.variants.push(v),
                }
            }
        } else {
            cat.enums.push(Enum {
                name,
                variants,
                by_ident: Default::default(),
                by_wname: Default::default(),
            });
        }
    }
    let enum_names: Vec<&'static str> = cat.enums.iter().map(|e| e.name).collect();
    let lookup = |n: &str| {
        enum_names
            .iter()
            .position(|e| *e == n)
            .map(|i| EnumId(i as u16))
    };

    // Pass 2: everything else.
    for d in &decls {
        let text: &'static str = intern_static(&d.text);
        let mut c = Cur { s: text, i: 0 };
        let kw = c.word().unwrap_or("");
        match kw {
            "enum" => {}
            "event" => {
                let ident = c
                    .word()
                    .ok_or_else(|| err(d, "expected event ident".into()))?;
                let wname = c
                    .quoted()
                    .ok_or_else(|| err(d, format!("expected quoted name for event {ident}")))?;
                let rest = c.rest();
                let player = rest.contains("player");
                cat.events.push(Event {
                    ident,
                    wname,
                    player,
                });
            }
            "action" | "value" => {
                let ident = c
                    .word()
                    .ok_or_else(|| err(d, format!("expected {kw} ident")))?;
                let wname = c
                    .quoted()
                    .ok_or_else(|| err(d, format!("expected quoted name for {kw} {ident}")))?;
                let ret = if kw == "value" {
                    if !c.eat_str("->") {
                        return Err(err(d, format!("value {ident} is missing `-> Type`")));
                    }
                    c.ws();
                    let start = c.i;
                    let mut depth = 0;
                    for (off, ch) in text[start..].char_indices() {
                        match ch {
                            '<' => depth += 1,
                            '>' => depth -= 1,
                            ch if depth == 0 && (ch.is_whitespace() || ch == '[' || ch == '(') => {
                                c.i = start + off;
                                break;
                            }
                            _ => {}
                        }
                        c.i = start + off + ch.len_utf8();
                    }
                    let tname = &text[start..c.i];
                    Ty::parse(tname, &lookup)
                        .ok_or_else(|| err(d, format!("unknown type `{tname}` in {ident}")))?
                } else {
                    Ty::VOID
                };
                let mut tags = Tags::default();
                if c.eat('[') {
                    let end = text[c.i..]
                        .find(']')
                        .ok_or_else(|| err(d, "unclosed tag list".into()))?
                        + c.i;
                    for t in text[c.i..end].split(',') {
                        tags.0 |= match t.trim() {
                            "flow" => Tags::FLOW,
                            "ext" => Tags::EXT,
                            "deprecated" => Tags::DEPRECATED,
                            "ctx" => Tags::CTX,
                            "const" => Tags::CONST,
                            "pure" => 0,
                            "variadic" => Tags::VARIADIC,
                            "literal" => Tags::LITERAL,
                            "test" => Tags::TEST,
                            "" => 0,
                            other => {
                                return Err(err(d, format!("unknown tag `{other}` on {ident}")));
                            }
                        };
                    }
                    c.i = end + 1;
                }
                let mut params = Vec::new();
                if c.eat('(') {
                    let inner = c
                        .balanced()
                        .ok_or_else(|| err(d, format!("unbalanced parentheses in {ident}")))?;
                    for p in split_top(inner) {
                        let (head, default) = match find_top_eq(p) {
                            Some(eq) => (&p[..eq], Some(p[eq + 1..].trim())),
                            None => (p, None),
                        };
                        let (pname, pty) = head.split_once(':').ok_or_else(|| {
                            err(d, format!("parameter `{p}` of {ident} needs `name: Type`"))
                        })?;
                        let ty = Ty::parse(pty, &lookup).ok_or_else(|| {
                            err(
                                d,
                                format!(
                                    "unknown type `{}` for parameter {} of {ident}",
                                    pty.trim(),
                                    pname.trim()
                                ),
                            )
                        })?;
                        params.push(Param {
                            name: pname.trim(),
                            ty,
                            default: default.filter(|s| !s.is_empty()),
                        });
                    }
                }
                // Tags may also follow the parameter list.
                if c.eat('[') {
                    let end = text[c.i..]
                        .find(']')
                        .ok_or_else(|| err(d, "unclosed tag list".into()))?
                        + c.i;
                    for t in text[c.i..end].split(',') {
                        if t.trim() == "variadic" {
                            tags.0 |= Tags::VARIADIC;
                        }
                    }
                }
                let f = Func {
                    ident,
                    wname,
                    ret,
                    params,
                    tags,
                    line: d.line,
                };
                if kw == "action" {
                    cat.actions.push(f)
                } else {
                    cat.values.push(f)
                }
            }
            _ => {
                return Err(err(
                    d,
                    format!("unexpected line `{}`", d.text.lines().next().unwrap_or("")),
                ));
            }
        }
    }
    cat.index().map_err(|mut e| {
        e.file = "catalog";
        e
    })?;
    check_same(&cat)?;
    for &(_, src) in sources {
        note_extensions(&mut cat, src);
    }
    Ok(cat)
}

/// Each `= Ident` names another variant of its own enum, one that is not
/// itself held as another: a name the reader would otherwise drop from its
/// own lookup, or an alias that silently stops being one.
fn check_same(cat: &Catalog) -> Result<(), CatalogError> {
    for en in &cat.enums {
        for v in &en.variants {
            let Some(b) = v.same else { continue };
            let why = if b == v.ident {
                "is itself".to_string()
            } else {
                match en.variant(b) {
                    None => format!("is not a variant of {}", en.name),
                    Some(i) if en.variants[i as usize].same.is_some() => {
                        format!(
                            "is itself held as {}",
                            en.variants[i as usize].same.unwrap()
                        )
                    }
                    Some(_) => continue,
                }
            };
            return Err(CatalogError {
                file: "catalog",
                line: 0,
                message: format!("{}::{} = {b}: `{b}` {why}", en.name, v.ident),
            });
        }
    }
    Ok(())
}

/// Records the variants after a `# ext: Name` line of an enum as needing
/// that Workshop extension, up to the next marker or the enum's end.
fn note_extensions(cat: &mut Catalog, src: &'static str) {
    let mut current: Option<EnumId> = None;
    let mut ext: Option<&'static str> = None;
    for line in src.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("enum ") {
            let name = rest.split([' ', '{']).next().unwrap_or("");
            current = cat.enum_by_name(name);
            ext = None;
        } else if t == "}" {
            current = None;
            ext = None;
        } else if let Some(name) = t.strip_prefix("# ext:") {
            ext = Some(name.trim());
        } else if let (Some(e), Some(x), Some(rest)) = (current, ext, t.strip_prefix('|')) {
            let ident = rest.split_whitespace().next().unwrap_or("");
            if let Some(v) = cat.enum_(e).variant(ident) {
                cat.extensions.insert((e.0, v), x);
            }
        }
    }
}

fn find_top_eq(p: &str) -> Option<usize> {
    let mut in_str = false;
    for (i, c) in p.char_indices() {
        match c {
            '"' => in_str = !in_str,
            '=' if !in_str => return Some(i),
            _ => {}
        }
    }
    None
}

/// Declarations are reassembled strings (comments stripped, lines joined), so
/// they must outlive the catalog. The catalog is created once per process and
/// lives forever, so leaking is the correct ownership model here.
fn intern_static(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_variants_are_tagged() {
        let c = crate::catalog();
        let e = c.enum_by_name("BeamEffect").unwrap();
        let tagged = |id: &str| c.extension_of(e, c.enum_(e).variant(id).unwrap());
        assert_eq!(tagged("GoodBeam"), None);
        assert_eq!(tagged("MercyHealBeam"), Some("Beam Effects"));
        let p = c.enum_by_name("PlayEffect").unwrap();
        let v = c.enum_(p).variant("AnaSleepingSound").unwrap();
        assert_eq!(c.extension_of(p, v), Some("Buff and Debuff Sounds"));
    }

    #[test]
    fn parses_all_forms() {
        let src = r#"
# comment
event ongoing_global "Ongoing - Global"
event player_died "Player Died" [player]
enum WaitBehavior { IgnoreCondition "Ignore Condition", AbortWhenFalse "Abort When False" }
enum Op {
  | Eq "=="  # trailing
  | Ne "!="
}
value add "Add" -> Any [const] (left: Any = 0, right: Any = 0)
value event_player "Event Player" -> Player [ctx]
value players "All Players" -> Array<Player> (team: Team = All Teams)
action wait "Wait" [flow] (time: Number = 0.016, behavior: @WaitBehavior = Ignore Condition)
action teleport "Teleport" (player: Players = Event Player,
  | position: Vector = Vector(0, 0, 0))
"#;
        let src: &'static str = Box::leak(src.to_string().into_boxed_str());
        let c = parse_catalog(&[("t.def", src)]).unwrap();
        assert_eq!(c.events.len(), 2);
        assert!(c.events[1].player);
        let wait = c.action(c.action_by_ident("wait").unwrap());
        assert!(wait.tags.has(Tags::FLOW));
        assert_eq!(wait.params[1].default, Some("Ignore Condition"));
        let tp = c.action(c.action_by_ident("teleport").unwrap());
        assert_eq!(tp.params[1].default, Some("Vector(0, 0, 0)"));
        let ap = c.value(c.value_by_ident("players").unwrap());
        assert_eq!(ap.ret, Ty::PLAYER.array_of());
        assert_eq!(c.enum_(c.enum_by_name("Op").unwrap()).variants.len(), 2);
    }

    fn same_err(body: &str) -> String {
        let src: &'static str = Box::leak(format!("enum E {{ {body} }}\n").into_boxed_str());
        parse_catalog(&[("t.def", src)]).unwrap_err().message
    }

    #[test]
    fn a_held_variant_names_another_of_its_enum() {
        let src: &'static str = "enum E { A \"A\", B \"B\" = A }\n";
        let c = parse_catalog(&[("t.def", src)]).unwrap();
        let e = c.enum_(c.enum_by_name("E").unwrap());
        assert_eq!(e.same_as(1), Some(0));
        assert_eq!(e.same_as(0), None);
        assert!(same_err("A \"A\", B \"B\" = C").contains("not a variant"));
        assert!(same_err("A \"A\" = A").contains("is itself"));
        assert!(same_err("A \"A\" = B, B \"B\" = A").contains("held as"));
        assert!(same_err("A \"A\", B \"B\" = A, C \"C\" = B").contains("held as"));
    }

    #[test]
    fn rejects_unknown_types() {
        let src: &'static str = "value v \"V\" -> Nonsense\n";
        assert!(parse_catalog(&[("t.def", src)]).is_err());
    }
}
