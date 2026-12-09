//! Phase II B2: the name an option test binds reads the tested variable
//! itself when nothing in its scope can change it, and keeps a copy when
//! anything might: a write, a wait (other rules write globals and player
//! variables then), a call (a function may write it, a subroutine may
//! wait), a loop, or a parameter that stands for the caller's variable.
//! Whether the behaviour is right is `tests/behaviour/option_direct.ovr`;
//! this checks the output has the copy exactly where it must.

use overrust_compiler::{Options, compile_str};

const HEAD: &str = "
global target: Option<Player> = None;
global n: Number = 0;
#[subroutine]
fn sub() { n += 1; }
fn clear() { target = None; }
fn after(p: Player) -> Number { target = None; health(p) }
fn read_param(o: Option<Player>) { if let Some(p) = o { target = None; n = health(p); } }
";

fn compile(rule: &str) -> String {
    let src = format!("{HEAD}\nrule \"R\" {{\n{rule}\n}}\n");
    let (c, _) = compile_str("t.ovr", &src, Options::default());
    c.output
        .unwrap_or_else(|| panic!("does not compile:\n{rule}\n{:?}", c.diags.list))
}

/// Whether `out` copies variable `var` (`x = Global.var;`).
fn copies_var(out: &str, var: &str) -> bool {
    let tail = format!("= Global.{var};");
    out.lines().any(|l| l.trim_end().ends_with(&tail))
}

/// Whether the rule copies the tested variable `target`.
fn copies(rule: &str) -> bool {
    copies_var(&compile(rule), "target")
}

#[track_caller]
fn direct(rule: &str) {
    assert!(!copies(rule), "copied, but nothing changes it:\n{rule}");
}

#[track_caller]
fn copied(rule: &str) {
    assert!(copies(rule), "not copied, but it may change:\n{rule}");
}

#[test]
fn if_let_reads_in_place() {
    direct("if let Some(p) = target { n = health(p); }");
    direct("if let Some(p) = target { n = health(p); } else { n = 0; }");
    // Only the `then` block holds the name: the `else` may do anything.
    direct("if let Some(p) = target { n = health(p); } else { wait(1); target = None; }");
    direct("if let Some(p) = (target) { n = health(p); }");
}

#[test]
fn if_let_copies_when_the_body_may_change_it() {
    copied("if let Some(p) = target { target = None; n = health(p); }");
    copied("if let Some(p) = target { target = Some(p); n = health(p); }");
    copied("if let Some(p) = target { wait(1); n = health(p); }");
    copied("if let Some(p) = target { wait_until(n > 0, 5); n = health(p); }");
    copied("if let Some(p) = target { sub(); n = health(p); }");
    copied("if let Some(p) = target { clear(); n = health(p); }");
    copied("if let Some(p) = target { n = after(p); }");
    copied("if let Some(p) = target { for i in 0..2 { n += i; } n = health(p); }");
    copied("if let Some(p) = target { while n < 3 { n += 1; } n = health(p); }");
    copied("if let Some(p) = target { if n > 1 { target = None; } n = health(p); }");
}

#[test]
fn if_let_copies_a_parameter_standing_for_a_variable() {
    // The parameter reads the caller's variable; the body writes that
    // variable under its own name.
    copied("read_param(target);");
}

#[test]
fn let_else_reads_in_place_when_the_rest_cannot_change_it() {
    direct("{ let Some(q) = target else { return; }; n = health(q); }");
    // The rest of the block, not of the rule.
    direct("{ let Some(q) = target else { return; }; n = health(q); } wait(1); target = None;");
}

#[test]
fn let_else_copies_when_the_rest_may_change_it() {
    copied("let Some(q) = target else { return; }; wait(1); n = health(q);");
    copied("let Some(q) = target else { return; }; target = None; n = health(q);");
    copied("let Some(q) = target else { return; }; sub(); n = health(q);");
    copied("let Some(q) = target else { return; }; clear(); n = health(q);");
    copied("let Some(q) = target else { return; }; for i in 0..2 { n += i; } n = health(q);");
    copied("let Some(q) = target else { return; }; if n > 1 { wait(1); } n = health(q);");
}

#[test]
fn match_reads_in_place_when_its_arm_cannot_change_it() {
    direct("match target { Some(m) => { n = health(m); } None => { n = 0; } }");
    // The arm that does not hold the name may do anything.
    direct("match target { Some(m) => { n = health(m); } None => { wait(1); target = None; } }");
}

#[test]
fn match_copies_when_its_arm_may_change_it() {
    copied("match target { Some(m) => { target = None; n = health(m); } None => {} }");
    copied("match target { Some(m) => { wait(1); n = health(m); } None => {} }");
    copied("match target { Some(m) => { sub(); n = health(m); } None => {} }");
    copied("match target { Some(m) => { clear(); n = health(m); } None => {} }");
}

#[test]
fn values_read_in_place_unless_they_call() {
    direct("n = match target { Some(m) => health(m), None => 0 };");
    direct("n = if let Some(m) = target { health(m) } else { 0 };");
    copied("n = match target { Some(m) => after(m), None => 0 };");
    copied("n = if let Some(m) = target { after(m) } else { 0 };");
}

/// Whether `out` copies one temporary into another (`_tmp1 = _tmp0;`).
fn copies_local(out: &str) -> bool {
    out.lines().any(|l| {
        let l = l.trim();
        l.starts_with("Global._tmp") && l.contains(" = Global._tmp") && l.ends_with(';')
    })
}

#[test]
fn a_local_source_follows_the_same_rule() {
    // The local `o` is copied from `target` by its own `let`; the name
    // then reads the local itself, or a copy of it.
    let head = "let o: Option<Player> = target; ";
    let out = compile(&format!("{head}if let Some(p) = o {{ n = health(p); }}"));
    assert!(!copies_local(&out), "{out}");
    let out = compile(&format!(
        "{head}if let Some(p) = o {{ o = None; n = health(p); }}"
    ));
    assert!(copies_local(&out), "{out}");
    // Folded into `target` here, so the name's copy is of `target`.
    let out = compile(&format!(
        "{head}if let Some(p) = o {{ wait(1); n = health(p); }}"
    ));
    assert!(copies_var(&out, "target") && !out.contains("_tmp"), "{out}");
}
