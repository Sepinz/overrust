//! A list literal of several types: an error where its type is written, a
//! warning (W0117) where nothing says it is meant (1.0 audit, A2-1).

use overrust_compiler::{Options, compile_str};

fn codes(body: &str) -> Vec<&'static str> {
    let src = format!(
        "global o: Any;\nglobal nn: Number;\nglobal gl: [Number];\nglobal gp: [Player];\nplayer k: Number;\n\
         fn first(x: [Number]) -> Number {{ x[0] }}\nfn any(x: Any) {{ o = x; }}\nfn anys(x: [Any]) {{ o = x; }}\n\
         rule \"r\" {{ wait(1); let h = host_player(); gp = [h]; {body} }}\n"
    );
    let c = compile_str("t.ovr", &src, Options::default()).0;
    (c.diags.list.iter())
        .map(|d| d.code)
        .filter(|c| !matches!(*c, "W0108"))
        .collect()
}

#[test]
fn a_mixed_list_nothing_asks_for_is_warned_about() {
    for body in [
        "let z = [h, all_players()]; z[1].k = 3;",
        "let z = [1, \"x\"]; o = z[1];",
        "nn = [1, \"x\"][1];",
        "let z = [[1, 2], [\"a\"]]; o = z[0];",
        "let z = [1, [2]]; nn = z[1];",
        "for v in [1, \"x\"] { o = v; }",
    ] {
        assert_eq!(codes(body), ["W0117"], "{body}");
    }
}

#[test]
fn an_element_of_another_type_than_written_is_refused() {
    for body in [
        "let z: [Number] = [1, \"x\"]; o = z;",
        "gl = [1, \"x\"];",
        "gp = [h, all_players()];",
        "gp = [h, 3];",
        "nn = first([1, \"x\"]);",
    ] {
        assert_eq!(codes(body), ["E0313"], "{body}");
    }
}

#[test]
fn any_says_it_is_meant() {
    for body in [
        "let z: [Any] = [1, \"x\"]; o = z;",
        "let z: [[Any]] = [[1, \"x\"], [h, 2]]; o = z;",
        "let z = [1, \"x\"] as [Any]; o = z;",
        "let z: Any = [1, \"x\"]; o = z;",
        "o = [1, \"x\"];",
        "o = [[1, \"x\"], [2, \"y\"]];",
        "any([1, \"x\"]); anys([1, \"x\"]);",
        "o = [1, o];",
        "nn = [1, \"x\"].len();",
        // One type, or what every type holds.
        "gp = [h, null]; let z = [[1, 2], []]; o = z;",
    ] {
        assert!(codes(body).is_empty(), "{body}: {:?}", codes(body));
    }
}

#[test]
fn allow_silences_it() {
    let src = "global o: Any;\n#[allow(W0117)]\nrule \"r\" { let z = [1, \"x\"]; o = z; }\n";
    assert!(
        compile_str("t.ovr", src, Options::default())
            .0
            .diags
            .list
            .is_empty()
    );
}

/// The optimiser put the vector itself in the condition, which the game's
/// import refuses, and the program was refused (E0536) where the unoptimised
/// one was not (A2-3).
#[test]
fn an_element_folded_from_a_list_does_not_make_a_loop_refused() {
    use overrust_compiler::goal::Goal;
    for test in [
        "while t { n += 1; wait(0.1); }",
        "while z[1] as Bool { n += 1; wait(0.1); }",
    ] {
        let src = format!(
            "global n: Number;\nrule \"r\" {{ let z: [Any] = [0, vector(1, 2, 3)]; let t: Bool = z[1]; n = if t {{ 1 }} else {{ 0 }}; {test} }}\n"
        );
        for goal in [Goal::Balanced, Goal::Size, Goal::Speed] {
            let o = Options {
                goal,
                ..Options::default()
            };
            let c = compile_str("t.ovr", &src, o).0;
            assert!(c.output.is_some(), "{test} {goal:?}: {:?}", c.diags.list);
        }
    }
}
