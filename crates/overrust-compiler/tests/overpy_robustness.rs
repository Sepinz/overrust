//! OverPy input that crashed or ran away (v1.0 audit): each test failed
//! before its fix.
use std::path::Path;

fn opy(src: &str) -> overrust_syntax::Diagnostics {
    let mut sm = overrust_syntax::SourceMap::new();
    let file = sm.add("main.opy", src);
    let mut d = overrust_syntax::Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("no includes".into());
    let _ =
        overrust_compiler::overpy::compile(&mut sm, file, Path::new("main.opy"), &mut load, &mut d);
    d
}

/// overpy/mod.rs:38 slices `r[1..]` assuming a one-byte quote.
#[test]
fn opy_main_file_with_multibyte_quote_does_not_panic() {
    assert_eq!(
        overrust_compiler::overpy::main_file_of("#!mainFile \u{20ac}a.opy\u{20ac}\n"),
        Some("a.opy".into())
    );
}

/// overpy/lex.rs:568 slices the `\x`/`\u` digits across a character.
#[test]
fn opy_escape_before_multibyte_char_does_not_panic() {
    let bs = '\\';
    let _ = opy(&format!(
        "globalvar x\nrule \"r\":\n    x = \"{bs}xa\u{20ac}\"\n"
    ));
    let _ = opy(&format!(
        "globalvar x\nrule \"r\":\n    x = \"{bs}u12\u{20ac}\"\n"
    ));
}

/// A self-referencing define is reported once, not once per expansion
/// that reaches the depth limit (pre.rs:309 runs before the budget check).
#[test]
fn opy_self_referencing_define_reports_once() {
    let d = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            opy("#!define A A A\nglobalvar x\nrule \"r\":\n    x = A\n")
                .list
                .len()
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(d < 10, "{d} diagnostics");
}

/// `#!define D(a) a + a` nested 60 deep doubles its text at each level:
/// it is refused quickly instead of using gigabytes of memory.
#[test]
fn opy_doubling_define_is_refused_quickly() {
    let mut x = "1".to_string();
    for _ in 0..60 {
        x = format!("D({x})");
    }
    let src = format!("#!define D(a) a + a\nglobalvar x\nrule \"r\":\n    x = {x}\n");
    let start = std::time::Instant::now();
    let d = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || opy(&src))
        .unwrap()
        .join()
        .unwrap();
    assert!(d.list.iter().any(|x| x.code == "E0910"), "{:?}", d.list);
    assert!(d.list.len() < 10, "{} diagnostics", d.list.len());
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

/// OverPy refuses `max([1, 5, 2])` (a missing required argument); OverRust
/// filled in the Workshop default and computed another value silently.
#[test]
fn opy_missing_required_arguments_are_refused() {
    for call in ["max([1, 5, 2])", "vect(1, 2)", "abs()", "random.randint(1)"] {
        let d = opy(&format!("globalvar x\nrule \"r\":\n    x = {call}\n"));
        assert!(
            d.list.iter().any(|x| x.code == "E0955"),
            "{call}: {:?}",
            d.list
        );
    }
    let d = opy("globalvar x\nrule \"r\":\n    x = max(1, 5)\n");
    assert!(!d.has_errors(), "{:?}", d.list);
}

fn workshop(src: &str) -> String {
    let mut sm = overrust_syntax::SourceMap::new();
    let file = sm.add("main.opy", src);
    let mut d = overrust_syntax::Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("no includes".into());
    let p =
        overrust_compiler::overpy::compile(&mut sm, file, Path::new("main.opy"), &mut load, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    overrust_workshop::emit(&p, Default::default())
}

/// A byte order mark was read as part of the first name (E0901), and a
/// lone CR did not end a line, so a CR-only file compiled into other
/// rules: every line ending gives the same program.
#[test]
fn opy_line_endings_and_bom_give_one_program() {
    let lf = [
        "globalvar x",
        "rule \"r\":",
        "    x = 1",
        "    # note",
        "    x = 2",
        "",
    ];
    let want = workshop(&lf.join("\n"));
    assert!(want.contains("rule(\"r\")"), "{want}");
    assert_eq!(workshop(&lf.join("\r\n")), want);
    assert_eq!(workshop(&lf.join("\r")), want);
    assert_eq!(workshop(&format!("\u{feff}{}", lf.join("\n"))), want);
}

/// `pass` in a rule that skips is OverPy's disabled placeholder, so a
/// `Skip` counts the same actions as in OverPy's output (whether or not
/// the game counts disabled actions); a rule that does not skip loses it.
#[test]
fn opy_pass_keeps_its_slot_where_a_skip_counts_it() {
    let src = "globalvar x\nrule \"p\":\n    x = 0\n    goto loc+1\n    pass\n    x += 1\n\
               rule \"q\":\n    if x:\n        pass\n    x += 2\n";
    let out = workshop(src);
    let (p, q) = out.split_once("rule(\"q\")").expect("two rules");
    let squashed: String = p.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        squashed.contains("Skip(1); \"pass\" disabled Abort; Global.x += 1;"),
        "{p}"
    );
    assert!(!q.contains("disabled"), "{q}");
}
