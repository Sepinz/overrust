//! Two refusals the game made of pastes on 2026-12-10, found in migrated
//! OverPy programs: a value only a visual or HUD action may read (`Local
//! Player`) assigned to a temporary by hoisting ("Local values may only be
//! used in visual or HUD actions"), and a `Number` where a `String` goes
//! ("Encountered a value of an incompatible type after ...").

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};

fn compile(src: &str, goal: Goal) -> overrust_compiler::Compilation {
    let o = Options {
        goal,
        ..Options::default()
    };
    compile_str("t.ovr", src, o).0
}

fn output(src: &str, goal: Goal) -> String {
    let c = compile(src, goal);
    c.output
        .unwrap_or_else(|| panic!("does not compile: {:?}", c.diags.list))
}

/// A line that writes a variable from an expression that reads `Local
/// Player`.
fn stores_local(out: &str) -> Option<&str> {
    out.lines().find(|l| {
        let l = l.trim_start();
        (l.starts_with("Global.") || l.starts_with("Event Player."))
            && l.contains(" = ")
            && l.contains("Local Player")
    })
}

const LOCAL: &str = r#"
player lang: Number;
global texts: Any = [[1, 2, 3, 4, 5, 6], [7, 8, 9, 10, 11, 12]];
rule "r" {
    wait(1);
    small_message(all_players(), custom_string("{0} {1}", texts[0][local_player().lang], 1));
    small_message(all_players(), custom_string("{0} {1}", texts[0][local_player().lang], 2));
    small_message(all_players(), custom_string("{0} {1}", texts[0][local_player().lang], 3));
}
"#;

#[test]
fn hoisting_leaves_a_local_value_in_the_action_that_reads_it() {
    for goal in [Goal::Size, Goal::Speed] {
        let out = output(LOCAL, goal);
        assert_eq!(stores_local(&out), None, "{out}");
        assert_eq!(out.matches("Local Player.lang").count(), 3, "{out}");
    }
}

#[test]
fn what_hoisting_did_with_a_local_value_is_the_pass_not_the_value() {
    // The same shape on a value that is not local is still shared.
    let src = LOCAL.replace("local_player()", "all_players()[0]");
    let out = output(&src, Goal::Size);
    assert!(out.contains("_hoist"), "{out}");
}

const NUMBER_IN_STRING: &str = r#"
global n: Number = 0;
rule "r" {
    wait(1);
    small_message(all_players(), string_replace("a[X]", "[X]", (2 + 0) as Any));
    small_message(all_players(), string_replace("a[X]", "[X]", n as Any));
    small_message(all_players(), string_replace("a[X]", "[X]", abs(n) as Any));
    small_message(all_players(), string_replace("a[X]", "[X]", "s"));
}
"#;

#[test]
fn a_number_where_a_string_goes_is_moved_into_a_temporary() {
    for goal in [Goal::Size, Goal::Speed] {
        let out = output(NUMBER_IN_STRING, goal);
        // A bare literal (folded from `2 + 0`) is assigned first; a Number
        // value, a variable and a String stay (probe of 2026-12-10).
        assert!(out.contains("Global._nest"), "{out}");
        assert!(!out.contains("Global._hoist2, 2)"), "{out}");
        assert!(out.contains("Absolute Value(Global.n)))"), "{out}");
        assert!(out.contains("Global._hoist2, Global.n)"), "{out}");
        assert!(out.contains("Custom String(\"s\")"), "{out}");
    }
}

#[test]
fn a_number_in_a_string_place_that_cannot_be_moved_is_an_error() {
    let src = r#"
rule "r" {
    create_hud_text(all_players(), "a" + "b", "", "", Top, 0, Color::White, Color::White, Color::White, VisibleToAndString, DefaultVisibility);
    wait_until(string_replace("a", "b", 2 as Any) == "a", 1);
}
"#;
    let c = compile(src, Goal::Size);
    assert!(
        c.diags.list.iter().any(|d| d.code == "E0536"),
        "{:?}",
        c.diags.list
    );
}
