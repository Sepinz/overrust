//! Names that Workshop text and OverPy give variables and subroutines are
//! kept as written, so one the Workshop does not take (not ASCII, over 32
//! bytes) is refused (E0302), as in OverRust source, at every goal; a name
//! it takes is written unchanged.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Compilation, Options, compile_program};
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::parse_workshop;
use std::path::Path;

fn goals() -> [Options; 3] {
    let at = |goal| Options {
        goal,
        ..Options::default()
    };
    [Options::default(), at(Goal::Speed), at(Goal::Size)]
}

fn workshop(text: &str, opts: Options) -> Compilation {
    let mut d = Diagnostics::new();
    let prog = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    compile_program(prog, opts)
}

fn overpy(src: &str, opts: Options) -> Compilation {
    let mut sm = SourceMap::new();
    let file = sm.add("main.opy", src);
    let mut d = Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("nothing to include".into());
    let prog =
        overrust_compiler::overpy::compile(&mut sm, file, Path::new("main.opy"), &mut load, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    compile_program(prog, opts)
}

/// The E0302 messages, in order.
fn refused(c: &Compilation) -> Vec<&str> {
    c.diags
        .list
        .iter()
        .filter(|d| d.code == "E0302")
        .map(|d| d.message.as_str())
        .collect()
}

const LONG: &str = "gggggggggggggggggggggggggggggggggggggggg";

fn workshop_text(names: [&str; 4]) -> String {
    let [g, p, s, used] = names;
    format!(
        "variables\n{{\n\tglobal:\n\t\t0: {g}\n\tplayer:\n\t\t0: {p}\n}}\n\
         subroutines\n{{\n\t0: {s}\n}}\n\
         rule(\"Start\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Each Player;\n\t\tAll;\n\t\tAll;\n\t}}\n\
         \tactions\n\t{{\n\t\tWait(0.1, Ignore Condition);\n\t\tGlobal.{g} = 1;\n\
         \t\tGlobal.{used} = 2;\n\t\tEvent Player.{p} = 4;\n\t\tCall Subroutine({s});\n\
         \t\tSmall Message(All Players(All Teams), Custom String(\"{{0}} {{1}} {{2}}\", Global.{g}, Global.{used}, Event Player.{p}));\n\t}}\n}}\n\
         rule(\"Sub\")\n{{\n\tevent\n\t{{\n\t\tSubroutine;\n\t\t{s};\n\t}}\n\
         \tactions\n\t{{\n\t\tGlobal.{g} += 5;\n\t}}\n}}\n"
    )
}

fn overpy_text(names: [&str; 4]) -> String {
    let [g, p, s, other] = names;
    format!(
        "globalvar {g}\nglobalvar {other}\nplayervar {p}\nsubroutine {s}\n\n\
         rule \"Start\":\n    @Event eachPlayer\n    wait(0.1)\n    {g} = 2\n    {other} = 3\n\
         \x20   eventPlayer.{p} = 3\n    {s}()\n\
         \x20   smallMessage(getAllPlayers(), \"{{}} {{}} {{}}\".format({g}, {other}, eventPlayer.{p}))\n\n\
         def {s}():\n    {g} += 5\n"
    )
}

#[test]
fn workshop_text_names_the_workshop_does_not_take_are_refused() {
    // `used` is not declared: the reader gives it a slot (W0702), and
    // its name is checked as a declared one is.
    let text = workshop_text(["café", "größe", "grüß", LONG]);
    for opts in goals() {
        let c = workshop(&text, opts);
        assert_eq!(
            refused(&c),
            [
                "global variable name `café` is not a valid Workshop name",
                "player variable name `größe` is not a valid Workshop name",
                "subroutine name `grüß` is not a valid Workshop name",
                &format!("global variable name `{LONG}` is not a valid Workshop name"),
            ],
            "{:?}",
            c.diags.list
        );
        assert!(c.output.is_none());
    }
}

#[test]
fn overpy_names_the_workshop_does_not_take_are_refused() {
    let src = overpy_text(["café", "größe", "grüß", LONG]);
    for opts in goals() {
        let c = overpy(&src, opts);
        assert_eq!(
            refused(&c),
            [
                "global variable name `café` is not a valid Workshop name",
                &format!("global variable name `{LONG}` is not a valid Workshop name"),
                "player variable name `größe` is not a valid Workshop name",
                "subroutine name `grüß` is not a valid Workshop name",
            ],
            "{:?}",
            c.diags.list
        );
        assert!(c.output.is_none());
    }
}

#[test]
fn names_the_workshop_takes_are_written_as_read() {
    // 32 bytes, led by `_`, a Workshop word: all taken, none changed.
    let long = "g".repeat(32);
    let names = ["cafe", "_tmp0", "bump", long.as_str()];
    for opts in goals() {
        for c in [
            workshop(&workshop_text(names), opts),
            overpy(&overpy_text(names), opts),
        ] {
            assert!(refused(&c).is_empty(), "{:?}", c.diags.list);
            let out = c.output.expect("compiles");
            for n in ["cafe", "_tmp0", long.as_str()] {
                assert!(out.contains(&format!(": {n}\n")), "{n} in\n{out}");
            }
        }
    }
}

#[test]
fn an_editor_is_told_of_them_too() {
    let mut d = Diagnostics::new();
    let prog = parse_workshop(&workshop_text(["café", "ok", "s", "x"]), 0, &mut d);
    let mut checked = Diagnostics::new();
    overrust_compiler::check_import(&prog, &mut checked);
    let codes: Vec<&str> = checked.list.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["E0302"]);
}

#[test]
fn a_subroutine_first_named_by_its_rule_is_checked_too() {
    // No `subroutines` block: the rule's event names it first.
    let text = "rule(\"Sub\")\n{\n\tevent\n\t{\n\t\tSubroutine;\n\t\tgrüß;\n\t}\n\
                \tactions\n\t{\n\t\tWait(0.1, Ignore Condition);\n\t}\n}\n";
    let mut d = Diagnostics::new();
    let prog = parse_workshop(text, 0, &mut d);
    let c = compile_program(prog, Options::default());
    assert_eq!(
        refused(&c),
        ["subroutine name `grüß` is not a valid Workshop name"]
    );
}
