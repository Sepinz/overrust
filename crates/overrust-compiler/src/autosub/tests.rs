use super::*;

/// A lowering of nothing, with `n` functions called twice each.
fn lowered(n: usize) -> Lowered {
    let mut l = crate::lower::lower(
        &overrust_syntax::ast::Ast::default(),
        &mut overrust_syntax::Interner::new(),
        &overrust_syntax::SourceMap::new(),
        &mut Diagnostics::new(),
    );
    l.auto = (0..n)
        .map(|fi| AutoFn {
            fi,
            calls: 2,
            sub: None,
            live: false,
            raw: false,
            hot: false,
            span: (0, 0),
            params: 1,
            copies: Vec::new(),
        })
        .collect();
    l
}

#[test]
fn the_compilations_are_bounded_whatever_the_candidates() {
    // No set ever saves an element: every set is split, down to single
    // functions, until the bound.
    for n in [1, 7, 100, 200, 1000] {
        let mut builds = 0;
        let mut st = State {
            codes: Vec::new(),
            best: 0,
            deepest: 0,
            chosen: AutoSubs::default(),
            trials: 0,
        };
        st.settle((0..n).collect(), &mut |_, _| {
            builds += 1;
            Some((
                Diagnostics::new(),
                lowered(n),
                Program::default(),
                Program::default(),
            ))
        });
        assert!(st.chosen.is_empty());
        assert!(builds <= MAX_TRIALS, "{n} candidates: {builds} builds");
    }
}

#[test]
fn raw_control_hot_calls_and_single_calls_are_never_tried() {
    let mut builds = 0;
    choose(|_, _| {
        builds += 1;
        let mut l = lowered(3);
        l.auto[0].raw = true;
        l.auto[1].hot = true;
        l.auto[2].calls = 1;
        Some((
            Diagnostics::new(),
            l,
            Program::default(),
            Program::default(),
        ))
    });
    assert_eq!(builds, 1, "only the probe");
}

#[test]
fn a_program_that_does_not_lower_tries_nothing() {
    let mut builds = 0;
    let made = choose(|_, _| {
        builds += 1;
        None
    });
    assert!(made.is_empty());
    assert_eq!(builds, 1, "only the probe");
}

/// The lowering of `src` (one file, no library), recording the calls of
/// its functions as `choose`'s probe does.
fn lowered_src(src: &str) -> Lowered {
    let mut sm = overrust_syntax::SourceMap::new();
    sm.add("t.ovr", src);
    let mut ast = overrust_syntax::ast::Ast::default();
    let mut int = overrust_syntax::Interner::new();
    let mut d = Diagnostics::new();
    overrust_syntax::parser::parse_file(src, 0, &mut ast, &mut int, &mut d);
    let l = crate::lower::lower_with_test(
        &ast,
        &mut int,
        &sm,
        &mut d,
        crate::lower::With {
            account: true,
            ..Default::default()
        },
    );
    assert!(!d.has_errors(), "{:?}", d.list);
    l
}

/// A function worth a subroutine by the estimate, called twice.
const WORTH_ONE: &str = "global n: Number = 0;\nglobal m: Number = 0;\n\
    fn big(k: Number) { n += k * 2; m += k * 3; n += m * 5; m += n * 7; n += k * 11; m += n * 13; }\n\
    rule \"a\" { big(1); big(m); }\n";

/// How many compilations `choose` asks for, the probe included, when
/// every one gives the lowering of `src` with `subs` subroutines already
/// declared.
fn builds_for(src: &str, subs: usize) -> u32 {
    let mut builds = 0;
    choose(|_, _| {
        builds += 1;
        let mut l = lowered_src(src);
        l.subroutine_names = vec![Some("x".to_string()); subs];
        Some((
            Diagnostics::new(),
            l,
            Program::default(),
            Program::default(),
        ))
    });
    builds
}

#[test]
fn functions_estimated_to_save_nothing_are_never_compiled() {
    // Called twice each, but with no copies to save: each would cost its
    // rule, its calls and the writing of its parameter.
    let mut builds = 0;
    let made = choose(|_, _| {
        builds += 1;
        Some((
            Diagnostics::new(),
            lowered(3),
            Program::default(),
            Program::default(),
        ))
    });
    assert!(made.is_empty());
    assert_eq!(builds, 1, "only the probe");
}

#[test]
fn no_subroutine_left_means_no_compilation_past_the_probe() {
    // With room, the function is tried: its estimate saves elements.
    assert!(builds_for(WORTH_ONE, 0) > 1);
    // Every subroutine taken: a set would be an error (E0309), and is
    // not compiled.
    assert_eq!(
        builds_for(WORTH_ONE, crate::lower::MAX_SUBROUTINES),
        1,
        "only the probe"
    );
}

// ---- The checks on a set, on programs written out (Workshop text)

/// A lowering in which function `fi` was made subroutine `sub` of
/// `names`, for each `(fi, sub)` of `made`.
fn made(names: &[&str], made: &[(usize, u8)]) -> Lowered {
    let mut l = lowered(0);
    l.subroutine_names = names.iter().map(|n| Some(n.to_string())).collect();
    l.auto = (made.iter())
        .map(|&(fi, s)| AutoFn {
            fi,
            calls: 2,
            sub: Some(SubIdx(s)),
            live: false,
            raw: false,
            hot: false,
            span: (0, 0),
            params: 0,
            copies: Vec::new(),
        })
        .collect();
    l
}

fn workshop(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

#[test]
fn a_new_warning_refuses_the_set_and_only_a_w0503_may_go() {
    let w0503 = (overrust_workshop::rule_size::WARNING_CODE, 1, 2);
    let w0606 = ("W0606", 3, 4);
    assert!(same_findings(&[w0606], &[w0606]));
    assert!(same_findings(&[w0503, w0606], &[w0606]), "a W0503 goes");
    assert!(!same_findings(&[w0606], &[]), "another code goes");
    assert!(!same_findings(&[], &[w0503]), "a W0503 comes");
}

#[test]
fn a_set_that_saves_no_element_is_not_taken() {
    let text = "variables { global: 0: a } subroutines { 0: f }\n\
        rule(\"r\") { event { Ongoing - Global; } actions { Call Subroutine(f); Call Subroutine(f); } }\n\
        rule(\"f\") { event { Subroutine; f; } actions { Global.a += 1; } }\n";
    let p = workshop(text);
    let elements = crate::count(&p).elements;
    for (best, taken) in [(elements + 1, true), (elements, false)] {
        let mut st = State {
            codes: Vec::new(),
            best,
            deepest: 0,
            chosen: AutoSubs::default(),
            trials: 0,
        };
        st.settle(vec![0], &mut |_, _| {
            Some((
                Diagnostics::new(),
                made(&["f"], &[(0, 0)]),
                p.clone(),
                p.clone(),
            ))
        });
        assert_eq!(st.chosen.has(0), taken, "best {best}, the set {elements}");
    }
}

/// A program with subroutine `f` called from a rule, `body` its actions.
fn one_sub(conditions: &str, body: &str) -> Program {
    workshop(&format!(
        "variables {{ global: 0: a }} subroutines {{ 0: f 1: w }}\n\
         rule(\"r\") {{ event {{ Ongoing - Global; }} {conditions} actions {{ Call Subroutine(f); Call Subroutine(f); }} }}\n\
         rule(\"f\") {{ event {{ Subroutine; f; }} actions {{ {body} }} }}\n\
         rule(\"w\") {{ event {{ Subroutine; w; }} actions {{ Abort If Condition Is False; Global.a = 1; }} }}\n"
    ))
}

#[test]
fn a_subroutine_that_waits_recurses_or_tests_the_rule_s_conditions_does_not_fit() {
    let low = made(&["f", "w"], &[(0, 0)]);
    // Past any depth: a cyclic subroutine is as deep as can be.
    let check = |p: &Program| misfits(&low, p, &[0], u8::MAX);
    assert_eq!(check(&one_sub("", "Global.a += 1;")), Some(vec![]));
    for (conditions, body) in [
        // Its own wait (`Touch::waits` counts only those of what it calls).
        ("", "Wait(0.1, Ignore Condition); Global.a += 1;"),
        ("", "Global.a += 1; Call Subroutine(f);"),
        // `w` tests the conditions of the rule that calls it, through `f`.
        (
            "conditions { Global.a == 0; }",
            "Global.a += 2; Call Subroutine(w);",
        ),
    ] {
        assert_eq!(check(&one_sub(conditions, body)), Some(vec![0]), "{body}");
    }
}

#[test]
fn a_new_call_that_takes_one_made_before_too_deep_refuses_the_set() {
    // `g`, made before, reads `Event Player`; `h`, new, calls it: under `x`
    // `g` is three calls deep, past two, which is all a global rule has.
    let text = "variables { global: 0: a player: 0: a } subroutines { 0: x 1: g 2: h }\n\
        rule(\"r\") { event { Ongoing - Global; } actions { Call Subroutine(x); } }\n\
        rule(\"x\") { event { Subroutine; x; } actions { Call Subroutine(h); Call Subroutine(h); } }\n\
        rule(\"h\") { event { Subroutine; h; } actions { Global.a += 1; Call Subroutine(g); Call Subroutine(g); } }\n\
        rule(\"g\") { event { Subroutine; g; } actions { Event Player.a += 1; } }\n";
    let p = workshop(text);
    let low = made(&["x", "g", "h"], &[(0, 1), (1, 2)]);
    // `g` new: it does not fit itself.
    assert_eq!(misfits(&low, &p, &[0], 0), Some(vec![0]));
    // `h` new fits, but the set does not.
    assert_eq!(misfits(&low, &p, &[1], 0), None);
    // `Event Player` alone, in a rule of every player, three calls deep:
    // what G11 read (2026-12-17). Both fit.
    let each = text.replace("Ongoing - Global;", "Ongoing - Each Player; All; All;");
    let p = workshop(&each);
    assert_eq!(misfits(&low, &p, &[0], 0), Some(Vec::new()));
    assert_eq!(misfits(&low, &p, &[1], 0), Some(Vec::new()));
    // From a rule for damage taken (G9's event) too; not from a death,
    // which no sitting read three calls down, nor when a global rule
    // reaches `x` beside the each-player one.
    let damage = text.replace("Ongoing - Global;", "Player Took Damage; All; All;");
    assert_eq!(misfits(&low, &workshop(&damage), &[1], 0), Some(Vec::new()));
    let died = text.replace("Ongoing - Global;", "Player Died; All; All;");
    assert_eq!(misfits(&low, &workshop(&died), &[1], 0), None);
    let mixed = format!(
        "{each}rule(\"q\") {{ event {{ Ongoing - Global; }} actions {{ Call Subroutine(x); }} }}\n"
    );
    assert_eq!(misfits(&low, &workshop(&mixed), &[1], 0), None);
    // A fourth level, through `y`: the set does not do.
    let four = each
        .replace("1: g 2: h }", "1: g 2: h 3: y }")
        .replace(
            "actions { Call Subroutine(h); Call Subroutine(h); } }",
            "actions { Call Subroutine(y); Call Subroutine(y); } }\n\
             rule(\"y\") { event { Subroutine; y; } actions { Call Subroutine(h); Call Subroutine(h); } }",
        );
    assert_eq!(misfits(&low, &workshop(&four), &[1], 0), None);
}

#[test]
fn the_compilations_after_the_first_are_twelve_at_most() {
    // The bound the CHANGELOG and docs/optimisation.md give.
    let mut builds = 0;
    let mut st = State {
        codes: Vec::new(),
        best: 0,
        deepest: 0,
        chosen: AutoSubs::default(),
        trials: 0,
    };
    st.settle((0..1000).collect(), &mut |_, _| {
        builds += 1;
        Some((
            Diagnostics::new(),
            lowered(1000),
            Program::default(),
            Program::default(),
        ))
    });
    assert_eq!(builds, 12);
}

#[test]
fn a_neighbour_is_found_and_checked_through_the_copies() {
    // `f` new, with its copy `f_left`; `g` made before, whose own
    // subroutine inline-subs wrote in place, leaving its copy `g_left`,
    // which `f_left` calls. `g` is a neighbour through the copies alone,
    // and with its own subroutine gone it no longer fits: the set does
    // not do.
    let text = "variables { global: 0: a } subroutines { 0: f 1: f_left 2: g_left }\n\
        rule(\"r\") { event { Ongoing - Global; } actions { Call Subroutine(f); Call Subroutine(f); } }\n\
        rule(\"l\") { event { Ongoing - Global; } actions { Wait(1, Ignore Condition); Call Subroutine(f_left); Call Subroutine(f_left); } }\n\
        rule(\"f\") { event { Subroutine; f; } actions { Global.a += 1; Global.a += 2; } }\n\
        rule(\"f_left\") { event { Subroutine; f_left; } actions { Global.a += 1; Call Subroutine(g_left); } }\n\
        rule(\"g_left\") { event { Subroutine; g_left; } actions { Global.a += 3; } }\n";
    let p = workshop(text);
    let mut low = made(&["f", "f_left", "g", "g_left"], &[(0, 0), (1, 2)]);
    low.auto[0].copies = vec![SubIdx(1)];
    low.auto[1].copies = vec![SubIdx(3)];
    assert_eq!(misfits(&low, &p, &[0], 0), None);
    // With `g`'s own subroutine there, it fits, and so does the set.
    let with_g = text.replace("2: g_left }", "2: g_left 3: g }").replace(
        "Global.a += 2; } }",
        "Global.a += 2; Call Subroutine(g); } }\n\
             rule(\"g\") { event { Subroutine; g; } actions { Global.a += 3; } }",
    );
    assert_eq!(misfits(&low, &workshop(&with_g), &[0], 0), Some(vec![]));
}
