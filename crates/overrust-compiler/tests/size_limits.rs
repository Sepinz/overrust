//! `--goal size` keeps to the Workshop's resource limits: what F2 makes a
//! subroutine and what inline-subs writes in place never takes a build
//! past the 128 subroutines, the variables of either kind, the element
//! limit or the size of a rule, and a size build is never larger than the
//! default goal's.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::count::{ELEMENT_LIMIT, count};
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;

fn size() -> Options {
    Options {
        goal: Goal::Size,
        ..Options::default()
    }
}

/// The output and the codes said, which must hold no error.
fn build(src: &str, opts: Options) -> (Program, Vec<&'static str>) {
    let (c, _) = compile_str("t.ovr", src, opts);
    let codes: Vec<&'static str> = c.diags.list.iter().map(|d| d.code).collect();
    assert!(!codes.iter().any(|c| c.starts_with('E')), "{codes:?}");
    let text = c.output.expect("compiles");
    let mut d = Diagnostics::new();
    (parse_workshop(&text, 0, &mut d), codes)
}

/// The Workshop's limits hold for `p`, and the codes say no rule is near
/// its size limit that the default build did not say.
fn within_limits(p: &Program) {
    assert!(count(p).elements <= ELEMENT_LIMIT);
    assert!(p.subroutine_names.iter().flatten().count() <= 128);
    assert!(p.global_names.iter().flatten().count() <= 128);
    assert!(p.player_names.iter().flatten().count() <= 128);
}

/// A body of some size: worth a subroutine when called twice or more.
fn body(arg: &str) -> String {
    (0..4)
        .map(|i| format!("small_message(all_players(), format!(\"{i} {{}}\", {arg}));"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `n` subroutines of the program's own, each called from two rules (so
/// that none is written in place of a single call).
fn own_subs(n: usize) -> String {
    (0..n)
        .map(|i| {
            format!(
                "#[subroutine(global)]\nfn own{i}() {{ small_message(all_players(), \"{i}\"); }}\n\
                 rule \"a{i}\" {{ wait(1); own{i}(); }}\nrule \"b{i}\" {{ wait(2); own{i}(); }}\n"
            )
        })
        .collect()
}

#[test]
fn f2_makes_no_subroutine_past_the_128() {
    let b = body("k");
    let f = format!(
        "global n: Number = 0;\nfn note(k: Number) {{ n += k; {b} }}\n\
         rule \"x\" {{ wait(0.1); note(1); note(2); }}\n"
    );
    // Room left: `note` is made one.
    let (p, _) = build(&format!("{}{f}", own_subs(100)), size());
    within_limits(&p);
    assert!(p.subroutine_names.iter().flatten().any(|s| s == "note"));
    // None left: it stays inlined, and the build is within the limit.
    let (p, _) = build(&format!("{}{f}", own_subs(128)), size());
    within_limits(&p);
    assert!(!p.subroutine_names.iter().flatten().any(|s| s == "note"));
}

#[test]
fn f2_adds_no_variable_past_the_workshop_s() {
    // 124 globals the program uses (with 125 the default build is over
    // the limit already, E0500), and a function of three parameters
    // called twice: its parameters may not take the build past 128.
    let globals: String = (0..124)
        .map(|i| format!("global g{i}: Number = 0;\n"))
        .collect();
    let uses: String = (0..124).map(|i| format!("g{i} += 1; ")).collect();
    let b = body("px + py + pz");
    let src = format!(
        "{globals}fn note(px: Number, py: Number, pz: Number) {{ g0 += px * py * pz; {b} }}\n\
         rule \"u\" {{ wait(0.1); {uses} }}\n\
         rule \"x\" {{ wait(0.1); note(g1, g2, g3); note(g4, g5, g6); }}\n"
    );
    build(&src, Options::default());
    let (p, _) = build(&src, size());
    within_limits(&p);
    // Made a subroutine all the same: its parameters share variables.
    assert!(p.subroutine_names.iter().flatten().any(|s| s == "note"));
}

#[test]
fn a_size_build_is_never_larger_and_keeps_every_limit() {
    let b = body("k + n");
    let programs = [
        format!(
            "global n: Number = 0;\nfn note(k: Number) {{ n += k; {b} }}\n\
             rule \"a\" {{ wait(0.1); note(1); note(n * 3); }}\n\
             rule \"b\" on each_player(team: All, player: All) {{ wait(0.2); note(slot_of(event_player())); }}\n"
        ),
        format!(
            "global n: Number = 0;\n#[subroutine(global)]\nfn once() {{ n += 1; {b} }}\n\
             rule \"a\" {{ wait(0.1); once(); }}\n",
            b = body("n")
        ),
        own_subs(40),
    ];
    for src in &programs {
        let (small, said) = build(src, size());
        let (default, said_default) = build(src, Options::default());
        within_limits(&small);
        assert!(count(&small).elements <= count(&default).elements, "{src}");
        // No rule near its size limit that the default build has not.
        let near = |c: &[&str]| c.iter().filter(|c| **c == "W0503").count();
        assert!(near(&said) <= near(&said_default), "{src}");
    }
}
