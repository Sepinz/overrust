//! Re-entrant calls (Phase II A3): a call back into its own recursion
//! cycle saves the caller's live values on a stack (`lower/spill.rs`).
//! The behaviour is in tests/behaviour/recursion_spill.ovr; these tests
//! pin the shape the debugger relies on, what costs nothing, and the
//! diagnostics.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::Path;

fn compile(src: &str, opts: Options) -> overrust_compiler::Compilation {
    let (c, _) = compile_str("spill.ovr", src, opts);
    let errs: Vec<String> = (c.diags.list.iter())
        .filter(|d| d.code.starts_with('E'))
        .map(|d| format!("{d:?}"))
        .collect();
    assert!(errs.is_empty(), "{errs:?}");
    c
}

fn output(src: &str) -> String {
    compile(src, Options::default()).output.expect("output")
}

fn codes(src: &str) -> Vec<String> {
    let (c, _) = compile_str("spill.ovr", src, Options::default());
    c.diags.list.iter().map(|d| d.code.to_string()).collect()
}

const FACT: &str = r#"
global out: Number = 0;
#[subroutine(global)]
fn fact(n: Number) -> Number {
    if n <= 1 {
        return 1;
    }
    n * fact(n - 1)
}
rule "go" { out = fact(5); }
"#;

/// The lines of the subroutine rule `name`'s actions.
fn actions_of(out: &str, name: &str) -> Vec<String> {
    let head = format!("rule(\"{name}\")");
    let at = out.find(&head).expect("rule");
    let body = &out[at..];
    let start = body.find("actions").unwrap();
    body[start..]
        .lines()
        .skip(2)
        .map(str::trim)
        .take_while(|l| *l != "}")
        .map(String::from)
        .collect()
}

#[test]
fn push_before_the_argument_writes_and_pop_right_after_the_call() {
    let a = actions_of(&output(FACT), "fact");
    let push = a
        .iter()
        .position(|l| l.contains("Append To Array"))
        .expect("push");
    let call = a
        .iter()
        .position(|l| l.starts_with("Call Subroutine(fact)"))
        .unwrap();
    // The argument write `fact_n -= 1` is between push and call.
    assert!(
        push < call && a[push + 1..call].iter().any(|l| l.contains("fact_n")),
        "{a:#?}"
    );
    // n = 1 value: one read, then the slice, right after the call.
    assert!(
        a[call + 1].contains("Global._stack[Count Of(Global._stack) - 1]"),
        "{a:#?}"
    );
    assert!(
        a[call + 2].starts_with(
            "Global._stack = Array Slice(Global._stack, 0, Count Of(Global._stack) - 1)"
        ),
        "{a:#?}"
    );
}

#[test]
fn only_values_read_after_the_call_are_saved() {
    let a = actions_of(&output(FACT), "fact");
    let push = a.iter().find(|l| l.contains("Append To Array")).unwrap();
    // `n` is copied before the call; only the copy is read after it.
    assert!(
        !push.contains("Array("),
        "one value, not a frame array: {push}"
    );
}

#[test]
fn calls_that_do_not_reenter_cost_nothing() {
    let src = r#"
global out: Number = 0;
#[subroutine(global)]
fn helper(x: Number) -> Number { x * 3 }
#[subroutine(global)]
fn outer(x: Number) -> Number {
    let k = x + 1;
    let r = helper(x);
    k + r
}
/// Recursion with nothing live across the call (a tail call).
#[subroutine(global)]
fn down(n: Number) {
    if n > 0 {
        down(n - 1);
    }
}
rule "go" { out = outer(2); down(3); }
"#;
    let out = output(src);
    assert!(!out.contains("_stack"), "{out}");
}

#[test]
fn a_live_array_keeps_e0464() {
    let src = r#"
global out: Number = 0;
#[subroutine(global)]
fn f(n: Number) -> Number {
    if n <= 0 { return 0; }
    let xs = [n, n];
    let r = f(n - 1);
    r + xs.len()
}
rule "go" { out = f(3); }
"#;
    assert!(codes(src).contains(&"E0464".to_string()));
}

#[test]
fn overlapping_waiting_recursion_warns() {
    let src = r#"
global a: Number = 0;
global b: Number = 0;
#[subroutine(global)]
fn slow(n: Number) -> Number {
    if n == 0 { return 0; }
    let k = n;
    wait(0.1);
    let r = slow(n - 1);
    k + r
}
rule "one" { a = slow(3); }
rule "two" { b = slow(4); }
"#;
    assert!(codes(src).contains(&"W0110".to_string()));
    // One rule: no warning.
    let one = src.replace("rule \"two\" { b = slow(4); }", "");
    assert!(!codes(&one).contains(&"W0110".to_string()));
}

#[test]
fn recursion_that_never_waits_is_not_a_wait_for_w0109() {
    let src = r#"
global a: Number = 0;
global b: Number = 0;
#[subroutine(global)]
fn fib(n: Number) -> Number {
    if n < 2 { return n; }
    fib(n - 1) + fib(n - 2)
}
rule "one" { a = fib(5); }
rule "two" { b = fib(6); }
"#;
    let c = codes(src);
    assert!(
        !c.contains(&"W0109".to_string()) && !c.contains(&"W0110".to_string()),
        "{c:?}"
    );
}

#[test]
fn debug_info_names_the_saved_values_and_the_call() {
    let c = compile(
        FACT,
        Options {
            debug_info: true,
            ..Options::default()
        },
    );
    let d = c.debug.expect("debug info");
    assert_eq!(d.spills.len(), 1, "{:?}", d.spills);
    let s = &d.spills[0];
    assert_eq!(
        (s.body.as_str(), s.callee.as_str(), s.nth),
        ("fn fact", "fn fact", 0)
    );
    assert_eq!(s.values.len(), 1);
    // The call action's line maps to the spill's origin, and so do the
    // push and the pop.
    let out = c.output.unwrap();
    let lines: Vec<&str> = out.lines().collect();
    // In the subroutine's own rule (rule "go" calls `fact` too).
    let from = lines
        .iter()
        .position(|l| l.contains("rule(\"fact\")"))
        .unwrap();
    let origin_of = |needle: &str| {
        let i = (from
            + lines[from..]
                .iter()
                .position(|l| l.contains(needle))
                .unwrap()) as u32;
        c.lines
            .iter()
            .find(|(l, _)| *l == i)
            .and_then(|(_, s)| s.index())
    };
    let o = Some(s.origin as usize);
    assert_eq!(origin_of("Call Subroutine(fact)"), o);
    assert_eq!(origin_of("Append To Array"), o);
    assert_eq!(origin_of("Array Slice"), o);
}

fn stacks_empty(src: &str, opts: Options) {
    let out = compile(src, opts).output.unwrap();
    let mut d = Diagnostics::new();
    let p = parse_workshop(&out, 0, &mut d);
    let o = simulate(&p, &Config::default());
    let msgs: Vec<String> = o.effects.iter().map(|e| format!("{e:?}")).collect();
    assert!(msgs.iter().any(|m| m.contains("DONE ok")), "{msgs:#?}");
    // The 0 a stack starts as stays under what is pushed (E34); pushes and
    // pops work from the end, so nothing reads it.
    let zero = |v: &Value| matches!(v, Value::Num(n) if *n == 0.0);
    let empty = |v: &Value| match v {
        Value::Array(a) => a.is_empty() || (a.len() == 1 && zero(&a[0])),
        v => zero(v),
    };
    for (n, v) in &o.globals {
        if n == "_stack" {
            assert!(empty(v), "global stack left: {v:?}");
        }
    }
    for p in &o.players {
        for (n, v) in p {
            if n == "_stack" {
                assert!(empty(v), "player stack left: {v:?}");
            }
        }
    }
}

#[test]
fn the_stacks_are_empty_after_the_behaviour_program() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/behaviour/recursion_spill.ovr");
    let src = std::fs::read_to_string(path).unwrap();
    stacks_empty(&src, Options::default());
    stacks_empty(
        &src,
        Options {
            optimize: false,
            ..Options::default()
        },
    );
}

/// The `For` counter is read by the loop itself, after the body: a call
/// in the body re-entering the subroutine must save it. rc.1 accepted
/// this program and ran the outer loop once (4 calls, not 7).
#[test]
fn a_for_counter_is_saved_across_the_call() {
    let src = r#"
global depth: Number = 0;
global calls: Number = 0;
#[subroutine(global)]
fn rep() {
    calls += 1;
    if depth >= 2 {
        return;
    }
    depth += 1;
    for i in 0..2 {
        rep();
    }
    depth -= 1;
}
rule "go" { rep(); }
"#;
    for optimize in [true, false] {
        let out = compile(
            src,
            Options {
                optimize,
                ..Options::default()
            },
        )
        .output
        .unwrap();
        let mut d = Diagnostics::new();
        let p = parse_workshop(&out, 0, &mut d);
        let o = simulate(&p, &Config::default());
        let calls = o
            .globals
            .iter()
            .find(|(n, _)| n == "calls")
            .map(|(_, v)| v.clone());
        assert!(
            matches!(calls, Some(Value::Num(n)) if n == 7.0),
            "{calls:?}
{out}"
        );
    }
}

/// The saved values of the only spill of `src`, as (binding name or path,
/// path, copy_of name) for the debugger.
fn saved(src: &str) -> Vec<(Option<String>, String, Option<String>)> {
    let c = compile(
        src,
        Options {
            debug_info: true,
            ..Options::default()
        },
    );
    let d = c.debug.expect("debug info");
    assert_eq!(d.spills.len(), 1, "{:?}", d.spills);
    let name = |b: Option<u32>| b.map(|b| d.bindings[b as usize].name.clone());
    (d.spills[0].values.iter())
        .map(|v| {
            assert!(v.binding.is_none() || v.copy_of.is_none(), "{v:?}");
            (name(v.binding), v.path.clone(), name(v.copy_of))
        })
        .collect()
}

#[test]
fn a_temporary_copy_shows_as_its_binding() {
    // `fact` saves `_t = n`, copied before the argument write `n -= 1`.
    assert_eq!(saved(FACT), [(None, String::new(), Some("n".to_string()))]);
}

#[test]
fn a_computed_temporary_is_not_a_copy() {
    let src = r#"
global out: Number = 0;
#[subroutine(global)]
fn f(n: Number) -> Number {
    if n <= 1 {
        return 1;
    }
    (n * 2) * f(n - 1)
}
rule "go" { out = f(4); }
"#;
    let v = saved(src);
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(
        (v[0].0.as_deref(), v[0].2.as_deref()),
        (None, None),
        "{v:?}"
    );
}

#[test]
fn a_value_saved_itself_has_no_copy() {
    let src = r#"
global out: Number = 0;
#[subroutine(global)]
fn f(n: Number) -> Number {
    if n <= 1 {
        return 1;
    }
    let r = f(n - 1);
    n * r
}
rule "go" { out = f(4); }
"#;
    let v = saved(src);
    assert!(
        v.iter()
            .any(|(b, p, c)| b.as_deref() == Some("n") && p.is_empty() && c.is_none()),
        "{v:?}"
    );
    assert!(v.iter().all(|(_, _, c)| c.is_none()), "{v:?}");
}

#[test]
fn a_copied_struct_field_names_its_leaf() {
    let src = r#"
global out: Number = 0;
struct P {
    x: Number,
    y: Number,
}
#[subroutine(global)]
fn f(p: P) -> Number {
    if p.x <= 1 {
        return 1;
    }
    p.x * f(P { x: p.x - 1, y: p.y })
}
rule "go" { out = f(P { x: 4, y: 1 }); }
"#;
    // The argument writes overwrite `p.x`, so it is copied first.
    let v = saved(src);
    assert!(
        v.contains(&(None, "x".to_string(), Some("p".to_string()))),
        "{v:?}"
    );
}
