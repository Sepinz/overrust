//! OverPy's `settings { ... }` block, translated to the Workshop's own
//! settings text (what `settings { ... }` holds in an OverRust program).
//!
//! OverPy writes its settings in JSON with its own key spellings
//! (`"heroes": {"allTeams": {"ana": {"ability1Cooldown%": 50}}}`); the
//! game reads them under their in-game names (`heroes { General { Ana {
//! Sleep Dart Cooldown Time: 50% } } }`). How each key and value is
//! written is in `catalog/overpy_settings.tsv`, observed from OverPy's
//! output by `bench/opy_settings.py`; no OverPy source is read. A key the
//! table does not have is written as it is given, which is what OverPy
//! does with a key it does not know, with warning W0912.

use super::Lower;
use crate::overpy::ast::{E, Expr};
use overrust_syntax::{Diagnostic, FxHashMap, Span};
use std::sync::OnceLock;

const TABLE: &str = include_str!("../../../../../catalog/overpy_settings.tsv");

/// How a setting's value is written.
#[derive(Debug, Default)]
enum Form {
    /// `{}` is the number: `{}%` or `{}`.
    Number(String),
    Bool {
        yes: String,
        no: String,
    },
    /// OverPy's value and the game's.
    Enum(Vec<(String, String)>),
    /// Free text, written quoted.
    Text,
    /// A list of maps or heroes, under this name (`enabled maps`).
    List(String),
    #[default]
    None,
}

#[derive(Default)]
struct Table {
    /// (context, OverPy key) → (Workshop name, form).
    settings: FxHashMap<(String, String), (String, Form)>,
    /// (kind, OverPy name) → Workshop name, for `mode`, `hero`, `map`
    /// and `team`.
    names: FxHashMap<(String, String), String>,
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = Table::default();
        for line in TABLE.lines() {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            let key = |_: usize| (f[1].to_string(), f[2].to_string());
            match f[0] {
                "number" if f.len() >= 5 => {
                    t.settings
                        .insert(key(1), (f[3].into(), Form::Number(f[4].into())));
                }
                "string" if f.len() >= 4 => {
                    t.settings.insert(key(1), (f[3].into(), Form::Text));
                }
                "list" if f.len() >= 4 => {
                    t.settings
                        .insert(key(1), (String::new(), Form::List(f[3].into())));
                }
                "bool" if f.len() >= 6 => {
                    let e = t.settings.entry(key(1)).or_insert_with(|| {
                        (
                            f[3].into(),
                            Form::Bool {
                                yes: String::new(),
                                no: String::new(),
                            },
                        )
                    });
                    if let Form::Bool { yes, no } = &mut e.1 {
                        if f[4] == "true" {
                            *yes = f[5].into();
                        } else {
                            *no = f[5].into();
                        }
                    }
                }
                "enum" if f.len() >= 6 => {
                    let e = t
                        .settings
                        .entry(key(1))
                        .or_insert_with(|| (f[3].into(), Form::Enum(Vec::new())));
                    if let Form::Enum(v) = &mut e.1 {
                        v.push((f[4].into(), f[5].into()));
                    }
                }
                "variant" if f.len() >= 4 => {
                    t.names
                        .insert((format!("variant:{}", f[1]), f[2].into()), f[3].into());
                }
                "map" | "hero" | "mode" | "team" if f.len() >= 3 => {
                    t.names.insert((f[0].into(), f[1].into()), f[2].into());
                }
                _ => {}
            }
        }
        t
    })
}

/// A line or a block of Workshop settings text.
enum Node {
    Line(String),
    Block(String, Vec<Node>),
}

fn render(nodes: &[Node], depth: usize, out: &mut String) {
    let tabs = "\t".repeat(depth);
    for n in nodes {
        match n {
            Node::Line(l) => {
                out.push_str(&tabs);
                out.push_str(l);
                out.push('\n');
            }
            Node::Block(name, kids) => {
                out.push_str(&format!("{tabs}{name}\n{tabs}{{\n"));
                render(kids, depth + 1, out);
                out.push_str(&format!("{tabs}}}\n"));
            }
        }
    }
}

/// A finite number as OverPy writes it: JavaScript's shortest form, with
/// an exponent outside 1e-6..1e21 (`1e+21`, `1e-7`; observed).
fn number(n: f64) -> String {
    if n == 0.0 {
        // Also -0, which JavaScript prints as 0.
        return "0".into();
    }
    if (1e-6..1e21).contains(&n.abs()) {
        return format!("{n}");
    }
    let s = format!("{n:e}");
    match s.split_once('e') {
        Some((m, e)) if !e.starts_with('-') => format!("{m}e+{e}"),
        _ => s,
    }
}

/// `Blizzard` with a soft hyphen after its first letter, in any case, as
/// OverPy writes it in settings text (observed; see `docs/overpy.md`).
fn soft_hyphens(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len() + 2);
    let mut last = 0;
    for (i, _) in lower.match_indices("blizzard") {
        out.push_str(&s[last..=i]);
        out.push('\u{ad}');
        last = i + 1;
    }
    out.push_str(&s[last..]);
    out
}

/// A string as the game reads it in settings.
fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The math functions OverPy works out in settings values, with
/// JavaScript's semantics (observed: `round(-2.5)` is -2, `sin` takes
/// radians and `sinDeg` degrees), except that `sqrt` of a negative number
/// is 0, as in the Workshop and in OverPy's output. `None` if `name` is not one; `Some(None)`
/// if the arguments do not fit it.
fn math(name: &str, x: &[f64]) -> Option<Option<f64>> {
    let one = |f: fn(f64) -> f64| Some(if let [a] = x { Some(f(*a)) } else { None });
    let deg = |f: fn(f64) -> f64| {
        Some(if let [a] = x {
            Some(f(a.to_radians()))
        } else {
            None
        })
    };
    match name {
        "sqrt" => one(|a| if a < 0.0 { 0.0 } else { a.sqrt() }),
        "abs" => one(f64::abs),
        "floor" => one(f64::floor),
        "ceil" => one(f64::ceil),
        "round" => one(|a| (a + 0.5).floor()),
        "sin" => one(f64::sin),
        "cos" => one(f64::cos),
        "tan" => one(f64::tan),
        "sinDeg" => deg(f64::sin),
        "cosDeg" => deg(f64::cos),
        "tanDeg" => deg(f64::tan),
        "min" => Some((!x.is_empty()).then(|| x.iter().copied().fold(f64::INFINITY, f64::min))),
        "max" => Some((!x.is_empty()).then(|| x.iter().copied().fold(f64::NEG_INFINITY, f64::max))),
        _ => None,
    }
}

/// An f-string's text with each `{}` replaced by the next part.
fn fill(text: &str, parts: Vec<String>) -> String {
    let mut it = parts.into_iter();
    let mut s = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("{}") {
        s.push_str(&rest[..i]);
        s.push_str(&it.next().unwrap_or_default());
        rest = &rest[i + 2..];
    }
    s.push_str(rest);
    s
}

/// A settings value, once macros, arithmetic and strings are worked out.
#[derive(Clone)]
enum V {
    Num(f64),
    Bool(bool),
    Str(String),
    List(Vec<(V, Span)>),
    /// An object: its keys in source order, with their expressions (each
    /// section reads them in its own context).
    Obj(Vec<(String, Expr)>),
}

/// How deep macros may nest inside a settings value.
const MAX_DEPTH: u32 = 64;
/// How many expressions one settings block may evaluate: macros that
/// double at each level would otherwise take exponential time.
const MAX_STEPS: u32 = 200_000;

impl Lower<'_> {
    /// The Workshop settings text for OverPy's `settings` value `e`, with
    /// the extensions `#!extension` enables.
    pub(super) fn settings_text(&mut self, e: &Expr, extensions: &[String]) -> Option<String> {
        self.settings_steps = 0;
        let V::Obj(sections) = self.svalue(e)? else {
            self.err(
                "E0974",
                "`settings` must be an object: `settings { ... }`",
                e.span,
            );
            return None;
        };
        let mut out = Vec::new();
        for (sec, body) in sections {
            let node = match sec.as_str() {
                "main" | "lobby" => self.section(&sec, &body),
                "gamemodes" => self.modes(&body),
                "heroes" => self.heroes(&body),
                "workshop" => self.workshop(&body),
                _ => {
                    self.warn(
                        "W0912",
                        format!("`{sec}` is not a settings section OverRust knows: it is left out"),
                        body.span,
                    );
                    None
                }
            };
            out.extend(node);
        }
        let ext = self.extension_names(extensions, e.span);
        if !ext.is_empty() {
            out.push(Node::Block(
                "extensions".into(),
                ext.into_iter().map(Node::Line).collect(),
            ));
        }
        // The block itself: the emitter writes the `settings` word.
        let mut text = String::from("{\n");
        render(&out, 1, &mut text);
        text.push_str("}\n");
        Some(text)
    }

    /// `#!extension` names in the game's spelling: `playMoreEffects` is
    /// `Play More Effects`.
    fn extension_names(&mut self, names: &[String], span: Span) -> Vec<String> {
        let squash = |s: &str| {
            s.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
                .to_lowercase()
        };
        names
            .iter()
            .filter_map(|n| {
                let found = crate::settings::EXTENSIONS
                    .iter()
                    .find(|e| squash(e) == squash(n))
                    .map(|e| e.to_string());
                if found.is_none() {
                    self.warn(
                        "W0912",
                        format!("`{n}` is not a Workshop extension: it is left out"),
                        span,
                    );
                }
                found
            })
            .collect()
    }

    /// The value of a settings expression. OverPy works settings values
    /// out when it compiles, so they may use macros (`percent(x)`),
    /// arithmetic and string concatenation, as long as everything is
    /// known then.
    fn svalue(&mut self, e: &Expr) -> Option<V> {
        self.svalue_at(e, 0)
    }

    fn svalue_at(&mut self, e: &Expr, depth: u32) -> Option<V> {
        self.settings_steps += 1;
        if self.settings_steps == MAX_STEPS {
            self.err(
                "E0974",
                "this settings block takes too long to work out (do its macros grow at each level?)",
                e.span,
            );
        }
        if self.settings_steps >= MAX_STEPS {
            return None;
        }
        let v = self.svalue_step(e, depth)?;
        if let V::Num(n) = v
            && !n.is_finite()
        {
            self.err(
                "E0974",
                format!("this settings value is not a finite number ({n})"),
                e.span,
            );
            return None;
        }
        Some(v)
    }

    fn svalue_step(&mut self, e: &Expr, depth: u32) -> Option<V> {
        if depth > MAX_DEPTH {
            self.err(
                "E0974",
                "macros nest too deeply in this settings value",
                e.span,
            );
            return None;
        }
        if matches!(e.k, E::Name(_) | E::Member(..) | E::Call(..))
            && let Some(x) = self.macro_target(e)
        {
            return self.svalue_at(&x, depth + 1);
        }
        Some(match &e.k {
            E::Num(n) => V::Num(*n),
            E::Member(o, m) if matches!(&o.k, E::Name(en) if self.enums.contains_key(en)) => {
                let E::Name(en) = &o.k else { unreachable!() };
                return self.enum_value(en, m, e.span, depth);
            }
            E::Name(n) if &**n == "true" || &**n == "True" => V::Bool(true),
            E::Name(n) if &**n == "false" || &**n == "False" => V::Bool(false),
            E::Unary(op, x) => match (*op, self.svalue_at(x, depth)?) {
                ("-", V::Num(n)) => V::Num(-n),
                ("+", V::Num(n)) => V::Num(n),
                ("not", V::Bool(b)) => V::Bool(!b),
                _ => return self.not_constant(e),
            },
            E::Binary(op, l, r) => {
                let l = self.svalue_at(l, depth)?;
                let r = self.svalue_at(r, depth)?;
                match (l, r) {
                    (V::Num(a), V::Num(b)) => V::Num(match *op {
                        "+" => a + b,
                        "-" => a - b,
                        "*" => a * b,
                        // Observed: OverPy writes x / 0 as 0, as the
                        // Workshop computes it.
                        "/" if b == 0.0 => 0.0,
                        "/" => a / b,
                        "%" => a % b,
                        "**" => a.powf(b),
                        _ => return self.not_constant(e),
                    }),
                    (V::Str(a), V::Str(b)) if *op == "+" => V::Str(a + &b),
                    (V::Str(a), V::Num(b)) if *op == "+" => V::Str(a + &number(b)),
                    (V::Num(a), V::Str(b)) if *op == "+" => V::Str(number(a) + &b),
                    _ => return self.not_constant(e),
                }
            }
            E::Call(f, args) if matches!(&f.k, E::Name(n) if math(n, &[]).is_some()) => {
                let E::Name(name) = &f.k else { unreachable!() };
                let mut xs = Vec::with_capacity(args.len());
                for a in args {
                    match self.svalue_at(&a.value, depth)? {
                        V::Num(n) if a.name.is_none() => xs.push(n),
                        _ => return self.not_constant(&a.value),
                    }
                }
                match math(name, &xs).flatten() {
                    Some(n) => V::Num(n),
                    None => return self.not_constant(e),
                }
            }
            E::IfElse { cond, then, els } => match self.svalue_at(cond, depth)? {
                V::Bool(true) => self.svalue_at(then, depth)?,
                V::Bool(false) => self.svalue_at(els, depth)?,
                _ => return self.not_constant(cond),
            },
            E::Str {
                prefix,
                text,
                fargs,
            } => {
                let text = self.prefixed_text(prefix, text, e.span);
                if !prefix.contains('f') {
                    if text.contains("{}") {
                        // OverPy refuses it: "Too few arguments in
                        // .format()" (observed).
                        self.err(
                            "E0974",
                            "`{}` in a settings string needs a value: write an f-string, f\"...{x}...\"",
                            e.span,
                        );
                        return None;
                    }
                    return Some(V::Str(text));
                }
                let mut parts = Vec::new();
                for a in fargs {
                    match self.svalue_at(a, depth)? {
                        V::Num(n) => parts.push(number(n)),
                        V::Str(s) => parts.push(s),
                        V::Bool(b) => parts.push(if b { "true" } else { "false" }.into()),
                        _ => return self.not_constant(a),
                    }
                }
                V::Str(fill(&text, parts))
            }
            E::List(items) => {
                let mut v = Vec::new();
                for i in items {
                    v.push((self.svalue_at(i, depth)?, i.span));
                }
                V::List(v)
            }
            E::Dict(entries) => {
                let mut v = Vec::new();
                for (k, val) in entries {
                    let key = match k {
                        None => "default".to_string(),
                        Some(k) => match self.svalue_at(k, depth)? {
                            V::Str(s) => s,
                            _ => {
                                self.err("E0974", "a settings key must be a string", k.span);
                                return None;
                            }
                        },
                    };
                    v.push((key, val.clone()));
                }
                V::Obj(v)
            }
            _ => return self.not_constant(e),
        })
    }

    /// `E.MEMBER` of a program's `enum`: its value, or the one after the
    /// member before it (from 0).
    fn enum_value(&mut self, en: &str, name: &str, span: Span, depth: u32) -> Option<V> {
        let members = self.enums.get(en).cloned().unwrap_or_default();
        let mut next = 0.0;
        for (m, v) in &members {
            let literal = v.as_ref().and_then(|x| match &x.k {
                E::Num(n) => Some(*n),
                E::Unary("-", y) => match y.k {
                    E::Num(n) => Some(-n),
                    _ => None,
                },
                _ => None,
            });
            if let Some(n) = literal {
                next = n;
            }
            if &**m == name {
                return match v {
                    Some(x) if literal.is_none() => self.svalue_at(x, depth + 1),
                    _ => Some(V::Num(next)),
                };
            }
            next += 1.0;
        }
        self.err("E0945", format!("`{en}` has no member `{name}`"), span);
        None
    }

    fn not_constant<T>(&mut self, e: &Expr) -> Option<T> {
        self.err(
            "E0974",
            "settings values must be constants: numbers, `true`/`false`, strings, lists and objects",
            e.span,
        );
        None
    }

    /// `main` or `lobby`.
    fn section(&mut self, sec: &str, body: &Expr) -> Option<Node> {
        let V::Obj(entries) = self.svalue(body)? else {
            return self.not_object(sec, body);
        };
        let mut kids = Vec::new();
        for (k, v) in entries {
            kids.extend(self.setting(sec, &k, &v));
        }
        Some(Node::Block(sec.into(), kids))
    }

    /// E0974 for a value that is not an object, unless working it out
    /// already reported why (`svalue` gave nothing).
    fn not_object_unless_reported(&mut self, what: &str, e: &Expr) {
        let before = self.diags.list.len();
        let reported = self.diags.list[..before]
            .iter()
            .rev()
            .take_while(|d| d.code == "E0974" || d.code == "E0945")
            .any(|d| e.span.lo <= d.span.lo && d.span.hi <= e.span.hi);
        if !reported {
            self.not_object::<()>(what, e);
        }
    }

    fn not_object<T>(&mut self, what: &str, e: &Expr) -> Option<T> {
        self.err(
            "E0974",
            format!("`{what}` must be an object: `{{ ... }}`"),
            e.span,
        );
        None
    }

    /// The name of a mode, hero, map or team in the game's spelling.
    fn setting_name(&mut self, kind: &str, opy: &str, span: Span) -> String {
        if let Some(n) = table().names.get(&(kind.to_string(), opy.to_string())) {
            return n.clone();
        }
        self.warn(
            "W0912",
            format!(
                "the {kind} `{opy}` is not in OverRust's table of OverPy settings: it is written as it is"
            ),
            span,
        );
        opy.to_string()
    }

    /// One `key: value` in context `ctx`.
    fn setting(&mut self, ctx: &str, key: &str, e: &Expr) -> Option<Node> {
        let v = self.svalue(e)?;
        self.setting_value(ctx, key, v, e)
    }

    /// Text written as it is must not break the settings block: OverPy
    /// writes it unchanged, and a line break or brace in it would end a
    /// line or a block early.
    fn raw_text(&mut self, text: String, span: Span) -> Option<String> {
        if text.contains(['\n', '\r', '{', '}']) {
            self.err(
                "E0974",
                "this value would be written as it is, and a line break or brace in it would break the settings block",
                span,
            );
            return None;
        }
        Some(text)
    }

    /// `setting` for a value already worked out.
    fn setting_value(&mut self, ctx: &str, key: &str, v: V, e: &Expr) -> Option<Node> {
        let t = table();
        // A list (`enabledMaps`) is written the same in every mode, so a
        // mode the table has not seen it in takes it from another.
        let found = t
            .settings
            .get(&(ctx.to_string(), key.to_string()))
            .or_else(|| {
                if !ctx.starts_with("mode:") {
                    return None;
                }
                t.settings
                    .iter()
                    .find(|((c, k), (_, f))| {
                        c.starts_with("mode:") && k == key && matches!(f, Form::List(_))
                    })
                    .map(|(_, v)| v)
            });
        let Some((name, form)) = found else {
            self.diags.push(
                Diagnostic::warning(
                    "W0912",
                    format!(
                        "the setting `{key}` is not in OverRust's table of OverPy settings: it is written as it is"
                    ),
                    e.span,
                )
                .with_help("OverPy writes a key it does not know as it is too; the game may refuse it"),
            );
            let line = format!("{key}: {}", self.raw_value(&v, false));
            return self.raw_text(line, e.span).map(Node::Line);
        };
        let text = match (form, &v) {
            (Form::Number(fmt), V::Num(n)) => fmt.replacen("{}", &number(*n), 1),
            (Form::Bool { yes, no }, V::Bool(b)) if !(if *b { yes } else { no }).is_empty() => {
                (if *b { yes } else { no }).clone()
            }
            (Form::Enum(values), V::Str(s)) => match values.iter().find(|(o, _)| o == s) {
                Some((_, w)) => w.clone(),
                None => {
                    self.warn(
                        "W0912",
                        format!("`{s}` is not a value OverRust knows for `{key}`: it is written as it is"),
                        e.span,
                    );
                    self.raw_text(s.clone(), e.span)?
                }
            },
            (Form::Text, V::Str(s)) => quoted(&soft_hyphens(s)),
            (Form::List(list), V::List(items)) => {
                let kind = if list.contains("map") { "map" } else { "hero" };
                let mut kids = Vec::new();
                for (item, span) in items {
                    match item {
                        V::Str(s) => kids.push(Node::Line(self.setting_name(kind, s, *span))),
                        // `{"watchpointGibraltar": ["972777519512068292"]}`:
                        // a map's variants, by id.
                        V::Obj(m) if kind == "map" && m.len() == 1 => {
                            let (map, ids) = &m[0];
                            let name = self.setting_name(kind, map, *span);
                            let mut line = format!("{name} ");
                            match self.svalue(ids)? {
                                V::List(ids) => {
                                    let ids: Vec<String> = ids
                                        .iter()
                                        .map(|(i, span)| self.variant_id(map, i, *span))
                                        .collect();
                                    line.push_str(&ids.join(" "));
                                }
                                _ => {
                                    self.err(
                                        "E0974",
                                        "a map's variants are a list of ids",
                                        ids.span,
                                    );
                                }
                            }
                            kids.push(Node::Line(line));
                        }
                        _ => {
                            self.err("E0974", format!("a {kind} name must be a string"), *span);
                        }
                    }
                }
                return Some(Node::Block(list.clone(), kids));
            }
            // A number given as a string (`"50"`) is written as given.
            (Form::Number(fmt), V::Str(s)) => {
                let s = self.raw_text(s.clone(), e.span)?;
                fmt.replacen("{}", &s, 1)
            }
            _ => {
                self.err(
                    "E0974",
                    format!("this value does not fit the setting `{key}`"),
                    e.span,
                );
                return None;
            }
        };
        Some(Node::Line(format!("{name}: {text}")))
    }

    /// A map variant's id: given as a number or a string of digits, or by
    /// the name OverPy knows it by (`"morning"`).
    fn variant_id(&mut self, map: &str, v: &V, span: Span) -> String {
        let given = self.raw_value(v, false);
        if given.chars().all(|c| c.is_ascii_digit()) {
            return given;
        }
        let key = (format!("variant:{map}"), given.clone());
        if let Some(id) = table().names.get(&key) {
            return id.clone();
        }
        self.warn(
            "W0912",
            format!("`{given}` is not a variant of `{map}` OverRust knows: it is written as it is"),
            span,
        );
        given
    }

    /// A value written as it is, for a key the table does not have.
    /// `on_off`: a Workshop Setting's `true` is `On`; OverPy writes an
    /// unknown key's `true` as `true`.
    fn raw_value(&self, v: &V, on_off: bool) -> String {
        match v {
            V::Num(n) => number(*n),
            V::Bool(b) => match (on_off, b) {
                (true, true) => "On".into(),
                (true, false) => "Off".into(),
                (false, b) => b.to_string(),
            },
            V::Str(s) => s.clone(),
            V::List(items) => {
                let parts: Vec<String> = items
                    .iter()
                    .map(|(i, _)| self.raw_value(i, on_off))
                    .collect();
                format!("[{}]", parts.join(", "))
            }
            V::Obj(_) => "{}".into(),
        }
    }

    /// `gamemodes`: a block per mode, `disabled` when `enabled` is false.
    fn modes(&mut self, body: &Expr) -> Option<Node> {
        let V::Obj(modes) = self.svalue(body)? else {
            return self.not_object("gamemodes", body);
        };
        let mut out = Vec::new();
        for (mode, e) in modes {
            let Some(V::Obj(entries)) = self.svalue(&e) else {
                self.not_object_unless_reported(&mode, &e);
                continue;
            };
            let (ctx, title) = if mode == "general" {
                ("mode:general".to_string(), "General".to_string())
            } else {
                (
                    format!("mode:{mode}"),
                    self.setting_name("mode", &mode, e.span),
                )
            };
            let mut enabled = true;
            let mut kids = Vec::new();
            for (k, v) in entries {
                if k == "enabled" && mode != "general" {
                    match self.svalue(&v) {
                        Some(V::Bool(b)) => enabled = b,
                        Some(_) => {
                            self.err("E0974", "`enabled` is `true` or `false`", v.span);
                        }
                        None => {}
                    }
                    continue;
                }
                kids.extend(self.setting(&ctx, &k, &v));
            }
            let title = if enabled {
                title
            } else {
                format!("disabled {title}")
            };
            out.push(Node::Block(title, kids));
        }
        Some(Node::Block("modes".into(), out))
    }

    /// `heroes`: a block per team; inside, `general` settings directly,
    /// a block per hero, and the lists of enabled and disabled heroes.
    fn heroes(&mut self, body: &Expr) -> Option<Node> {
        let V::Obj(teams) = self.svalue(body)? else {
            return self.not_object("heroes", body);
        };
        let mut out = Vec::new();
        for (team, e) in teams {
            let title = self.setting_name("team", &team, e.span);
            let Some(V::Obj(entries)) = self.svalue(&e) else {
                self.not_object_unless_reported(&team, &e);
                continue;
            };
            let mut kids = Vec::new();
            for (hero, he) in entries {
                let keys = match self.svalue(&he) {
                    Some(V::Obj(keys)) => keys,
                    Some(v) => {
                        kids.extend(self.setting_value("heroes", &hero, v, &he));
                        continue;
                    }
                    None => continue,
                };
                let ctx = format!("hero:{hero}");
                let mut hk = Vec::new();
                for (k, v) in keys {
                    hk.extend(self.setting(&ctx, &k, &v));
                }
                if hero == "general" {
                    kids.extend(hk);
                } else {
                    let name = self.setting_name("hero", &hero, he.span);
                    kids.push(Node::Block(name, hk));
                }
            }
            out.push(Node::Block(title, kids));
        }
        Some(Node::Block("heroes".into(), out))
    }

    /// `workshop`: the values of the program's Workshop Settings, under
    /// their own names: `true` is `On`, a list `[n]` picks a combo entry.
    fn workshop(&mut self, body: &Expr) -> Option<Node> {
        let V::Obj(entries) = self.svalue(body)? else {
            return self.not_object("workshop", body);
        };
        let mut kids = Vec::new();
        for (k, e) in entries {
            let Some(v) = self.svalue(&e) else {
                continue;
            };
            let text = match &v {
                V::Num(_) | V::Bool(_) | V::List(_) => self.raw_value(&v, true),
                _ => {
                    self.err(
                        "E0974",
                        "a Workshop Setting value is a number, `true`/`false` or `[index]`",
                        e.span,
                    );
                    continue;
                }
            };
            kids.extend(
                self.raw_text(format!("{k}: {text}"), e.span)
                    .map(Node::Line),
            );
        }
        Some(Node::Block("workshop".into(), kids))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_reads() {
        let t = table();
        assert!(t.settings.len() > 1000, "{}", t.settings.len());
        let (name, form) = &t.settings[&("hero:ana".into(), "ability1Cooldown%".into())];
        assert_eq!(name, "Sleep Dart Cooldown Time");
        assert!(matches!(form, Form::Number(f) if f == "{}%"));
        let (name, form) = &t.settings[&("lobby".into(), "allowPlayersInQueue".into())];
        assert_eq!(name, "Allow Players Who Are In Queue");
        assert!(matches!(form, Form::Bool { yes, no } if yes == "Yes" && no == "No"));
        assert_eq!(
            t.names[&("map".into(), "workshopIsland".into())],
            "Workshop Island"
        );
        assert_eq!(t.names[&("team".into(), "allTeams".into())], "General");
    }

    #[test]
    fn numbers_as_overpy_writes_them() {
        assert_eq!(number(50.0), "50");
        assert_eq!(number(33.3), "33.3");
        assert_eq!(number(-2.5), "-2.5");
        assert_eq!(number(1000.0), "1000");
        assert_eq!(quoted("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }

    #[test]
    fn blizzard_gets_a_soft_hyphen_in_any_case() {
        assert_eq!(soft_hyphens("Blizzard World"), "B\u{ad}lizzard World");
        assert_eq!(
            soft_hyphens("blizzard BLIZZARD"),
            "b\u{ad}lizzard B\u{ad}LIZZARD"
        );
        assert_eq!(soft_hyphens("Blizz"), "Blizz");
    }

    #[test]
    fn math_as_javascript_does_it() {
        // Observed from OverPy: round(2.5) 3, round(-2.5) -2, sin(90) in
        // radians, cosDeg(0) 1.
        assert_eq!(math("round", &[2.5]), Some(Some(3.0)));
        assert_eq!(math("round", &[-2.5]), Some(Some(-2.0)));
        assert_eq!(
            math("sin", &[90.0]).flatten().map(number).as_deref(),
            Some("0.8939966636005579")
        );
        assert_eq!(math("cosDeg", &[0.0]), Some(Some(1.0)));
        assert_eq!(math("max", &[1.0, 5.0, 2.0]), Some(Some(5.0)));
        assert_eq!(math("sqrt", &[1.0, 2.0]), Some(None));
        assert_eq!(math("hudText", &[]), None);
    }
}
