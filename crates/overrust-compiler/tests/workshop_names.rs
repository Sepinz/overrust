//! Every name in the Workshop text is one the Workshop accepts: ASCII
//! letters, digits or `_`, at most 32 of them (E0302). OverRust names may
//! hold any letter; what the compiler names after them (F2's subroutines
//! under `--goal size`, a method's `Struct_method`, the variables of
//! parameters and locals) keeps only what the Workshop takes. The second
//! review of de573d5b found F2 writing `café` and `Zähler_add`.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::simulate;

const MAX_NAME_LEN: usize = 32;

fn size() -> Options {
    Options {
        goal: Goal::Size,
        ..Options::default()
    }
}

fn program(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

fn output(src: &str, opts: Options) -> Program {
    let (c, _) = compile_str("t.ovr", src, opts);
    assert!(!c.diags.has_errors(), "{:?}", c.diags.list);
    program(&c.output.expect("compiles"))
}

/// The names in `p` the Workshop does not accept.
fn bad_names(p: &Program) -> Vec<String> {
    let ok = |n: &str| {
        !n.is_empty()
            && n.len() <= MAX_NAME_LEN
            && !n.as_bytes()[0].is_ascii_digit()
            && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    (p.subroutine_names.iter())
        .chain(&p.global_names)
        .chain(&p.player_names)
        .flatten()
        .filter(|n| !ok(n))
        .cloned()
        .collect()
}

/// The default and the `--goal size` builds of `src` act alike in every
/// scenario; the size build's subroutines are returned, sorted.
fn size_names(src: &str) -> Vec<String> {
    let default = output(src, Options::default());
    let small = output(src, size());
    assert_eq!(bad_names(&default), Vec::<String>::new());
    assert_eq!(bad_names(&small), Vec::<String>::new());
    for s in ScenarioSet::parse("all").expect("scenarios").list() {
        let cfg = s.config(500);
        let (a, b) = (simulate(&default, &cfg), simulate(&small, &cfg));
        assert!(!a.effects.is_empty(), "the program does nothing");
        assert_eq!(difference(&a, &b), None, "world {}", s.name);
    }
    let mut names: Vec<String> = small.subroutine_names.into_iter().flatten().collect();
    names.sort();
    names
}

#[test]
fn a_function_with_a_non_ascii_name_is_made_a_subroutine_with_an_ascii_one() {
    // The review's `n14_names.ovr`.
    let src = "global one: Number = 0;\nglobal seen: Number = 0;\n\
        fn café(k: Number) { seen += k * 3 + one; \
        small_message(all_players(), format!(\"cafe {} {}\", k, seen)); \
        small_message(all_players(), format!(\"cafe2 {} {}\", k * 2, seen * 2)); }\n\
        fn r#match(k: Number) { seen += k * 5 + one; \
        small_message(all_players(), format!(\"match {} {}\", k, seen)); \
        small_message(all_players(), format!(\"match2 {} {}\", k * 7, seen * 3)); }\n\
        rule \"Setup\" { one = 1; }\n\
        rule \"Join\" on each_player(team: All, player: All) { wait(0.2); \
        café(slot_of(event_player())); café(slot_of(event_player()) + 10); \
        r#match(slot_of(event_player()) + 3); r#match(slot_of(event_player()) + 30); }\n";
    assert_eq!(size_names(src), ["caf", "match"]);
    // Taken already: numbered.
    let taken = src.replace(
        "rule \"Setup\" { one = 1; }",
        "#[subroutine]\nfn caf() { one = 1; }\nrule \"Setup\" { caf(); wait(0.1); caf(); }",
    );
    assert_eq!(size_names(&taken), ["caf", "caf_2", "match"]);
}

#[test]
fn a_method_of_a_struct_with_a_non_ascii_name_is_made_one_with_an_ascii_name() {
    // The review's `n14c_method_name.ovr`.
    let src = "global one: Number = 0;\nglobal seen: Number = 0;\n\
        struct Zähler { n: Number }\n\
        impl Zähler { fn add(self, k: Number) { seen += self.n * k + one; \
        small_message(all_players(), format!(\"add {} {}\", k, seen)); \
        small_message(all_players(), format!(\"add2 {} {}\", k * 3, seen * 2)); } }\n\
        rule \"Setup\" { one = 1; }\n\
        rule \"Join\" on each_player(team: All, player: All) { wait(0.2); \
        let z = Zähler { n: slot_of(event_player()) + one }; z.add(2); \
        z.add(slot_of(event_player()) + 5); }\n";
    assert_eq!(size_names(src), ["Zhler_add"]);
}

#[test]
fn a_declared_subroutine_with_a_non_ascii_name_is_refused() {
    // The review's `n14b_user_sub.ovr`, and a method's `Struct_method`,
    // which no goal may write as it is.
    for src in [
        "global seen: Number = 0;\n#[subroutine]\nfn café(k: Number) { seen += k; }\n\
         rule \"Join\" on each_player(team: All, player: All) { café(1); café(2); }\n",
        "global seen: Number = 0;\nstruct Zähler { n: Number }\n\
         impl Zähler { #[subroutine]\nfn add(self, k: Number) { seen += self.n * k; } }\n\
         rule \"Join\" on each_player(team: All, player: All) { let z = Zähler { n: 1 }; z.add(2); z.add(3); }\n",
        // A long struct variable's name, cut for its fields' variables:
        // cut inside `ü`, it was a crash.
        "struct S { abc: Number, d: Number }\nglobal ganz_langer_name_fuer_den_ortüüüü: S = S { abc: 1, d: 2 };\n\
         rule \"R\" { wait(0.1); small_message(all_players(), format!(\"{}\", ganz_langer_name_fuer_den_ortüüüü.abc)); }\n",
    ] {
        for opts in [Options::default(), size()] {
            let (c, _) = compile_str("t.ovr", src, opts);
            assert!(
                c.diags.list.iter().any(|d| d.code == "E0302"),
                "{:?}",
                c.diags.list
            );
        }
    }
}

#[test]
fn the_variables_of_fields_with_non_ascii_names_have_ascii_names() {
    // A struct variable takes a Workshop variable per field, named after
    // the path to it: `o_wärme` was written as it is at every goal.
    let src = "struct Innen { tiefe: Number, länge: Number }\n\
        struct Ort { wärme: Number, innen: Innen }\n\
        global o: Ort = Ort { wärme: 1, innen: Innen { tiefe: 2, länge: 3 } };\n\
        player mine: Ort = Ort { wärme: 4, innen: Innen { tiefe: 5, länge: 6 } };\n\
        global ganz_langer_name_fuer_den_ort: Ort = Ort { wärme: 1, innen: Innen { tiefe: 2, länge: 3 } };\n\
        rule \"R\" on each_player(team: All, player: All) { wait(0.1); o.innen.länge += 1; mine.wärme += o.wärme; \
        small_message(all_players(), format!(\"{} {} {}\", o.innen.länge, mine.wärme, \
        ganz_langer_name_fuer_den_ort.innen.länge)); }\n";
    for opts in [Options::default(), size()] {
        let p = output(src, opts);
        assert_eq!(bad_names(&p), Vec::<String>::new());
        let globals: Vec<&str> = p
            .global_names
            .iter()
            .flatten()
            .map(String::as_str)
            .collect();
        assert!(
            globals.contains(&"o_wrme") && globals.contains(&"o_innen_lnge"),
            "{globals:?}"
        );
        assert!(p.player_names.iter().flatten().any(|n| n == "mine_wrme"));
    }
}

#[test]
fn two_fields_whose_variables_would_share_a_name_have_a_name_each() {
    // `größe` and `grße` both keep `gre`; `v.a_b` and `v_a.b` are both
    // `v_a_b`, which was written twice.
    for (src, names) in [
        (
            "struct S { größe: Number, grße: Number }\nglobal v: S = S { größe: 1, grße: 2 };\n\
             rule \"R\" { wait(0.1); v.größe += 1; small_message(all_players(), format!(\"{} {}\", v.größe, v.grße)); }\n",
            vec!["v_gre", "v_gre_2"],
        ),
        // A third: `_2` is taken, so `_3`.
        (
            "struct S { größe: Number, grße: Number, gröe: Number }\nglobal v: S = S { größe: 1, grße: 2, gröe: 3 };\n\
             rule \"R\" { wait(0.1); v.größe += v.gröe; small_message(all_players(), format!(\"{} {}\", v.größe, v.grße)); }\n",
            vec!["v_gre", "v_gre_2", "v_gre_3"],
        ),
        (
            "struct P { b: Number }\nstruct Q { a_b: Number }\nglobal v_a: P = P { b: 1 };\nglobal v: Q = Q { a_b: 2 };\n\
             rule \"R\" { wait(0.1); v.a_b += 1; small_message(all_players(), format!(\"{} {}\", v_a.b, v.a_b)); }\n",
            vec!["v_a_b", "v_a_b_2"],
        ),
    ] {
        for opts in [Options::default(), size()] {
            let p = output(src, opts);
            assert_eq!(bad_names(&p), Vec::<String>::new());
            let globals: Vec<&str> = p
                .global_names
                .iter()
                .flatten()
                .map(String::as_str)
                .collect();
            assert_eq!(globals, names);
        }
        let (default, small) = (output(src, Options::default()), output(src, size()));
        assert_eq!(default.global_names, small.global_names);
    }
}

/// The messages of `src`'s errors at the default goal and at size; they
/// must be the same.
fn errors(src: &str) -> Vec<(&'static str, String)> {
    let said = |opts| {
        let (c, _) = compile_str("t.ovr", src, opts);
        (c.diags.list.iter())
            .filter(|d| d.code.starts_with('E'))
            .map(|d| (d.code, d.message.clone()))
            .collect::<Vec<_>>()
    };
    let at_default = said(Options::default());
    assert_eq!(at_default, said(size()));
    at_default
}

#[test]
fn a_field_s_variable_never_takes_a_name_the_user_wrote() {
    // `v.a_b` would be stored in `v_a_b`, which the user named: refused
    // (E0303), as it was before fields' variables were numbered, for a
    // global or a player variable of that name, in the user's words.
    for decl in ["global v_a_b: Number = 5;", "player v_a_b: Number = 5;"] {
        let src = format!(
            "struct Q {{ a_b: Number }}\n{decl}\nglobal v: Q = Q {{ a_b: 2 }};\n\
             rule \"R\" {{ wait(0.1); v.a_b += 1; small_message(all_players(), format!(\"{{}}\", v.a_b)); }}\n"
        );
        let said = errors(&src);
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(said[0].0, "E0303");
        assert!(
            said[0].1.contains("`v.a_b`") && said[0].1.contains("`v_a_b`"),
            "{said:?}"
        );
    }
    // A field whose name is not ASCII: the message names the field as
    // written, not only the name made of it.
    let src = "struct S { größe: Number }\nplayer v: S = S { größe: 1 };\nglobal v_gre: Number = 3;\n\
         rule \"R\" on each_player(team: All, player: All) { wait(0.1); event_player().v.größe += v_gre; }\n";
    let said = errors(src);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, "E0303");
    assert!(said[0].1.contains("`v.größe`"), "{said:?}");
}

#[test]
fn a_field_meeting_a_name_of_another_kind_is_told_what_it_meets() {
    // Only a variable of the field's own kind shares its Workshop name;
    // a player variable or a constant of the name is refused too, and
    // the message says which it is.
    for (decl, what) in [
        ("global v_a_b: Number = 5;", None),
        ("player v_a_b: Number = 5;", Some("player variable")),
        ("const v_a_b: Number = 5;", Some("constant")),
    ] {
        let src = format!(
            "struct Q {{ a_b: Number }}\n{decl}\nglobal v: Q = Q {{ a_b: 2 }};\nrule \"R\" {{ wait(0.1); }}\n"
        );
        let message = match what {
            None => "`v.a_b` and `v_a_b` would share a Workshop variable's name".to_string(),
            Some(w) => format!(
                "`v.a_b` would be stored in a Workshop variable named `v_a_b`, the name of your {w} `v_a_b`"
            ),
        };
        assert_eq!(errors(&src), [("E0303", message)], "{decl}");
    }
}

#[test]
fn an_enum_with_data_meeting_a_name_is_told_in_the_user_s_words() {
    // The variables of an enum with data are named after it (`st_tag`,
    // `st_s0`): the compiler's `tag` and `s0` are not the user's, so the
    // message names the variable, or the field, holding the enum.
    let enum_ = "enum Zust { Ruhe, Jagd { ziel: Number } }\n";
    for (decls, said_of) in [
        (
            "global st: Zust = Zust::Ruhe;\nglobal st_tag: Number = 7;",
            "`st` and `st_tag` would share a Workshop variable's name",
        ),
        (
            "player st: Zust = Zust::Ruhe;\nplayer st_s0: Number = 7;",
            "`st` and `st_s0` would share a Workshop variable's name",
        ),
        (
            "struct Q { e: Zust }\nglobal v: Q = Q { e: Zust::Ruhe };\nglobal v_e_s0: Number = 7;",
            "`v.e` and `v_e_s0` would share a Workshop variable's name",
        ),
    ] {
        let src = format!("{enum_}{decls}\nrule \"R\" {{ wait(0.1); }}\n");
        let said = errors(&src);
        assert_eq!(said, [("E0303", said_of.to_string())]);
        // The note says why: the enum's variables are named after it.
        let (c, _) = compile_str("t.ovr", &src, Options::default());
        assert!(
            c.diags.list[0]
                .notes
                .iter()
                .any(|n| n.contains("holds a `Zust`, an enum with data")),
            "{:?}",
            c.diags.list[0]
        );
    }
}

#[test]
fn a_number_given_to_a_field_s_variable_skips_the_names_the_user_wrote() {
    // `v_gre_2` is the user's: the second leaf takes `v_gre_3`.
    let src = "struct S { größe: Number, grße: Number }\nglobal v_gre_2: Number = 7;\n\
         global v: S = S { größe: 1, grße: 2 };\n\
         rule \"R\" { wait(0.1); v.größe += 1; small_message(all_players(), format!(\"{} {} {}\", v.größe, v.grße, v_gre_2)); }\n";
    for opts in [Options::default(), size()] {
        let p = output(src, opts);
        let globals: Vec<&str> = p
            .global_names
            .iter()
            .flatten()
            .map(String::as_str)
            .collect();
        assert_eq!(globals, ["v_gre_2", "v_gre", "v_gre_3"]);
    }
    // Nor a name that is not a variable's (a constant, which has no
    // Workshop variable): every name the user wrote is skipped.
    let src = "struct S { größe: Number, grße: Number }\nconst v_gre_2: Number = 7;\n\
         global v: S = S { größe: 1, grße: 2 };\n\
         rule \"R\" { wait(0.1); v.größe += v_gre_2; small_message(all_players(), format!(\"{} {}\", v.größe, v.grße)); }\n";
    for opts in [Options::default(), size()] {
        let p = output(src, opts);
        let globals: Vec<&str> = p
            .global_names
            .iter()
            .flatten()
            .map(String::as_str)
            .collect();
        assert_eq!(globals, ["v_gre", "v_gre_3"]);
    }
}

#[test]
fn player_variables_whose_fields_meet_have_a_name_each() {
    // The first declared keeps the name.
    let src = "struct P { b: Number }\nstruct Q { a_b: Number }\n\
         player w: Q = Q { a_b: 2 };\nplayer w_a: P = P { b: 1 };\n\
         rule \"R\" on each_player(team: All, player: All) { wait(0.1); event_player().w.a_b += event_player().w_a.b; \
         small_message(all_players(), format!(\"{}\", event_player().w.a_b)); }\n";
    for opts in [Options::default(), size()] {
        let p = output(src, opts);
        let players: Vec<&str> = p
            .player_names
            .iter()
            .flatten()
            .map(String::as_str)
            .collect();
        assert_eq!(players, ["w_a_b", "w_a_b_2"]);
        assert!(p.global_names.iter().flatten().all(|n| !n.starts_with('w')));
    }
}

#[test]
fn a_method_s_subroutine_named_as_a_function_s_is_numbered() {
    // `S.m` is `S_m`, and so is `fn S_m`, which keeps it: both were
    // written `S_m`, every call `Call Subroutine(S_m)`.
    let src = "global seen: Number = 0;\nstruct S { n: Number }\n\
         impl S { #[subroutine]\nfn m(self, k: Number) { seen += self.n * k; } }\n\
         #[subroutine]\nfn S_m() { seen += 100; }\n\
         rule \"R\" on each_player(team: All, player: All) { let z = S { n: 1 }; z.m(2); z.m(3); S_m(); S_m(); \
         small_message(all_players(), format!(\"{}\", seen)); }\n";
    for opts in [Options::default(), size()] {
        let (c, _) = compile_str("t.ovr", src, opts);
        let text = c.output.expect("compiles");
        let p = program(&text);
        assert_eq!(
            p.subroutine_names.iter().flatten().collect::<Vec<_>>(),
            ["S_m", "S_m_2"]
        );
        // The function keeps its name: its calls are `S_m`'s; the
        // method's are `S_m_2`'s.
        assert_eq!(text.matches("Call Subroutine(S_m)").count(), 2, "{text}");
        assert_eq!(text.matches("Call Subroutine(S_m_2)").count(), 2, "{text}");
    }
    // Two functions of one name are refused as before (E0303): two names
    // the user wrote never meet.
    let src = "#[subroutine]\nfn a() { }\n#[subroutine]\nfn a() { }\nrule \"R\" { a(); }\n";
    assert!(errors(src).iter().any(|e| e.0 == "E0303"));
}

#[test]
fn a_subroutine_named_after_a_function_is_not_led_by_an_underscore() {
    // `ß` keeps nothing and `é1x` a digit first: `_` and `_1x` were
    // written, which the debugger takes for the compiler's own.
    let src = "global one: Number = 0;\nglobal seen: Number = 0;\n\
         fn ß(k: Number) { seen += k * 3 + one; small_message(all_players(), format!(\"a {} {}\", k, seen)); \
         small_message(all_players(), format!(\"b {} {}\", k * 2, seen * 2)); }\n\
         fn é1x(k: Number) { seen += k * 5 + one; small_message(all_players(), format!(\"c {} {}\", k, seen)); \
         small_message(all_players(), format!(\"d {} {}\", k * 7, seen * 3)); }\n\
         rule \"Setup\" { one = 1; }\n\
         rule \"Join\" on each_player(team: All, player: All) { wait(0.2); ß(slot_of(event_player())); \
         ß(slot_of(event_player()) + 10); é1x(slot_of(event_player()) + 3); é1x(slot_of(event_player()) + 30); }\n";
    assert_eq!(size_names(src), ["f", "f_1x"]);
    let p = output(src, size());
    assert!(
        (p.player_names.iter().flatten()).all(|n| !n.starts_with('_')),
        "{:?}",
        p.player_names
    );
}
