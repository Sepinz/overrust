//! Constant tables (Phase II B6, `--experimental const-tables`): a constant
//! array written more than once is set once in a global at the start of
//! the globals' initialisation rule and read there, when that saves
//! elements. The behaviour is checked by running every behaviour program
//! with each flag (tests/simulate.rs, `behaviour/const_tables.ovr` among
//! them); these tests pin the shape and the decision.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::{Options, compile_str};

fn compile(src: &str, tables: bool) -> overrust_compiler::Compilation {
    let opts = Options {
        experimental: if tables {
            Experimental::only("const-tables")
        } else {
            Experimental::default()
        },
        ..Options::default()
    };
    let (c, _) = compile_str("tables.ovr", src, opts);
    let errs: Vec<String> = (c.diags.list.iter())
        .filter(|d| d.code.starts_with('E'))
        .map(|d| format!("{d:?}"))
        .collect();
    assert!(errs.is_empty(), "{errs:?}");
    c
}

fn output(src: &str, tables: bool) -> String {
    compile(src, tables).output.expect("output")
}

/// The actions of rule `name`, trimmed.
fn actions_of(out: &str, name: &str) -> Vec<String> {
    let from = out
        .find(&format!("rule(\"{name}\")"))
        .unwrap_or_else(|| panic!("no rule {name} in\n{out}"));
    let body = &out[from..];
    let start = body.find("actions").expect("actions");
    let end = body[start..].find("\n}").map_or(body.len(), |e| start + e);
    body[start..end]
        .lines()
        .skip(2)
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "}")
        .map(String::from)
        .collect()
}

/// The names in the output's `variables { global: .. }` block.
fn global_names(out: &str) -> Vec<String> {
    let start = out.find("global:").expect("global variables");
    let end = out[start..].find('}').map_or(out.len(), |e| start + e);
    out[start..end]
        .lines()
        .skip(1)
        .filter_map(|l| l.split_once(':').map(|(_, n)| n.trim().to_string()))
        .filter(|n| !n.is_empty())
        .collect()
}

const PRICES: &str = r#"
const PRICES: [Number] = [10, 25, 40, 60, 85, 120];
global total: Number = 0;
global pick: Number = 2;
rule "a" { total = total + PRICES[pick]; }
rule "b" { wait(1); total = total + PRICES[pick + 1]; }
rule "c" { wait(2); if array_contains(PRICES, 40) { total = total + 1; } }
"#;

#[test]
fn off_by_default() {
    let out = output(PRICES, false);
    assert!(!out.contains("_table"), "{out}");
    assert_eq!(
        Experimental::default().enabled(),
        Vec::<&str>::new(),
        "no experimental flag is on by default"
    );
}

#[test]
fn a_table_is_set_first_and_read_everywhere() {
    let off = compile(PRICES, false);
    let on = compile(PRICES, true);
    let out = on.output.as_deref().expect("output");
    let init = actions_of(out, "OverRust: initialize globals");
    assert!(
        init[0].starts_with("Global._table")
            && init[0].ends_with("= Array(10, 25, 40, 60, 85, 120);"),
        "{init:?}"
    );
    // The array is written once: in the table's assignment.
    assert_eq!(
        out.matches("Array(10, 25, 40, 60, 85, 120)").count(),
        1,
        "{out}"
    );
    assert!(
        on.counts.elements < off.counts.elements,
        "{} !< {}",
        on.counts.elements,
        off.counts.elements
    );
}

#[test]
fn an_array_used_once_stays_written_out() {
    let src = r#"
const PRICES: [Number] = [10, 25, 40, 60, 85, 120];
global total: Number = 0;
global pick: Number = 2;
rule "a" { total = total + PRICES[pick]; }
"#;
    assert_eq!(output(src, true), output(src, false));
}

#[test]
fn a_small_table_that_saves_nothing_is_not_made() {
    // Two reads of a one-element array: the assignment and the reads cost
    // as much as the copies, so nothing is gained.
    let src = r#"
const AB: [Number] = [7];
global total: Number = 5;
global pick: Number = 0;
rule "a" { total = total + AB[pick]; }
rule "b" { wait(1); total = total + AB[pick + 1]; }
"#;
    assert_eq!(output(src, true), output(src, false));
}

#[test]
fn without_initialisers_the_rule_is_made_first() {
    let src = r#"
const PRICES: [Number] = [10, 25, 40, 60, 85, 120];
global total: Number;
global pick: Number;
rule "a" { total = total + PRICES[pick]; }
rule "b" { wait(1); total = total + PRICES[pick + 1]; }
"#;
    assert!(!output(src, false).contains("OverRust: initialize globals"));
    let out = output(src, true);
    let first = out.find("rule(").expect("a rule");
    assert!(
        out[first..].starts_with("rule(\"OverRust: initialize globals\")"),
        "{out}"
    );
    let init = actions_of(&out, "OverRust: initialize globals");
    assert_eq!(init.len(), 1, "{init:?}");
}

#[test]
fn a_user_variable_named_like_a_table_keeps_its_name() {
    // Every slot below the table's is taken, one of them by `_table2`.
    let src = r#"
const PRICES: [Number] = [10, 25, 40, 60, 85, 120];
global total: Number = 0;
global pick: Number = 2;
global _table2: Number = 0;
rule "a" { total = total + PRICES[pick] + _table2; }
rule "b" { wait(1); total = total + PRICES[pick + 1]; }
rule "c" { wait(2); if array_contains(PRICES, 40) { total = total + 1; } }
"#;
    let out = output(src, true);
    let names = global_names(&out);
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(names.len(), unique.len(), "{names:?}");
    assert!(
        names
            .iter()
            .any(|n| n.starts_with("_table") && n != "_table2"),
        "{names:?}"
    );
}

#[test]
fn equal_array_literals_share_one_table() {
    // Not a `const`: the same literal written in three rules is one node.
    let src = r#"
global total: Number = 0;
global pick: Number = 2;
rule "a" { total = total + [10, 25, 40, 60, 85, 120][pick]; }
rule "b" { wait(1); total = total + [10, 25, 40, 60, 85, 120][pick + 1]; }
rule "c" { wait(2); if array_contains([10, 25, 40, 60, 85, 120], 40) { total = total + 1; } }
"#;
    let out = output(src, true);
    assert_eq!(
        out.matches("Array(10, 25, 40, 60, 85, 120)").count(),
        1,
        "{out}"
    );
}
