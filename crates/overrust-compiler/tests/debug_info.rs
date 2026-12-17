//! Debug info is a by-product: building it changes nothing the compiler
//! writes. Every program in the test corpus compiles to the same Workshop
//! text and diagnostics with and without it, optimised and not, and so do
//! its `#[test]` builds (the ones the debugger runs).

use overrust_compiler::{Options, compile_str};
use std::path::{Path, PathBuf};

fn corpus() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in [
        "tests/cases",
        "tests/behaviour",
        "../../examples",
        "../../verify",
    ] {
        let Ok(rd) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        files.extend(
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "ovr")),
        );
    }
    files.sort();
    files
}

/// Output, diagnostics and the number of tests, as text.
fn build(
    name: &str,
    src: &str,
    optimize: bool,
    test: Option<usize>,
    debug_info: bool,
) -> (String, usize) {
    let opts = Options {
        optimize,
        test,
        debug_info,
        ..Options::default()
    };
    let (c, _) = compile_str(name, src, opts);
    assert_eq!(
        c.debug.is_some(),
        debug_info && c.output.is_some(),
        "{name}"
    );
    let diags: Vec<String> = c.diags.list.iter().map(|d| format!("{d:?}")).collect();
    (
        format!("{:?}\n{}", c.output, diags.join("\n")),
        c.tests.len(),
    )
}

#[test]
fn debug_info_changes_no_output() {
    let files = corpus();
    assert!(files.len() > 20, "the corpus: {}", files.len());
    let mut builds = 0;
    for p in &files {
        let src = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        for optimize in [true, false] {
            let (plain, tests) = build(&name, &src, optimize, None, false);
            let (debug, _) = build(&name, &src, optimize, None, true);
            assert!(
                plain == debug,
                "{name} (optimize {optimize}): debug info changed the output"
            );
            builds += 1;
            // A test's build is put together on the mode as `compile` gives
            // it; with debug information it is the whole program compiled at
            // once (the debugger says so), so only whether it compiles is
            // the same.
            for t in 0..tests {
                let (plain, _) = build(&name, &src, optimize, Some(t), false);
                let (debug, _) = build(&name, &src, optimize, Some(t), true);
                assert_eq!(
                    plain.starts_with("Some("),
                    debug.starts_with("Some("),
                    "{name} test {t} (optimize {optimize}): debug info changed whether it compiles"
                );
                builds += 1;
            }
        }
    }
    eprintln!("{} files, {builds} builds compared", files.len());
}

/// The variables of Workshop text, by scope (`global:` / `player:`).
fn variables(text: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let mut global = true;
    let section = text.split("subroutines").next().unwrap_or(text);
    for line in section.lines().map(str::trim) {
        match line {
            "global:" => global = true,
            "player:" => global = false,
            _ => {
                if let Some((n, name)) = line.split_once(": ")
                    && n.bytes().all(|b| b.is_ascii_digit())
                {
                    out.push((global, name.to_string()));
                }
            }
        }
    }
    out
}

/// `DebugInfo::state` lists what the source declares, struct leaves
/// included, and none of the compiler's own variables (parameters,
/// results, locals, temporaries): a comparison of two builds reads only it.
#[test]
fn declared_state_is_the_declared_variables() {
    let src = r#"
struct Point { x: Number, y: Number }
struct Zone { center: Point, radius: Number }
global total: Number = 0;
global zone: Zone = Zone { center: Point { x: 0, y: 0 }, radius: 5 };
global zones: Array<Zone> = [];
player mine: Number = 0;

#[subroutine(global)]
fn helper(x: Number) -> Number {
    let y = x * 2;
    wait(0.1);
    y + x
}

rule "r" {
    let a = total + 1;
    total = helper(a) + a;
    zone.radius = helper(total);
    zones.push(zone);
}
"#;
    let opts = Options {
        debug_info: true,
        ..Options::default()
    };
    let (c, _) = compile_str("state.ovr", src, opts);
    let text = c.output.expect("compiles");
    let state = &c.debug.expect("debug info").state;
    let has = |scope, name: &str| state.iter().any(|(s, n)| *s == scope && n == name);
    use overrust_workshop::VarScope::{Global, Player};
    assert!(has(Global, "total") && has(Player, "mine"), "{state:?}");
    // zone: center.x, center.y, radius; zones: the same three.
    let leaves = |p: &str| {
        state
            .iter()
            .filter(|(s, n)| *s == Global && n.starts_with(p) && n != "total")
            .count()
    };
    assert_eq!(leaves("zone"), 6, "{state:?}");
    assert_eq!(state.len(), 8, "{state:?}");
    let vars = variables(&text);
    for (scope, name) in state {
        assert!(
            vars.contains(&(*scope == Global, name.clone())),
            "`{name}` is not a variable of the output:\n{text}"
        );
    }
    // The parameter, result and locals are variables, but not state.
    assert!(vars.len() > state.len(), "{vars:?}");
    assert!(
        state
            .iter()
            .all(|(_, n)| !n.starts_with("helper") && !n.starts_with('_'))
    );
}
