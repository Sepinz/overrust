//! `custom_string("...", a, b, c)` called directly: the game takes only a
//! text written in place as its first argument, and fills `{0}` to `{2}`
//! from the others. It once compiled to `Custom String(Custom String(..))`,
//! which no Workshop parser reads.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

fn compile(src: &str) -> overrust_compiler::Compilation {
    compile_str("cs.ovr", src, Options::default()).0
}

/// The messages the compiled program shows, read back from its text.
fn messages(src: &str) -> Vec<String> {
    let c = compile(src);
    let ow = c
        .output
        .unwrap_or_else(|| panic!("does not compile: {:?}", c.diags.list));
    let mut d = Diagnostics::new();
    let p = parse_workshop(&ow, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{ow}", d.list);
    simulate(&p, &Config::default())
        .effects
        .iter()
        .filter(|e| overrust_catalog::catalog().action(e.action).ident == "small_message")
        .map(|e| e.args[1].to_string())
        .collect()
}

#[test]
fn placeholders_are_filled_from_the_arguments() {
    let src = r#"
global a: Number = 0;
rule "r" {
    a = 3;
    small_message(all_players(), custom_string("{0} of {1}, {2}! {3} {", a, 4, "x"));
    small_message(all_players(), custom_string("plain"));
    small_message(all_players(), custom_string("{{0}} {}", 5));
}
"#;
    // The game's rules, not `format!`'s: no `{{` escape, `{}` is text.
    assert_eq!(messages(src), ["3 of 4, x! {3} {", "plain", "{5} {}"]);
}

#[test]
fn a_long_text_is_split_like_any_other() {
    let long = "abcdefghij".repeat(20);
    let src = format!(
        r#"
global a: Number = 0;
rule "r" {{
    a = 7;
    small_message(all_players(), custom_string("{long} {{0}}", a));
}}
"#
    );
    assert_eq!(messages(&src), [format!("{long} 7")]);
}

#[test]
fn the_text_must_be_written_in_place() {
    let src = r#"
global t: String = "";
rule "r" {
    small_message(all_players(), custom_string(t));
}
"#;
    let c = compile(src);
    assert!(c.output.is_none());
    assert!(
        c.diags
            .list
            .iter()
            .any(|d| d.code == "E0451" && d.message.contains("custom_string")),
        "{:?}",
        c.diags.list
    );
}

fn codes(src: &str) -> Vec<&'static str> {
    compile(src).diags.list.iter().map(|d| d.code).collect()
}

#[test]
fn every_argument_is_shown_and_every_placeholder_given() {
    let unused = r#"
rule "r" {
    small_message(all_players(), custom_string("hi {0}", 1, 2));
}
"#;
    assert_eq!(codes(unused), ["E0435"]);
    let missing = r#"
rule "r" {
    small_message(all_players(), custom_string("hp {1}", 1));
}
"#;
    assert_eq!(codes(missing), ["E0435", "E0433"]);
}

/// A random argument shown twice is drawn once, as Rust evaluates it once.
#[test]
fn an_argument_shown_twice_is_evaluated_once() {
    let src = r#"
rule "r" {
    small_message(all_players(), custom_string("{0} {0}", random_integer(1, 1000000)));
}
"#;
    let c = compile(src);
    let ow = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
    assert_eq!(ow.matches("Random Integer").count(), 1, "{ow}");
    for m in messages(src) {
        let (a, b) = m.split_once(' ').unwrap();
        assert_eq!(a, b, "{m}");
    }
}

#[test]
fn a_receiver_text_is_reported_at_the_call() {
    let src = r#"
rule "r" {
    small_message(all_players(), "x".custom_string());
}
"#;
    let c = compile(src);
    let d = c.diags.list.iter().find(|d| d.code == "E0451");
    assert!(d.is_some_and(|d| d.span.lo > 0), "{:?}", c.diags.list);
}
