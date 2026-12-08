//! Closure parameters on inlined functions (phase II B4): what each
//! error says, that a closure compiles to what the same code written out
//! by hand compiles to, and that the formatter keeps the syntax.
//! Behaviour in the simulator is `tests/behaviour/closure_params.ovr`.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::format::format;

fn codes(src: &str) -> Vec<&'static str> {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    c.diags
        .list
        .iter()
        .filter(|d| d.code.starts_with('E'))
        .map(|d| d.code)
        .collect()
}

fn output(src: &str) -> String {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    c.output
        .unwrap_or_else(|| panic!("does not compile: {:?}", c.diags.list))
}

const PRELUDE: &str = "global xs: [Number] = [1, 5, 9];\nglobal limit: Number = 4;\nglobal out: Number = 0;\nglobal flag: Bool = false;\n\
fn count_where(arr: [Number], pred: fn(Number) -> Bool) -> Number { arr.filter(pred).len() }\n\
fn apply(x: Number, f: fn(Number) -> Number) -> Number { f(x) }\n\
fn pair(x: Number, f: fn(Number, Number) -> Number) -> Number { f(x, x) }\n";

fn rule(body: &str) -> String {
    format!("{PRELUDE}rule \"R\" {{\n{body}\n}}\n")
}

#[test]
fn a_closure_of_the_wrong_shape_is_e0530() {
    // Wrong number of parameters.
    assert_eq!(codes(&rule("out = apply(1, |a, b| a);")), ["E0530"]);
    assert_eq!(codes(&rule("out = pair(1, |a| a);")), ["E0530"]);
    // The wrong result type.
    assert_eq!(codes(&rule("out = apply(1, |a| a > 1);")), ["E0530"]);
    assert_eq!(codes(&rule("out = count_where(xs, |a| a + 1);")), ["E0530"]);
    // Not a closure.
    assert_eq!(codes(&rule("out = apply(1, 5);")), ["E0530"]);
    assert_eq!(codes(&rule("out = apply(1, apply);")), ["E0530"]);
    // The function calls its closure the wrong way.
    let src = format!(
        "{PRELUDE}fn bad(f: fn(Number) -> Number) -> Number {{ f(1, 2) }}\n\
         rule \"R\" {{ out = bad(|x| x); }}"
    );
    assert_eq!(codes(&src), ["E0530"]);
    let src = format!(
        "{PRELUDE}fn bad(f: fn(Number) -> Number) -> Number {{ f(true) }}\n\
         rule \"R\" {{ out = bad(|x| x); }}"
    );
    assert_eq!(codes(&src), ["E0530"]);
    // Passed on to a function that wants another shape.
    let src = format!(
        "{PRELUDE}fn fwd(f: fn(Number) -> Number) -> Number {{ pair(1, f) }}\n\
         rule \"R\" {{ out = fwd(|x| x); }}"
    );
    assert_eq!(codes(&src), ["E0530"]);
}

#[test]
fn a_closure_parameter_as_a_value_is_e0531() {
    for body in [
        "let g = f; f(1)",
        "f + 1",
        "f",
        "if f == f { 1 } else { 0 }",
    ] {
        let src = format!(
            "{PRELUDE}fn bad(f: fn(Number) -> Number) -> Number {{ {body} }}\n\
             rule \"R\" {{ out = bad(|x| x); }}"
        );
        assert!(codes(&src).contains(&"E0531"), "{body}: {:?}", codes(&src));
    }
}

#[test]
fn a_closure_that_is_stored_is_e0532() {
    assert_eq!(codes(&rule("let f = |x| x;")), ["E0532"]);
    assert_eq!(codes(&rule("let f = [|x| x];")), ["E0532"]);
    assert_eq!(codes(&rule("let f: fn(Number) -> Number = 1;")), ["E0532"]);
    let src = format!("{PRELUDE}global g: fn(Number) -> Number = 0;");
    assert_eq!(codes(&src), ["E0532"]);
    let src = "struct S { f: fn(Number) -> Number }\nglobal s: Number = 0;";
    assert!(codes(src).contains(&"E0532"));
    let src = format!("{PRELUDE}fn make() -> fn(Number) -> Number {{ 0 }}");
    assert!(codes(&src).contains(&"E0532"));
}

#[test]
fn a_closure_cannot_change_what_it_captures() {
    let src = "struct C { n: Number }\n\
        impl C { fn add(&mut self, k: Number) -> Number { self.n += k; self.n } }\n\
        fn apply(x: Number, f: fn(Number) -> Number) -> Number { f(x) }\n\
        global out: Number = 0;\n\
        rule \"R\" { let c = C { n: 0 }; out = apply(1, |x| c.add(x)); }";
    assert_eq!(codes(src), ["E0533"]);
    // A global struct is not a captured local, and a function the closure
    // calls may change its own locals.
    let src = "struct C { n: Number }\n\
        impl C { fn add(&mut self, k: Number) -> Number { self.n += k; self.n } }\n\
        fn apply(x: Number, f: fn(Number) -> Number) -> Number { f(x) }\n\
        fn bump(k: Number) -> Number { let c = C { n: 0 }; c.add(k) }\n\
        global g: C = C { n: 0 };\n\
        global out: Number = 0;\n\
        rule \"R\" { out = apply(1, |x| g.add(x)); out = apply(1, |x| bump(x)); }";
    assert!(codes(src).is_empty(), "{:?}", codes(src));
}

#[test]
fn a_closure_function_that_cannot_inline_is_e0534() {
    let src = "#[subroutine]\nfn s(f: fn(Number) -> Number) -> Number { f(1) }\n\
        global out: Number = 0;\nrule \"R\" { out = s(|x| x); }";
    assert_eq!(codes(src), ["E0534"]);
    let src = "fn r(f: fn(Number) -> Number, n: Number) -> Number { if n > 0 { r(f, n - 1) } else { f(n) } }\n\
        global out: Number = 0;\nrule \"R\" { out = r(|x| x, 3); }";
    assert_eq!(codes(src), ["E0534"]);
    // A method too.
    let src = "struct S { n: Number }\nimpl S {\n    #[subroutine]\n    fn m(&self, f: fn(Number) -> Number) -> Number { f(1) }\n}\n";
    assert!(codes(src).contains(&"E0534"), "{:?}", codes(src));
}

#[test]
fn a_missing_closure_argument_is_e0450() {
    assert_eq!(codes(&rule("out = apply(1);")), ["E0450"]);
}

#[test]
fn the_element_of_a_closure_is_not_passed_into_a_closure_of_its_own() {
    let src = rule("flag = any_by(xs, |a| xs.any(|b| b > a));").replace(
        "rule \"R\"",
        "fn any_by(arr: [Number], f: fn(Number) -> Bool) -> Bool { arr.any(|e| f(e)) }\nrule \"R\"",
    );
    assert_eq!(codes(&src), ["E0406"]);
}

/// A closure is substituted, so the call compiles to exactly the code that
/// writes the closure's body where the function uses it.
#[test]
fn a_closure_call_compiles_like_the_code_written_out() {
    let pairs = [
        (
            "out = count_where(xs, |s| s > limit);",
            "out = xs.filter(|s| s > limit).len();",
        ),
        ("out = apply(3, |v| v * 2 + limit);", "out = 3 * 2 + limit;"),
        (
            "let k = 5; out = apply(k, |v| v + limit) + apply(2, |v| v * k);",
            "let k = 5; out = (k + limit) + (2 * k);",
        ),
        ("out = pair(limit, |a, b| a * b);", "out = limit * limit;"),
    ];
    for (closure, by_hand) in pairs {
        assert_eq!(output(&rule(closure)), output(&rule(by_hand)), "{closure}");
    }
}

/// What the closure reads is the caller's, whatever the function names its
/// own variables.
#[test]
fn names_do_not_meet() {
    let src = format!(
        "{PRELUDE}fn total(arr: [Number], key: fn(Number) -> Number) -> Number {{\n\
         let acc = 0; let i = 100; for x in arr {{ acc += key(x); }} acc + i }}\n\
         rule \"R\" {{ let i = 2; let acc = 3; out = total(xs, |x| x * i + acc); }}"
    );
    let a = output(&src);
    // The renamed closure and variables give the same program.
    let b = output(
        &src.replace("let i = 2", "let k = 2")
            .replace("x * i", "x * k"),
    );
    assert_eq!(a, b);
}

#[test]
fn the_type_syntax_is_kept_by_the_formatter() {
    let src = "fn f(a: [Number], p: fn(Number) -> Bool, q: fn(Number, Number) -> Number, r: fn(Player)) {\n    r(a[0]);\n}\n";
    let once = format(src).expect("formats");
    assert!(once.contains("p: fn(Number) -> Bool"), "{once}");
    assert!(once.contains("q: fn(Number, Number) -> Number"), "{once}");
    assert!(once.contains("r: fn(Player)"), "{once}");
    assert_eq!(format(&once).unwrap(), once);
}

/// `std::array` is the same functions as written here.
#[test]
fn std_array_compiles_like_the_functions_written_out() {
    let std = "use std::array::{count_where, any_where, all_where, sum_by};\n\
        global xs: [Number] = [1, 5, 9];\nglobal limit: Number = 4;\nglobal out: Number = 0;\n\
        rule \"R\" { out = count_where(xs, |s| s > limit); out += sum_by(xs, |s| s * 2);\n\
        if any_where(xs, |s| s == 5) && all_where(xs, |s| s > 0) { out += 1; } }";
    let own = "global xs: [Number] = [1, 5, 9];\nglobal limit: Number = 4;\nglobal out: Number = 0;\n\
        fn count_where(arr, pred: fn(Any) -> Bool) -> Number { arr.filter(pred).len() }\n\
        fn any_where(arr, pred: fn(Any) -> Bool) -> Bool { arr.any(pred) }\n\
        fn all_where(arr, pred: fn(Any) -> Bool) -> Bool { arr.all(pred) }\n\
        fn sum_by(arr, key: fn(Any) -> Number) -> Number {\n\
            let total = 0;\n    for x in arr { total += key(x); }\n    total\n}\n\
        rule \"R\" { out = count_where(xs, |s| s > limit); out += sum_by(xs, |s| s * 2);\n\
        if any_where(xs, |s| s == 5) && all_where(xs, |s| s > 0) { out += 1; } }";
    assert_eq!(output(std), output(own));
}

#[test]
fn a_closure_literal_sees_the_self_of_the_code_that_wrote_it() {
    let src = "struct A { n: Number }\nstruct B { k: Number }\n\
        impl A {\n    fn make(k: Number) -> Self { A { n: k } }\n    fn above(&self, b: B) -> Number { b.count(|x| Self::make(x).n > self.n) }\n}\n\
        impl B {\n    fn count(&self, f: fn(Number) -> Bool) -> Number { if f(self.k) { 1 } else { 0 } }\n}\n\
        global out: Number = 0;\n\
        rule \"R\" { let a = A { n: 1 }; out = a.above(B { k: 3 }); }";
    assert!(codes(src).is_empty(), "{:?}", codes(src));
}

#[test]
fn a_closure_body_may_be_written_in_braces() {
    let a = output(&rule("out = count_where(xs, |s| { s > limit });"));
    let b = output(&rule("out = count_where(xs, |s| s > limit);"));
    assert_eq!(a, b);
}

const EACH: &str = "global out: Number = 0;\nglobal gl: [Number] = [];\n\
    struct Z { r: Number }\n\
    impl Z { fn grow(&mut self, k: Number) { self.r += k; } }\n\
    fn each(arr: [Number], f: fn(Number)) { for x in arr { f(x); } }\n";

/// A closure reads what it captures and writes none of it: not through
/// `&mut self`, nor `push`, `remove` and `remove_at`, nor a path.
#[test]
fn no_write_reaches_a_captured_local() {
    for body in [
        "let acc: [Number] = []; each([1], |x| acc.push(x)); out = acc.len();",
        "let acc: [Number] = [1]; each([1], |x| acc.remove(x)); out = acc.len();",
        "let acc: [Number] = [1]; each([1], |x| acc.remove_at(x)); out = acc.len();",
        "let zs = [Z { r: 1 }]; each([1], |x| zs.push(Z { r: x })); out = zs.len();",
        "let zs = [Z { r: 1 }]; each([1], |x| zs.remove_at(0)); out = zs.len();",
        "let z = Z { r: 1 }; each([1], |x| z.grow(x)); out = z.r;",
        "let zs = [Z { r: 1 }]; each([1], |x| zs[0].grow(x)); out = zs[0].r;",
    ] {
        let src = format!("{EACH}rule \"R\" {{ {body} }}");
        assert_eq!(codes(&src), ["E0533"], "{body}");
    }
    // A global, and a local of a function the closure calls, may change.
    for body in [
        "each([1], |x| gl.push(x)); out = gl.len();",
        "let zs = [Z { r: 1 }]; each([1], |x| bump(x)); out = zs.len();",
    ] {
        let src = format!(
            "{EACH}fn bump(k: Number) {{ let a: [Number] = []; a.push(k); let z = Z {{ r: 0 }}; z.grow(k); }}\n\
             rule \"R\" {{ {body} }}"
        );
        assert!(codes(&src).is_empty(), "{body}: {:?}", codes(&src));
    }
}

/// A body is lowered at every call of its closure, so closures that call
/// closures multiply; one call stops at 256 bodies.
#[test]
fn closures_that_multiply_stop_at_a_cap() {
    let mut src = String::from("global out: Number = 0;\n");
    src.push_str("fn l0(x: Number, f: fn(Number) -> Number) -> Number { f(x) + f(x) }\n");
    for k in 1..=9 {
        src.push_str(&format!(
            "fn l{k}(x: Number, f: fn(Number) -> Number) -> Number {{ l{}(x, |v| f(v) + f(v)) }}\n",
            k - 1
        ));
    }
    let deep = |n: usize| format!("{src}rule \"R\" {{ out = l{n}(1, |v| v); }}");
    assert!(codes(&deep(5)).is_empty(), "{:?}", codes(&deep(5)));
    assert_eq!(codes(&deep(9)), ["E0534"]);
}

/// A random argument is drawn once, where the closure is called, even
/// when its one read is in an array closure that runs per element.
#[test]
fn a_random_argument_is_drawn_once() {
    let src = rule("out = apply(random_integer(0, 9), |x| xs.filter(|e| e > x).len());");
    let text = output(&src);
    assert_eq!(text.matches("Random Integer").count(), 1, "{text}");
    // Where nothing can hold a temporary, it is refused.
    let src = rule(
        "if xs.any(|e| apply(random_integer(0, 9), |x| xs.filter(|f| f > x).len() + x) > e) { out = 1; }",
    );
    assert!(!codes(&src).is_empty());
}

#[test]
fn a_closure_typed_field_is_e0532_only() {
    let src = "struct S { f: fn(Number) -> Number }\nglobal s: Number = 0;";
    assert_eq!(codes(src), ["E0532"], "{:?}", codes(src));
}

#[test]
fn a_braced_closure_body_is_the_whole_body() {
    // Rust reads `|x| { x } + 1` as `{ x } + 1`; here the braces end the
    // body, so what follows is refused, with help, not read otherwise.
    assert_eq!(codes(&rule("out = apply(1, |x| { x } + 1);")), ["E0109"]);
    assert!(codes(&rule("out = apply(1, |x| { x + 1 });")).is_empty());
}

/// KNOWN BAD until `p2/tail-if-effects` lands: a function whose tail is
/// `if c { p(1) } else { 0 }` runs the statements of `p(1)` when `c` is
/// false. Run with `--ignored` to see it; un-ignore after that merge.
#[test]
#[ignore = "waits for p2/tail-if-effects"]
fn a_tail_if_runs_the_closure_only_when_taken() {
    let src = "global calls: Number = 0;\nglobal never: Bool = false;\nglobal bad: Number = 0;\n\
        fn bump(v: Number) -> Number { calls += 1; v + 1 }\n\
        fn pick(c: Bool, p: fn(Number) -> Number) -> Number { if c { p(1) } else { 0 } }\n\
        rule \"R\" { wait(0.1); let r = pick(never, |v| bump(v)); \
        if calls != 0 || r != 0 { bad = 1; } wait(0.1);\n\
        if bad == 0 { small_message(all_players(), \"DONE ok\"); } else { small_message(all_players(), \"FAIL\"); } }";
    let text = output(src);
    let mut d = overrust_syntax::Diagnostics::new();
    let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
    let out = overrust_workshop::sim::simulate(&p, &overrust_workshop::sim::Config::default());
    let said: Vec<String> = out
        .effects
        .iter()
        .filter(|e| overrust_catalog::catalog().action(e.action).ident == "small_message")
        .map(|e| e.args.get(1).map(|a| a.to_string()).unwrap_or_default())
        .collect();
    assert!(said.iter().any(|m| m == "DONE ok"), "{said:?}");
}

/// A closure given to a `&mut self` method may not read the receiver's
/// root, which the method changes before it runs the closure.
#[test]
fn a_closure_may_not_read_what_the_method_it_is_given_to_changes() {
    let base = "struct C { n: Number }\n\
        impl C { fn run(&mut self, f: fn(Number) -> Number) -> Number { self.n += 1; f(0) } }\n\
        global out: Number = 0;\n";
    let bad = format!("{base}rule \"R\" {{ let c = C {{ n: 5 }}; out = c.run(|x| x + c.n); }}");
    assert_eq!(codes(&bad), ["E0533"]);
    let ok = format!(
        "{base}rule \"R\" {{ let c = C {{ n: 5 }}; let k = c.n; out = c.run(|x| x + k); }}"
    );
    assert!(codes(&ok).is_empty(), "{:?}", codes(&ok));
}

const RUN: &str = "struct C { n: Number }\n\
    impl C { fn run(&mut self, f: fn(Number) -> Number) -> Number { self.n += 1; f(0) } }\n\
    global g: C = C { n: 5 };\nglobal out: Number = 0;\n";

/// What a name means is judged where the closure was written, not by its
/// spelling: a forwarded closure's `c` is its own caller's.
#[test]
fn the_receiver_check_compares_variables_not_names() {
    let src = format!(
        "{RUN}fn outer(f: fn(Number) -> Number) -> Number {{ let c = C {{ n: 1 }}; c.run(f) }}\n\
         rule \"R\" {{ let c = 7; out = outer(|x| x + c); }}"
    );
    assert!(codes(&src).is_empty(), "{:?}", codes(&src));
}

/// A global the method changes cannot be read by the closure, nor by a
/// function the closure calls.
#[test]
fn a_global_receiver_is_not_read_by_the_closure_or_what_it_calls() {
    let direct = format!("{RUN}rule \"R\" {{ out = g.run(|x| x + g.n); }}");
    assert_eq!(codes(&direct), ["E0533"]);
    let helper = format!(
        "{RUN}fn peek(x: Number) -> Number {{ x + g.n }}\n\
         fn deeper(x: Number) -> Number {{ peek(x) }}\n\
         rule \"R\" {{ out = g.run(|x| deeper(x)); }}"
    );
    assert_eq!(codes(&helper), ["E0533"]);
    let fine = format!(
        "{RUN}fn other(x: Number) -> Number {{ x + 1 }}\n\
         rule \"R\" {{ out = g.run(|x| other(x)); }}"
    );
    assert!(codes(&fine).is_empty(), "{:?}", codes(&fine));
}

/// A struct that stands on a global's places (`&mut self` of a global,
/// in an inlined method) may be changed by a closure; one rooted in a
/// local may not. A player variable's field is not a captured local of the
/// same name.
#[test]
fn only_locals_are_captured() {
    let src = "struct Z { r: Number }\n\
        impl Z {\n    fn grow(&mut self, k: Number) { self.r += k; }\n    fn grow_all(&mut self, arr: [Number]) { each(arr, |x| self.grow(x)); }\n}\n\
        fn each(arr: [Number], f: fn(Number)) { for x in arr { f(x); } }\n\
        global z: Z = Z { r: 0 };\nglobal out: Number = 0;\n\
        rule \"R\" { z.grow_all([1, 2]); out = z.r; }";
    assert!(codes(src).is_empty(), "{:?}", codes(src));
    let src = "player items: [Number];\nglobal out: Number = 0;\n\
        fn each(arr: [Number], f: fn(Number)) { for x in arr { f(x); } }\n\
        rule \"R\" on each_player(all, all) { let items = 1; let p = event_player(); each([1], |x| p.items.push(x)); out = items; }";
    assert!(codes(src).is_empty(), "{:?}", codes(src));
}

/// The budget of closure bodies is per call that takes a closure: a
/// helper that makes many such calls, each small, is not over it.
#[test]
fn the_expansion_budget_is_per_closure_call() {
    let mut body = String::new();
    for _ in 0..40 {
        body.push_str("out += twice(1, |v| v + 1 + twice(v, |w| w * 2));\n");
    }
    let src = format!(
        "global out: Number = 0;\n\
         fn twice(x: Number, f: fn(Number) -> Number) -> Number {{ f(x) + f(x) }}\n\
         fn helper() {{ {body} }}\n\
         rule \"R\" {{ helper(); }}"
    );
    assert!(codes(&src).is_empty(), "{:?}", codes(&src));
}

const RUN2: &str = "struct C { n: Number }\n\
    impl C {\n    fn run(&mut self, f: fn(Number) -> Number) -> Number { self.n += 1; f(0) }\n\
    fn outer(&mut self) -> Number { self.run(|x| x + self.n) }\n}\n\
    global g: C = C { n: 5 };\nplayer st: C = C { n: 5 };\nglobal out: Number = 0;\nglobal xs: [Number] = [1, 2];\n";

/// The receiver is compared with everything the closure reads, whatever
/// it stands on: `self` in an inlined method, a player variable's field
/// path, a function the closure calls.
#[test]
fn a_closure_does_not_read_the_receiver_on_any_place() {
    // `self` of a method of a global.
    let d1 = format!("{RUN2}rule \"R\" {{ out = g.outer(); }}");
    assert_eq!(codes(&d1), ["E0533"]);
    // A player variable read as a field path.
    let d2 = format!(
        "{RUN2}rule \"R\" on each_player(all, all) {{ let p = event_player(); out = p.st.run(|x| x + p.st.n); }}"
    );
    assert_eq!(codes(&d2), ["E0533"]);
    // A helper reading it through the event player.
    let d3 = format!(
        "{RUN2}fn peek(x: Number) -> Number {{ x + event_player().st.n }}\n\
         rule \"R\" on each_player(all, all) {{ let p = event_player(); out = p.st.run(|x| peek(x)); }}"
    );
    assert_eq!(codes(&d3), ["E0533"]);
    // A local struct, read through its name.
    let local = "struct C { n: Number }\n\
        impl C { fn run(&mut self, f: fn(Number) -> Number) -> Number { self.n += 1; f(0) } }\n\
        global out: Number = 0;\nrule \"R\" { let c = C { n: 1 }; out = c.run(|x| x + c.n); }";
    assert_eq!(codes(local), ["E0533"]);
    // What does not read it is fine: a value passed in, another variable, a
    // helper's own `let` named like the global, a lambda parameter named
    // like it.
    let fine = format!(
        "{RUN2}fn own(x: Number) -> Number {{ let g = 3; x + g }}\n\
         rule \"R\" {{ out = g.run(|x| x + out); out = g.run(|x| own(x)); \
         out = g.run(|x| x + xs.filter(|g| g > 1).len()); }}"
    );
    assert!(codes(&fine).is_empty(), "{:?}", codes(&fine));
    let arg = "struct C { n: Number }\n\
        impl C { fn run(&mut self, f: fn(Number) -> Number) -> Number { self.n += 1; f(self.n) } }\n\
        global out: Number = 0;\nrule \"R\" { let c = C { n: 1 }; out = c.run(|x| x * 2); }";
    assert!(codes(arg).is_empty(), "{:?}", codes(arg));
}

/// `arr.filter(p)` in a closure-taking function counts against the cap
/// as well.
#[test]
fn array_method_closures_count_against_the_cap() {
    let terms = vec!["a.filter(p).len()"; 100].join(" + ");
    let mut src = String::from("global a: [Number] = [1];\nglobal out: Number = 0;\n");
    src.push_str(&format!(
        "fn l0(p: fn(Number) -> Bool) -> Number {{ {terms} }}\n"
    ));
    src.push_str("fn l1(p: fn(Number) -> Bool) -> Number { l0(p) + l0(p) + l0(p) }\n");
    src.push_str("rule \"R\" { out = l1(|v| v > 0); }");
    assert_eq!(codes(&src), ["E0534"]);
}

/// Names in a refused closure are not reported as unused.
#[test]
fn a_refused_closure_leaves_no_unused_warning() {
    let src = format!("{EACH}rule \"R\" {{ let acc: [Number] = []; each([1], |x| acc.push(x)); }}");
    let (c, _) = compile_str("t.ovr", &src, Options::default());
    assert!(
        c.diags.list.iter().all(|d| d.code != "W0108"),
        "{:?}",
        c.diags.list
    );
}

#[test]
fn an_index_or_range_after_a_braced_body_is_e0109() {
    assert_eq!(codes(&rule("out = apply(1, |x| { x }[0]);")), ["E0109"]);
    assert_eq!(codes(&rule("out = apply(1, |x| { x } .. 3);")), ["E0109"]);
}

/// A subroutine's reads are not followed, so a guarded closure that calls
/// one is refused, directly, through another subroutine, or for a player
/// variable.
#[test]
fn a_guarded_closure_does_not_call_a_subroutine() {
    let head = "struct C { n: Number }\n\
        impl C { fn run(&mut self, f: fn(Number) -> Number) -> Number { self.n += 1; f(0) } }\n\
        global g: C = C { n: 5 };\nplayer st: C = C { n: 5 };\nglobal out: Number = 0;\n";
    let r1 = format!(
        "{head}#[subroutine]\nfn peek() -> Number {{ g.n }}\n\
         rule \"R\" {{ out = g.run(|x| x + peek()); }}"
    );
    assert_eq!(codes(&r1), ["E0533"]);
    let deep = format!(
        "{head}#[subroutine]\nfn peek() -> Number {{ g.n }}\n\
         #[subroutine]\nfn outer() -> Number {{ peek() }}\n\
         rule \"R\" {{ out = g.run(|x| x + outer()); }}"
    );
    assert_eq!(codes(&deep), ["E0533"]);
    let player = format!(
        "{head}#[subroutine(player)]\nfn mine() -> Number {{ event_player().st.n }}\n\
         rule \"R\" on each_player(all, all) {{ let p = event_player(); out = p.st.run(|x| x + mine()); }}"
    );
    assert_eq!(codes(&player), ["E0533"]);
    // A subroutine called before the method, and a closure given to a
    // method that does not change the receiver, are fine.
    let before = format!(
        "{head}#[subroutine]\nfn peek() -> Number {{ g.n }}\n\
         rule \"R\" {{ let k = peek(); out = g.run(|x| x + k); }}"
    );
    assert!(codes(&before).is_empty(), "{:?}", codes(&before));
}
