//! Miscompilations found by the pre-1.0 correctness audit. Each program
//! checks itself in the simulator (run from the emitted Workshop text, as
//! the game reads it) and prints `FAIL name` for every wrong result.
//! Each failed before its fix.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

fn modes() -> Vec<(&'static str, Options)> {
    vec![
        ("optimised", Options::default()),
        (
            "unoptimised",
            Options {
                optimize: false,
                ..Options::default()
            },
        ),
        (
            "--goal speed",
            Options {
                goal: Goal::Speed,
                ..Options::default()
            },
        ),
    ]
}

fn failures(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (label, opts) in modes() {
        let (c, _) = compile_str("audit.ovr", text, opts);
        let Some(ow) = c.output else {
            out.push(format!("{label}: does not compile: {:?}", c.diags.list));
            continue;
        };
        let mut d = Diagnostics::new();
        let p = parse_workshop(&ow, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let msgs: Vec<String> = simulate(&p, &Config::default())
            .effects
            .iter()
            .filter(|e| overrust_catalog::catalog().action(e.action).ident == "small_message")
            .map(|e| e.args.get(1).map(|a| a.to_string()).unwrap_or_default())
            .collect();
        for m in &msgs {
            if m.starts_with("FAIL") {
                out.push(format!("{label}: {m}"));
            }
        }
        if !msgs.iter().any(|m| m == "DONE") {
            out.push(format!("{label}: did not finish: {msgs:?}"));
        }
    }
    out
}

const PRELUDE: &str = r#"
global one: Number = 0;
global c: Number = 0;
global last: Number = 0;
fn check(ok: Bool, name: String) {
    if !ok {
        small_message(all_players(Team::AllTeams), format!("FAIL {}", name));
    }
}
"#;

fn run(body: &str) {
    let text = format!("{PRELUDE}\n{body}");
    let bad = failures(&text);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// `push` of an array onto an array of arrays appends it as one element
/// (Rust's `Vec<Vec<_>>::push`); `Append To Array` flattens it.
#[test]
fn push_onto_array_of_arrays_adds_one_element() {
    run(r#"
global grid: Array<Array<Number>> = [];
global row: Array<Number> = [];
rule "t" {
    one = 1;
    row = [5, one];
    grid = [[1, 2]];
    grid.push(row);
    check(grid.len() == 2, "grid len");
    check(grid[1][1] == 1, "grid[1][1]");
    small_message(all_players(Team::AllTeams), "DONE");
}
"#);
}

/// The same for an array of structs with an array field: the field
/// arrays lose their alignment.
#[test]
fn push_struct_with_array_field() {
    run(r#"
struct Bag { id: Number, items: Array<Number> }
global bags: Array<Bag> = [];
rule "t" {
    one = 1;
    bags.push(Bag { id: 7, items: [one, 2, 3] });
    bags.push(Bag { id: 8, items: [4, 5] });
    check(bags[0].items.len() == 3, "bags[0].items len");
    check(bags[1].items[0] == 4, "bags[1].items[0]");
    small_message(all_players(Team::AllTeams), "DONE");
}
"#);
}

/// `a..=b step s` with a negative step must include `b`: the stop is
/// `b - 1`, not `b + 1`.
#[test]
fn inclusive_range_with_negative_step() {
    run(r#"
global st: Number = 0;
rule "t" {
    st = -1;
    c = 0;
    for i in 10..=0 step -1 { c += 1; last = i; }
    check(c == 11, "constant step count");
    check(last == 0, "constant step last");
    c = 0;
    for i in 10..=0 step st { c += 1; }
    check(c == 11, "variable step count");
    small_message(all_players(Team::AllTeams), "DONE");
}
"#);
}

/// A literal `{0}` (plain string, or `{{0}}` in `format!`) is text, not a
/// Custom String placeholder (in game, check Q4: `[{0}]` shows `[0]`).
#[test]
fn literal_braces_are_not_placeholders() {
    run(r#"
global s: String = "";
rule "t" {
    one = 4;
    s = "a{0}b";
    check(string_length(s) == 5, "plain literal");
    s = format!("{} and {{1}}", one);
    check(string_length(s) == 9, "escaped in format");
    small_message(all_players(Team::AllTeams), "DONE");
}
"#);
}

/// `format!("{0} {0}", x)` evaluates `x` once, as Rust does, also when
/// `x` draws a random number.
#[test]
fn positional_format_argument_is_evaluated_once() {
    run(r#"
global s: String = "";
global parts: Array<String> = [];
rule "t" {
    s = format!("{0}|{0}", random_integer(1, 1000000));
    parts = string_split(s, "|");
    check(parts[0] == parts[1], "same draw");
    small_message(all_players(Team::AllTeams), "DONE");
}
"#);
}

/// The hoisting pass names its temporaries `_hoistN` without checking
/// the name is free: a user variable of that name and the temporary then
/// share one name in the output, so the game binds both to one variable.
#[test]
fn hoist_temporary_does_not_take_a_user_name() {
    run(r#"
global _hoist9: Number = 0;
global a: Number = 0;
global g: Number = 0;
global h: Number = 0;
global arr: Array<Number> = [];
rule "t" {
    g = 2;
    h = 5;
    _hoist9 = 77;
    for i in 0..50 {
        a += distance_between(vector(g, h, g * h), vector(h, g, h * g + 1)) * i;
        arr.push(distance_between(vector(g, h, g * h), vector(h, g, h * g + 1)));
    }
    check(_hoist9 == 77, "user _hoist9");
    small_message(all_players(Team::AllTeams), "DONE");
}
"#);
}

/// A `//` comment ran to the next `\n`: in a file with classic Mac line
/// ends (lone `\r`), it swallowed the statements after it on later lines.
#[test]
fn a_lone_cr_ends_a_line_comment() {
    let lines = [
        "global n: Number = 0;",
        "rule \"r\" {",
        "    n = 5; // five",
        "    n = 7;",
        "}",
        "",
    ];
    let lf = compile_str("a.ovr", &lines.join("\n"), Options::default()).0;
    let cr = compile_str("a.ovr", &lines.join("\r"), Options::default()).0;
    let crlf = compile_str("a.ovr", &lines.join("\r\n"), Options::default()).0;
    let want = lf.output.expect("LF compiles");
    assert!(want.contains("= 7"), "{want}");
    assert_eq!(
        cr.output.as_deref(),
        Some(want.as_str()),
        "{:?}",
        cr.diags.list
    );
    assert_eq!(crlf.output.as_deref(), Some(want.as_str()));
}

#[test]
fn a_lone_cr_starts_a_line_in_positions() {
    let mut sm = overrust_syntax::SourceMap::new();
    let f = sm.add("a.ovr", "a\rb\r\nc\nd".to_string());
    let lines: Vec<String> = (0..4)
        .map(|l| sm.file(f).line_text(l).to_string())
        .collect();
    assert_eq!(lines, ["a", "b", "c", "d"]);
}

/// `for x in arr` over a global runs over the array as it was when the
/// loop started, also when another rule changes the global while the
/// body waits (the body itself never writes `arr`).
#[test]
fn for_over_a_global_ignores_changes_made_while_it_waits() {
    run(r#"
global arr: Array<Number> = [];
rule "t" {
    arr = [1, 2, 3];
    c = 0;
    for x in arr {
        wait(0.1);
        c += 1;
    }
    check(c == 3, "visited the elements the loop started with");
    small_message(all_players(Team::AllTeams), "DONE");
}
rule "other" {
    wait(0.15);
    arr.push(9);
    arr.push(9);
}
"#);
}

/// The same when the wait is written as a method, `(0.1).wait()`.
#[test]
fn for_over_a_global_ignores_changes_made_while_a_method_waits() {
    run(r#"
global arr: Array<Number> = [];
rule "t" {
    arr = [1, 2, 3];
    c = 0;
    for x in arr {
        (0.1).wait();
        c += 1;
    }
    check(c == 3, "visited the elements the loop started with");
    small_message(all_players(Team::AllTeams), "DONE");
}
rule "other" {
    wait(0.15);
    arr.push(9);
    arr.push(9);
}
"#);
}

/// The same when the wait is in the default of a parameter.
#[test]
fn for_over_a_global_ignores_changes_made_while_a_default_waits() {
    run(r#"
global arr: Array<Number> = [];
fn nap() -> Number { wait(0.1); 0 }
fn pause(x: Number = nap()) { c += x; }
rule "t" {
    arr = [1, 2, 3];
    c = 0;
    for x in arr {
        pause();
        c += 1;
    }
    check(c == 3, "visited the elements the loop started with");
    small_message(all_players(Team::AllTeams), "DONE");
}
rule "other" {
    wait(0.15);
    arr.push(9);
    arr.push(9);
}
"#);
}

/// A body that changes the array through a parameter's default, a method's
/// too, or in the player of a `for p.i in ..`, runs over it as it was.
#[test]
fn for_over_a_global_ignores_what_a_default_pushes() {
    run(r#"
struct Bag { id: Number }
impl Bag { fn put(&self, x: Number = grow()) { c += x; } }
global arr: Array<Number> = [];
global bags: Array<Bag> = [];
player i: Number = 0;
fn grow() -> Number { if arr.len() < 6 { arr.push(9); } 0 }
fn who() -> Player { arr.push(9); host_player() }
fn add(x: Number = grow()) { c += x; }
fn deeper(x: Number = 1, y: Number = grow()) -> Number { x + y - 1 }
fn more_bags() -> Number { if bags.len() < 6 { bags.push(Bag { id: 9 }); } 0 }
fn add_bag(x: Number = more_bags()) { c += x; }
rule "t" {
    wait_until(entity_exists(host_player()), 9);
    arr = [1, 2, 3]; c = 0;
    for x in arr { add(); c += 1; }
    check(c == 3, "a function's default");
    arr = [1, 2, 3]; c = 0;
    for x in arr { c += deeper(); c += 1; }
    check(c == 3, "a second default");
    arr = [1, 2, 3]; c = 0;
    let b = Bag { id: 1 };
    for x in arr { b.put(); c += 1; }
    check(c == 3, "a method's default");
    arr = [1, 2, 3]; c = 0;
    for x in arr { if c < 6 { for who().i in 0..1 { c += 1; } } }
    check(c == 3, "the player of a counting loop");
    bags = [Bag { id: 1 }, Bag { id: 2 }]; c = 0;
    for x in bags { add_bag(); c += 1; }
    check(c == 2, "an array of structs");
    small_message(all_players(Team::AllTeams), "DONE");
}
"#);
}

/// The same for an array of structs, which is one Workshop array per field.
#[test]
fn for_over_a_global_struct_array_ignores_changes_made_while_it_waits() {
    run(r#"
struct Bag { id: Number }
global bags: Array<Bag> = [];
rule "t" {
    bags = [];
    bags.push(Bag { id: 1 });
    bags.push(Bag { id: 2 });
    c = 0;
    for b in bags {
        wait(0.1);
        c += b.id;
    }
    check(c == 3, "visited the bags the loop started with");
    small_message(all_players(Team::AllTeams), "DONE");
}
rule "other" {
    wait(0.15);
    bags.push(Bag { id: 40 });
}
"#);
}

/// `with` and `without` on an array of arrays take the row as one element,
/// as `push` and `remove` do (`Append To Array` flattens an array).
#[test]
fn with_and_without_on_an_array_of_arrays_take_one_row() {
    run(r#"
global grid: Array<Array<Number>> = [];
global more: Array<Array<Number>> = [];
global row: Array<Number> = [];
rule "t" {
    one = 1;
    row = [5, one];
    grid = [[1, 2]];
    more = grid.with(row);
    check(more.len() == 2, "with len");
    check(more[1][1] == 1, "with row");
    more = more.without(row);
    check(more.len() == 1, "without len");
    small_message(all_players(Team::AllTeams), "DONE");
}
"#);
}

/// `push` and `remove` take one element of the array's type: a string or
/// an array pushed onto an `Array<Number>` was compiled without an error.
#[test]
fn push_checks_the_element_type() {
    for bad in [
        r#"nums.push("ten");"#,
        "nums.push([1, 2]);",
        r#"nums.remove("x");"#,
    ] {
        let text = format!("global nums: Array<Number> = [];\nrule \"t\" {{ {bad} }}\n");
        let (c, _) = compile_str("t.ovr", &text, Options::default());
        assert!(
            c.diags.list.iter().any(|d| d.code == "E0313"),
            "{bad}: {:?}",
            c.diags.list
        );
    }
    let ok = "global nums: Array<Number> = [];\nglobal grid: Array<Array<Number>> = [];\n\
              rule \"t\" { nums.push(1); grid.push(nums); grid[0].push(2); nums.remove_at(0); }\n";
    let (c, _) = compile_str("t.ovr", ok, Options::default());
    assert!(!c.diags.has_errors(), "{:?}", c.diags.list);
}

/// Functions that each call the next twice double the work per level: 25
/// levels ran for hours (a check walked the call tree once per path).
/// Inlining stops at a budget with E0501, and the check is remembered.
#[test]
fn exponential_inlining_stops_at_a_budget() {
    let mut text = String::from("global g: Number = 0;\n");
    for i in 0..25 {
        text += &format!(
            "fn f{i}(x: Number) -> Number {{ f{}(x) + f{}(x) }}\n",
            i + 1,
            i + 1
        );
    }
    text += "fn f25(x: Number) -> Number { x }\nrule \"t\" { g = f0(g); }\n";
    let start = std::time::Instant::now();
    let (c, _) = compile_str("t.ovr", &text, Options::default());
    assert!(start.elapsed().as_secs() < 5, "took {:?}", start.elapsed());
    let e0501: Vec<_> = c.diags.list.iter().filter(|d| d.code == "E0501").collect();
    assert!(!e0501.is_empty(), "{:?}", c.diags.list);
    assert!(c.diags.list.len() < 10, "{:?}", c.diags.list);
}

/// The analyses that decide whether a loop copies its array visit each
/// function once, however often the call graph rejoins: a chain of 25
/// diamonds (`f` calls `a` and `b`, both call the next `f`) is answered
/// at once, then the inlining budget refuses the program.
#[test]
fn a_loop_over_rejoining_calls_is_analysed_once_per_function() {
    let mut text = String::from("global g: Number = 0;\nglobal arr: Array<Number> = [];\n");
    for i in 0..25 {
        let n = i + 1;
        text += &format!(
            "fn f{i}(x: Number) -> Number {{ a{i}(x) + b{i}(x) }}\n\
             fn a{i}(x: Number) -> Number {{ f{n}(x) }}\n\
             fn b{i}(x: Number) -> Number {{ f{n}(x) + 1 }}\n"
        );
    }
    text += "fn f25(x: Number) -> Number { x }\n\
             rule \"t\" { for v in arr { g = f0(v); wait(0.1); } }\n";
    let start = std::time::Instant::now();
    let (c, _) = compile_str("t.ovr", &text, Options::default());
    assert!(start.elapsed().as_secs() < 5, "took {:?}", start.elapsed());
    assert!(
        c.diags.list.iter().any(|d| d.code == "E0501"),
        "{:?}",
        c.diags.list
    );
}

/// A vector plus a number is a number in game, the vector counted as 0
/// (num-a.ow Q1, 2026-12-13). The type says so, so a lost vector is an
/// error where a vector is wanted.
#[test]
fn a_vector_plus_a_number_is_typed_as_the_number_it_is() {
    let codes = |body: &str| -> Vec<&'static str> {
        let src = format!(
            "global v: Vector; global a: Any; global n: Number;
            rule \"r\" {{ a = 3; v = vector(1, 2, 3); {body} }}"
        );
        let (c, _) = compile_str("vec.ovr", &src, Options::default());
        (c.diags.list.iter())
            .filter(|d| d.code.starts_with('E'))
            .map(|d| d.code)
            .collect()
    };
    for lost in [
        "v = add(v, 1);",
        "v = add(1, v);",
        "v = subtract(v, 0);",
        "v = add(v, true);",
    ] {
        assert_eq!(codes(lost), ["E0313"], "{lost}");
    }
    // What an `Any` holds is not known, so neither is the sum's type.
    for fine in [
        "n = add(v, 1);",
        "n = (v + a) + 0;",
        "v = v + a;",
        "n = (v + a).x;",
        "v = (v + a) * 2;",
        "v = add(v, v);",
        "v = subtract(v, v) * 2;",
        "v += a;",
        "v = multiply(v, 2);",
        "v = divide(v, 2);",
    ] {
        assert_eq!(codes(fine), [""; 0], "{fine}");
    }
}
