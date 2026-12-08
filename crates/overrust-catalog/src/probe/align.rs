//! Reads a copy of the probe pastes back out of a client, in any text
//! language, and finds what that language calls each element: the
//! alignment half of Phase II C1.
//!
//! Nothing here assumes the language's keywords. A rule is a block whose
//! header ends in `("<name>")`; its sections are found by order (the event
//! first, the actions last, the conditions between when there are three);
//! a statement ends at `;` and a comment is a quoted line before one. The
//! rule name says which element the rule holds and where.

use super::{action_line, host_of};
use crate::catalog;

/// What one language writes for one probe key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aligned {
    /// The probe key: `a:wait`, `v:event_player`, `c:Hero:Ana`,
    /// `ev:ongoing_global`, `k:rule`, ...
    pub key: String,
    /// The text, or `infix: <statement>` where the game wrote the element
    /// as an operator or an assignment rather than by name.
    pub text: String,
}

enum Node {
    Block { header: String, children: Vec<Node> },
    Stmt(String),
}

/// The copy as a tree of blocks and statements.
fn tree(src: &str) -> Vec<Node> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut stack: Vec<(String, Vec<Node>)> = vec![(String::new(), Vec::new())];
    let mut cur = String::new();
    let mut in_str = false;
    let mut esc = false;
    for ch in src.chars() {
        if in_str {
            cur.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                cur.push(ch);
            }
            '{' => {
                stack.push((cur.trim().to_string(), Vec::new()));
                cur.clear();
            }
            '}' => {
                let rest = cur.trim();
                if stack.len() > 1 {
                    let (header, mut children) = stack.pop().unwrap_or_default();
                    // Lines with no `;` (variable names, extensions).
                    children.extend(
                        rest.lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty())
                            .map(|l| Node::Stmt(l.to_string())),
                    );
                    if let Some(top) = stack.last_mut() {
                        top.1.push(Node::Block { header, children });
                    }
                }
                cur.clear();
            }
            ';' => {
                if let Some(top) = stack.last_mut() {
                    top.1.push(Node::Stmt(cur.trim().to_string()));
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    stack.into_iter().next().map(|t| t.1).unwrap_or_default()
}

/// A statement without the comment the game may write before it.
fn uncommented(s: &str) -> (Option<String>, String) {
    let t = s.trim();
    if !t.starts_with('"') {
        return (None, t.to_string());
    }
    let mut esc = false;
    for (i, ch) in t.char_indices().skip(1) {
        if esc {
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            let rest = t[i + 1..].trim();
            if rest.is_empty() {
                return (None, t.to_string());
            }
            return (Some(t[1..i].to_string()), rest.to_string());
        }
    }
    (None, t.to_string())
}

/// Splits `s` at the top-level occurrences of `sep` (outside brackets and
/// strings).
fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut parts = Vec::new();
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    let mut cur = String::new();
    for ch in s.chars() {
        if in_str {
            cur.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            c if c == sep && depth == 0 => {
                parts.push(cur.trim().to_string());
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    parts.push(cur.trim().to_string());
    parts
}

/// The text of `s` outside brackets and strings, for finding operators.
fn top_level(s: &str) -> String {
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    let mut out = String::new();
    for ch in s.chars() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

const ASSIGN: &[&str] = &[
    " = ", " += ", " -= ", " *= ", " /= ", " %= ", " ^= ", " min= ", " max= ",
];
const OPERATORS: &[&str] = &[
    " + ", " - ", " * ", " / ", " % ", " ^ ", " == ", " != ", " <= ", " >= ", " < ", " > ", " && ",
    " || ", " ? ", "[",
];

/// The right-hand side of a top-level assignment, if `s` is one.
fn assigned(s: &str) -> Option<String> {
    let top = top_level(s);
    let op = ASSIGN.iter().find(|op| top.contains(*op))?;
    s.find(op).map(|i| s[i + op.len()..].trim().to_string())
}

/// Whether `s` is an operator expression rather than a named element.
fn is_operator(s: &str) -> bool {
    let top = top_level(s);
    top.starts_with('!') || top.starts_with('-') || OPERATORS.iter().any(|op| top.contains(op))
}

/// The element's name: the text before its arguments.
fn head(s: &str) -> String {
    s.find('(').map_or(s, |i| &s[..i]).trim().to_string()
}

/// The arguments of a call, at the top level.
fn call_args(s: &str) -> Vec<String> {
    let Some(open) = s.find('(') else {
        return Vec::new();
    };
    let Some(close) = s.rfind(')') else {
        return Vec::new();
    };
    if close <= open {
        return Vec::new();
    }
    split_top(&s[open + 1..close], ',')
}

fn named(s: &str) -> String {
    if is_operator(s) {
        format!("infix: {s}")
    } else {
        head(s)
    }
}

/// A constant as written: the game's strings without their quotes.
fn constant_text(s: &str) -> String {
    s.trim().trim_matches('"').to_string()
}

/// The constant at argument `k` of the element `s` hosting it. The game
/// rewrites some hosts when it copies them: `Team(Team 1)` as the bare
/// `Team 1` (the constant itself), and `Compare(a, ==, b)` or
/// `Modify Global Variable(out, Add, x)` as `a == b` or `out += x`, whose
/// operators are not translated (`infix: ..`, as for `a:` and `v:` keys).
fn hosted(s: &str, k: usize) -> Option<String> {
    if let Some(a) = call_args(s).get(k) {
        return Some(constant_text(a));
    }
    let s = s.trim();
    if assigned(s).is_some() || is_operator(s) {
        Some(format!("infix: {s}"))
    } else if !s.is_empty() && !s.contains('(') {
        Some(constant_text(s))
    } else {
        None
    }
}

struct Rule<'a> {
    name: String,
    keyword: String,
    sections: Vec<(&'a str, Vec<String>)>,
}

impl Rule<'_> {
    fn event(&self) -> &[String] {
        self.sections.first().map_or(&[], |s| &s.1)
    }
    fn actions(&self) -> &[String] {
        self.sections.last().map_or(&[], |s| &s.1)
    }
}

fn rules(nodes: &[Node]) -> Vec<Rule<'_>> {
    let mut out = Vec::new();
    for n in nodes {
        let Node::Block { header, children } = n else {
            continue;
        };
        let (Some(open), true) = (header.find("(\""), header.ends_with("\")")) else {
            continue;
        };
        // A key the game refuses as a rule name is written under another
        // name (`super::RULE_NAMES`).
        let name = super::rule_key(&header[open + 2..header.len() - 2]).to_string();
        let keyword = header[..open].trim().to_string();
        let sections = children
            .iter()
            .filter_map(|c| match c {
                Node::Block { header, children } => Some((
                    header.as_str(),
                    children
                        .iter()
                        .filter_map(|s| match s {
                            Node::Stmt(t) => Some(t.clone()),
                            Node::Block { .. } => None,
                        })
                        .collect(),
                )),
                Node::Stmt(_) => None,
            })
            .collect();
        out.push(Rule {
            name,
            keyword,
            sections,
        });
    }
    out
}

/// The value a `v:` or value-hosted `c:` rule sets: the second argument of
/// `Set Global Variable(out, ...)`, or the right-hand side of `out = ...`.
fn set_value(stmt: &str) -> Option<String> {
    let (_, s) = uncommented(stmt);
    assigned(&s).or_else(|| call_args(&s).get(1).cloned())
}

/// How this copy writes the wrapper of the array values: the name of
/// `Mapped Array` (from its own rule, `v:mapped_array`) and the `Global`
/// of `Global.p0` (from `k:syntax`). Both are translated in some languages.
struct Wrapper {
    name: Option<String>,
    first: Option<String>,
}

/// The value of `Current Array Element` or `Current Array Index` as the
/// copy writes it. The game refuses them outside an array callback, and a
/// mode with that error cannot be saved as a preset, which is how a mode
/// reaches a client in another text language (sitting 2026-12-07, row 2h).
/// The preset variant ([`super::preset_variant`]) therefore holds them as
/// `Mapped Array(Global.p0, <value>)`. A value with a call in it is taken
/// out of only that exact wrapper, and only when what it holds is a bare
/// name; any other value with a call, an operator form included, is not
/// this value (`None`). A value with no call is returned as it is.
fn in_array(ident: &str, v: String, w: &Wrapper) -> Option<String> {
    if !super::ARRAY_WRAPPED.contains(&ident) {
        return Some(v);
    }
    if let Some(inner) = unwrapped(&v, w) {
        return Some(inner);
    }
    // Written plainly: no call, so no wrapper to check.
    (!v.contains('(')).then_some(v)
}

/// What `v` holds, if it is exactly `Mapped Array(Global.p0, <name>)` as
/// this copy writes those, with a bare name inside.
fn unwrapped(v: &str, w: &Wrapper) -> Option<String> {
    let (name, first) = (w.name.as_deref()?, w.first.as_deref()?);
    if head(v) != name || !v.trim_end().ends_with(')') {
        return None;
    }
    let [p0, inner]: [String; 2] = call_args(v).try_into().ok()?;
    let inner = inner.trim();
    let bare = !inner.is_empty()
        && !inner.contains(['(', ')', '"'])
        && !inner.starts_with(&format!("{first}."))
        && !is_operator(inner);
    (p0 == format!("{first}.p0") && bare).then(|| inner.to_string())
}

/// The `Global` of `Global.p0` in the `k:syntax` rule's first condition.
fn global_prefix(r: &Rule) -> Option<String> {
    r.sections
        .get(1)
        .and_then(|s| s.1.first())
        .and_then(|c| c.find(".p0").map(|i| c[..i].trim().to_string()))
}

/// What the copy `src` writes for each probe key, and the keys it does not
/// hold or that could not be read.
pub fn align(src: &str) -> (Vec<Aligned>, Vec<String>) {
    let c = catalog();
    let nodes = tree(src);
    let rules = rules(&nodes);
    let mut out = Vec::new();
    let mut problems = Vec::new();
    let mut push = |key: String, text: Option<String>, problems: &mut Vec<String>| match text {
        // A constant can be the empty text (the game string `Empty`).
        Some(t) => out.push(Aligned { key, text: t }),
        None => problems.push(format!("{key}: not found")),
    };
    for (key, text) in blocks(&nodes) {
        push(key.into(), text, &mut problems);
    }
    let by_name: std::collections::HashMap<&str, &Rule> =
        rules.iter().map(|r| (r.name.as_str(), r)).collect();
    let wrapper = Wrapper {
        name: by_name
            .get("v:mapped_array")
            .and_then(|r| r.actions().first().and_then(|s| set_value(s)))
            .filter(|v| v.contains('(') && !is_operator(v))
            .map(|v| head(&v)),
        first: by_name.get("k:syntax").and_then(|r| global_prefix(r)),
    };
    // An action the game writes as an operator in its own rule may show
    // its name where it hosts a constant that has no operator: `x += 1`,
    // but `Modify Global Variable(x, Append To Array, 1)` (statistic
    // sitting 2026-12-08). By host, the name written there.
    let mut host_names: std::collections::HashMap<&str, String> = Default::default();
    for r in &rules {
        let key = r.name.as_str();
        if let Some(ident) = key.strip_prefix("a:") {
            let at = action_line(ident);
            let stmt = r.actions().get(at).map(|s| uncommented(s).1);
            let text = stmt.map(|s| match assigned(&s) {
                Some(_) => format!("infix: {s}"),
                None => head(&s),
            });
            push(key.to_string(), text, &mut problems);
        } else if let Some(ident) = key.strip_prefix("v:") {
            // A value that takes arguments but is written without any
            // shows no name: the game writes `Global Variable(x)` as
            // `Global.x`, `Value In Array` as an index, `Number(5)` as
            // `5` and `Team(All)` as `All Teams` (sitting 2026-12-06
            // row 2h).
            let takes = c
                .values
                .iter()
                .any(|f| f.ident == ident && !f.params.is_empty());
            let text = r
                .actions()
                .first()
                .and_then(|s| set_value(s))
                .and_then(|v| in_array(ident, v, &wrapper))
                .map(|v| {
                    if takes && !is_operator(&v) && !v.contains('(') {
                        format!("infix: {v}")
                    } else {
                        named(&v)
                    }
                });
            push(key.to_string(), text, &mut problems);
        } else if key.starts_with("ev:") {
            push(key.to_string(), r.event().first().cloned(), &mut problems);
        } else if let Some(rest) = key.strip_prefix("c:") {
            let Some((en, _)) = rest.split_once(':') else {
                problems.push(format!("{key}: not a constant key"));
                continue;
            };
            let text = match (c.enum_by_name(en).and_then(host_of), en) {
                (Some((_, true, k)), _) => r
                    .actions()
                    .first()
                    .and_then(|s| set_value(s))
                    .and_then(|v| hosted(&v, k)),
                (Some((f, false, k)), _) => {
                    let stmt = r
                        .actions()
                        .get(action_line(f.ident))
                        .map(|s| uncommented(s).1);
                    if let Some(s) = &stmt
                        && assigned(s).is_none()
                        && !is_operator(s)
                        && s.contains('(')
                    {
                        host_names.entry(f.ident).or_insert_with(|| head(s));
                    }
                    stmt.and_then(|s| hosted(&s, k))
                }
                (None, "EventTeam") => r.event().get(1).map(|t| constant_text(t)),
                (None, "PlayerSlot") => r.event().get(2).map(|t| constant_text(t)),
                (None, _) => None,
            };
            push(key.to_string(), text, &mut problems);
        }
    }
    // The keywords, from the rules that show them.
    if let Some(r) = by_name.get("k:syntax") {
        for (key, text) in syntax_keywords(r) {
            push(key.into(), text, &mut problems);
        }
        for (i, (_, stmts)) in r.sections.iter().enumerate() {
            for (j, s) in stmts.iter().enumerate() {
                let (comment, s) = uncommented(s);
                if let Some(cm) = comment {
                    push(format!("k:comment:{i}:{j}"), Some(cm), &mut problems);
                }
                push(format!("k:syntax:{i}:{j}"), Some(s), &mut problems);
            }
        }
    } else {
        problems.push("k:syntax: not found".into());
    }
    if let Some(r) = by_name.get("k:disabled") {
        push(
            "k:disabled_rule".into(),
            Some(r.keyword.clone()),
            &mut problems,
        );
    } else {
        problems.push("k:disabled: not found".into());
    }
    for a in out.iter_mut() {
        if let Some(name) = a.key.strip_prefix("a:").and_then(|i| host_names.get(i))
            && a.text.starts_with("infix: ")
        {
            a.text = name.clone();
        }
    }
    (out, problems)
}

/// The labels of a `variables` block: lines that end in `:` and are not
/// `<index>: <name>`.
fn labels(children: &[Node]) -> Vec<String> {
    children
        .iter()
        .filter_map(|c| match c {
            Node::Stmt(s) if s.ends_with(':') && !s.contains(": ") => {
                Some(s.trim_end_matches(':').trim().to_string())
            }
            _ => None,
        })
        .collect()
}

/// The top-level blocks, told apart by what they hold: the settings
/// block holds blocks, the variables block holds labels (`global:`,
/// `player:`), the subroutines block only `<index>: <name>` lines. The
/// first of each kind is used.
fn blocks(nodes: &[Node]) -> Vec<(&'static str, Option<String>)> {
    let (mut settings, mut variables, mut subroutines) = (None, None, None);
    let mut label = Vec::new();
    for n in nodes {
        let Node::Block { header, children } = n else {
            continue;
        };
        if header.ends_with("\")") {
            continue;
        }
        let h = Some(header.clone());
        let numbered = |c: &Node| {
            matches!(c, Node::Stmt(s) if s.split_once(": ")
                .is_some_and(|(i, _)| i.chars().all(|d| d.is_ascii_digit())))
        };
        if children.iter().any(|c| matches!(c, Node::Block { .. })) {
            settings = settings.or(h);
        } else if !labels(children).is_empty() {
            // Both labels, or the order cannot say which is which.
            if variables.is_none() && labels(children).len() == 2 {
                label = labels(children);
                variables = h;
            }
        } else if !children.is_empty() && children.iter().all(numbered) {
            subroutines = subroutines.or(h);
        }
    }
    vec![
        ("k:settings", settings),
        ("k:variables", variables),
        ("k:global", label.first().cloned()),
        ("k:player", label.get(1).cloned()),
        ("k:subroutines", subroutines),
    ]
}

/// The keywords the `k:syntax` rule shows: its own keyword, its sections,
/// `Global` in `Global.p0`, the number 12345.678, and `disabled` before an
/// action (the statement after `Global.out /= 4` is that action disabled)
/// and before a condition (the last condition is the one before it,
/// disabled).
fn syntax_keywords(r: &Rule) -> Vec<(&'static str, Option<String>)> {
    let section = |i: usize| r.sections.get(i).map(|s| s.0.to_string());
    let conditions = r.sections.get(1).map_or(&[][..], |s| &s.1[..]);
    let prefix = global_prefix(r);
    let disabled_condition = conditions.windows(2).find_map(|w| {
        w[1].strip_suffix(w[0].as_str())
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty())
    });
    let actions: Vec<String> = r.actions().iter().map(|s| uncommented(s).1).collect();
    let number = actions.first().and_then(|s| assigned(s));
    let disabled = actions
        .iter()
        .position(|s| s.ends_with("/= 4"))
        .and_then(|i| {
            let (plain, off) = (&actions[i], actions.get(i + 1)?);
            off.strip_suffix(plain.as_str())
                .map(|d| d.trim().to_string())
        });
    vec![
        ("k:rule", Some(r.keyword.clone())),
        ("k:event", section(0)),
        ("k:conditions", section(1)),
        ("k:actions", section(2)),
        ("k:global_prefix", prefix),
        ("k:number", number),
        ("k:disabled_action", disabled),
        ("k:disabled_condition", disabled_condition),
    ]
}

/// The aligned keys as a table for [`crate::locale::Lang::from_table`]:
/// `key<TAB>text` lines. A text with a tab or a line break cannot be
/// written and is returned as a problem instead.
pub fn to_table(header: &str, found: &[Aligned]) -> (String, Vec<String>) {
    let mut out = format!("# {header}\n");
    let mut problems = Vec::new();
    for f in found {
        if f.key.contains(['\t', '\n', '\r']) || f.text.contains(['\t', '\n', '\r']) {
            problems.push(format!("{}: a tab or line break in the text", f.key));
            continue;
        }
        out.push_str(&f.key);
        out.push('\t');
        out.push_str(&f.text);
        out.push('\n');
    }
    (out, problems)
}
