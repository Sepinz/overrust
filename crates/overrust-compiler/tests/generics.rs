//! Generics and traits (Phase II F): what each error says, that a generic
//! compiles to what the same code written with concrete types compiles
//! to, and that the formatter keeps the syntax. Behaviour in the simulator
//! is `tests/behaviour/generics.ovr`.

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

const PRELUDE: &str = "global out: Number = 0;\nglobal flag: Bool = false;\nglobal v: Vector = vector(0, 0, 0);\n\
fn largest<T>(a: T, b: T) -> T { if a > b { a } else { b } }\n\
fn pick<T>(c: Bool, a: T, b: T) -> T { if c { a } else { b } }\n\
fn zero<T>() -> T { 0 as T }\n";

fn rule(body: &str) -> String {
    format!("{PRELUDE}rule \"R\" {{\n{body}\n}}\n")
}

#[test]
fn a_generic_function_compiles_like_the_concrete_one() {
    let generic = rule("out = largest(out, 4); v = pick(flag, v, vector(1, 2, 3));");
    let concrete = "global out: Number = 0;\nglobal flag: Bool = false;\nglobal v: Vector = vector(0, 0, 0);\n\
        fn largest(a: Number, b: Number) -> Number { if a > b { a } else { b } }\n\
        fn pick(c: Bool, a: Vector, b: Vector) -> Vector { if c { a } else { b } }\n\
        rule \"R\" {\nout = largest(out, 4); v = pick(flag, v, vector(1, 2, 3));\n}\n";
    assert_eq!(output(&generic), output(concrete));
}

#[test]
fn type_arguments_may_be_written_or_inferred() {
    let inferred = rule("out = largest(out, 4);");
    let written = rule("out = largest::<Number>(out, 4);");
    assert_eq!(output(&inferred), output(&written));
}

#[test]
fn the_wrong_number_of_type_arguments_is_e0538() {
    assert_eq!(
        codes(&rule("out = largest::<Number, Bool>(1, 2);")),
        ["E0538"]
    );
    let src = format!(
        "{PRELUDE}fn plain(x: Number) -> Number {{ x }}\nrule \"R\" {{ out = plain::<Number>(1); }}"
    );
    assert_eq!(codes(&src), ["E0538"]);
}

#[test]
fn a_type_nothing_gives_is_e0540() {
    assert_eq!(codes(&rule("let z = zero();")), ["E0540"]);
    assert!(codes(&rule("out = zero::<Number>();")).is_empty());
}

#[test]
fn arguments_of_two_types_for_one_parameter_are_a_mismatch() {
    assert_eq!(codes(&rule("out = largest(1, true);")), ["E0313"]);
}

#[test]
fn a_generic_subroutine_is_e0544() {
    let src = "#[subroutine] fn shared<T>(x: T) -> T { x }\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0544"]);
}

#[test]
fn a_closure_type_may_not_name_a_type_parameter() {
    let src = "fn takes<T>(f: fn(T) -> Bool) -> Bool { true }\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0544"]);
}

#[test]
fn dyn_and_impl_trait_arguments_are_refused() {
    let src = "trait Scored { fn score(self) -> Number; }\nfn f(x: dyn Scored) -> Number { 0 }\nrule \"R\" { wait(1); }";
    assert!(codes(src).contains(&"E0545"), "{:?}", codes(src));
    let src = "trait Scored { fn score(self) -> Number; }\nfn f(x: impl Scored) -> Number { 0 }\nrule \"R\" { wait(1); }";
    assert!(codes(src).contains(&"E0546"), "{:?}", codes(src));
}

#[test]
fn the_formatter_keeps_generics() {
    let src = "fn largest<T: Scored + Other, U>(a: T, b: T) -> T {\n    if a > b {\n        a\n    } else {\n        b\n    }\n}\n\nrule \"R\" {\n    out = largest::<Number>(1, 2);\n    let p: Pool<Number> = Pool::<Number>::new();\n}\n";
    let formatted = format(src).expect("formats");
    assert_eq!(formatted, src);
}

const TRAITS: &str = "global out: Number = 0;\nstruct Zone { radius: Number }\n\
trait Scored { fn score(self) -> Number; fn double(self) -> Number { self.score() * 2 } }\n\
impl Scored for Zone { fn score(self) -> Number { self.radius } }\n\
impl Scored for Number { fn score(self) -> Number { self } }\n\
fn best<T: Scored>(a: T, b: T) -> T { if a.score() > b.score() { a } else { b } }\n";

#[test]
fn a_trait_method_is_the_method_of_the_type_it_is_called_on() {
    let generic = format!(
        "{TRAITS}rule \"R\" {{ let z = Zone {{ radius: 3 }}; out = best(z, z).double() + best(out, 4).double(); }}"
    );
    let direct = "global out: Number = 0;\nstruct Zone { radius: Number }\n\
        impl Zone { fn score(self) -> Number { self.radius } fn double(self) -> Number { self.score() * 2 } }\n\
        fn best(a: Zone, b: Zone) -> Zone { if a.score() > b.score() { a } else { b } }\n\
        fn bestn(a: Number, b: Number) -> Number { if a > b { a } else { b } }\n\
        rule \"R\" { let z = Zone { radius: 3 }; out = best(z, z).double() + bestn(out, 4) * 2; }";
    assert_eq!(output(&generic), output(direct));
}

#[test]
fn an_unmet_bound_is_e0541() {
    let src = format!("{TRAITS}rule \"R\" {{ out = best(true, false).len(); }}");
    // The instantiation with `Bool` is lowered too, and its receivers are
    // checked: `a.score()` finds no `Scored` method on a `Bool`.
    let c = codes(&src);
    assert_eq!(c[0], "E0541");
    assert!(c[1..].iter().all(|c| *c == "E0451"), "{c:?}");
}

#[test]
fn an_unknown_trait_is_e0542() {
    let src = "fn f<T: Missing>(a: T) -> T { a }\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0542"]);
    let src = "struct Z { r: Number }\nimpl Missing for Z { }\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0542"]);
}

#[test]
fn an_impl_must_fit_its_trait_e0543() {
    // A required method left out.
    let src = "trait T { fn a(self) -> Number; }\nimpl T for Number { }\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0543"]);
    // A method the trait does not have.
    let src = "trait T { fn a(self) -> Number; }\nimpl T for Number { fn a(self) -> Number { 1 } fn b(self) -> Number { 2 } }\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0543"]);
    // Another shape.
    let src = "trait T { fn a(self) -> Number; }\nimpl T for Number { fn a(self, k: Number) -> Number { k } }\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0543"]);
    // Twice.
    let src = "trait T { fn a(self) -> Number { 1 } }\nimpl T for Number { }\nimpl T for Number { }\nrule \"R\" { wait(1); }";
    assert!(codes(src).contains(&"E0543"));
}

#[test]
fn a_provided_method_needs_no_body_in_the_impl() {
    let src = "trait T { fn a(self) -> Number { 4 } }\nimpl T for Number { }\nglobal out: Number = 0;\nrule \"R\" { out = out.a(); }";
    assert!(codes(src).is_empty());
}

#[test]
fn what_an_impl_of_a_built_in_type_may_not_be() {
    for body in [
        "fn push(self) -> Number { 0 }",
        "fn bump(&mut self) { }",
        "#[subroutine] fn sub(self) -> Number { 0 }",
    ] {
        let src = format!("impl Number {{ {body} }}\nrule \"R\" {{ wait(1); }}");
        assert_eq!(codes(&src), ["E0544"], "{body}");
    }
    assert_eq!(codes("impl Any { }\nrule \"R\" { wait(1); }"), ["E0544"]);
}

#[test]
fn a_method_of_a_built_in_type_is_found_by_the_value_or_the_path() {
    let src = "impl Number { fn sq(self) -> Number { self * self } }\nglobal out: Number = 3;\nrule \"R\" { out = out.sq(); }";
    let path = "impl Number { fn sq(self) -> Number { self * self } }\nglobal out: Number = 3;\nrule \"R\" { out = Number::sq(out); }";
    assert_eq!(output(src), output(path));
    let missing = "impl Number { fn sq(self) -> Number { self * self } }\nglobal out: Number = 3;\nrule \"R\" { out = out.cube(); }";
    assert!(codes(missing).contains(&"E0444"));
}

const POOL: &str = "global out: Number = 0;\n\
struct Pool<T> { items: [T], cap: Number }\n\
impl<T> Pool<T> {\n\
    fn new(cap: Number) -> Self { Pool { items: [], cap } }\n\
    fn full(&self) -> Bool { self.items.len() >= self.cap }\n\
    fn add(&mut self, x: T) { if !self.full() { self.items.push(x); } }\n\
}\n";

#[test]
fn a_generic_struct_compiles_like_the_struct_written_out() {
    let generic = format!(
        "{POOL}global ps: Pool<Number> = Pool::<Number>::new(2);\nrule \"R\" {{ ps.add(out); out = ps.items.len(); }}"
    );
    let concrete = "global out: Number = 0;\n\
struct PoolN { items: [Number], cap: Number }\n\
impl PoolN {\n\
    fn new(cap: Number) -> Self { PoolN { items: [], cap } }\n\
    fn full(&self) -> Bool { self.items.len() >= self.cap }\n\
    fn add(&mut self, x: Number) { if !self.full() { self.items.push(x); } }\n\
}\n\
global ps: PoolN = PoolN::new(2);\nrule \"R\" { ps.add(out); out = ps.items.len(); }";
    // The variables are named after the global, so the programs agree.
    assert_eq!(output(&generic), output(concrete));
}

#[test]
fn instances_of_different_types_are_different_structs() {
    let src = format!(
        "{POOL}global a: Pool<Number> = Pool::<Number>::new(1);\nglobal b: Pool<Vector> = Pool::<Vector>::new(1);\n\
         rule \"R\" {{ a.add(1); b.add(vector(1, 2, 3)); b.add(1); }}"
    );
    assert!(codes(&src).contains(&"E0313"), "{:?}", codes(&src));
}

#[test]
fn the_type_arguments_of_a_struct_are_counted_e0539() {
    for ty in ["Pool", "Pool<Number, Bool>"] {
        let src = format!("{POOL}global p: {ty};\nrule \"R\" {{ wait(1); }}");
        assert_eq!(codes(&src), ["E0539"], "{ty}");
    }
    let src = "struct S { x: Number }\nglobal p: S<Number>;\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0539"]);
    // An impl names the struct's parameters once each.
    for head in ["impl Pool { }", "impl Pool<Number> { }"] {
        let src = format!("{POOL}{head}\nrule \"R\" {{ wait(1); }}");
        assert_eq!(codes(&src), ["E0539"], "{head}");
    }
}

#[test]
fn the_types_of_a_struct_nothing_gives_are_e0540() {
    let src = format!("{POOL}rule \"R\" {{ let p = Pool::new(3); }}");
    assert_eq!(codes(&src), ["E0540"]);
    let src = format!("{POOL}rule \"R\" {{ let p = Pool {{ items: [], cap: 1 }}; }}");
    assert_eq!(codes(&src), ["E0540"]);
    // A type on the let, or the types written, give them.
    let src = format!(
        "{POOL}rule \"R\" {{ let p: Pool<Number> = Pool::new(3); let q = Pool::<Bool>::new(1); out = p.cap; }}"
    );
    assert!(codes(&src).is_empty(), "{:?}", codes(&src));
}

#[test]
fn a_bound_on_a_struct_is_checked_where_it_is_named() {
    let src = "trait Scored { fn score(self) -> Number; }\nimpl Scored for Number { fn score(self) -> Number { self } }\n\
        struct Box1<T: Scored> { v: T }\nglobal a: Box1<Number>;\nglobal b: Box1<Bool>;\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0541"]);
}

#[test]
fn a_generic_struct_method_cannot_be_a_subroutine() {
    let src = "struct W<T> { v: T }\nimpl<T> W<T> { #[subroutine] fn f(self) -> Number { 0 } }\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0544"]);
}

#[test]
fn a_type_parameter_may_come_from_the_type_the_result_is_expected_to_have() {
    assert!(codes(&rule("out = zero();")).is_empty());
    assert_eq!(codes(&rule("let z = zero();")), ["E0540"]);
}

// ---- the adversarial review

fn diags_text(src: &str) -> String {
    let (c, sm) = compile_str("t.ovr", src, Options::default());
    c.diags
        .list
        .iter()
        .map(|d| {
            overrust_syntax::diag::render(d, &sm, overrust_syntax::diag::RenderOptions::default())
        })
        .collect()
}

#[test]
fn an_any_argument_cannot_pick_an_impl_for_a_bound() {
    let src = "global out: Number = 0;\nglobal raw: Any = 7;\nglobal arr: [Any] = [7];\n\
        trait Measured { fn magnitude(self) -> Number; }\n\
        impl Measured for Number { fn magnitude(self) -> Number { self * 10 } }\n\
        fn size<T: Measured>(x: T) -> Number { x.magnitude() }\n\
        rule \"R\" { out = size(raw); out = size(arr[0]); }";
    assert_eq!(codes(src), ["E0540", "E0540"]);
    // Without a bound an Any receiver is as before: the catalog's function.
    let src = "global out: Number = 0;\nglobal raw: Any = 7;\n\
        impl Number { fn magnitude(self) -> Number { self * 10 } }\n\
        rule \"R\" { out = raw.magnitude(); }";
    assert!(codes(src).is_empty());
}

#[test]
fn a_method_two_traits_or_an_impl_provide_twice_is_e0303_in_any_order() {
    let tr = "trait A { fn f(self) -> Number { 1 } }\ntrait B { fn f(self) -> Number { 2 } }\n";
    for impls in [
        "impl A for Number {}\nimpl B for Number {}\n",
        "impl B for Number {}\nimpl A for Number {}\n",
    ] {
        let src = format!("{tr}{impls}rule \"R\" {{ wait(1); }}");
        assert_eq!(codes(&src), ["E0303"], "{impls}");
        assert!(diags_text(&src).contains("provided by `impl"), "{impls}");
    }
    // Inherent against provided, both ways.
    let a = "trait A { fn f(self) -> Number { 1 } }\n";
    for impls in [
        "impl Number { fn f(self) -> Number { 2 } }\nimpl A for Number {}\n",
        "impl A for Number {}\nimpl Number { fn f(self) -> Number { 2 } }\n",
    ] {
        let src = format!("{a}{impls}rule \"R\" {{ wait(1); }}");
        assert_eq!(codes(&src), ["E0303"], "{impls}");
    }
    // Written against provided: one error, not also a missing method.
    let src = "trait A { fn f(self) -> Number { 1 } }\ntrait B { fn f(self) -> Number; }\n\
        impl A for Number {}\nimpl B for Number { fn f(self) -> Number { 2 } }\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0303"]);
    let src = "trait A { fn f(self) -> Number { 1 } }\ntrait B { fn f(self) -> Number; }\n\
        impl B for Number { fn f(self) -> Number { 2 } }\nimpl A for Number {}\nrule \"R\" { wait(1); }";
    assert_eq!(codes(src), ["E0303"]);
}

#[test]
fn an_instantiation_that_never_ends_is_e0334_and_terminates() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let src =
            "struct L<T> { a: Number, b: L<L<T>> }\nglobal g: L<Number>;\nrule \"R\" { wait(1); }";
        let _ = tx.send(codes(src));
    });
    let got = rx
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("the compile ended");
    assert_eq!(got, ["E0334"]);
}

#[test]
fn a_struct_literal_in_a_generic_impl_takes_its_types_from_its_fields() {
    let src = "struct Pair<A, B> { a: A, b: B }\n\
        impl<A, B> Pair<A, B> { fn swap(self) -> Pair<B, A> { let s = Pair { a: self.b, b: self.a }; s } }\n\
        global p: Pair<Number, Vector>;\nglobal q: Pair<Vector, Number>;\nrule \"R\" { q = p.swap(); }";
    assert!(codes(src).is_empty(), "{:?}", codes(src));
}

#[test]
fn a_computed_argument_gives_a_generic_function_its_type() {
    let src = "global out: Number = 0;\nglobal n: Number = 3;\nstruct Pair<T> { a: T, b: T }\n\
        fn wrap<T>(x: T) -> Pair<T> { Pair { a: x, b: x } }\nrule \"R\" { let p = wrap(n + 1); out = p.a; }";
    assert!(codes(src).is_empty(), "{:?}", codes(src));
    // When it cannot be told, the error says to annotate the let.
    let src = "global out: Number = 0;\nstruct Pair<T> { a: T, b: T }\n\
        fn wrap<T>(x: T) -> Pair<T> { Pair { a: x, b: x } }\nrule \"R\" { let p = wrap(position_of(event_player())); out = p.a.x; }";
    let text = diags_text(src);
    assert!(
        text.contains("E0333") && text.contains("annotate the `let`"),
        "{text}"
    );
}

#[test]
fn a_method_type_parameter_may_not_hide_the_impls() {
    let src = "struct Pool<T> { a: T }\nimpl<T> Pool<T> { fn f<T>(self, x: T) -> T { x } }\n\
        global p: Pool<Number>;\nglobal o: Vector = vector(0, 0, 0);\nrule \"R\" { o = p.f(vector(1, 2, 3)); }";
    assert_eq!(codes(src), ["E0544"]);
}

#[test]
fn type_arguments_are_not_dropped_or_mislabelled() {
    assert_eq!(
        codes("global o: Number = 0;\nrule \"R\" { o = abs::<Number>(o); }"),
        ["E0538"]
    );
    assert_eq!(
        codes("global o: Number<Number> = 1;\nrule \"R\" { wait(1); }"),
        ["E0539"]
    );
    let src = "trait Scored { fn s(self) -> Number; }\nfn f(x: Scored) -> Number { 1 }\nglobal o: Number = 0;\nrule \"R\" { o = f(1); }";
    assert!(diags_text(src).contains("fn f<T: Scored>(x: T)"));
    let src =
        "fn f<T>(x: T) -> T { x }\nglobal o: Number = 0;\nrule \"R\" { o = o.f::<Number>(); }";
    assert_eq!(codes(src), ["E0547"]);
}

#[test]
fn a_default_that_calls_its_function_is_a_recursive_call() {
    let src =
        "fn f(x: Number = f()) -> Number { x }\nglobal o: Number = 0;\nrule \"R\" { o = f(); }";
    assert_eq!(codes(src), ["E0459"]);
    let src = "fn a(x = b()) -> Number { x }\nfn b<T>(y: T = a()) -> Number { y }\nglobal o: Number = 0;\nrule \"R\" { o = a(); }";
    assert!(codes(src).contains(&"E0459"), "{:?}", codes(src));
}

/// The first element says which instance the array is of; one of another is
/// refused, as an array of a type written out does. Values: tests/behaviour.
#[test]
fn an_array_literal_takes_its_instance_from_its_first_element() {
    let of = |ty: &str, second: &str| {
        format!(
            "struct Pair<T> {{ a: T, b: Number }}\nglobal o: Number = 0;\n\
             rule \"R\" {{ wait(1); let ls{ty} = [Pair {{ a: 1, b: 2 }}, {second}]; o = ls[0].a + ls[1].b; }}"
        )
    };
    let same = "Pair { a: 3, b: 4 }";
    assert_eq!(output(&of("", same)), output(&of(": [Pair<Number>]", same)));
    assert_eq!(codes(&of("", "Pair { a: \"x\", b: 4 }")), ["E0313"]);
    assert!(codes(&of("", "5")).contains(&"E0313"));
}

/// A field's value tells the type parameter also as a list literal, as a
/// generic literal of its own and as what a function returns: the same
/// program as with the type written.
#[test]
fn a_literals_type_comes_from_lists_and_literals_in_its_fields() {
    let of = |ty: &str, value: &str| {
        format!(
            "struct Bx<T> {{ v: T, w: Number }}\nstruct Wrap<T> {{ inner: Bx<T>, list: Array<T> }}\n\
             fn mk(n: Number) -> Bx<Number> {{ Bx {{ v: n, w: 2 }} }}\n\
             global o: Any = 0;\nrule \"R\" {{ wait(1); let x{ty} = {value}; o = x.{}; }}",
            if value.starts_with("Wrap") {
                "list"
            } else {
                "v == x.v"
            }
        )
    };
    for (ty, value) in [
        ("Bx<[Number]>", "Bx { v: [1, 2], w: 3 }"),
        ("Bx<[Number]>", "Bx { v: ([abs(o), 2]), w: 3 }"),
        ("Bx<Bx<Number>>", "Bx { v: Bx { v: 1, w: 2 }, w: 3 }"),
        (
            "Bx<Bx<Bx<String>>>",
            "Bx { v: Bx { v: Bx { v: \"s\", w: 1 }, w: 2 }, w: 3 }",
        ),
        ("Bx<Bx<Number>>", "Bx { v: mk(3), w: 5 }"),
        (
            "Wrap<Number>",
            "Wrap { inner: Bx { v: 1, w: 2 }, list: [8, 9] }",
        ),
    ] {
        assert_eq!(
            output(&of("", value)),
            output(&of(&format!(": {ty}"), value)),
            "{value}"
        );
    }
}

/// One message where the source leaves it open, none for the fields after.
#[test]
fn what_a_literal_leaves_open_is_said_once() {
    let of = |value: &str| {
        format!(
            "struct Bx<T> {{ v: T, w: Number }}\nstruct Wrap<T> {{ inner: Bx<T>, list: Array<T> }}\n\
             global o: Any = 0;\nrule \"R\" {{ let x = {value}; o = x.w; o = x.v; let ls = [{value}]; o = ls[0].w; }}"
        )
    };
    for value in ["[]", "[1, \"a\"]", "abs(1)", "Bx { v: [], w: 1 }"] {
        let got = codes(&of(&format!("Bx {{ v: {value}, w: 3 }}")));
        assert!(
            got.len() >= 2 && got.iter().all(|c| *c == "E0540"),
            "{value} {got:?}"
        );
    }
    let mixed = "struct Bx<T> { v: T, w: Number }\nstruct Wrap<T> { inner: Bx<T>, list: Array<T> }\n\
        global o: Any = 0;\nrule \"R\" { let x = Wrap { inner: Bx { v: \"z\", w: 2 }, list: [8, 9] }; o = x.list; }";
    assert_eq!(codes(mixed), ["E0313"]);
}

/// A list whose elements are of several types takes that of the first local,
/// parameter or function result, as in 1.0.0-rc.9.
#[test]
fn a_mixed_list_in_a_field_still_says_its_type() {
    let of = |ty: &str, list: &str| {
        format!(
            "struct Bx<T> {{ v: T, w: Number }}\nglobal a: Any = 3;\nglobal o: Any;\n\
             fn anyf() -> Any {{ a }}\nfn one() -> Number {{ 1 }}\n\
             fn go(p: Any) -> Number {{ let ln = 4; let lt = \"t\"; let la: Any = 5; \
             let q{ty} = Bx {{ v: {list}, w: 1 }}; o = q.v; q.w }}\n\
             rule \"R\" {{ wait(1); o = go(a); }}"
        )
    };
    for (list, ty) in [
        ("[ln, a]", "[Number]"),
        ("[a, ln]", "[Number]"),
        ("[anyf(), 1]", "[Any]"),
        ("[1, p]", "[Any]"),
        ("[la, ln]", "[Any]"),
    ] {
        assert_eq!(
            output(&of("", list)),
            output(&of(&format!(": Bx<{ty}>"), list)),
            "{list}"
        );
    }
    // The type is that of the first element, and one of another type does
    // not fit it, written or not.
    for (list, ty) in [
        ("[ln, \"a\"]", "[Number]"),
        ("[\"a\", ln]", "[Number]"),
        ("[lt, 1]", "[String]"),
        ("[one(), a, \"a\"]", "[Number]"),
    ] {
        for written in [String::new(), format!(": Bx<{ty}>")] {
            assert!(
                codes(&of(&written, list)).contains(&"E0313"),
                "{list}{written}"
            );
        }
    }
    assert_eq!(codes(&of("", "[1, \"a\"]")), ["E0540"]);
}

/// A list of literals or a generic literal in a field says the type only
/// where nothing else does: not over the `impl`'s instance, nor over another
/// field. As in 1.0.0-rc.9.
#[test]
fn a_list_of_literals_is_asked_last() {
    let in_impl = "struct Ls<T> { l: [T], w: Number }\n\
        impl<T> Ls<T> { fn two(&self) -> Ls<T> { let q = Ls { l: [2], w: 3 }; q } }\n\
        global a: Any = 3;\nglobal o: Any;\n\
        rule \"R\" { wait(1); let x: Ls<Any> = Ls { l: [a], w: 1 }; let y = x.two(); o = y.l; }";
    assert_eq!(codes(in_impl), [""; 0]);
    assert!(output(in_impl).contains("Array(2)"));
    let two = |ty: &str| {
        format!(
            "struct Vl<T> {{ v: T, l: [T], w: Number }}\nplayer pn: Number;\nglobal o: Any;\n\
             rule \"R\" {{ wait(1); let ln = 4; \
             let q{ty} = Vl {{ l: [host_player().pn, 1], v: ln, w: 3 }}; o = q.l; o = q.v; }}"
        )
    };
    assert_eq!(output(&two("")), output(&two(": Vl<Number>")));
}
