//! Merging nested custom strings into their parent (experimental
//! `long-strings`, check A15).
//!
//! Lowering splits strings at 125 characters, a margin below the 128 the
//! Workshop is documented to accept. With the flag on, a nested
//! `Custom String` is moved back into its parent wherever the result keeps
//! to 128 characters (a `{n}` counts as 3) and 3 arguments, as OverPy
//! writes them. Each merge saves the nested string and its null arguments.

use overrust_syntax::FxHashMap;
use overrust_workshop::build::Builder;
use overrust_workshop::{Expr, ExprId, Rule, Stmt};

/// The documented limit of characters in one custom string.
pub const LONG_TEXT_LIMIT: usize = 128;
/// Arguments one custom string takes.
const MAX_ARGS: usize = 3;

/// Merges nested custom strings in every rule.
pub fn merge_strings(b: &mut Builder, rules: &mut [Rule]) {
    let mut memo = FxHashMap::default();
    for r in rules.iter_mut() {
        for c in r.conditions.iter_mut() {
            *c = merge(b, *c, &mut memo);
        }
        stmts(b, &mut r.actions, &mut memo);
    }
}

fn stmts(b: &mut Builder, ss: &mut [Stmt], memo: &mut FxHashMap<ExprId, ExprId>) {
    for s in ss {
        match s {
            Stmt::Action { args, .. } => {
                for a in args.iter_mut() {
                    *a = merge(b, *a, memo);
                }
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                *cond = merge(b, *cond, memo);
                stmts(b, then, memo);
                for (c, body) in elifs {
                    *c = merge(b, *c, memo);
                    stmts(b, body, memo);
                }
                if let Some(e) = els {
                    stmts(b, e, memo);
                }
            }
            Stmt::While { cond, body, .. } => {
                *cond = merge(b, *cond, memo);
                stmts(b, body, memo);
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                if let Some(p) = player {
                    *p = merge(b, *p, memo);
                }
                *start = merge(b, *start, memo);
                *stop = merge(b, *stop, memo);
                *step = merge(b, *step, memo);
                stmts(b, body, memo);
            }
        }
    }
}

fn merge(b: &mut Builder, id: ExprId, memo: &mut FxHashMap<ExprId, ExprId>) -> ExprId {
    if let Some(&m) = memo.get(&id) {
        return m;
    }
    let out = match b.get(id).clone() {
        Expr::Value(v, args) => {
            let new: Vec<ExprId> = args.iter().map(|&a| merge(b, a, memo)).collect();
            let id = if new[..] == args[..] {
                id
            } else {
                b.value(v, &new)
            };
            if v == b.sp.custom_string {
                merge_into(b, id)
            } else {
                id
            }
        }
        Expr::Player(p, var) => {
            let np = merge(b, p, memo);
            if np == p {
                id
            } else {
                b.add(Expr::Player(np, var))
            }
        }
        _ => id,
    };
    memo.insert(id, out);
    out
}

/// A custom string's text as pieces: text, or a `{n}` field.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    Text(String),
    Field(usize),
}

fn parts(text: &str) -> Option<Vec<Part>> {
    // Doubled braces have no settled meaning: leave such strings alone.
    if text.contains("{{") || text.contains("}}") {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        let b = rest.as_bytes();
        if b.len() >= i + 3 && b[i + 2] == b'}' && (b'0'..=b'2').contains(&b[i + 1]) {
            buf.push_str(&rest[..i]);
            if !buf.is_empty() {
                out.push(Part::Text(std::mem::take(&mut buf)));
            }
            out.push(Part::Field(usize::from(b[i + 1] - b'0')));
            rest = &rest[i + 3..];
        } else {
            buf.push_str(&rest[..=i]);
            rest = &rest[i + 1..];
        }
    }
    buf.push_str(rest);
    if !buf.is_empty() {
        out.push(Part::Text(buf));
    }
    Some(out)
}

fn width(ps: &[Part]) -> usize {
    ps.iter()
        .map(|p| match p {
            Part::Text(t) => t.chars().count(),
            Part::Field(_) => 3,
        })
        .sum()
}

fn render(ps: &[Part]) -> String {
    let mut s = String::new();
    for p in ps {
        match p {
            Part::Text(t) => s.push_str(t),
            Part::Field(k) => {
                s.push('{');
                s.push(char::from(b'0' + *k as u8));
                s.push('}');
            }
        }
    }
    s
}

/// A custom string as its pieces and the arguments its fields use.
fn decompose(b: &Builder, id: ExprId) -> Option<(Vec<Part>, Vec<ExprId>)> {
    let Expr::Value(v, args) = b.get(id) else {
        return None;
    };
    if *v != b.sp.custom_string {
        return None;
    }
    let Expr::Text(t) = b.get(*args.first()?) else {
        return None;
    };
    let ps = parts(t)?;
    let used = ps
        .iter()
        .filter_map(|p| match p {
            Part::Field(k) => Some(k + 1),
            Part::Text(_) => None,
        })
        .max()
        .unwrap_or(0);
    if used > args.len() - 1 {
        return None;
    }
    Some((ps, args[1..=used].to_vec()))
}

/// Moves nested custom strings into `id` while they fit.
fn merge_into(b: &mut Builder, mut id: ExprId) -> ExprId {
    loop {
        let Some((ps, args)) = decompose(b, id) else {
            return id;
        };
        let Some((ps, args)) = (0..args.len()).find_map(|k| inline(b, &ps, &args, k)) else {
            return id;
        };
        let t = b.text(&render(&ps));
        let null = b.null();
        let mut all = vec![t];
        all.extend(&args);
        all.resize(MAX_ARGS + 1, null);
        let cs = b.sp.custom_string;
        id = b.value(cs, &all);
    }
}

/// `ps` with argument `k` (a custom string used by exactly one field)
/// written in place, if the result fits.
fn inline(b: &Builder, ps: &[Part], args: &[ExprId], k: usize) -> Option<(Vec<Part>, Vec<ExprId>)> {
    if ps.iter().filter(|p| **p == Part::Field(k)).count() != 1 {
        return None;
    }
    let (inner, inner_args) = decompose(b, args[k])?;
    let mut new_args: Vec<ExprId> = args.to_vec();
    new_args.remove(k);
    let base = new_args.len();
    new_args.extend(&inner_args);
    if new_args.len() > MAX_ARGS {
        return None;
    }
    let mut out = Vec::new();
    for p in ps {
        match p {
            Part::Field(j) if *j == k => out.extend(inner.iter().map(|q| match q {
                Part::Field(i) => Part::Field(base + i),
                t => t.clone(),
            })),
            Part::Field(j) if *j > k => out.push(Part::Field(j - 1)),
            p => out.push(p.clone()),
        }
    }
    // Join neighbouring texts so widths and output stay plain.
    let mut joined: Vec<Part> = Vec::new();
    for p in out {
        match (joined.last_mut(), p) {
            (Some(Part::Text(a)), Part::Text(c)) => a.push_str(&c),
            (_, p) => joined.push(p),
        }
    }
    // Text joined across a field can spell a new field (`a` + `{` + `0}b`
    // reads `a{0}b`, where `{` was a literal brace): keep only merges
    // whose text reads back as the same pieces.
    let reads_back = parts(&render(&joined)).as_ref() == Some(&joined);
    (reads_back && width(&joined) <= LONG_TEXT_LIMIT).then_some((joined, new_args))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Options, compile_str};

    /// Compiled with the default passes, or with `long-strings` off.
    fn compiled(src: &str, long: bool) -> String {
        let mut opts = Options::default();
        if !long {
            opts.passes = opts.passes.without("long-strings");
        }
        compile_str("t.ovr", src, opts).0.output.expect("compiles")
    }

    #[test]
    fn strings_fill_to_128_characters_by_default() {
        let text = "x".repeat(127);
        let src =
            format!("rule \"r\" {{ small_message(all_players(Team::AllTeams), \"{text}\"); }}");
        let short = compiled(&src, false);
        assert_eq!(short.matches("Custom String(").count(), 2, "{short}");
        let long = compiled(&src, true);
        assert_eq!(long.matches("Custom String(").count(), 1, "{long}");
        assert!(
            long.contains(&format!("Custom String(\"{text}\")")),
            "{long}"
        );
        // The flag turns the pass back on after `--no-opt=long-strings`.
        let mut opts = Options::default();
        opts.passes = opts.passes.without("long-strings");
        opts.experimental.long_strings = true;
        let flag = compile_str("t.ovr", &src, opts).0.output.expect("compiles");
        assert_eq!(flag, long);
    }

    #[test]
    fn fields_are_renumbered_and_limits_kept() {
        // Three values: they need one string with 3 fields, then text
        // that no longer fits stays nested.
        let src = format!(
            "global a: Number = 1; global b: Number = 2; global c: Number = 3;\n\
             rule \"r\" {{ small_message(all_players(Team::AllTeams), \
             format!(\"{{}} {} {{}} {{}}\", a, b, c)); }}",
            "y".repeat(120)
        );
        let long = compiled(&src, true);
        assert!(long.matches("Custom String(").count() >= 2, "{long}");
        let small = "global a: Number = 1; rule \"r\" { small_message(all_players(Team::AllTeams), \
             format!(\"{} and {}\", 1 + a, 2)); }";
        let long = compiled(small, true);
        assert_eq!(long.matches("Custom String(").count(), 1, "{long}");
    }

    fn custom(b: &mut Builder, text: &str, args: &[ExprId]) -> ExprId {
        let t = b.text(text);
        let null = b.null();
        let mut all = vec![t];
        all.extend(args);
        all.resize(MAX_ARGS + 1, null);
        let cs = b.sp.custom_string;
        b.value(cs, &all)
    }

    #[test]
    fn a_nested_string_takes_the_place_of_its_field() {
        let mut b = Builder::new();
        let (x, y, z) = (b.num(1.0), b.num(2.0), b.num(3.0));
        let inner = custom(&mut b, "c{0}d{1}", &[x, y]);
        let outer = custom(&mut b, "a{0}b{1}", &[inner, z]);
        let merged = merge_into(&mut b, outer);
        let (ps, args) = decompose(&b, merged).unwrap();
        assert_eq!(render(&ps), "ac{1}d{2}b{0}");
        assert_eq!(args, vec![z, x, y]);
        // A fourth argument does not fit: nothing changes.
        let w = b.num(4.0);
        let inner = custom(&mut b, "c{0}{1}", &[x, y]);
        let outer = custom(&mut b, "{0}{1}{2}", &[inner, z, w]);
        assert_eq!(merge_into(&mut b, outer), outer);
        // A field used twice is not inlined (that would evaluate it twice).
        let inner = custom(&mut b, "c{0}", &[x]);
        let outer = custom(&mut b, "{0}{0}", &[inner]);
        assert_eq!(merge_into(&mut b, outer), outer);
        // A literal brace passed as an argument stays an argument: merged,
        // `a{0}0}b` with `{` would read as a field.
        let brace = custom(&mut b, "{", &[]);
        let outer = custom(&mut b, "a{0}0}b", &[brace]);
        assert_eq!(merge_into(&mut b, outer), outer);
        // Over 128 characters stays nested.
        let long = "y".repeat(127);
        let inner = custom(&mut b, "zz", &[]);
        let outer = custom(&mut b, &format!("{long}{{0}}"), &[inner]);
        assert_eq!(merge_into(&mut b, outer), outer);
    }

    #[test]
    fn fields_and_text_are_read_and_written_back() {
        let ps = parts("a{0}b{2}{x}").unwrap();
        assert_eq!(
            ps,
            vec![
                Part::Text("a".into()),
                Part::Field(0),
                Part::Text("b".into()),
                Part::Field(2),
                Part::Text("{x}".into()),
            ]
        );
        assert_eq!(render(&ps), "a{0}b{2}{x}");
        assert_eq!(width(&ps), 1 + 3 + 1 + 3 + 3);
        assert_eq!(parts("{{0}}"), None);
    }
}
