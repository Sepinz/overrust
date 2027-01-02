//! Enums with payloads, and the warning for a `match` statement that
//! leaves cases out (Phase II B3, second part).
//!
//! `tests/behaviour/payload_enums.ovr` runs the values in the simulator
//! in every mode; `tests/cases/payload_enums.err.ovr` is the refusals.
//! These tests pin what the text of the output says about the layout, and
//! that programs without payloads compile as before.

use overrust_compiler::{Options, compile_str};

fn compile(src: &str) -> (Option<String>, Vec<(&'static str, String)>) {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let diags = c
        .diags
        .list
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect();
    (c.output, diags)
}

fn ok(src: &str) -> String {
    let (out, diags) = compile(src);
    out.unwrap_or_else(|| panic!("failed: {diags:?}"))
}

fn codes(src: &str) -> Vec<&'static str> {
    compile(src).1.into_iter().map(|d| d.0).collect()
}

const STATE: &str = "enum State { Idle, Chasing { target: Player }, Cooldown(Number) }\n";

/// The Workshop variables the text declares, in order.
fn variables(out: &str) -> Vec<String> {
    out.lines()
        .take_while(|l| !l.starts_with("rule"))
        .filter_map(|l| l.trim().split_once(": ").map(|(_, n)| n.to_string()))
        .collect()
}

// ---------------------------------------------------------------- layout

#[test]
fn a_variable_is_a_tag_and_shared_slots() {
    let out = ok(&format!(
        "{STATE}global state: State;\nplayer mood: State;\nrule \"r\" {{ state = State::Idle; }}"
    ));
    // One slot for the player and one for the number: not one per field.
    assert_eq!(
        variables(&out),
        [
            "state_tag",
            "state_s0",
            "state_s1",
            "mood_tag",
            "mood_s0",
            "mood_s1"
        ]
    );
}

#[test]
fn fields_of_one_type_share_slots_across_variants() {
    let src = "enum Shape { Dot, Circle(Number), Rect { w: Number, h: Number }, Pair(Number, Number), Named { label: String } }
        global shape: Shape;
        rule \"r\" { shape = Shape::Dot; }";
    // Two number slots (the most any variant needs) and one string slot.
    assert_eq!(
        variables(&ok(src)),
        ["shape_tag", "shape_s0", "shape_s1", "shape_s2"]
    );
}

#[test]
fn assigning_a_variant_writes_its_tag_and_its_fields_only() {
    let out = ok(&format!(
        "{STATE}global state: State;
        rule \"r\" {{ state = State::Cooldown(5); state = State::Idle; }}"
    ));
    assert!(out.contains("Global.state_tag = 2;"), "{out}");
    assert!(out.contains("Global.state_s1 = 5;"), "{out}");
    assert!(out.contains("Global.state_tag = 0;"), "{out}");
    // `Idle` writes nothing else: the player slot is never written.
    assert!(!out.contains("Global.state_s0 ="), "{out}");
    assert_eq!(out.matches("Global.state_").count(), 3, "{out}");
}

#[test]
fn a_match_tests_the_tag_and_reads_its_variants_slots() {
    let out = ok(&format!(
        "{STATE}global state: State;
        global n: Number;
        rule \"r\" {{
            match state {{
                State::Idle => n = 1,
                State::Chasing {{ target }} => {{ small_message(target, \"x\"); }}
                State::Cooldown(t) => n = t,
            }}
        }}"
    ));
    assert!(out.contains("If(Global.state_tag == 0);"), "{out}");
    assert!(out.contains("Else If(Global.state_tag == 1);"), "{out}");
    assert!(out.contains("Small Message(Global.state_s0,"), "{out}");
    // Every variant is named: the last one needs no test of its own.
    assert!(out.contains("Global.n = Global.state_s1;"), "{out}");
    assert!(!out.contains("state_tag == 2"), "{out}");
}

#[test]
fn a_binding_is_a_copy_of_the_field() {
    let out = ok(&format!(
        "{STATE}global state: State;
        global n: Number;
        rule \"r\" {{
            if let State::Cooldown(t) = state {{
                state = State::Cooldown(t + 1);
                n = t;
            }}
        }}"
    ));
    // `n` gets the value `t` had, not the new one: the arm copies it
    // before it writes the variable.
    let write = out.find("Global.state_s1 = ").expect("writes the slot");
    let copy = out.find("= Global.state_s1;").expect("copies the slot");
    assert!(copy < write, "{out}");
}

#[test]
fn every_kind_of_storage_compiles() {
    ok(&format!(
        "{STATE}struct Bot {{ id: Number, state: State }}
        enum Wrap {{ One(State), Two {{ b: Bot }} }}
        global state: State;
        global bots: [Bot] = [];
        global states: [State] = [];
        global wrap: Wrap;
        player mood: State;
        fn make(n: Number) -> State {{ State::Cooldown(n) }}
        fn left(s: State) -> Number {{ match s {{ State::Cooldown(t) => t, _ => 0 }} }}
        #[subroutine]
        fn sub_make(s: State) -> State {{ let mut r = s; r = State::Idle; r }}
        impl State {{
            fn is_idle(&self) -> Bool {{ match self {{ State::Idle => true, _ => false }} }}
        }}
        rule \"r\" on each_player(All, All) {{
            let local = make(2);
            mood = local;
            states.push(local);
            bots.push(Bot {{ id: 1, state: State::Idle }});
            wrap = Wrap::One(sub_make(state));
            if bots[0].state.is_idle() && left(states[0]) == 2 {{ state = mood; }}
        }}"
    ));
}

// ------------------------------------------- programs without payloads

#[test]
fn an_unused_enum_with_payloads_changes_nothing() {
    let rest = "enum Phase { Lobby, Playing, Ended }
        global phase: Phase = Phase::Lobby;
        global n: Number;
        rule \"r\" {
            match phase { Phase::Lobby => n = 1, Phase::Playing => n = 2, Phase::Ended => n = 3 }
            n = match phase { Phase::Lobby => 1, Phase::Playing | Phase::Ended => 2 };
        }";
    let plain = ok(rest);
    let with = ok(&format!("{STATE}{rest}"));
    assert_eq!(plain, with);
    // And an enum with empty parentheses or braces carries nothing.
    let empty = ok(&format!(
        "enum Phase {{ Lobby(), Playing {{ }}, Ended }}\n{}",
        rest.split_once('\n').unwrap().1
    ));
    assert_eq!(plain, empty);
}

#[test]
fn an_enum_without_payloads_is_still_a_number() {
    let out = ok("enum Phase { Lobby, Playing = 5, Ended }
        global phase: Phase = Phase::Playing;
        rule \"r\" { if phase == Phase::Ended { phase = Phase::Lobby; } }");
    assert_eq!(variables(&out), ["phase"]);
    assert!(out.contains("Global.phase = 5;"), "{out}");
    assert!(out.contains("If(Global.phase == 6);"), "{out}");
}

// ------------------------------------------------------------- refusals

#[test]
fn refusals_have_their_codes() {
    let refused = |body: &str, want: &str| {
        let src = format!(
            "{STATE}global state: State;\nglobal other: State;\nglobal n: Number;\nrule \"r\" on each_player(All, All) {{ {body} }}"
        );
        let c = codes(&src);
        assert!(c.contains(&want), "{body}: wanted {want}, got {c:?}");
    };
    refused("if state == other { n = 1; }", "E0498");
    refused("if state != State::Cooldown(3) { n = 1; }", "E0498");
    refused("state = State::Cooldown;", "E0499");
    refused("state = State::Idle(1);", "E0499");
    refused("state = State::Cooldown(1, 2);", "E0499");
    refused(
        "match state { State::Chasing => n = 1, _ => n = 2 }",
        "E0499",
    );
    refused(
        "match state { State::Cooldown(a, b) => n = 1, _ => n = 2 }",
        "E0499",
    );
    refused(
        "match state { State::Idle | State::Cooldown(t) => n = 1, _ => n = 2 }",
        "E0499",
    );
    refused(
        "match state { State::Chasing { } => n = 1, _ => n = 2 }",
        "E0499",
    );
    refused("state = State::Sleeping;", "E0412");
    refused("n = state.target;", "E0420");
    refused(
        "state = State::Chasing { target: event_player(), x: 1 };",
        "E0420",
    );
    refused("state = State::Chasing { };", "E0331");
    refused(
        "n = match state { State::Idle => 1, State::Cooldown(t) => t };",
        "E0489",
    );
    refused(
        "while (match state { State::Idle => State::Idle, _ => other }) == State::Idle { n = 1; }",
        "E0335",
    );
}

#[test]
fn recursion_and_arrays_of_structs_are_refused() {
    let own = "enum List { Nil, Cons(Number, List) }\nglobal l: List;";
    assert!(codes(own).contains(&"E0497"));
    let through = "enum A { X, Y(B) }\nenum B { Z, W(A) }\nglobal a: A;";
    assert!(codes(through).contains(&"E0497"));
    let array = "struct Zone { r: Number }\nenum Spots { No, Many([Zone]) }\nglobal s: Spots;";
    assert!(codes(array).contains(&"E0335"));
}

// ------------------------------------------------------------- warnings

#[test]
fn a_match_statement_on_a_payload_enum_that_leaves_variants_out_warns() {
    let src = format!(
        "{STATE}global state: State;\nglobal n: Number;
        rule \"r\" {{ match state {{ State::Idle => n = 1, State::Cooldown(t) => n = t }} }}"
    );
    let (out, diags) = compile(&src);
    assert!(out.is_some());
    let w: Vec<_> = diags.iter().filter(|d| d.0 == "W0111").collect();
    assert_eq!(w.len(), 1, "{diags:?}");
    assert!(w[0].1.contains("State::Chasing"), "{diags:?}");
}

#[test]
fn a_variant_literal_of_something_else_is_refused() {
    // Not an enum with payloads: an error, not a value that vanishes.
    let phase = "enum Phase { Lobby, Playing }\nglobal n: Number;\n";
    assert!(
        codes(&format!(
            "{phase}rule \"r\" {{ n = 1; let x = Phase::Lobby {{ a: 1 }}; }}"
        ))
        .contains(&"E0330")
    );
    assert!(
        codes("global n: Number;\nrule \"r\" { let x = Nothing::Here { a: 1 }; }")
            .contains(&"E0330")
    );
}

#[test]
fn comparing_what_holds_an_enum_is_refused() {
    let base = format!(
        "{STATE}struct A {{ st: State, hp: Number }}
        enum Cell {{ Empty, Has(A) }}
        global a: A;
        global b: A;
        global arr: [A] = [];
        global states: [State] = [];
        global cells: [Cell] = [];
        global n: Number;
        rule \"r\" {{ BODY }}"
    );
    let refused = |body: &str| {
        let c = codes(&base.replace("BODY", body));
        assert!(c.contains(&"E0498"), "{body}: {c:?}");
    };
    refused("if a == b { n = 1; }");
    refused("if a != b { n = 1; }");
    refused("if arr.contains(a) { n = 1; }");
    refused("n = arr.index_of(a);");
    refused("if states.contains(State::Idle) { n = 1; }");
    refused("n = cells.index_of(Cell::Empty);");
    // Structs that hold no enum, and the tag test, still work.
    let ok = |body: &str| {
        let src = format!(
            "{STATE}struct P {{ x: Number }}\nglobal p: P;\nglobal q: P;\nglobal ps: [P] = [];
            global s: State;\nglobal n: Number;\nrule \"r\" {{ {body} }}"
        );
        assert!(!codes(&src).contains(&"E0498"), "{body}");
    };
    ok("if p == q { n = 1; } if ps.contains(p) { n = 2; }");
    ok("if s == State::Idle { n = 1; } if s != State::Idle { n = 2; }");
    // A payload-less enum in a struct compares as before.
    let src = "enum Phase { A, B }\nstruct W { ph: Phase, hp: Number }\nglobal x: W;\nglobal y: W;\nglobal n: Number;\nrule \"r\" { if x == y { n = 1; } }";
    assert!(codes(src).is_empty());
}

#[test]
fn an_any_closure_on_an_enum_array_tests_the_tag() {
    let out = ok(&format!(
        "{STATE}global states: [State] = [];\nglobal n: Number;
        rule \"r\" {{ if states.any(|e| e == State::Idle) {{ n = 1; }} }}"
    ));
    let rules = &out[out.find("rule(\"r\")").expect("a rule")..];
    assert!(rules.contains("states_tag"), "{out}");
    assert!(!rules.contains("states_s"), "{out}");
}

/// Malformed declarations of an enum with payloads give diagnostics, never
/// a panic (found by the mutation fuzzer).
#[test]
fn a_malformed_variant_declaration_is_a_diagnostic() {
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/behaviour/payload_enums.ovr"),
    )
    .unwrap()
    .replace("\r\n", "\n");
    let bad = [
        (
            "Rect { w: Number, h: Number }",
            "Rect { w:        Shape::Rect { w,Number, h: Number }",
        ),
        ("Circle(Number)", "Circle(Nope)"),
        ("Pair(Number, Number)", "Pair("),
        ("Chasing { target: Player }", "Chasing { target: }"),
        ("Cooldown(Number),", "Cooldown(State),"),
        ("Wrapped(State)", "Wrapped(Outer)"),
    ];
    for (from, to) in bad {
        assert!(src.contains(from), "{from}");
        let (out, diags) = compile(&src.replacen(from, to, 1));
        assert!(
            out.is_none() && !diags.is_empty(),
            "{to}: compiled, or no diagnostic"
        );
    }
    // An enum whose layout failed, used in every way.
    let (out, diags) = compile(
        "enum E { A(Nope), B }\nglobal e: E;\nglobal n: Number;
        rule \"r\" { e = E::A(1); e = E::B; match e { E::A(x) => n = 1, E::B => n = 2 }
            if let E::A(y) = e { n = 3; } if e == E::B { n = 4; } n = match e { E::B => 1, _ => 2 }; }",
    );
    assert!(out.is_none() && !diags.is_empty());
}

#[test]
fn a_path_without_its_variant_is_a_diagnostic() {
    for body in [
        "if state == State:: { n = 1; }",
        "if State:: == state { n = 1; }",
        "state = State::;",
    ] {
        let src =
            format!("{STATE}global state: State;\nglobal n: Number;\nrule \"r\" {{ {body} }}");
        let (out, diags) = compile(&src);
        assert!(out.is_none() && !diags.is_empty(), "{body}");
    }
}

/// A field given a value that failed is the value's error alone: no internal
/// error follows it (E0498; 1.0 audit, A4).
#[test]
fn a_field_with_a_failed_value_is_no_internal_error() {
    let got = codes(
        "enum In { A(Number), B }\nenum Out { W(In), P }\nglobal o: Out;\nglobal n: Number;\n\
         rule \"r\" { match missing { Out::W(x) => n = 1, Out::P => n = 2 } }\n\
         rule \"s\" { o = Out::W(gone); }\n",
    );
    assert!(got.contains(&"E0410"), "{got:?}");
    assert!(!got.contains(&"E0498"), "{got:?}");
}
