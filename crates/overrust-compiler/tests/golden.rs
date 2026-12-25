//! Golden tests: every `tests/cases/*.ovr` compiles to the adjacent `.ow`
//! file (or, for `*.err.ovr`, produces the diagnostics in `.err`).
//! Run with `BLESS=1` to update expectations.

#[path = "common/numbers.rs"]
mod numbers;

use numbers::keeping_numbers;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::diag::{RenderOptions, render};
use std::path::Path;

fn check(path: &Path, actual: &str) {
    let bless = std::env::var_os("BLESS").is_some();
    if bless {
        std::fs::write(path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    if expected != actual {
        panic!(
            "mismatch for {}\n--- expected\n{expected}\n--- actual\n{actual}\n(run with BLESS=1 to update)",
            path.display()
        );
    }
}

#[test]
fn golden_cases() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases");
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    let mut n = 0;
    for p in entries
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "ovr"))
    {
        n += 1;
        let src = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        // `//@ experimental: a,b` enables experimental optimisations.
        let mut opts = Options::default();
        for line in src.lines() {
            if line == "//@ portable" {
                opts.portable = true;
                opts.emit.portable = true;
            }
            if let Some(list) = line.strip_prefix("//@ experimental:") {
                for f in list.split(',') {
                    assert!(opts.experimental.enable(f.trim()), "{name}: bad flag {f}");
                }
            }
        }
        let (c, sm) = compile_str(&name, &src, opts);
        let mut diag_text = String::new();
        for d in &c.diags.list {
            diag_text.push_str(&render(d, &sm, RenderOptions::default()));
            diag_text.push('\n');
        }
        if name.ends_with(".err.ovr") {
            assert!(c.output.is_none(), "{name} should fail to compile");
            check(&p.with_extension("txt"), &diag_text);
        } else {
            let out = c
                .output
                .unwrap_or_else(|| panic!("{name} failed:\n{diag_text}"));
            check(&p.with_extension("ow"), &out);
        }
    }
    assert!(n > 0);
}

/// The in-game verification mode (`verify/`) compiles with one warning,
/// W0115, and the checked-in `.ow` files are up to date (with and without
/// settings).
/// It predicts its own element count, so it follows the compiler; the other
/// modes here stay the pastes that were read in game, their numbers kept.
#[test]
fn verification_mode_is_up_to_date() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify");
    let src = std::fs::read_to_string(dir.join("verify.ovr"))
        .unwrap()
        .replace("\r\n", "\n");
    let (c, _) = compile_str("verify.ovr", &src, Options::default());
    // `called_sub` asks whether its player is the host. The test rule, a
    // global one, runs it for check E6, which looks only at whether it ran.
    let codes: Vec<&str> = c.diags.list.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["W0115"], "verify.ovr diagnostics");
    let full = c.output.expect("verify.ovr compiles");
    let rules_only = full
        .find("variables\n")
        .map_or(full.as_str(), |i| &full[i..])
        .to_string();
    check(&dir.join("verify.ow"), &full);
    check(&dir.join("verify-rules-only.ow"), &rules_only);

    let src = std::fs::read_to_string(dir.join("omit-end.ovr"))
        .unwrap()
        .replace("\r\n", "\n");
    let (c, _) = compile_str("omit-end.ovr", &src, keeping_numbers());
    assert!(c.diags.list.is_empty(), "omit-end.ovr has diagnostics");
    let out = c.output.expect("omit-end.ovr compiles");
    assert!(
        out.matches("End;").count() == 0,
        "omit-end.ow should contain no End"
    );
    check(&dir.join("omit-end.ow"), &out);

    let src = std::fs::read_to_string(dir.join("events.ovr"))
        .unwrap()
        .replace("\r\n", "\n");
    let (c, _) = compile_str("events.ovr", &src, keeping_numbers());
    assert!(c.diags.list.is_empty(), "events.ovr has diagnostics");
    check(
        &dir.join("events.ow"),
        &c.output.expect("events.ovr compiles"),
    );

    // The call checks warn W0109 on purpose: C5 shows the hazard.
    let src = std::fs::read_to_string(dir.join("calls.ovr"))
        .unwrap()
        .replace("\r\n", "\n");
    let (c, _) = compile_str("calls.ovr", &src, keeping_numbers());
    let codes: Vec<_> = c.diags.list.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["W0109"], "calls.ovr diagnostics");
    check(
        &dir.join("calls.ow"),
        &c.output.expect("calls.ovr compiles"),
    );

    // The limits checks create 200 texts on purpose (`#[allow(W0606)]`).
    let src = std::fs::read_to_string(dir.join("limits.ovr"))
        .unwrap()
        .replace("\r\n", "\n");
    let (c, _) = compile_str("limits.ovr", &src, keeping_numbers());
    assert!(c.diags.list.is_empty(), "limits.ovr: {:?}", c.diags.list);
    check(
        &dir.join("limits.ow"),
        &c.output.expect("limits.ovr compiles"),
    );

    // The entity checks (N1 to N6, S6).
    let src = std::fs::read_to_string(dir.join("entities.ovr"))
        .unwrap()
        .replace("\r\n", "\n");
    let (c, _) = compile_str("entities.ovr", &src, keeping_numbers());
    assert!(c.diags.list.is_empty(), "entities.ovr: {:?}", c.diags.list);
    check(
        &dir.join("entities.ow"),
        &c.output.expect("entities.ovr compiles"),
    );

    // The std HUD checks (G1, G2) and F1, whose `For` has a step of 0 on
    // purpose: one W0107 and nothing else.
    let src = std::fs::read_to_string(dir.join("hud-std.ovr"))
        .unwrap()
        .replace("\r\n", "\n");
    let (c, _) = compile_str("hud-std.ovr", &src, keeping_numbers());
    let codes: Vec<_> = c.diags.list.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["W0107"], "hud-std.ovr diagnostics");
    check(
        &dir.join("hud-std.ow"),
        &c.output.expect("hud-std.ovr compiles"),
    );

    // The settings paste is OverPy's settings.opy as `overrust compile`
    // writes it.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/overpy/settings.opy");
    let src = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    let mut sm = overrust_syntax::SourceMap::new();
    let file = sm.add("settings.opy", src);
    let mut d = overrust_syntax::Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("settings.opy includes nothing".into());
    let prog = overrust_compiler::overpy::compile(&mut sm, file, &path, &mut load, &mut d);
    assert!(!d.has_errors(), "settings.opy: {:?}", d.list);
    let c = overrust_compiler::compile_program(prog, Options::default());
    check(
        &dir.join("overpy-settings.ow"),
        &c.output.expect("settings.opy compiles"),
    );

    // The v0.9 behaviour checks (A22, A24, A26).
    let src = std::fs::read_to_string(dir.join("v09.ovr"))
        .unwrap()
        .replace("\r\n", "\n");
    // Built without O6 and O9, which became defaults after it ran in
    // game: A26 and A27 compare filters and loops with the built-ins, which
    // those passes would rewrite into what they are compared with. The
    // paste stays the one that ran.
    let opts = Options {
        passes: overrust_compiler::passes::Passes::default()
            .without("living-players")
            .without("loop-builtins")
            .without("short-numbers"),
        ..Options::default()
    };
    let (c, _) = compile_str("v09.ovr", &src, opts);
    assert!(c.diags.list.is_empty(), "v09.ovr: {:?}", c.diags.list);
    check(&dir.join("v09.ow"), &c.output.expect("v09.ovr compiles"));

    // Check A14 is hand-written (OverRust never writes a lone `Else`): it
    // must read with one W0705 per lone `Else` and nothing else.
    let src = std::fs::read_to_string(dir.join("lone-else.ow"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut d = overrust_syntax::Diagnostics::new();
    let _ = overrust_workshop::parse::parse_workshop(&src, 0, &mut d);
    let codes: Vec<_> = d.list.iter().map(|x| x.code).collect();
    assert_eq!(codes, ["W0705", "W0705"], "lone-else.ow");

    // Check A15 is hand-written too: it reads without a finding, and its
    // two strings are 128 characters, `{0}` counted as 3.
    let src = std::fs::read_to_string(dir.join("strings-numbers.ow"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut d = overrust_syntax::Diagnostics::new();
    let p = overrust_workshop::parse::parse_workshop(&src, 0, &mut d);
    assert!(d.list.is_empty(), "strings-numbers.ow: {:?}", d.list);
    // Check P1: a Skip counts a disabled action, in the game (2026-12-01)
    // and in the simulator.
    let shown: Vec<String> = overrust_workshop::sim::simulate(&p, &Default::default())
        .effects
        .iter()
        .flat_map(|e| e.args.iter().map(|a| a.to_string()))
        .filter(|s| s.contains("P1"))
        .collect();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].contains("action: 1 "), "{shown:?}");
    let lens: Vec<usize> = src
        .lines()
        .filter_map(|l| {
            l.trim()
                .strip_prefix("Global.")
                .and_then(|l| l.split_once("Custom String(\""))
        })
        .map(|(_, rest)| rest.split('"').next().unwrap().chars().count())
        .collect();
    assert_eq!(lens, [128, 128], "strings-numbers.ow");
}

/// `f(n - 1)` inside `f` writes the parameter slot with one Modify, as the
/// statement `n = n - 1` does, with or without optimisations.
#[test]
fn a_call_updating_its_own_parameter_is_one_modify() {
    let src = "global total: Number = 0;
        #[subroutine]
        fn count_down(n: Number, by: Number) {
            if n <= 0 { return; }
            total += n;
            count_down(n - by, by);
        }
        rule \"r\" { count_down(5, 1); count_down(9, 3); }";
    for optimize in [true, false] {
        let opts = Options {
            optimize,
            ..Options::default()
        };
        let (c, _) = compile_str("t.ovr", src, opts);
        let out = c.output.expect("compiles");
        assert!(
            out.contains("Global.count_down_n -= Global.count_down_by;"),
            "optimize={optimize}:\n{out}"
        );
        assert!(!out.contains("Global.count_down_n = Global.count_down_n"));
    }
}

/// Subroutine parameters and structs cost what the v0.2 idiom they replace
/// costs: `bench/v0.3/X.ovr` and `X_v2.ovr` (parameters in globals, one
/// variable per field) compile to the same elements and variables.
#[test]
fn new_abstractions_cost_what_their_hand_written_idiom_costs() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/v0.3");
    for name in ["sub_params", "structs"] {
        let compile = |file: String| {
            let src = std::fs::read_to_string(dir.join(&file)).unwrap();
            let (c, _) = compile_str(&file, &src, Options::default());
            let out = c.output.unwrap_or_else(|| panic!("{file}: {:?}", c.diags));
            let vars = out
                .lines()
                .filter(|l| l.trim_start().starts_with(|c: char| c.is_ascii_digit()))
                .count();
            (c.counts.elements, vars)
        };
        assert_eq!(
            compile(format!("{name}.ovr")),
            compile(format!("{name}_v2.ovr")),
            "{name}: (elements, variables) with the feature and without"
        );
    }
}

/// A parameter the body reads only in a format string is used: it gets its
/// variable and the caller's value.
#[test]
fn a_parameter_read_only_in_a_format_string_is_passed() {
    let src = "#[subroutine(global)]
        fn show(n: Number) { small_message(all_players(), format!(\"n={n}\")); }
        rule \"r\" { wait(0.1); show(7); show(8); }";
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let out = c.output.expect("compiles");
    assert!(out.contains("Global.show_n = 7;"), "{out}");
    assert!(out.contains("Global.show_n = 8;"), "{out}");
}
