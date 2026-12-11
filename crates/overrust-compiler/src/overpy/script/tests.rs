//! `__script__` macros and `#!postCompileHook`, through the compiler with
//! a stand-in runner. What OverPy does with each was observed with OverPy
//! 9.7 as a black box (`docs/qualification/phase2-D3.md`).

use super::*;
use crate::overpy::{self, Compiled};
use overrust_syntax::{Diagnostics, Span};
use overrust_workshop::emit::{EmitOptions, emit};

/// A stand-in for Node.js: a script's text is its result, with each
/// `$name` replaced by the text of that argument; `FAIL` fails.
/// A script's path and arguments.
type Call = (String, Vec<(Box<str>, String)>);

#[derive(Default)]
struct Fake {
    calls: Vec<Call>,
}

impl Scripts for Fake {
    fn macro_result(
        &mut self,
        path: &Path,
        code: &str,
        args: &[(Box<str>, String)],
    ) -> Result<String, String> {
        let path = path.to_string_lossy().replace('\\', "/");
        self.calls.push((path, args.to_vec()));
        if code == "FAIL" {
            return Err("Error: boom".into());
        }
        let mut out = code.to_string();
        for (n, v) in args {
            out = out.replace(&format!("${n}"), v);
        }
        Ok(out)
    }
}

struct Out {
    text: String,
    diags: Diagnostics,
    hook: Option<(String, Span)>,
}

/// Compiles `/p/` + `files[0]` (the others can be included or run).
fn build(files: &[(&str, &str)], scripts: Option<&mut Fake>, hooks: bool) -> Out {
    let mut sm = SourceMap::new();
    let main = format!("/p/{}", files[0].0);
    let root = sm.add(main.clone(), files[0].1);
    let mut diags = Diagnostics::new();
    let owned: Vec<(String, String)> = files
        .iter()
        .map(|(p, t)| (format!("/p/{p}"), t.to_string()))
        .collect();
    let mut load = move |p: &Path| {
        let p = p.to_string_lossy().replace('\\', "/");
        owned
            .iter()
            .find(|(n, _)| *n == p)
            .map(|(_, t)| t.clone())
            .ok_or_else(|| "not found".to_string())
    };
    let scripting = Scripting {
        scripts: scripts.map(|s| s as &mut dyn Scripts),
        hooks,
    };
    let Compiled {
        program,
        post_compile_hook,
    } = overpy::compile_with(
        &mut sm,
        root,
        Path::new(&main),
        &mut load,
        crate::viewer::Tables::None,
        scripting,
        &mut diags,
    );
    let text = emit(
        &program,
        EmitOptions {
            infix: false,
            portable: true,
            lang: None,
        },
    );
    let hook = post_compile_hook.map(|(p, s)| (p.to_string_lossy().replace('\\', "/"), s));
    Out { text, diags, hook }
}

fn codes(d: &Diagnostics) -> Vec<&'static str> {
    d.list.iter().map(|x| x.code).collect()
}

fn run(files: &[(&str, &str)]) -> (Out, Fake) {
    let mut fake = Fake::default();
    let out = build(files, Some(&mut fake), false);
    assert!(
        !out.diags.has_errors(),
        "{:?}\n{}",
        out.diags.list,
        out.text
    );
    (out, fake)
}

const MSG: &str = "Big Message(All Players(All Teams), ";

#[test]
fn arguments_are_given_as_written_and_the_result_is_read_in_place() {
    let (out, fake) = run(&[
        (
            "main.opy",
            "#!define f(a, b) __script__(\"s.js\")\n#!define g(x) f(x, \"z\")\nrule \"r\":\n    bigMessage(getAllPlayers(), f(1+2, \"x y\"))\n    bigMessage(getAllPlayers(), g([1,\n        2]))\n",
        ),
        ("s.js", "$b"),
    ]);
    // Observed: the arguments are evaluated as JavaScript, so they are
    // given as written (defines in them are not expanded).
    let args: Vec<Vec<(&str, &str)>> = fake
        .calls
        .iter()
        .map(|(_, a)| a.iter().map(|(n, v)| (&**n, v.as_str())).collect())
        .collect();
    assert_eq!(
        args,
        [
            vec![("a", "1+2"), ("b", "\"x y\"")],
            vec![("a", "[1,\n        2]"), ("b", "\"z\"")],
        ]
    );
    assert_eq!(fake.calls[0].0, "/p/s.js");
    assert_eq!(
        out.text
            .matches(&format!("{MSG}Custom String(\"x y\"))"))
            .count(),
        1,
        "{}",
        out.text
    );
    assert_eq!(
        out.text
            .matches(&format!("{MSG}Custom String(\"z\"))"))
            .count(),
        1,
        "{}",
        out.text
    );
}

#[test]
fn a_result_can_define_macros_and_write_rules() {
    // Observed: OverPy reads the result as source pasted where the macro
    // is used, with its directives.
    let (out, _) = run(&[
        (
            "main.opy",
            "#!define f() __script__(\"s.js\")\nf()\nrule \"r\":\n    bigMessage(getAllPlayers(), K)\n",
        ),
        (
            "s.js",
            "\n  #!define K 41\nrule \"q\":\n    bigMessage(getAllPlayers(), 9)\n",
        ),
    ]);
    assert!(out.text.contains("rule(\"q\")"), "{}", out.text);
    assert!(out.text.contains(&format!("{MSG}9)")), "{}", out.text);
    assert!(out.text.contains(&format!("{MSG}41)")), "{}", out.text);
}

#[test]
fn a_result_of_several_lines_is_statements_and_blocks_at_the_use() {
    // Observed: later lines are indented from the use, so both an
    // unindented second line and an `if` with its block stay in the rule.
    let (out, _) = run(&[
        (
            "main.opy",
            "globalvar g\n#!define f() __script__(\"s.js\")\nrule \"r\":\n    f()\n    bigMessage(getAllPlayers(), 9)\n",
        ),
        (
            "s.js",
            "bigMessage(getAllPlayers(), 6)\nbigMessage(getAllPlayers(), 7)\nif g:\n    bigMessage(getAllPlayers(), 5)\n",
        ),
    ]);
    let at = |n: u32| {
        out.text
            .find(&format!("{MSG}{n})"))
            .unwrap_or_else(|| panic!("{n} missing:\n{}", out.text))
    };
    let end = out.text[at(5)..].find("End;").unwrap() + at(5);
    assert!(
        at(6) < at(7) && at(7) < at(5) && end < at(9),
        "{}",
        out.text
    );
}

#[test]
fn a_result_inside_brackets_keeps_its_directives() {
    // Observed (`create numbers.js` in the corpus does this): numbers and
    // `#!define` lines pasted into a multi-line array.
    let (out, _) = run(&[
        (
            "main.opy",
            "#!define f() __script__(\"s.js\")\nglobalvar g = [\n    f()\n]\nrule \"r\":\n    bigMessage(getAllPlayers(), K)\n",
        ),
        ("s.js", "  1,\n  #!define K 8\n  2,\n"),
    ]);
    assert!(out.text.contains(&format!("{MSG}8)")), "{}", out.text);
    assert!(out.text.contains("Array(1, 2)"), "{}", out.text);
}

#[test]
fn a_result_starting_with_a_directive_keeps_it() {
    let (out, _) = run(&[
        (
            "main.opy",
            "#!define f() __script__(\"s.js\")\nrule \"r\":\n    bigMessage(getAllPlayers(), f())\n",
        ),
        ("s.js", "#!define K 5\nK"),
    ]);
    assert!(out.text.contains(&format!("{MSG}5)")), "{}", out.text);
}

#[test]
fn a_directive_among_arguments_is_read_and_not_passed_on() {
    let (out, fake) = run(&[
        (
            "main.opy",
            "#!define f(a, b) __script__(\"s.js\")\nrule \"r\":\n    bigMessage(getAllPlayers(), f(1,\n    #!define K 3\n    2))\n    bigMessage(getAllPlayers(), K)\n",
        ),
        ("s.js", "$a + $b"),
    ]);
    let args: Vec<&str> = fake.calls[0].1.iter().map(|(_, v)| v.as_str()).collect();
    assert_eq!(args, ["1", "2"]);
    assert!(out.text.contains(&format!("{MSG}3)")), "{}", out.text);
}

#[test]
fn a_failed_script_after_a_colon_stands_as_pass() {
    let src = "globalvar g\n#!define f() __script__(\"s.js\")\nrule \"r\":\n    if g: f()\n    bigMessage(getAllPlayers(), 1)\n";
    let out = build(
        &[("main.opy", src), ("s.js", "FAIL")],
        Some(&mut Fake::default()),
        false,
    );
    assert_eq!(codes(&out.diags), ["E0981"], "{:?}", out.diags.list);
}

#[test]
fn a_script_is_found_from_the_file_its_macro_is_defined_in() {
    let (out, fake) = run(&[
        (
            "main.opy",
            "#!include \"sub/i.opy\"\nrule \"r\":\n    bigMessage(getAllPlayers(), f())\n",
        ),
        ("sub/i.opy", "#!define f() __script__(\"s.js\")\n"),
        ("sub/s.js", "7"),
        ("s.js", "8"),
    ]);
    assert_eq!(fake.calls[0].0, "/p/sub/s.js");
    assert!(out.text.contains(&format!("{MSG}7)")), "{}", out.text);
}

#[test]
fn script_failures_are_reported_at_the_use() {
    let src =
        "#!define f() __script__(\"s.js\")\nrule \"r\":\n    bigMessage(getAllPlayers(), f())\n";
    let mut fake = Fake::default();
    let out = build(
        &[("main.opy", src), ("s.js", "FAIL")],
        Some(&mut fake),
        false,
    );
    // One error: the use is not also short of an argument.
    assert_eq!(codes(&out.diags), ["E0981"], "{:?}", out.diags.list);
    let e = &out.diags.list[0];
    assert!(e.message.contains("Error: boom"), "{}", e.message);
    assert_eq!(e.secondary.len(), 1);
    let mut fake = Fake::default();
    let out = build(&[("main.opy", src)], Some(&mut fake), false);
    assert_eq!(codes(&out.diags), ["E0981"], "{:?}", out.diags.list);
    assert!(fake.calls.is_empty());
    // As a statement, nothing stands in for it.
    let stmt = "#!define f() __script__(\"s.js\")\nrule \"r\":\n    f()\n    bigMessage(getAllPlayers(), 1)\n";
    let out = build(
        &[("main.opy", stmt), ("s.js", "FAIL")],
        Some(&mut Fake::default()),
        false,
    );
    assert_eq!(codes(&out.diags), ["E0981"], "{:?}", out.diags.list);
}

#[test]
fn a_script_that_uses_its_own_macro_stops() {
    let mut fake = Fake::default();
    let out = build(
        &[
            (
                "main.opy",
                "#!define f() __script__(\"s.js\")\nrule \"r\":\n    bigMessage(getAllPlayers(), f())\n",
            ),
            ("s.js", "f()"),
        ],
        Some(&mut fake),
        false,
    );
    assert!(codes(&out.diags).contains(&"E0910"), "{:?}", out.diags.list);
    assert!(fake.calls.len() < 100, "{}", fake.calls.len());
}

#[test]
fn without_a_runner_scripts_are_refused_and_elsewhere_too() {
    let src =
        "#!define f() __script__(\"s.js\")\nrule \"r\":\n    bigMessage(getAllPlayers(), f())\n";
    let out = build(&[("main.opy", src), ("s.js", "1")], None, false);
    let e = out
        .diags
        .list
        .iter()
        .find(|d| d.code == "E0970")
        .expect("E0970");
    assert!(
        e.help.iter().any(|h| h.contains("--allow-scripts")),
        "{e:?}"
    );
    // Observed: OverPy runs `__script__` only as a whole macro body.
    let mut fake = Fake::default();
    let out = build(
        &[
            (
                "main.opy",
                "globalvar x\nrule \"r\":\n    x = __script__(\"s.js\")\n",
            ),
            ("s.js", "1"),
        ],
        Some(&mut fake),
        false,
    );
    let e = out
        .diags
        .list
        .iter()
        .find(|d| d.code == "E0970")
        .expect("E0970");
    assert!(e.message.contains("whole body"), "{}", e.message);
    assert!(fake.calls.is_empty());
}

#[test]
fn a_post_compile_hook_needs_consent_and_is_found_from_the_main_folder() {
    let files = [
        (
            "main.opy",
            "#!include \"sub/i.opy\"\nrule \"r\":\n    bigMessage(getAllPlayers(), 1)\n",
        ),
        ("sub/i.opy", "#!postCompileHook \"h.js\"\n"),
    ];
    let out = build(&files, None, false);
    assert_eq!(codes(&out.diags), ["E0973"]);
    assert!(out.hook.is_none());
    // Observed: the path is from the main file's folder, wherever the
    // directive is.
    let out = build(&files, None, true);
    assert!(!out.diags.has_errors(), "{:?}", out.diags.list);
    assert_eq!(out.hook.as_ref().map(|(p, _)| p.as_str()), Some("/p/h.js"));
    let out = build(
        &[(
            "main.opy",
            "#!postCompileHook \"a.js\"\n#!postCompileHook \"b.js\"\nrule \"r\":\n    bigMessage(getAllPlayers(), 1)\n",
        )],
        None,
        true,
    );
    assert_eq!(codes(&out.diags), ["E0982"]);
    assert_eq!(out.hook.as_ref().map(|(p, _)| p.as_str()), Some("/p/a.js"));
}
