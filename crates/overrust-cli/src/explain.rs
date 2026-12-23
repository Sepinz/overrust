//! `overrust explain`: what optimisation did to each rule and source line.
//!
//! The program is compiled twice, without optimisation and as asked, and
//! both outputs are read back and counted statement by statement. Through
//! the source map each statement's elements are charged to the source line
//! it came from (with the calls it was inlined through), so the report says
//! where the optimiser saved elements, where it spent them, and how much
//! code it added that no line wrote. Comparing the two compilations, rather
//! than having every pass log what it did, keeps the report true for every
//! pass, present and future: it describes the result, not the passes'
//! intentions.
//!
//! What each pass is worth is measured the same way: the program is also
//! compiled with that one pass off, and the difference is what the pass
//! does in the presence of all the others. The passes interact (folding
//! makes more locals single-use, for one), so these differences need not
//! add up to the total.

use overrust_compiler::Compilation;
use overrust_compiler::srcmap::{LineIndex, SourceLines};
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::count::Counter;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// Rows shown in each table, most changed first.
const TOP_RULES: usize = 20;
const TOP_LINES: usize = 40;
/// Source lines shown under each pass.
const TOP_PASS_LINES: usize = 3;

/// The program compiled with one pass off.
pub struct Without<'a> {
    pub pass: &'static str,
    pub what: &'static str,
    pub build: (&'a Compilation, &'a SourceMap),
}

/// Elements of one compilation, by rule and by source line.
#[derive(Default)]
struct Counted {
    total: u32,
    /// By rule name (rules of the same name are added up).
    rules: BTreeMap<String, u32>,
    /// By source line (`main.ovr:4 via main.ovr:13`); statements no line
    /// wrote are charged to `(added in rule "…")`, and rule headers and
    /// conditions to `(headers and conditions of rule "…")`.
    lines: BTreeMap<String, u32>,
}

/// Counts a compiled program, read back from its output.
fn count(c: &Compilation, sm: &SourceMap) -> Result<Counted, String> {
    let text = c.output.as_deref().ok_or("the program does not compile")?;
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        return Err(crate::unreadable(&d));
    }
    let lines = SourceLines::new(c, sm);
    let index = LineIndex::new(text);
    let counter = Counter::new(&p);
    let mut out = Counted::default();
    for r in &p.rules {
        let rule = counter.rule(r).elements;
        out.total += rule;
        *out.rules.entry(r.name.clone()).or_default() += rule;
        let mut statements = 0;
        counter.by_statement(r, &mut |src, n| {
            statements += n;
            let at = p
                .origin_of(src)
                .map(|o| lines.describe(index.line(o.span.lo)))
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| format!("(added in rule \"{}\")", r.name));
            *out.lines.entry(at).or_default() += n;
        });
        *out.lines
            .entry(format!("(headers and conditions of rule \"{}\")", r.name))
            .or_default() += rule - statements;
    }
    Ok(out)
}

/// Orders text with its numbers compared as numbers (`a:9` before `a:10`).
fn natural(a: &str, b: &str) -> Ordering {
    fn chunks(s: &str) -> Vec<(bool, &str)> {
        let mut out = Vec::new();
        let mut start = 0;
        let bytes = s.as_bytes();
        for i in 1..=bytes.len() {
            if i == bytes.len() || bytes[i].is_ascii_digit() != bytes[start].is_ascii_digit() {
                out.push((bytes[start].is_ascii_digit(), &s[start..i]));
                start = i;
            }
        }
        out
    }
    let (ca, cb) = (chunks(a), chunks(b));
    for (x, y) in ca.iter().zip(&cb) {
        let o = match (x, y) {
            ((true, x), (true, y)) => x
                .parse::<u64>()
                .unwrap_or(u64::MAX)
                .cmp(&y.parse::<u64>().unwrap_or(u64::MAX)),
            ((_, x), (_, y)) => x.cmp(y),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    ca.len().cmp(&cb.len())
}

/// The keys of two maps whose values differ, with both values, largest
/// change first (savings before costs of the same size, then in natural
/// order).
fn changes<'a>(
    before: &'a BTreeMap<String, u32>,
    after: &'a BTreeMap<String, u32>,
) -> (Vec<(&'a str, u32, u32)>, usize) {
    let keys: BTreeSet<&str> = before
        .keys()
        .chain(after.keys())
        .map(String::as_str)
        .collect();
    let mut unchanged = 0;
    let mut rows: Vec<(&str, u32, u32)> = keys
        .into_iter()
        .map(|k| {
            (
                k,
                before.get(k).copied().unwrap_or(0),
                after.get(k).copied().unwrap_or(0),
            )
        })
        .filter(|&(_, b, a)| {
            unchanged += usize::from(b == a);
            b != a
        })
        .collect();
    rows.sort_by(|x, y| {
        let d = |r: &(&str, u32, u32)| i64::from(r.1).abs_diff(i64::from(r.2));
        d(y).cmp(&d(x))
            .then((x.2 > x.1).cmp(&(y.2 > y.1)))
            .then_with(|| natural(x.0, y.0))
    });
    (rows, unchanged)
}

/// Names shown for a group of rows that changed alike.
const NAMED: usize = 3;

/// Writes the rows, those with the same before and after as one row
/// (`R0, R1, R2 and 297 more, each`), largest change first.
fn table(s: &mut String, title: &str, rows: &[(&str, u32, u32)], unchanged: usize, top: usize) {
    let mut groups: Vec<(u32, u32, Vec<&str>)> = Vec::new();
    for &(k, b, a) in rows {
        match groups.iter_mut().find(|g| g.0 == b && g.1 == a) {
            Some(g) => g.2.push(k),
            None => groups.push((b, a, vec![k])),
        }
    }
    let _ = writeln!(
        s,
        "
{title}
  {:>7} {:>7} {:>7}",
        "before", "after", "change"
    );
    for (b, a, keys) in groups.iter().take(top) {
        let what = match (b, a) {
            (_, 0) => "  (removed)",
            (0, _) => "  (new)",
            _ => "",
        };
        let names = match keys.len() {
            1 => keys[0].to_string(),
            n if n <= NAMED => format!("{}, each", keys.join(", ")),
            n => format!("{} and {} more, each", keys[..NAMED].join(", "), n - NAMED),
        };
        let _ = writeln!(
            s,
            "  {b:>7} {a:>7} {:>+7}  {names}{what}",
            i64::from(*a) - i64::from(*b)
        );
    }
    if groups.len() > top {
        let rest = &groups[top..];
        let n: usize = rest.iter().map(|g| g.2.len()).sum();
        let change: i64 = rest
            .iter()
            .map(|g| (i64::from(g.1) - i64::from(g.0)) * g.2.len() as i64)
            .sum();
        let _ = writeln!(s, "  ... {n} more, {change:+} in all");
    }
    let _ = writeln!(s, "  ({unchanged} unchanged)");
}

/// What each pass changes: the build without it against the full build.
fn by_pass(s: &mut String, after: &Counted, without: &[Without<'_>]) -> Result<(), String> {
    if without.is_empty() {
        return Ok(());
    }
    let _ = writeln!(
        s,
        "\nby pass (the change each makes, measured by turning it off)"
    );
    for w in without {
        let off = count(w.build.0, w.build.1)?;
        let change = i64::from(after.total) - i64::from(off.total);
        let _ = writeln!(s, "  {change:>+7}  {:<15} {}", w.pass, w.what);
        let (lines, _) = changes(&off.lines, &after.lines);
        for (k, b, a) in lines.iter().take(TOP_PASS_LINES) {
            let _ = writeln!(
                s,
                "  {:>7}  {:<15}   {:>+5}  {k}  ({b} -> {a})",
                "",
                "",
                i64::from(*a) - i64::from(*b)
            );
        }
        if lines.len() > TOP_PASS_LINES {
            let _ = writeln!(
                s,
                "  {:>7}  {:<15}   ... {} more lines",
                "",
                "",
                lines.len() - TOP_PASS_LINES
            );
        }
    }
    Ok(())
}

/// The report, from the unoptimised compilation, the optimised one and
/// the optimised one with each pass off.
pub fn report(
    (plain, plain_sm): (&Compilation, &SourceMap),
    (optimised, sm): (&Compilation, &SourceMap),
    without: &[Without<'_>],
    goal: &str,
) -> Result<String, String> {
    let before = count(plain, plain_sm)?;
    let after = count(optimised, sm)?;
    let (tb, ta) = (before.total, after.total);
    let saved = i64::from(tb) - i64::from(ta);
    let mut s = String::new();
    let _ = writeln!(
        s,
        "{tb} elements unoptimised, {ta} optimised (goal {goal}{}): {} {} ({:.1}%)",
        match optimised.experimental.as_slice() {
            [] => String::new(),
            x => format!(", experimental {}", x.join(", ")),
        },
        if saved >= 0 { "saves" } else { "costs" },
        saved.abs(),
        100.0 * saved.abs() as f64 / f64::from(tb.max(1))
    );
    let (rules, same_rules) = changes(&before.rules, &after.rules);
    if rules.is_empty() {
        let _ = writeln!(s, "\noptimisation changed no rule's elements");
        return Ok(s);
    }
    by_pass(&mut s, &after, without)?;
    table(&mut s, "by rule", &rules, same_rules, TOP_RULES);
    let (lines, same_lines) = changes(&before.lines, &after.lines);
    table(&mut s, "by source line", &lines, same_lines, TOP_LINES);
    let _ = writeln!(
        s,
        "\nA function's lines are listed once per call (`via` the call). Removed \
         lines were folded into constants, merged into other lines or could never \
         run; code added in a rule computes a value once for several lines (it is \
         charged to the first of them when it is known) or calls an outlined \
         subroutine."
    );
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_compiler::{Options, compile_str};

    #[test]
    fn numbers_sort_as_numbers() {
        let mut v = [
            "a.ovr:10",
            "a.ovr:9",
            "b.ovr:1",
            "a.ovr:9 via a.ovr:12",
            "a.ovr:9 via a.ovr:3",
        ];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(
            v,
            [
                "a.ovr:9",
                "a.ovr:9 via a.ovr:3",
                "a.ovr:9 via a.ovr:12",
                "a.ovr:10",
                "b.ovr:1"
            ]
        );
    }

    #[test]
    fn reports_what_optimisation_did_to_each_line() {
        // The code after `abort()` never runs.
        let src = "global x: Number = 0;\nglobal y: Number = 0;\n\
                   rule \"r\" {\n    y = x * 1;\n    abort();\n    y = 2;\n}\n";
        let (plain, psm) = compile_str(
            "a.ovr",
            src,
            Options {
                optimize: false,
                ..Options::default()
            },
        );
        let (opt, sm) = compile_str("a.ovr", src, Options::default());
        let r = report((&plain, &psm), (&opt, &sm), &[], "balanced").unwrap();
        let line = |l: &str| {
            r.lines()
                .find(|x| x.ends_with(l))
                .unwrap_or_default()
                .to_string()
        };
        assert!(
            r.starts_with(&format!(
                "{} elements unoptimised, {} optimised",
                plain.counts.elements, opt.counts.elements
            )),
            "{r}"
        );
        // Lowering already folded `x * 1`: line 4 is the same either way.
        assert_eq!(line("  r"), "        9       7      -2  r", "{r}");
        assert_eq!(
            line("a.ovr:6  (removed)"),
            "        2       0      -2  a.ovr:6  (removed)",
            "{r}"
        );
        assert!(r.contains("(3 unchanged)"), "{r}");
    }

    #[test]
    fn reports_what_each_pass_does() {
        // `t` is set once and read once, not to be copied (inline-locals); `y = 2` after
        // `abort()` never runs (fold).
        let src = "global x: Number = 0;\nglobal y: Number = 0;\n\
                   rule \"r\" {\n    let t = x + 1;\n    y = t * 2;\n    abort();\n    y = 2;\n}\n";
        let build = |o: Options| compile_str("a.ovr", src, o);
        let (plain, psm) = build(Options {
            optimize: false,
            ..Options::default()
        });
        let (opt, sm) = build(Options::default());
        let off: Vec<_> = overrust_compiler::passes::PASSES
            .iter()
            .filter(|p| p.goal.is_none())
            .map(|p| {
                let o = Options {
                    passes: Options::default().passes.without(p.name),
                    ..Options::default()
                };
                (p, build(o))
            })
            .collect();
        let without: Vec<Without<'_>> = off
            .iter()
            .map(|(p, (c, sm))| Without {
                pass: p.name,
                what: p.what,
                build: (c, sm),
            })
            .collect();
        let r = report((&plain, &psm), (&opt, &sm), &without, "balanced").unwrap();
        assert!(r.contains("\nby pass (the change each makes"), "{r}");
        let pass = |name: &str| {
            r.lines()
                .find(|l| l.split_whitespace().nth(1) == Some(name))
                .unwrap_or_default()
                .to_string()
        };
        assert!(pass("fold").trim_start().starts_with('-'), "{r}");
        assert!(pass("inline-locals").trim_start().starts_with('-'), "{r}");
        assert!(pass("hoist").trim_start().starts_with("+0"), "{r}");
        // The lines under fold include the one it dropped.
        let fold_at = r.find(&pass("fold")).unwrap();
        let next = r[fold_at..].find("long-strings").unwrap();
        assert!(
            r[fold_at..fold_at + next].contains("a.ovr:7  (2 -> 0)"),
            "{r}"
        );
    }
}
