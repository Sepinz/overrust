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
    compile_with(rule, Options::default())
}

/// Without the passes that take a local away again after it was made.
fn compile_as_lowered(rule: &str) -> String {
    let passes = ["dead-temp", "copy-coalesce", "tmp-forward"]
        .into_iter()
        .fold(Options::default().passes, |p, name| p.without(name));
    compile_with(
        rule,
        Options {
            passes,
            ..Options::default()
        },
    )
}

fn compile_with(rule: &str, opts: Options) -> String {
    let src = format!("{HEAD}\nrule \"R\" {{\n{rule}\n}}\n");
    let (c, _) = compile_str("t.ovr", &src, opts);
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
    let out = compile_as_lowered(&format!(
        "{head}if let Some(p) = o {{ o = None; n = health(p); }}"
    ));
    assert!(copies_local(&out), "{out}");
    // Folded into `target` here, so the name's copy is of `target`.
    let out = compile(&format!(
        "{head}if let Some(p) = o {{ wait(1); n = health(p); }}"
    ));
    assert!(copies_var(&out, "target") && !out.contains("_tmp"), "{out}");
}

/// Compiles `src` as it is and whether it copies `target`.
fn copies_src(src: &str) -> bool {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let out = c.output.unwrap_or_else(|| {
        panic!(
            "does not compile:
{src}
{:?}",
            c.diags.list
        )
    });
    copies_var(&out, "target")
}

const STRUCT_HEAD: &str = "
global target: Option<Player> = None;
global n: Number = 0;
global pos: Vector = vector(0, 0, 0);
struct S { a: Number }
impl S {
    fn clear(&self) -> Number { target = None; self.a }
    fn pause(&self) { wait(1); }
    fn quiet(&self) -> Number { self.a }
}
";

#[test]
fn actions_that_keep_reading_their_arguments_keep_the_copy() {
    // The action reads `x` (here `target`) on later ticks, after `target`
    // is cleared.
    copied("if let Some(x) = target { chase_global_var_over_time(n, health(x), 1); }");
    copied(
        "if let Some(x) = target { create_hud_text(visible_to: all_players(), header: x,          location: HudLocation::Left, sort_order: 1); }",
    );
}

#[test]
fn actions_that_write_a_variable_by_name_keep_the_copy() {
    copied("if let Some(x) = target { set_global_var(target, null); n = health(x); }");
    copied(
        "if let Some(x) = target { modify_global_var(target, Operation::Add, 1); n = health(x); }",
    );
    copied("if let Some(x) = target { chase_global_var_at_rate(target, null, 1); n = health(x); }");
    copied("let Some(x) = target else { return; }; set_global_var(target, null); n = health(x);");
}

#[test]
fn a_player_variable_written_by_name_keeps_the_copy() {
    let src = "player mark: Option<Player> = None;
player n: Number = 0;
rule \"P\" on each_player {
    if let Some(x) = mark {
        set_player_var(all_players(), mark, null);
        n = health(x);
    }
}";
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
    assert!(
        out.lines()
            .any(|l| l.trim_end().ends_with("= Event Player.mark;")),
        "{out}"
    );
}

#[test]
fn methods_of_structs_bound_in_the_scope_keep_the_copy() {
    let rule = |body: &str| {
        format!(
            "{STRUCT_HEAD}
rule \"R\" {{
{body}
}}
"
        )
    };
    assert!(copies_src(&rule(
        "if let Some(x) = target { let s = S { a: 1 }; n = s.clear(); n = health(x); }"
    )));
    assert!(copies_src(&rule(
        "let Some(x) = target else { return; }; let s = S { a: 1 }; s.pause(); n = health(x);"
    )));
    // Every method of that name does nothing of the sort: read in place.
    assert!(!copies_src(&rule(
        "if let Some(x) = target { let s = S { a: 1 }; n = s.quiet(); n = health(x); }"
    )));
}

#[test]
fn catalog_actions_in_method_syntax_are_seen() {
    let player = |body: &str| {
        let src = format!(
            "player mark: Option<Player> = None;\nplayer pn: Number = 0;\n\
             rule \"P\" on each_player {{\n{body}\n}}\n"
        );
        let (c, _) = compile_str("t.ovr", &src, Options::default());
        let out = c
            .output
            .unwrap_or_else(|| panic!("does not compile:\n{src}\n{:?}", c.diags.list));
        out.lines()
            .any(|l| l.trim_end().ends_with("= Event Player.mark;"))
    };
    // Writes the variable it is given by name.
    assert!(player(
        "if let Some(x) = mark { event_player().set_player_var(mark, null); pn = health(x); }"
    ));
    assert!(player(
        "if let Some(x) = mark { all_players().set_player_var(mark, null); pn = health(x); }"
    ));
    // Keeps reading its arguments after the scope.
    assert!(player(
        "if let Some(x) = mark { event_player().start_facing(direction_towards(eye_position(event_player()), x), 100); }"
    ));
    // Nothing of the kind: read in place.
    assert!(!player("if let Some(x) = mark { pn = health(x); }"));
}

#[test]
fn a_for_loop_reads_an_array_live_only_where_a_method_form_action_cannot_write_it() {
    let uses_copy = |body: &str| {
        let src = format!(
            "player parr: [Number] = [];\nglobal n: Number = 0;\n\
             rule \"F\" on each_player {{\n{body}\n}}\n"
        );
        let (c, _) = compile_str("t.ovr", &src, Options::default());
        let out = c
            .output
            .unwrap_or_else(|| panic!("does not compile:\n{src}\n{:?}", c.diags.list));
        out.lines()
            .any(|l| l.trim_end().ends_with("= Event Player.parr;"))
    };
    assert!(uses_copy(
        "for v in parr { all_players().set_player_var(parr, []); n += v; }"
    ));
    assert!(uses_copy(
        "for v in parr { set_player_var(all_players(), parr, []); n += v; }"
    ));
    assert!(!uses_copy("for v in parr { n += v; }"));
}

#[test]
fn a_method_name_of_any_struct_counts_whatever_the_receiver_is() {
    let head = "
global target: Option<Player> = None;
global n: Number = 0;
global m: Number = 0;
struct A { a: Number }
struct B { b: Number }
impl A { fn go(&self) -> Number { self.a } }
impl B { fn go(&self) -> Number { target = None; self.b } }
fn helper(p: B) -> Number { let k = p.go(); k + 1 }
";
    // A struct local shadowed in the scope by another type.
    let shadow = format!(
        "{head}rule \"R\" {{ let s = A {{ a: 1 }}; m = s.go();
         if let Some(x) = target {{ let s = B {{ b: 2 }}; m = s.go(); n = health(x); }} }}"
    );
    assert!(copies_src(&shadow));
    // A parameter named like a local of the caller, of another type.
    let leak = format!(
        "{head}rule \"R\" {{ let p = A {{ a: 1 }}; m = p.go();
         if let Some(x) = target {{ m = helper(B {{ b: 2 }}); n = health(x); }} }}"
    );
    assert!(copies_src(&leak));
    // No method of that name anywhere: read in place.
    let none = format!("{head}rule \"R\" {{ if let Some(x) = target {{ n = health(x); }} }}");
    assert!(!copies_src(&none));
}

#[test]
fn a_self_path_in_a_called_method_is_every_method_of_its_name() {
    let src = "
global target: Option<Player> = None;
global n: Number = 0;
global m: Number = 0;
struct B { b: Number }
impl B {
    fn clear() -> Number { target = None; 7 }
    fn run(&self) -> Number { let k = Self::clear(); k + self.b }
}
rule \"R\" {
    if let Some(x) = target { let s = B { b: 2 }; m = s.run(); n = health(x); }
}";
    assert!(copies_src(src));
    // The associated function called by its type's name, from a rule.
    let named = src.replace("let s = B { b: 2 }; m = s.run();", "m = B::clear();");
    assert!(copies_src(&named));
}

#[test]
fn an_assignment_through_a_name_that_is_a_struct_here_but_a_player_there_counts() {
    // In `clr`, `p` is a player and `p.mark` a player variable. In the
    // rule, `p` is a struct: the field's root must not be taken as `p`.
    let src = "
player mark: Option<Player> = None;
player pn: Number = 0;
struct S { a: Number }
fn clr(p: Player) { p.mark = None; }
rule \"P\" on each_player {
    let p = S { a: 1 };
    if let Some(x) = mark { clr(event_player()); pn = health(x); }
}";
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
    assert!(
        out.lines()
            .any(|l| l.trim_end().ends_with("= Event Player.mark;")),
        "{out}"
    );
}
