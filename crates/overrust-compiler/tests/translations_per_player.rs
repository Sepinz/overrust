//! Translations chosen per player at run time (Phase II C4,
//! `--per-player-language`): each translated text is written as a choice
//! made from the viewer's text language, read from the game's own strings
//! (`overrust_compiler::viewer`, row 2j of the locale sitting).

#[path = "common/numbers.rs"]
mod numbers;

use numbers::keeping_numbers;
use overrust_compiler::po::Translation;
use overrust_compiler::viewer::{PerPlayer, Tables};
use overrust_compiler::{Options, compile_str, overpy};
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::emit::{EmitOptions, emit};
use std::path::Path;

fn table(lang: &str, entries: &[(&str, &str)]) -> &'static Translation {
    let mut text = format!("msgid \"\"\nmsgstr \"Language: {lang}\\n\"\n\n");
    for (id, s) in entries {
        text.push_str(&format!("msgid \"{id}\"\nmsgstr \"{s}\"\n\n"));
    }
    Box::leak(Box::new(Translation::parse(&text, "xx").unwrap()))
}

fn fr() -> &'static Translation {
    table(
        "fr",
        &[
            ("Hello, {}!", "Bonjour, {} !"),
            ("Score: {0} of {1}", "{1} points, dont {0}"),
            ("Same", "Same"),
            ("Roll {0}", "Lancer {0} et {0}"),
            ("Hi {score}", "Salut {score}"),
            ("some string", "une chaine"),
        ],
    )
}

fn de() -> &'static Translation {
    table("de", &[("Hello, {}!", "Hallo, {}!"), ("Same", "Same")])
}

fn plan(tables: &[&'static Translation]) -> &'static PerPlayer {
    Box::leak(Box::new(PerPlayer::plan(tables).unwrap()))
}

fn compile(src: &str, pp: Option<&'static PerPlayer>) -> (String, Vec<&'static str>) {
    let opts = Options {
        per_player: pp,
        ..Options::default()
    };
    let c = compile_str("t.ovr", src, opts).0;
    let codes = c.diags.list.iter().map(|d| d.code).collect();
    (c.output.unwrap_or_default(), codes)
}

fn rule(body: &str) -> String {
    format!("global score: Number = 0;\nrule \"r\" on joined {{\n{body}\n}}\n")
}

const FR_TEST: &str =
    "(String Length(String(\"Hello\")) == 7) && (String Length(String(\"Victory\")) == 8)";
const DE_TEST: &str = "String Length(String(\"Victory\")) == 4";

#[test]
fn a_hud_text_is_chosen_by_the_viewers_language() {
    let src = rule(
        "    create_hud_text(visible_to: all_players(), header: tr!(\"Hello, {}!\", local_player()), \
         location: HudLocation::Left, sort_order: 1);",
    );
    let (out, codes) = compile(&src, Some(plan(&[fr(), de()])));
    assert!(codes.is_empty(), "{codes:?}");
    let want = format!(
        "Create HUD Text(All Players(All Teams), ({FR_TEST}) ? Custom String(\"Bonjour, {{0}} !\", \
         Local Player) : (({DE_TEST}) ? Custom String(\"Hallo, {{0}}!\", Local Player) : \
         Custom String(\"Hello, {{0}}!\", Local Player)), Null, Null, Left, True,"
    );
    assert!(out.contains(&want), "{want}\n{out}");
}

#[test]
fn arguments_follow_each_translation() {
    let src = rule("    small_message(event_player(), tr!(\"Score: {0} of {1}\", score, 10));");
    let (out, codes) = compile(&src, Some(plan(&[fr(), de()])));
    // de lacks the text: its viewers see it as written, with no branch.
    assert_eq!(codes, ["W0436"]);
    let want = format!(
        "Small Message(Event Player, ({FR_TEST}) ? Custom String(\"10 points, dont {{0}}\", \
         Global.score) : Custom String(\"Score: {{0}} of 10\", Global.score));"
    );
    assert!(out.contains(&want), "{want}\n{out}");
    // An inline variable is the source's.
    let src = rule("    small_message(event_player(), tr!(\"Hi {score}\"));");
    let (out, codes) = compile(&src, Some(plan(&[fr()])));
    assert!(codes.is_empty(), "{codes:?}");
    assert!(
        out.contains(
            "? Custom String(\"Salut {0}\", Global.score) : Custom String(\"Hi {0}\", Global.score)"
        ),
        "{out}"
    );
}

#[test]
fn a_random_argument_one_translation_shows_twice_is_drawn_once() {
    let src = rule("    small_message(event_player(), tr!(\"Roll {0}\", random_integer(1, 6)));");
    let (out, codes) = compile(&src, Some(plan(&[fr()])));
    assert!(codes.is_empty(), "{codes:?}");
    let msg = out.lines().find(|l| l.contains("Small Message")).unwrap();
    assert!(!msg.contains("Random Integer"), "{out}");
    assert!(out.contains("= Random Integer(1, 6);"), "{out}");
    // Without the choice, the source shows it once: no temporary.
    let (out, _) = compile(&src, None);
    let msg = out.lines().find(|l| l.contains("Small Message")).unwrap();
    assert!(msg.contains("Random Integer(1, 6)"), "{out}");
}

#[test]
fn a_translation_that_is_the_text_adds_no_choice() {
    let src = rule("    small_message(event_player(), tr!(\"Same\"));");
    let (out, codes) = compile(&src, Some(plan(&[fr(), de()])));
    assert!(codes.is_empty(), "{codes:?}");
    assert!(
        out.contains("Small Message(Event Player, Custom String(\"Same\"));"),
        "{out}"
    );
}

#[test]
fn what_the_choice_cannot_do_is_said_once() {
    let ko = table("ko", &[("Hello, {}!", "KO {}")]);
    let src = rule(
        "    small_message(event_player(), tr!(\"Hello, {}!\", 1));\n    \
         small_message(event_player(), tr!(\"Hello, {}!\", 2));",
    );
    let (out, codes) = compile(&src, Some(plan(&[ko, fr()])));
    assert_eq!(codes, ["W0438"]);
    assert!(!out.contains("KO"), "{out}");
    // A program without translated texts hears nothing of it.
    let (_, codes) = compile(
        &rule("    small_message(event_player(), \"x\");"),
        Some(plan(&[ko])),
    );
    assert!(codes.is_empty(), "{codes:?}");
}

#[test]
fn the_game_strings_of_a_choice_stay_where_it_is_evaluated() {
    // The same choice in a message and an assignment, repeated: the
    // lengths are not computed once into a temporary, which the server
    // would evaluate for everyone.
    let src = rule(
        "    small_message(all_players(), tr!(\"Hello, {}!\", 1));\n    \
         small_message(all_players(), tr!(\"Hello, {}!\", 1));\n    \
         score = string_length(tr!(\"Hello, {}!\", 1));\n    \
         create_hud_text(visible_to: all_players(), header: tr!(\"Hello, {}!\", 1), \
         location: HudLocation::Left, sort_order: 1);",
    );
    let (out, _) = compile(&src, Some(plan(&[fr(), de()])));
    // The texts themselves may be (they read no game string).
    for l in out
        .lines()
        .filter(|l| l.trim_start().starts_with("Global._hoist"))
    {
        assert!(!l.contains("String Length"), "{l}");
    }
    assert_eq!(out.matches(DE_TEST).count(), 4, "{out}");
}

#[test]
fn programs_without_translations_are_unchanged() {
    // The option changes nothing in a program without `tr!`.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pp = plan(&[fr(), de()]);
    let mut n = 0;
    let dirs = [
        "examples",
        "verify",
        "crates/overrust-compiler/tests/behaviour",
    ];
    let files = dirs
        .iter()
        .flat_map(|d| std::fs::read_dir(root.join(d)).unwrap().flatten());
    for e in files {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "ovr") {
            continue;
        }
        let src = std::fs::read_to_string(&p).unwrap();
        if src.contains("tr!") {
            continue;
        }
        n += 1;
        assert_eq!(
            compile(&src, None),
            compile(&src, Some(pp)),
            "{}",
            p.display()
        );
    }
    assert!(n >= 30, "{n}");
}

/// Compiles an OverPy program.
fn opy(src: &str, t: Tables<'_>) -> (String, Diagnostics) {
    let mut sm = SourceMap::new();
    let root = sm.add("main.opy", src);
    let mut d = Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("not found".into());
    let prog = overpy::compile_in(&mut sm, root, Path::new("main.opy"), &mut load, t, &mut d);
    let text = emit(
        &prog,
        EmitOptions {
            infix: true,
            portable: true,
            lang: None,
        },
    );
    (text, d)
}

fn codes(d: &Diagnostics) -> Vec<&'static str> {
    d.list.iter().map(|x| x.code).collect()
}

fn opy_rule(head: &str, body: &str) -> String {
    format!("{head}\nglobalvar x\nrule \"r\":\n    @Event eachPlayer\n{body}")
}

#[test]
fn overpy_strings_are_chosen_among_the_listed_tables() {
    let src = opy_rule(
        "#!translations en fr de",
        "    smallMessage(eventPlayer, _(\"some string\"))\n    \
         hudHeader(getAllPlayers(), t\"Hello, {}!\".format(localPlayer))\n",
    );
    let (out, d) = opy(&src, Tables::PerPlayer(plan(&[fr(), de()])));
    // de lacks `some string`; W0915 (one language) is not said.
    assert_eq!(codes(&d), ["W0436"], "{:?}", d.list);
    assert!(
        out.contains(&format!(
            "Small Message(Event Player, ({FR_TEST}) ? Custom String(\"une chaine\") : \
             Custom String(\"some string\"));"
        )),
        "{out}"
    );
    assert!(
        out.contains(&format!(
            "({FR_TEST}) ? Custom String(\"Bonjour, {{0}} !\", Local Player) : (({DE_TEST}) ? \
             Custom String(\"Hallo, {{0}}!\", Local Player) : Custom String(\"Hello, {{0}}!\", \
             Local Player))"
        )),
        "{out}"
    );
}

#[test]
fn overpy_tables_and_languages_that_do_not_meet_are_said() {
    // de is not listed; es is listed without a table.
    let src = opy_rule(
        "#!translations en fr es",
        "    smallMessage(eventPlayer, _(\"Hello, {}!\").format(x))\n",
    );
    let (out, d) = opy(&src, Tables::PerPlayer(plan(&[fr(), de()])));
    assert_eq!(codes(&d), ["W0916", "W0916"], "{:?}", d.list);
    assert!(d.list[0].message.contains("`de` table is not used"));
    assert!(d.list[1].message.contains("`es` has no table"));
    assert!(
        out.contains("Bonjour, {0} !") && !out.contains("Hallo"),
        "{out}"
    );
    // Without `#!translations` a translated string is refused, as before.
    let src = opy_rule(
        "",
        "    smallMessage(eventPlayer, _(\"Hello, {}!\").format(1))\n",
    );
    let (_, d) = opy(&src, Tables::PerPlayer(plan(&[fr()])));
    assert!(codes(&d).contains(&"E0973"), "{:?}", codes(&d));
    // `_` of a run-time value stays refused.
    let src = opy_rule(
        "#!translations en fr",
        "    smallMessage(eventPlayer, _(x))\n",
    );
    let (_, d) = opy(&src, Tables::PerPlayer(plan(&[fr()])));
    assert!(codes(&d).contains(&"E0973"), "{:?}", codes(&d));
}

#[test]
fn the_per_player_paste_is_the_compiled_program() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify");
    let langs = [
        "en", "de", "fr", "es", "it", "ru", "pl", "pt", "tr", "ja", "th", "zh",
    ];
    let tables: Vec<&'static Translation> = langs
        .iter()
        .map(|l| {
            let text = std::fs::read_to_string(dir.join(format!("translations/{l}.po"))).unwrap();
            &*Box::leak(Box::new(Translation::parse(&text, l).unwrap()))
        })
        .collect();
    let pp = plan(&tables);
    // Every measured language but ko-KR sees a table of its own.
    assert_eq!(pp.choices.len(), 12);
    let src = std::fs::read_to_string(dir.join("translations.ovr")).unwrap();
    let opts = Options {
        per_player: Some(pp),
        ..keeping_numbers()
    };
    let c = compile_str("translations.ovr", &src, opts).0;
    let codes: Vec<_> = c.diags.list.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["W0438"], "{:?}", c.diags.list);
    let out = c.output.unwrap();
    let on_disk = std::fs::read_to_string(dir.join("translations.ow")).unwrap();
    let command: String = langs
        .iter()
        .map(|l| format!(" --translation verify/translations/{l}.po"))
        .collect();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        out.replace("\r\n", "\n"),
        "regenerate with `overrust compile verify/translations.ovr --no-opt=short-numbers --per-player-language{command} \
         -q -o verify/translations.ow`"
    );
    // Rows L1 to L4 choose among the 12 tables where they are shown.
    for row in ["L1 hud", "L2 local", "L3 world", "L4 message"] {
        let line = out
            .lines()
            .find(|l| l.contains(row) && l.contains(" ? "))
            .unwrap();
        assert_eq!(line.matches(" ? ").count(), 12, "{line}");
        assert!(
            line.contains("zh-CN/zh-TW") && line.contains("as written"),
            "{line}"
        );
    }
}
