//! `std::ui` (unstable): its glue rules are the same text in the docs page,
//! the example mode and the template, so a copy cannot drift (U2, the
//! reset, names the mode's own handles: the template has its own body);
//! the template and the example compile cleanly; the example mode, with
//! its glue rules, does in the simulator what the docs say; each function
//! compiles to the text the docs describe (where it is, which font, sort
//! order, colour, reevaluation), reading the mode's variables live; and a
//! closure that would act inside the checked creation is refused.

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

const DOCS: &str = "docs/std/ui.md";
const EXAMPLE: &str = "examples/ui/main.ovr";
const TEMPLATE: &str = "docs/std/ui-template.ovr";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel))
        .unwrap_or_else(|e| panic!("{rel}: {e}"))
        .replace("\r\n", "\n")
}

/// The glue rules of the docs page: the `rust` blocks of its "Rules you
/// write" section that start with a numbered comment (`// U1: ...`).
fn documented_glue() -> Vec<String> {
    glue_of(DOCS, "// U")
}

/// The `rust` blocks of `docs`' "Rules you write" section that start with
/// `prefix` (`// U`, `// E`).
fn glue_of(docs: &str, prefix: &str) -> Vec<String> {
    let docs = read(docs);
    let section = docs
        .split("\n## Rules you write\n")
        .nth(1)
        .expect("the docs have a \"Rules you write\" section");
    let section = section.split("\n## ").next().unwrap();
    let mut out = Vec::new();
    let mut rest = section;
    while let Some(at) = rest.find("```rust\n") {
        let body = &rest[at + "```rust\n".len()..];
        let end = body.find("```").expect("a closed block");
        let block = &body[..end];
        if block.starts_with(prefix) {
            out.push(block.to_string());
        }
        rest = &body[end + 3..];
    }
    out
}

#[test]
fn the_glue_rules_are_the_same_in_the_docs_the_example_and_the_template() {
    let glue = documented_glue();
    let names: Vec<&str> = glue.iter().map(|b| &b[..b.find(':').unwrap()]).collect();
    assert_eq!(names, ["// U1", "// U2"], "{glue:#?}");
    for file in [EXAMPLE, TEMPLATE] {
        // A copy inside `/* */` is text, not a rule: compare against the
        // code only.
        let src = without_block_comments(&read(file));
        for block in &glue {
            // The template's U2 resets the template's own texts: its
            // comment and rule header are the docs', its body its own.
            let whole = file == EXAMPLE || block.starts_with("// U1");
            let part = if whole {
                block.as_str()
            } else {
                &block[..block.find('{').unwrap()]
            };
            assert!(
                src.contains(part),
                "{file} does not contain this glue rule of {DOCS} verbatim:\n{part}"
            );
        }
        // No glue rule in the file that the docs do not show.
        let in_file = src.matches("rule \"ui: ").count();
        let in_docs: usize = glue.iter().map(|b| b.matches("rule \"ui: ").count()).sum();
        assert_eq!(in_file, in_docs, "{file}");
    }
}

/// `src` without its `/* */` comments (nested ones too). Line comments
/// stay: the glue rules' own comments are part of the text compared.
fn without_block_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut depth = 0usize;
    let mut rest = src;
    while !rest.is_empty() {
        if rest.starts_with("/*") {
            depth += 1;
            rest = &rest[2..];
        } else if depth > 0 && rest.starts_with("*/") {
            depth -= 1;
            rest = &rest[2..];
        } else {
            let c = rest.chars().next().unwrap();
            if depth == 0 {
                out.push(c);
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// The names of the rules a file compiles to (`rule("...")` in the
/// Workshop text).
fn compiled_rule_names(file: &str) -> Vec<String> {
    let o = Command::new(EXE)
        .arg("compile")
        .arg(root().join(file))
        .output()
        .unwrap();
    assert!(o.status.success(), "{file} does not compile");
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter_map(|l| l.strip_prefix("rule(\"")?.strip_suffix("\")"))
        .map(str::to_string)
        .collect()
}

/// The rule names a glue block declares.
fn rule_names(block: &str) -> Vec<String> {
    block
        .lines()
        .filter_map(|l| l.strip_prefix("rule \"")?.split('"').next())
        .map(str::to_string)
        .collect()
}

#[test]
fn every_documented_glue_rule_is_compiled_in_the_example_and_the_template() {
    let names: Vec<String> = documented_glue()
        .iter()
        .flat_map(|b| rule_names(b))
        .collect();
    assert_eq!(names.len(), 3, "{names:?}");
    for file in [EXAMPLE, TEMPLATE] {
        let compiled = compiled_rule_names(file);
        for n in &names {
            assert!(
                compiled.contains(n),
                "{file} compiles to no rule \"{n}\": {compiled:?}"
            );
        }
    }
}

#[test]
fn a_glue_rule_inside_a_block_comment_is_not_counted() {
    let glue = documented_glue();
    let u1 = &glue[0];
    let hidden = format!("/* {u1} */\n");
    assert!(!without_block_comments(&hidden).contains(u1.as_str()));
    let nested = format!("/* /* x */ {u1} */\n");
    assert!(!without_block_comments(&nested).contains(u1.as_str()));
    assert!(without_block_comments(u1).contains(u1.as_str()));
}

/// A mode with every documented glue rule of `std::entity` (E1 to E4) and
/// of `std::ui` (U1, U2), copied verbatim from the two pages, the
/// declarations they name, and a round start that raises every reset
/// flag, as both pages say.
fn both_libraries_mode() -> String {
    let mut src = String::from(
        "use std::entity::{Fx, Hud, HudBar, WorldBar, Pool, Throttle, Handle};\n\
         use std::ui::top;\n\
         global auras: Pool<Fx> = Pool::empty();\n\
         global trails: Pool<Fx> = Pool::empty();\n\
         global load: Throttle = Throttle::calm();\n\
         global personal: Pool<Hud> = Pool::empty();\n\
         global team1_line: Hud;\nglobal team2_line: Hud;\n\
         global first_row: Hud;\nglobal second_row: Hud;\nglobal third_row: Hud;\n\
         global capture_bar: HudBar;\nglobal hill_bar: WorldBar;\n\
         global hud_made: Bool;\n\
         global t0: Number;\n\n",
    );
    let entity = glue_of("docs/std/entity.md", "// E");
    assert_eq!(entity.len(), 4, "{entity:#?}");
    let ui = documented_glue();
    for block in entity.iter().chain(ui.iter()) {
        src.push_str(block);
        src.push('\n');
    }
    // The round start both pages show.
    let docs = read(DOCS);
    let at = docs
        .find("rule \"New round\"")
        .expect("ui.md shows the round start");
    let end = at + docs[at..].find("\n}\n").unwrap() + 3;
    let round_start = &docs[at..end];
    assert!(
        read("docs/std/entity.md").contains(round_start),
        "entity.md and ui.md show different round starts:\n{round_start}"
    );
    src.push_str(round_start);
    src
}

#[test]
fn both_libraries_documented_resets_clear_both() {
    let probe = r#"
#[test(players: 1)]
fn probe_both_resets() {
    wait(1);
    t0 = text_count();
    let a = players_in_slot(0, Team::Team1);
    create_effect(all_players(), Effect::Sphere, Color::White, vector(0, 0, 0), 1, EffectReevaluation::None);
    trails.keep(Fx::adopt(), a, 10);
    personal.keep(top(|| "a"), a, 10);
    team1_line = top(|| "b");
    assert_eq(trails.len(), 1);
    assert_eq(personal.len(), 1);
    assert_eq(text_count(), t0 + 2);
    start_holding_button(host_player(), Button::Ultimate);
    wait(0.1);
    stop_holding_button(host_player(), Button::Ultimate);
    wait(0.5);
    // Both reset rules ran: both flags are down, both pools empty, and
    // the texts are gone.
    assert(!entity_reset);
    assert(!ui_reset);
    assert_eq(trails.len(), 0);
    assert_eq(personal.len(), 0);
    assert(team1_line.is_none());
    assert_eq(text_count(), t0);
}
"#;
    let src = both_libraries_mode();
    let (ok, out, err) = run(&["check"], &src, "both-check");
    assert!(ok, "{out}\n{err}");
    passes(&(src + probe), "both");
}

#[test]
fn one_shared_reset_flag_would_leave_one_library_unreset() {
    // The control: the same mode with both reset rules on one flag (the
    // documented rules before each had its own) fails the probe's check.
    let src = both_libraries_mode()
        .replace("entity_reset", "reset_flag")
        .replace("ui_reset", "reset_flag")
        .replacen("global reset_flag: Bool;\n", "", 1);
    let probe = r#"
#[test(players: 1)]
fn probe_shared_flag() {
    wait(1);
    let a = players_in_slot(0, Team::Team1);
    create_effect(all_players(), Effect::Sphere, Color::White, vector(0, 0, 0), 1, EffectReevaluation::None);
    trails.keep(Fx::adopt(), a, 10);
    personal.keep(top(|| "a"), a, 10);
    reset_flag = true;
    wait(0.5);
    assert_eq(trails.len() + personal.len(), 0);
}
"#;
    let (ok, out, err) = run(&["test"], &(src + probe), "shared");
    // It compiles and runs; only the reset check fails.
    assert!(
        !ok && out.contains("probe_shared_flag ... FAILED")
            && out.contains("trails.len() + personal.len() == 0 (1 != 0)"),
        "{out}\n{err}"
    );
}

fn run(args: &[&str], src: &str, tag: &str) -> (bool, String, String) {
    let p = std::env::temp_dir().join(format!("overrust-std-ui-{tag}-{}.ovr", std::process::id()));
    std::fs::write(&p, src).unwrap();
    let o = Command::new(EXE).args(args).arg(&p).output().unwrap();
    let _ = std::fs::remove_file(&p);
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn the_template_and_the_example_compile_without_a_diagnostic() {
    for file in [TEMPLATE, EXAMPLE] {
        let o = Command::new(EXE)
            .arg("check")
            .arg(root().join(file))
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&o.stdout);
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(
            o.status.success() && out.trim().is_empty() && err.trim().is_empty(),
            "{file}:\n{out}\n{err}"
        );
    }
}

/// Played in the simulator: two players, a bot that joins and leaves, the
/// host's label within the budget, a bot that joins at the text cap, and
/// a reset.
const PROBE: &str = r#"
#[test(players: 2, seconds: 40)]
fn probe_ui_example() {
    wait(1.5);
    let a = players_in_slot(0, Team::Team1);
    // Two team lines, three score rows, two bars, and a panel per player.
    assert(hud_made);
    assert(!capture_bar.is_none());
    assert(!hill_bar.is_none());
    assert(personal.holds(a));
    assert_eq(personal.len(), 2);
    assert_eq(text_count(), 9);
    // A bot joins: one more panel, one more slot.
    create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(5, 0, 5), vector(0, 0, 1));
    wait(1.5);
    assert_eq(personal.len(), 3);
    assert_eq(text_count(), 10);
    // It leaves: a global rule made its panel, so the game keeps it (as the
    // simulator models check L6), and U1 forgets and destroys it a second
    // later.
    destroy_dummy_bot(Team::Team2, 3);
    wait(0.5);
    assert_eq(text_count(), 10);
    wait(1);
    assert(!ui_sweep);
    assert_eq(personal.len(), 2);
    assert_eq(text_count(), 9);
    // The label, within the budget: made once, replaced, not piled up.
    start_holding_button(host_player(), Button::Reload);
    wait(0.1);
    stop_holding_button(host_player(), Button::Reload);
    wait(0.1);
    assert(!bonus.is_none());
    assert_eq(text_count(), 10);
    assert_eq(free_texts, 128 - 8 - 10);
    start_holding_button(host_player(), Button::Reload);
    wait(0.1);
    stop_holding_button(host_player(), Button::Reload);
    wait(0.1);
    assert_eq(text_count(), 10);
    // Near the cap the budget keeps the reserve: no label.
    let i = 0;
    while i < 128 - 8 - 10 + 1 {
        create_hud_text(visible_to: all_players(), header: "filler");
        i += 1;
    }
    start_holding_button(host_player(), Button::Reload);
    wait(0.1);
    stop_holding_button(host_player(), Button::Reload);
    wait(0.1);
    assert(bonus.is_none());
    // At the cap a player who joins gets no panel (none, not another
    // text's id), and gets one once there is room.
    while text_count() < 128 {
        create_hud_text(visible_to: all_players(), header: "filler");
    }
    create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(5, 0, 5), vector(0, 0, 1));
    wait(1.5);
    let bot = players_in_slot(3, Team::Team2);
    assert(!personal.holds(bot));
    assert_eq(personal.len(), 2);
    destroy_hud_text(last_text_id());
    wait(1.5);
    assert(personal.holds(bot));
    assert_eq(personal.len(), 3);
    assert_eq(text_count(), 128);
    // U2: a reset destroys the round's texts, and the rules make them
    // again: the HUD at once, the panels on the next pass.
    start_holding_button(host_player(), Button::Ultimate);
    wait(0.1);
    stop_holding_button(host_player(), Button::Ultimate);
    wait(0.1);
    assert(hud_made);
    assert_eq(personal.len(), 0);
    assert_eq(text_count(), 128 - 3);
    wait(1.5);
    assert_eq(personal.len(), 3);
    assert_eq(text_count(), 128);
}
"#;

fn passes(src: &str, tag: &str) {
    let (ok, out, err) = run(&["test"], src, tag);
    assert!(
        ok && out.contains("test result: ok. 1 passed"),
        "{out}\n{err}"
    );
}

#[test]
fn the_example_shows_its_texts_and_sweeps_a_leaver_in_the_simulator() {
    passes(&(read(EXAMPLE) + PROBE), "example");
}

#[test]
fn without_the_sweep_a_leavers_panel_stays_in_the_pool() {
    // The probe's U1 check is not met by the game's own leave: take the
    // sweep away and the bot's entry and its panel stay.
    let src = read(EXAMPLE);
    let from = "    personal.release_gone();\n";
    assert!(src.contains(from), "U1 has changed: update this test");
    let probe = r#"
#[test(players: 0)]
fn probe_no_sweep() {
    create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(5, 0, 5), vector(0, 0, 1));
    wait(1.5);
    assert_eq(personal.len(), 1);
    assert_eq(text_count(), 8);
    destroy_dummy_bot(Team::Team2, 3);
    wait(2.5);
    assert_eq(personal.len(), 1);
    assert_eq(text_count(), 8);
}
"#;
    passes(&(src.replace(from, "") + probe), "nosweep");
}

/// Every function once, its options given in different ways.
const EVERY_FUNCTION: &str = r#"use std::entity::{Hud, HudBar, WorldBar, WorldText};
use std::ui::{top, top_for, left, left_for, right, right_for, bar_top, bar_at, label_at};
global score: Number;
global spot: Vector;
global h1: Hud;
global h2: Hud;
global h3: Hud;
global h4: Hud;
global h5: Hud;
global h6: Hud;
global h7: Hud;
global h8: Hud;
global hb: HudBar;
global wb: WorldBar;
global wt: WorldText;
player k: Number;
rule "HUD" {
    h1 = top(|| score);
    h2 = top_for(|| host_player(), || score, sort: 1, color: Color::Red);
    h3 = left(|| score, sort: 2, color: Color::Green);
    h4 = left_for(|| all_players(Team::Team1), || score, 3, Color::Blue);
    h5 = right(|| score, color: Color::Yellow);
    h6 = right_for(|| host_player(), || score);
    h7 = left(|| local_player().k);
    h8 = right(|| local_player().k, sort: 4);
    hb = bar_top(|| score, || "Cap", sort: 5, color: Color::Orange);
    wb = bar_at(|| spot, || score, || "Hill");
    wt = label_at(|| spot, || "Here", scale: 2, color: Color::Purple);
}
"#;

fn compiled(src: &str, tag: &str) -> String {
    let (ok, out, err) = run(&["compile"], src, tag);
    assert!(ok, "{out}\n{err}");
    out
}

#[test]
fn each_function_compiles_to_the_text_the_docs_describe() {
    let out = compiled(EVERY_FUNCTION, "every");
    // Only who sees it and what it says are re-evaluated: sort order and
    // colour are plain values, read once.
    let vs = "Visible To and String, Default Visibility);";
    for text in [
        // `top`: header, top; defaults sort 0 and white.
        format!(
            "Create HUD Text(All Players(All Teams), Global.score, Null, Null, Top, 0, Color(White), Color(White), Color(White), {vs}"
        ),
        format!(
            "Create HUD Text(Host Player, Global.score, Null, Null, Top, True, Color(Red), Color(White), Color(White), {vs}"
        ),
        // `left`: subheader, left.
        format!(
            "Create HUD Text(All Players(All Teams), Null, Global.score, Null, Left, 2, Color(White), Color(Green), Color(White), {vs}"
        ),
        format!(
            "Create HUD Text(All Players(Team 1), Null, Global.score, Null, Left, 3, Color(White), Color(Blue), Color(White), {vs}"
        ),
        // `right`: body, right.
        format!(
            "Create HUD Text(All Players(All Teams), Null, Null, Global.score, Right, 0, Color(White), Color(White), Color(Yellow), {vs}"
        ),
        format!(
            "Create HUD Text(Host Player, Null, Null, Global.score, Right, 0, Color(White), Color(White), Color(White), {vs}"
        ),
        // One text for everyone, reading the local player.
        format!(
            "Create HUD Text(All Players(All Teams), Null, Local Player.k, Null, Left, 0, Color(White), Color(White), Color(White), {vs}"
        ),
        format!(
            "Create HUD Text(All Players(All Teams), Null, Null, Local Player.k, Right, 4, Color(White), Color(White), Color(White), {vs}"
        ),
        "Create Progress Bar HUD Text(All Players(All Teams), Global.score, Custom String(\"Cap\"), Top, 5, Color(Orange), Color(White), Visible To and Values, Default Visibility);".to_string(),
        "Create Progress Bar In-World Text(All Players(All Teams), Global.score, Custom String(\"Hill\"), Global.spot, 1, Do Not Clip, Color(White), Color(White), Visible To Position and Values, Default Visibility);".to_string(),
        "Create In-World Text(All Players(All Teams), Custom String(\"Here\"), Global.spot, 2, Clip Against Surfaces, Visible To Position and String, Color(Purple), Default Visibility);".to_string(),
    ] {
        assert!(out.contains(&text), "no `{text}` in:\n{out}");
    }
    // Each reads the count, creates only below the cap, and adopts only
    // when the count rose by one across the creation.
    assert_eq!(out.matches(" = Text Count;").count(), 11, "{out}");
    assert_eq!(out.matches(" < 128);").count(), 11, "{out}");
    assert_eq!(
        out.matches("If(Text Count == (Global._tmp").count(),
        11,
        "{out}"
    );
    assert_eq!(out.matches("= Last Text ID;").count(), 11, "{out}");
    // The closures are live reads: no copy of `score` or `spot` is kept,
    // and constant options need no variable. The handles pass through
    // shared temporaries.
    let vars = out.split("rule(").next().unwrap();
    for v in ["score", "spot", "_tmp0"] {
        assert!(vars.contains(&format!(": {v}\n")), "{vars}");
    }
    let declared = vars
        .lines()
        .filter(|l| l.trim_start().starts_with(|c: char| c.is_ascii_digit()))
        .count();
    // score, spot, 11 handles, the temporaries, and the player's `k`.
    let temporaries = vars.matches(": _tmp").count();
    assert_eq!(declared, 2 + 11 + temporaries + 1, "{vars}");
}

#[test]
fn a_plain_value_would_be_frozen_where_a_closure_is_live() {
    // Why the text is a closure: the same line built from a value keeps a
    // copy of it in a variable, set once.
    let src = "global score: Number;\n\
               fn frozen_line(v: Number) {\n    create_hud_text(visible_to: all_players(), header: v);\n}\n\
               rule \"HUD\" {\n    frozen_line(score);\n    let _ = std::ui::top(|| score);\n}\n";
    let out = compiled(src, "frozen");
    assert!(out.contains("Global.v = Global.score;"), "{out}");
    assert!(
        out.contains("Create HUD Text(All Players(All Teams), Global.v,"),
        "{out}"
    );
    assert!(
        out.contains("Create HUD Text(All Players(All Teams), Global.score,"),
        "{out}"
    );
}

#[test]
fn a_panel_is_three_lines_in_one_text_and_a_score_row_sorts_the_lobby() {
    let src = r#"use std::entity::Hud;
use std::ui::{panel_left, panel_left_for, score_row};
player hill_time: Number;
global h1: Hud;
global h2: Hud;
rule "HUD" {
    h1 = panel_left(|| "Objective", || "Hold the hill", || local_player().hill_time, sort: 1, color: Color::Yellow);
    h2 = score_row(1, |p| p.hill_time, Color::Orange);
}
rule "Panel" on each_player(team: All, player: All) {
    let _ = panel_left_for(|| event_player(), || "You", || hero_of(event_player()), || hill_time);
}
"#;
    let out = compiled(src, "panels");
    for text in [
        "Create HUD Text(All Players(All Teams), Custom String(\"Objective\"), Custom String(\"Hold the hill\"), Local Player.hill_time, Left, True, Color(Yellow), Color(White), Color(White), Visible To and String, Default Visibility);",
        "Create HUD Text(Event Player, Custom String(\"You\"), Hero Of(Event Player), Event Player.hill_time, Left, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility);",
        "Create HUD Text(All Players(All Teams), Null, Null, Custom String(\"{0}. {1} {2}\", 2, Sorted Array(All Players(All Teams), 0 - Current Array Element.hill_time)[True], First Of(Mapped Array(Array(Sorted Array(All Players(All Teams), 0 - Current Array Element.hill_time)[True]), Current Array Element.hill_time))), Right, 11, Color(White), Color(White), Color(Orange), Visible To and String, Default Visibility);",
    ] {
        assert!(
            out.contains(text),
            "no `{text}` in:
{out}"
        );
    }
    // The two ids kept; `let _` keeps none.
    assert_eq!(out.matches("= Last Text ID;").count(), 2, "{out}");
}

#[test]
fn a_closure_that_would_act_inside_the_checked_creation_is_refused() {
    // The text closure lands between the count read and the check: a wait,
    // a second text or a subroutine call there is refused (E0530).
    for (body, what) in [
        ("fn slow() -> Number {\n    wait(0.5);\n    1\n}\n", "slow"),
        (
            "fn noisy() -> Number {\n    create_hud_text(visible_to: all_players(), header: \"side\");\n    1\n}\n",
            "noisy",
        ),
    ] {
        let src = format!("{body}rule \"HUD\" {{\n    let _ = std::ui::top(|| {what}());\n}}\n");
        let (ok, out, err) = run(&["check"], &src, what);
        assert!(!ok && err.contains("E0530"), "{what}:\n{out}\n{err}");
    }
}

#[test]
fn a_score_rows_rank_in_a_loop_is_one_variable_for_every_row() {
    // Why the rows are written out: `rank` is a plain parameter, kept in
    // one variable per call site, so in a loop every row reads the last
    // rank, with or without `evaluate_once` at the call.
    for arg in ["i", "evaluate_once(i)"] {
        let src = format!(
            "player k: Number;\nrule \"HUD\" {{\n    for i in 0..3 {{\n        let _ = std::ui::score_row({arg}, |p| p.k);\n    }}\n}}\n"
        );
        let out = compiled(&src, "rows");
        assert!(out.contains("Global.rank = "), "{out}");
        assert!(
            out.contains("Right, Global.base + Global.rank,")
                || out.contains("Right, 10 + Global.rank,"),
            "{out}"
        );
    }
}
