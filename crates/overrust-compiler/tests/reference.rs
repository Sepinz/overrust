//! The API reference in `docs/reference/` is generated from the catalog,
//! so it lists exactly what the compiler accepts. This test fails when the
//! files are out of date; `BLESS=1` rewrites them.

use overrust_catalog::{BaseTy, Catalog, Func, Tags, Ty, catalog};
use overrust_compiler::lower::EVENT_ALIASES;
use std::fmt::Write;
use std::path::Path;

const HEADER: &str = "<!-- Generated from the catalog by \
`crates/overrust-compiler/tests/reference.rs`; do not edit. \
Regenerate with `BLESS=1 cargo test -p overrust-compiler --test reference`. -->\n\n";

/// Flow actions whose names are OverRust keywords, so they cannot be
/// called by their plain name.
const KEYWORDS: &[&str] = &["if", "else", "while", "loop", "break", "continue"];

#[test]
fn keyword_flow_cannot_be_called() {
    for f in KEYWORDS {
        let src = format!("rule \"x\" {{ {f}(true); }}");
        let mut sm = overrust_syntax::SourceMap::new();
        let root = sm.add("t.ovr", src);
        let c = overrust_compiler::compile(
            &mut sm,
            root,
            &overrust_compiler::FsLoader,
            Default::default(),
        );
        assert!(c.diags.has_errors(), "`{f}(true)` compiled");
    }
}

fn ty(c: &Catalog, t: Ty) -> String {
    let base = match t.base {
        BaseTy::Literal(e) => c.enum_(e).name.to_string(),
        _ => Ty::of(t.base).to_string(),
    };
    let mut s = base;
    for _ in 0..t.depth {
        s = format!("[{s}]");
    }
    s
}

fn notes(f: &Func, action: bool) -> Vec<&'static str> {
    let mut n = Vec::new();
    if KEYWORDS.contains(&f.ident) {
        n.push(
            "its name is a keyword: usually written with OverRust's own syntax (see the \
             language guide); `r#name(...)` calls the action itself",
        );
    } else if f.tags.has(Tags::FLOW) {
        n.push(
            "control flow: usually written with `if`, `while`, `for`, `loop`, `break` and \
             `continue`. The call exists so Workshop text decompiles exactly; a rule \
             with a `skip` keeps its actions exactly as written",
        );
    }
    if f.tags.has(Tags::TEST) {
        n.push(
            "tests only: not an element of the game; the simulator answers it, in `#[test]` \
             functions run by `overrust test` (docs/testing.md)",
        );
    }
    if f.tags.has(Tags::DEPRECATED) {
        n.push("deprecated: still accepted, superseded in the game");
    }
    if f.tags.has(Tags::EXT) {
        n.push("needs a Workshop extension");
    }
    if f.tags.has(Tags::CTX) {
        n.push("depends on the rule's event");
    }
    if f.tags.has(Tags::LITERAL) {
        n.push("every argument must be written as a literal");
    }
    if f.tags.has(Tags::VARIADIC) {
        n.push("takes any number of arguments");
    }
    if action && f.reevaluates() {
        n.push("keeps evaluating its arguments after it runs");
    }
    n
}

fn func(out: &mut String, c: &Catalog, f: &Func, action: bool) {
    let _ = writeln!(out, "### `{}`\n", f.ident);
    let params: Vec<String> = f
        .params
        .iter()
        .map(|p| format!("{}: {}", p.name, ty(c, p.ty)))
        .collect();
    let ret = if action {
        String::new()
    } else {
        format!(" -> {}", ty(c, f.ret))
    };
    let _ = writeln!(out, "```\n{}({}){ret}\n```\n", f.ident, params.join(", "));
    let _ = writeln!(out, "Workshop: {}", f.wname);
    for n in notes(f, action) {
        let _ = writeln!(out, "* {n}");
    }
    let defaults: Vec<_> = f
        .params
        .iter()
        .filter_map(|p| p.default.map(|d| (p.name, d)))
        .collect();
    if !defaults.is_empty() {
        let _ = writeln!(out, "\nDefaults, as the game inserts them:\n");
        for (name, d) in defaults {
            let _ = writeln!(out, "* `{name}`: `{d}`");
        }
    }
    out.push('\n');
}

fn funcs(c: &Catalog, list: &[Func], action: bool) -> String {
    let (title, what) = if action {
        (
            "Actions",
            "Actions are statements: `small_message(event_player(), \"hi\");`.",
        )
    } else {
        (
            "Values",
            "Values are expressions: `let d = distance_between(a, b);`.",
        )
    };
    let mut out = format!(
        "{HEADER}# {title}\n\n{what} Arguments may be given by position \
or by name (`create_hud_text(visible_to: all_players(), header: \"x\")`), \
and the ones left out take the game's defaults. Many values also have an \
operator or a shorter form; see [the language guide](../language.md).\n\n"
    );
    let mut sorted: Vec<&Func> = list.iter().collect();
    sorted.sort_by_key(|f| f.ident);
    let _ = writeln!(out, "{} {}.\n", sorted.len(), title.to_lowercase());
    for f in sorted {
        func(&mut out, c, f, action);
    }
    out
}

fn constants(c: &Catalog) -> String {
    let mut out = format!(
        "{HEADER}# Constants\n\nConstants are written `Enum::Variant` \
(`HudLocation::Right`, `Hero::Ana`); where the type is known, the variant \
alone also works. The Workshop name is what the game writes.\n\n"
    );
    let mut enums: Vec<_> = c.enums.iter().enumerate().collect();
    enums.sort_by_key(|(_, e)| e.name);
    for (i, e) in enums {
        let _ = writeln!(out, "## `{}`\n", e.name);
        let _ = writeln!(out, "| Variant | Workshop | Extension |\n|---|---|---|");
        for (j, v) in e.variants.iter().enumerate() {
            let ext = c
                .extension_of(overrust_catalog::EnumId(i as u16), j as u16)
                .unwrap_or("");
            let held = match v.same {
                Some(b) => format!(" (the game holds it as `{b}`)"),
                None => String::new(),
            };
            let _ = writeln!(out, "| `{}` | {}{held} | {ext} |", v.ident, v.wname);
        }
        out.push('\n');
    }
    out
}

fn events(c: &Catalog) -> String {
    let mut out = format!(
        "{HEADER}# Events\n\nA rule's event follows `on`: `rule \"Count deaths\" on died {{ ... }}`. \
A rule without `on` is `ongoing_global`. Player events run once for each \
player they concern.\n\n| Event | Short names | Workshop | Per player |\n|---|---|---|---|\n"
    );
    for e in &c.events {
        let short: Vec<String> = EVENT_ALIASES
            .iter()
            .filter(|(_, ev)| *ev == e.ident)
            .map(|(a, _)| format!("`{a}`"))
            .collect();
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} |",
            e.ident,
            short.join(", "),
            e.wname,
            if e.player { "yes" } else { "" }
        );
    }
    out
}

#[test]
fn reference_is_current() {
    let c = catalog();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference");
    let files = [
        ("actions.md", funcs(c, &c.actions, true)),
        ("values.md", funcs(c, &c.values, false)),
        ("constants.md", constants(c)),
        ("events.md", events(c)),
    ];
    let bless = std::env::var_os("BLESS").is_some();
    let mut stale = Vec::new();
    for (name, text) in &files {
        let path = dir.join(name);
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        if old.replace("\r\n", "\n") == *text {
            continue;
        }
        if bless {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, text).unwrap();
        } else {
            stale.push(*name);
        }
    }
    assert!(
        stale.is_empty(),
        "docs/reference is out of date ({}); run with BLESS=1",
        stale.join(", ")
    );
}
