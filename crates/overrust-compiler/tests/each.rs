//! `#[each]` (Phase II B5): compile-time expansion of rules, variables,
//! functions and constants.

use overrust_compiler::{Options, compile_str};
use std::path::Path;

/// A diagnostic as (code, message, notes).
type Diag = (&'static str, String, Vec<String>);

fn build(src: &str) -> (Option<String>, Vec<Diag>) {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let diags = c
        .diags
        .list
        .iter()
        .map(|d| (d.code, d.message.clone(), d.notes.clone()))
        .collect();
    (c.output, diags)
}

fn ok(src: &str) -> String {
    let (out, diags) = build(src);
    out.unwrap_or_else(|| panic!("{diags:?}"))
}

fn codes(src: &str) -> Vec<&'static str> {
    build(src).1.into_iter().map(|d| d.0).collect()
}

#[test]
fn rules_variables_functions_and_consts_expand() {
    let out = ok(
        "#[each(team: Team1 | Team2)]\nglobal score_{team}: Number = 0;\n\
        #[each(team: Team1 | Team2)]\nplayer kills_{team}: Number = 0;\n\
        #[each(team: Team1 | Team2)]\nconst GOAL_{team}: Number = 3;\n\
        #[each(team: Team1 | Team2)]\nfn point_{team}(n: Number) { score_{team} += n; }\n\
        #[each(team: Team1 | Team2)]\nrule \"{team} scores\" on final_blow(team: team, player: All) {\n\
            point_{team}(GOAL_{team});\n    kills_{team} += 1;\n}\n",
    );
    for want in [
        "score_Team1",
        "score_Team2",
        "kills_Team1",
        "kills_Team2",
        "rule(\"Team1 scores\")",
        "rule(\"Team2 scores\")",
        "Team 1;",
        "Team 2;",
        "Global.score_Team1 += 3;",
        "Global.score_Team2 += 3;",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
}

#[test]
fn a_parameter_is_its_alternative_in_the_body() {
    let out = ok("global total: Number = 0;\n\
        #[each(n: 4 | 9)]\nrule \"Add {n}\" { wait(1); total += n * 2; }\n");
    assert!(out.contains("Global.total += 8;"), "{out}");
    assert!(out.contains("Global.total += 18;"), "{out}");
}

#[test]
fn several_parameters_make_the_product_in_order() {
    let out = ok("#[each(team: Team1 | Team2, slot: 0 | 1)]\nrule \"Check\" { wait(1); }\n");
    let names: Vec<&str> = out
        .lines()
        .filter_map(|l| l.strip_prefix("rule(\""))
        .collect();
    assert_eq!(
        names,
        [
            "Check [Team1, 0]\")",
            "Check [Team1, 1]\")",
            "Check [Team2, 0]\")",
            "Check [Team2, 1]\")"
        ]
    );
}

#[test]
fn stacked_attributes_are_the_same_as_one() {
    let one = ok(
        "#[each(a: 1 | 2, b: 5 | 6)]\nglobal g_{a}_{b}: Number = 0;\n\
        #[each(a: 1 | 2, b: 5 | 6)]\nrule \"r {a} {b}\" { wait(1); g_{a}_{b} = a + b; }\n",
    );
    let two = ok(
        "#[each(a: 1 | 2)]\n#[each(b: 5 | 6)]\nglobal g_{a}_{b}: Number = 0;\n\
        #[each(a: 1 | 2)]\n#[each(b: 5 | 6)]\nrule \"r {a} {b}\" { wait(1); g_{a}_{b} = a + b; }\n",
    );
    assert_eq!(one, two);
    assert_eq!(one.matches("rule(").count(), 4);
}

#[test]
fn rule_titles_interpolate_or_take_a_suffix() {
    let out = ok(
        "#[each(t: Team::Team1 | Team::Team2)]\nrule \"Plain\" { wait(1); }\n\
        #[each(w: \"red\" | \"blue sky\")]\nrule \"Mix {w} {{x}}\" { wait(1); }\n\
        #[each(t: Team::Team1 | Team::Team2)]\nrule { wait(1); }\n",
    );
    for want in [
        "rule(\"Plain [Team1]\")",
        "rule(\"Plain [Team2]\")",
        "rule(\"Mix red {x}\")",
        "rule(\"Mix blue sky {x}\")",
        "rule(\"t.ovr:6 [Team1]\")",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
}

#[test]
fn a_name_is_made_from_a_number_a_string_a_path_or_a_name() {
    let out = ok("const K: Number = 2;\n\
        #[each(a: 7 | \"x_y\" | Hero::Ana | K)]\nglobal v_{a}: Number = 0;\n");
    for want in ["v_7", "v_x_y", "v_Ana", "v_K"] {
        assert!(out.contains(want), "{want}\n{out}");
    }
}

#[test]
fn each_error_has_its_code() {
    let cases: [(&str, &str); 9] = [
        ("E0340", "#[each(a: 1 | 2)]\nrule \"x {b}\" { wait(1); }"),
        ("E0341", "#[each(a: )]\nrule \"x\" { wait(1); }"),
        ("E0342", "#[each(a: 1 | 2)]\nglobal v: Number;"),
        ("E0342", "#[each(a: 1 | 1)]\nglobal v_{a}: Number;"),
        ("E0343", "global v_{a}: Number;"),
        ("E0344", "#[each(a: wait(1) | 2)]\nrule \"x\" { wait(1); }"),
        (
            "E0345",
            "#[each(a: 1|2|3|4|5|6|7|8, b: 1|2|3|4|5|6|7|8, c: 1|2)]\nrule \"x\" { wait(1); }",
        ),
        ("E0346", "#[each(a: 1)]\nenum E { A }"),
        ("E0346", "#[each(a: 1)]\nrule \"x\" { let a = 1; wait(1); }"),
    ];
    for (code, src) in cases {
        let got = codes(src);
        assert!(got.contains(&code), "{code}: {got:?}\n{src}");
    }
    // The product at the limit is fine.
    let at_limit =
        "#[each(a: 1|2|3|4|5|6|7|8, b: 1|2|3|4|5|6|7|8)]\nrule \"x {a} {b}\" { wait(1); }";
    assert!(build(at_limit).0.is_some());
}

#[test]
fn two_items_may_not_make_one_name() {
    let src = "#[each(n: 1 | 2)]\nglobal s_{n}: Number;\n#[each(n: 2 | 3)]\nglobal s_{n}: Number;";
    assert_eq!(codes(src), ["E0342"]);
    let src = "#[each(n: 1 | 2)]\nglobal s_{n}: Number;\nglobal s_1: Number;";
    assert_eq!(codes(src), ["E0303"]);
}

#[test]
fn a_placeholder_needs_its_underscore() {
    // `Zone{radius}` is still a struct literal with a shorthand field.
    let out = ok("struct Zone { radius: Number }\nglobal r: Number = 0;\n\
        rule \"s\" { let radius = 4; let z = Zone{radius}; r = z.radius; wait(1); }\n");
    assert!(out.contains("Global.r = 4;"), "{out}");
}

#[test]
fn a_diagnostic_points_at_the_source_and_names_the_copy() {
    let src = "#[each(slot: 0 | 1)]\nrule \"S {slot}\" {\n    let n: Number = if slot == 0 { true } else { 1 };\n    wait(1);\n}\n";
    let (c, sm) = compile_str("t.ovr", src, Options::default());
    let d = c
        .diags
        .list
        .iter()
        .find(|d| d.code == "E0405")
        .unwrap_or_else(|| panic!("{:?}", c.diags.list));
    let f = sm.file(sm.lookup(d.span.lo).unwrap());
    let (line, _) = f.line_col(d.span.lo - f.base);
    assert_eq!(line + 1, 3, "the line written, not a generated one");
    assert_eq!(d.notes, ["in the copy made with slot = 0"]);
    // The other copy folds the test away and reports nothing of its own.
    assert_eq!(c.diags.list.iter().filter(|d| d.code == "E0405").count(), 1);
}

#[test]
fn an_error_in_a_function_names_the_first_copy_that_has_it() {
    let src = "#[each(n: 1 | 2)]\nfn f_{n}() -> Number { true }\n\
        #[each(n: 1 | 2)]\nrule \"r {n}\" { wait(1); let x = f_{n}(); }\n";
    let (_, diags) = build(src);
    assert!(
        diags
            .iter()
            .any(|(_, _, notes)| notes.iter().any(|n| n.ends_with("n = 1"))),
        "{diags:?}"
    );
}

#[test]
fn debug_info_names_the_expanded_rules_and_variables() {
    let src = "#[each(t: Team1 | Team2)]\nglobal s_{t}: Number = 0;\n\
        #[each(t: Team1 | Team2)]\nrule \"R {t}\" { wait(1); s_{t} += 1; }\n";
    let (c, _) = compile_str(
        "t.ovr",
        src,
        Options {
            debug_info: true,
            ..Options::default()
        },
    );
    let d = c.debug.unwrap_or_else(|| panic!("{:?}", c.diags.list));
    let items: Vec<&str> = d.items.iter().map(|(n, _)| n.as_str()).collect();
    assert!(items.iter().any(|n| n.contains("R Team1")), "{items:?}");
    assert!(items.iter().any(|n| n.contains("R Team2")), "{items:?}");
    let state: Vec<&str> = d.state.iter().map(|(_, n)| n.as_str()).collect();
    assert!(
        state.contains(&"s_Team1") && state.contains(&"s_Team2"),
        "{state:?}"
    );
    assert_eq!(
        c.rules.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        ["R Team1", "R Team2"]
    );
}

#[test]
fn formatting_keeps_each_and_is_stable() {
    let src = "#[each(team: Team1 | Team2, slot: 0 | 1)]\nglobal s_{team}_{slot}: Number = 0;\n\n\
        #[each(team: Team1 | Team2)]\nrule \"R {team}\" {\n    s_{team}_0 += 1;\n}\n";
    let once = overrust_syntax::format::format(src).unwrap();
    assert_eq!(once, src);
    assert_eq!(overrust_syntax::format::format(&once).unwrap(), once);
}

/// Programs that do not use `#[each]` compile as they did: the examples
/// are pinned to what `phase2/main` (d3f8383) wrote.
#[test]
fn programs_without_each_compile_as_before() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in ["hello", "streaks"] {
        let src = std::fs::read_to_string(root.join(format!("../../examples/{name}.ovr")))
            .unwrap()
            .replace("\r\n", "\n");
        let want = std::fs::read_to_string(root.join(format!("tests/data/pin_{name}.ow")))
            .unwrap()
            .replace("\r\n", "\n");
        let out = ok(&src);
        if std::env::var_os("BLESS").is_some() {
            std::fs::write(root.join(format!("tests/data/pin_{name}.ow")), &out).unwrap();
            continue;
        }
        assert_eq!(out, want, "{name}");
    }
}

/// Pruning a dependency's unused items moves the items after them: the
/// copies still get their own names.
#[test]
fn a_dependency_keeps_its_copy_names_after_pruning() {
    use overrust_compiler::{MemLoader, PackageInfo, compile};
    use overrust_syntax::SourceMap;
    use std::path::PathBuf;
    let kit = "pub fn helper() {}\npub global unused_a: Number = 0;\n#[subroutine]\nfn unused_b() { wait(1); }\n\
        #[each(t: Team1 | Team2)]\nrule \"X\" { wait(1); }\n\
        #[each(u: 7 | 8)]\nrule { wait(1); }\n";
    let mut loader = MemLoader::default();
    loader
        .files
        .push((PathBuf::from("deps/kit/lib.ovr"), kit.to_string()));
    loader.packages.push(PackageInfo {
        name: "kit".to_string(),
        entry: PathBuf::from("deps/kit/lib.ovr"),
        deps: Vec::new(),
    });
    loader.root_deps = vec!["kit".to_string()];
    let mut sm = SourceMap::new();
    let root = sm.add(
        "main.ovr",
        "use kit::unused_a;\nrule \"plain\" { wait(1); }\n",
    );
    let c = compile(&mut sm, root, &loader, Options::default());
    let out = c
        .output
        .clone()
        .unwrap_or_else(|| panic!("{:?}", c.diags.list));
    for want in ["kit: X [Team1]", "kit: X [Team2]", "kit: lib.ovr:8 [8]"] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    assert!(out.contains("rule(\"plain\")"));
    // The note of a diagnostic in a copy is the copy's, not a neighbour's.
    let bad = kit.replace(
        "rule \"X\" { wait(1); }",
        "rule \"X\" { let n: Number = true; wait(1); }",
    );
    loader.files[0].1 = bad;
    let mut sm = SourceMap::new();
    let root = sm.add(
        "main.ovr",
        "use kit::unused_a;\nrule \"plain\" { let m: Number = true; }\n",
    );
    let c = compile(&mut sm, root, &loader, Options::default());
    let plain = c
        .diags
        .list
        .iter()
        .find(|d| d.code == "E0313" && d.notes.is_empty());
    assert!(plain.is_some(), "{:?}", c.diags.list);
}

#[test]
fn attributes_are_repeated_on_every_copy() {
    // `#[index]` pins both copies to one variable.
    assert!(codes("#[each(n: 1 | 2)]\n#[index(3)]\nglobal v_{n}: Number;").contains(&"E0305"));
    // `#[subroutine]` and `#[test]` apply to each copy.
    let out = ok(
        "global g: Number = 0;\n#[each(n: 1 | 2)]\n#[subroutine]\nfn s_{n}() { wait(1); g += n; }\n\
        rule \"r\" { s_1(); s_2(); }\n",
    );
    assert!(
        out.contains("subroutine") || out.contains("Subroutine"),
        "{out}"
    );
    let src = "#[each(n: 1 | 2)]\n#[test]\nfn t_{n}() { assert(n > 0); }\n";
    let (c, _) = compile_str("t.ovr", src, Options::default());
    assert_eq!(c.tests.len(), 2, "{:?}", c.diags.list);
}

#[test]
fn a_struct_shorthand_names_the_alternative() {
    let out = ok("struct Zone { team: Team }\nglobal z: Number = 0;\n\
        #[each(team: Team::Team1 | Team::Team2)]\nrule \"r {team}\" {\n    wait(1);\n    let zone = Zone{team};\n    if zone.team == team { z += 1; }\n}\n");
    assert!(out.contains("rule(\"r Team1\")"), "{out}");
    // Parameters shadow nothing the program does not give them.
    assert!(
        build("#[each(team: Team::Team1)]\nrule \"x\" { wait(1); }")
            .0
            .is_some()
    );
}

#[test]
fn names_ending_in_an_underscore_stay_struct_literals_outside_each() {
    let out = ok("struct Zone_ { radius: Number }\nglobal r: Number = 0;\n\
        rule \"s\" { let radius = 4; let z = Zone_{radius}; r = z.radius; wait(1); }\n");
    assert!(out.contains("Global.r = 4;"), "{out}");
    // An `#[each]` item before one does not change that.
    let out = ok("struct Zone_ { radius: Number }\nglobal r: Number = 0;\n\
        #[each(n: 1 | 2)]\nglobal c_{n}: Number = 0;\n\
        rule \"s\" { let radius = 4; let z = Zone_{radius}; r = z.radius; wait(1); }\n");
    assert!(
        out.contains("Global.r = 4;") && out.contains("c_2"),
        "{out}"
    );
    // A placeholder with no `#[each]` is E0343 once the file fails to parse.
    assert!(codes("global lonely_{x}: Number;").contains(&"E0343"));
}

#[test]
fn arithmetic_alternatives_have_distinct_names() {
    let out = ok(
        "#[each(s: 1 + 1 | 2 * 3)]\nrule { wait(1); }\n#[each(s: 1 + 1 | 2 * 3)]\nrule \"T\" { wait(1); }\n",
    );
    for want in [
        "t.ovr:2 [1 + 1]",
        "t.ovr:2 [2 * 3]",
        "T [1 + 1]",
        "T [2 * 3]",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
}

#[test]
fn a_parameter_may_not_hide_an_item_or_be_captured() {
    // A global, constant or function named like a parameter.
    for decl in [
        "global team: Number;",
        "const team: Number = 1;",
        "fn team() {}",
    ] {
        let src = format!("{decl}\n#[each(team: 1 | 2)]\nrule \"x {{team}}\" {{ wait(1); }}");
        assert!(codes(&src).contains(&"E0346"), "{src}");
    }
    // A local named like an alternative would capture it.
    assert!(
        codes("#[each(t: Team1 | Team2)]\nrule \"x\" { let Team1 = 5; wait(t); }")
            .contains(&"E0346")
    );
    assert!(
        codes("#[each(t: Team::Team1)]\nrule \"x\" { let Team = 5; wait(t); }").contains(&"E0346")
    );
}

#[test]
fn a_hand_written_name_colliding_with_a_copy_names_the_copy() {
    let src = "#[each(t: Team1 | Team2)]\nglobal score_{t}: Number;\nglobal score_Team1: Number;\n";
    let (_, diags) = build(src);
    let d = diags.iter().find(|d| d.0 == "E0303").expect("E0303");
    assert!(d.2.iter().any(|n| n.contains("t = Team1")), "{d:?}");
    let src = "global score_Team1: Number;\n#[each(t: Team1 | Team2)]\nglobal score_{t}: Number;\n";
    let (_, diags) = build(src);
    let d = diags.iter().find(|d| d.0 == "E0303").expect("E0303");
    assert!(d.2.iter().any(|n| n.contains("t = Team1")), "{d:?}");
}

/// What a parameter may not hide is what its own file declares: a name in
/// a dependency or a sibling file is another scope, and the order files
/// are read in does not matter.
#[test]
fn parameter_names_are_checked_against_the_same_file_only() {
    use overrust_compiler::{MemLoader, PackageInfo, compile};
    use overrust_syntax::SourceMap;
    use std::path::PathBuf;
    let mut loader = MemLoader::default();
    loader.files.push((
        PathBuf::from("deps/kit/lib.ovr"),
        "pub fn t() {}\n".to_string(),
    ));
    loader.files.push((
        PathBuf::from("sib.ovr"),
        "#[each(t: Team1 | Team2)]
rule \"x {t}\" { wait(1); }
"
        .to_string(),
    ));
    loader.packages.push(PackageInfo {
        name: "kit".to_string(),
        entry: PathBuf::from("deps/kit/lib.ovr"),
        deps: Vec::new(),
    });
    loader.root_deps = vec!["kit".to_string()];
    let mut sm = SourceMap::new();
    let root = sm.add(
        "main.ovr",
        "mod sib;
fn t() {}
rule \"m\" { kit::t(); t(); }
",
    );
    let c = compile(&mut sm, root, &loader, Options::default());
    assert!(
        !c.diags.list.iter().any(|d| d.code == "E0346"),
        "{:?}",
        c.diags.list
    );
}

#[test]
fn a_local_only_captures_a_parameter_the_item_uses() {
    // `Team1` is a local and `t` is never used: nothing is replaced.
    assert!(
        build("#[each(t: Team1 | Team2)]\nrule \"x {t}\" { let Team1 = 5; wait(Team1); }")
            .0
            .is_some()
    );
    assert!(
        codes("#[each(t: Team1 | Team2)]\nrule \"x\" { let Team1 = 5; wait(t); }")
            .contains(&"E0346")
    );
}
