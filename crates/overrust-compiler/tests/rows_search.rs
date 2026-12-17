//! `index_of` on an array of arrays (n-ledger.ow R4, 2026-12-12, game
//! 2.26.0.0). The game's `Index Of Array Value` does not compare a needle
//! row with each row: it looks for the needle's first element in the rows
//! laid end to end, and gives the position in that flat list. So
//! `rows.index_of(row)` cannot be the catalog value alone. Lowering finds
//! the first row `Array Contains` says equal (which does compare whole
//! rows: `array.contains-rows`) and gives its position among the rows.
//!
//! Every test runs the compiled program in the simulator, which follows
//! the game (`array.index-of-flat`, `array.contains-rows`).

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

const HEAD: &str = "global rows: Array<Array<Number>> = [];\n\
    global needle: Array<Number> = [];\n\
    global at: Number = 0;\n\
    global has: Bool = false;\n";

fn compile(src: &str) -> (Option<String>, Vec<String>) {
    let (c, _) = compile_str("rows.ovr", src, Options::default());
    let errors = c
        .diags
        .list
        .iter()
        .filter(|d| format!("{:?}", d.severity) == "Error")
        .map(|d| d.code.to_string())
        .collect();
    (c.output, errors)
}

/// The globals of the simulated run, as text.
fn run(rule_body: &str) -> (String, std::collections::HashMap<String, String>) {
    let src = format!("{HEAD}rule \"r\" on ongoing_global {{\n{rule_body}\n}}\n");
    let (out, errors) = compile(&src);
    assert!(errors.is_empty(), "{errors:?}");
    let out = out.expect("compiles");
    let mut d = Diagnostics::new();
    let p = parse_workshop(&out, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let o = simulate(
        &p,
        &Config {
            ticks: 30,
            ..Config::default()
        },
    );
    let globals = o
        .globals
        .iter()
        .map(|(n, v)| (n.clone(), v.to_string()))
        .collect();
    (out, globals)
}

fn at(rows: &str, needle: &str) -> String {
    let (_, g) = run(&format!(
        "rows = {rows}; needle = {needle}; at = rows.index_of(needle); has = rows.contains(needle);"
    ));
    format!("{} {}", g["at"], g["has"])
}

// The rows of R4a, R4b, R4c, R4d, R4e and R4h as OverRust writes them: the
// row is found at its row's position, not the flat one the game's own value
// gives (2, 1, 3, 0, 0, 3).
#[test]
fn index_of_an_array_of_arrays_finds_the_equal_row() {
    assert_eq!(at("[[1, 2], [5, 6], [7]]", "[5, 6]"), "1 True");
    assert_eq!(at("[[9], [5, 6]]", "[5, 6]"), "1 True");
    assert_eq!(at("[[1, 2, 3], [5, 6]]", "[5, 6]"), "1 True");
    assert_eq!(at("[[5], [5, 6]]", "[5, 6]"), "1 True");
    assert_eq!(at("[[5, 6], [1, 2]]", "[5, 6]"), "0 True");
}

#[test]
fn index_of_a_row_that_is_not_there_is_minus_one_whatever_its_first_element() {
    // R4h: [5, 6] against [[1, 2], [6, 5]]: the game's own value gives 3,
    // the position of a 5 in the flat list.
    assert_eq!(at("[[1, 2], [6, 5]]", "[5, 6]"), "-1 False");
    assert_eq!(at("[[5], [5, 7]]", "[5, 6]"), "-1 False");
    assert_eq!(at("[]", "[5, 6]"), "-1 False");
}

#[test]
fn index_of_finds_the_first_of_equal_rows() {
    assert_eq!(at("[[1], [5, 6], [5, 6]]", "[5, 6]"), "1 True");
}

#[test]
fn a_row_of_a_global_array_found_in_a_loop() {
    // The needle is a row of the same array: its own position.
    let (_, g) = run("rows = [[3, 4], [5, 6], [7, 8]]; at = 0; \
         for i in 0..3 { at += rows.index_of(rows[i]); }");
    assert_eq!(g["at"], "3");
}

#[test]
fn a_flat_array_still_uses_index_of_array_value_alone() {
    let (out, g) = run("needle = [4, 5, 6]; at = needle.index_of(5);");
    assert_eq!(g["at"], "1");
    assert!(out.contains("Index Of Array Value"), "{out}");
    assert!(!out.contains("Mapped Array"), "{out}");
}

#[test]
fn contains_on_rows_stays_the_catalog_value() {
    let (out, g) = run("rows = [[1, 2], [5, 6]]; needle = [5, 6]; has = rows.contains(needle);");
    assert_eq!(g["has"], "True");
    assert!(out.contains("Array Contains"), "{out}");
}

#[test]
fn the_needle_row_is_read_once_when_it_is_drawn() {
    // A needle drawn by chance is drawn once, not once per row.
    let (_, g) = run("rows = [[1, 2], [1, 2], [1, 2]]; \
         at = rows.index_of([random_integer(1, 1), 2]);");
    assert_eq!(g["at"], "0");
}

#[test]
fn a_needle_that_is_the_closures_own_element_is_refused() {
    // `rows.map(..)` names the element of its own closure: the search
    // would name its own element instead.
    let src = format!(
        "{HEAD}rule \"r\" on ongoing_global {{ \
         let other = [[1, 2], [5, 6]]; \
         let found = rows.map(|r| other.index_of(r)); at = found.len(); }}\n"
    );
    let (_, errors) = compile(&src);
    assert_eq!(errors, ["E0549"]);
}

#[test]
fn a_drawn_needle_in_a_condition_is_refused() {
    // A condition has no statement to hold the draw before it.
    let src = format!(
        "{HEAD}rule \"r\" on ongoing_global when rows.index_of([random_integer(0, 2), 2]) == 0 {{ at = 1; }}\n"
    );
    let (_, errors) = compile(&src);
    assert_eq!(errors, ["E0549"]);
}

// ---- review of 4b1c869: repros a.ovr, b.ovr, d.ovr and what they showed.

fn diags(src: &str) -> (Option<String>, Vec<String>) {
    let (c, _) = compile_str("rows.ovr", src, Options::default());
    let list = c
        .diags
        .list
        .iter()
        .map(|d| format!("{:?} {}", d.severity, d.code))
        .collect();
    (c.output, list)
}

fn simulated(out: &str) -> std::collections::HashMap<String, String> {
    let mut d = Diagnostics::new();
    let p = parse_workshop(out, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(
        &p,
        &Config {
            ticks: 30,
            ..Config::default()
        },
    )
    .globals
    .iter()
    .map(|(n, v)| (n.clone(), v.to_string()))
    .collect()
}

#[test]
fn a_rows_held_in_any_or_nested_deeper_are_searched_by_row() {
    // a.ovr: `[Any]` holding rows, rows of rows, a needle built at run time.
    let src = "global rows: Array<Array<Number>> = [];\n\
        global anyrows: Array<Any> = [];\n\
        global nested: Array<Array<Array<Number>>> = [];\n\
        global at: Number = 0;\nglobal at2: Number = 0;\nglobal at3: Number = 0;\n\
        global at4: Number = 0;\nglobal s: Number = 0;\nglobal i: Number = 0;\n\
        rule \"r\" on ongoing_global {\n\
          rows = [[1, 2], [5, 6]];\n anyrows = [[1, 2], [5, 6]];\n\
          nested = [[[1], [2]], [[3], [4]]];\n\
          at = rows.index_of([5, 6]);\n at2 = anyrows.index_of([5, 6]);\n\
          at3 = nested.index_of([[3], [4]]);\n at4 = rows.index_of([0 + i, 2]);\n\
          s = [1000000000, 2000000000].sum();\n}\n";
    let (out, list) = diags(src);
    let out = out.expect("compiles");
    assert!(!list.iter().any(|d| d.starts_with("Error")), "{list:?}");
    let g = simulated(&out);
    assert_eq!(g["at"], "1");
    assert_eq!(g["at2"], "1", "an array needle on `[Any]` is a row search");
    assert_eq!(g["at3"], "1");
    assert_eq!(g["at4"], "-1");
    // The sum is left to the game: above 1e8 nothing is folded.
    assert!(!out.contains("3000000000"), "{out}");
    // The game holds it at 1e8 (num-a.ow Q2, 2026-12-13).
    assert_eq!(g["s"], "100000000");
}

#[test]
fn b_a_number_needle_on_rows_is_a_type_error_and_an_any_needle_warns() {
    let head = "global rows: Array<Array<Number>> = [];\nglobal other: Array<Number> = [];\n\
        global at: Number = 0;\nglobal n: Number = 0;\n\
        fn bump() -> Array<Number> { n += 1; return [n, 2]; }\n\
        fn pick(a: [Any], x: Any) -> Number { return a.index_of(x); }\n";
    let (_, list) = diags(&format!(
        "{head}rule \"r\" on ongoing_global {{ rows = [[1, 2], [5, 6]]; at = rows.index_of(5); }}\n"
    ));
    assert!(list.iter().any(|d| d.starts_with("Error")), "{list:?}");
    let (_, list) = diags(&format!(
        "{head}rule \"r\" on ongoing_global {{ rows = [[1, 2], [5, 6]]; at = pick(rows as [Any], [5, 6]); }}\n"
    ));
    assert!(list.contains(&"Warning W0439".to_string()), "{list:?}");
    // A needle with a side effect is evaluated once; conditions and waits
    // compile.
    let src = format!(
        "{head}rule \"r\" on ongoing_global {{ rows = [[1, 2], [5, 6]]; at = rows.index_of(bump()); }}\n\
         rule \"c\" on ongoing_global when rows.index_of([5,6]) >= 0 && rows.index_of(other) < 3 {{ at = 1; }}\n\
         rule \"w\" on ongoing_global {{ wait(rows.index_of(other)+1); }}\n"
    );
    let (out, list) = diags(&src);
    assert!(!list.iter().any(|d| d.starts_with("Error")), "{list:?}");
    let g = simulated(&out.expect("compiles"));
    assert_eq!(g["n"], "1", "bump() ran once");
}

#[test]
fn d_a_sum_above_the_ceiling_is_not_folded_and_never_written_non_finite() {
    let (out, list) = diags(
        "global x: Number = 0;\nrule \"r\" on ongoing_global {\n\
         x = [300000000, 5].sum();\n\
         x = [300000000000000000000000000000000000000.0, 300000000000000000000000000000000000000.0].sum();\n}\n",
    );
    assert!(!list.iter().any(|d| d.starts_with("Error")), "{list:?}");
    let out = out.expect("compiles");
    assert!(!out.to_lowercase().contains("inf"), "{out}");
    assert!(!out.contains("300000005"), "{out}");
    // A sum within 1e8 still folds.
    let (out, _) =
        diags("global x: Number = 0;\nrule \"r\" on ongoing_global { x = [3, 4].sum(); }\n");
    assert!(out.unwrap().contains("Global.x = 7;"));
}

#[test]
fn a_literal_that_is_not_finite_is_refused_not_written_as_inf() {
    let (_, list) = diags("global x: Number = 0;\nrule \"r\" on ongoing_global { x = 1e999; }\n");
    assert!(list.contains(&"Error E0106".to_string()), "{list:?}");
}

#[test]
fn a_needle_with_closures_of_its_own_is_not_refused_but_the_enclosing_element_is() {
    let head = "global rows: Array<Array<Number>> = [];\nglobal other: Array<Number> = [];\n\
        global groups: Array<Array<Number>> = [];\nglobal at: Number = 0;\n";
    for needle in ["other.filter(|x| x > 1)", "rows.map(|r| r.len())"] {
        let (out, list) = diags(&format!(
            "{head}rule \"r\" on ongoing_global {{ at = rows.index_of({needle}); }}\n"
        ));
        assert!(
            !list.iter().any(|d| d.starts_with("Error")) && out.is_some(),
            "{needle}: {list:?}"
        );
    }
    let (_, list) = diags(&format!(
        "{head}rule \"r\" on ongoing_global {{ let n = groups.filter(|g| rows.index_of(g) >= 0); at = n.len(); }}\n"
    ));
    assert!(list.contains(&"Error E0549".to_string()), "{list:?}");
}
