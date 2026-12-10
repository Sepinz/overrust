//! `--per-player-language` from the command line (Phase II C4), and in the
//! simulator. The simulator writes the game's strings in English (it
//! models no other text language), so a test there sees what an en-US
//! viewer sees: the `en` table, else the text as written. Which table a
//! viewer in another language sees is checked on the compiled text
//! (`overrust-compiler/tests/translations_per_player.rs`) and, in game,
//! by row 2p of the sitting (`verify/translations.ow`).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

const PROGRAM: &str = r#"global shown: String = "";
rule "show" {
    shown = tr!("Hello, {}!", 3);
}
#[test]
fn an_english_viewer() {
    wait(0.5);
    assert_eq(shown, "EXPECTED");
    create_hud_text(visible_to: all_players(), header: tr!("Hello, {}!", 4), location: HudLocation::Left, sort_order: 1);
}
"#;

fn po(lang: &str, hello: &str) -> String {
    format!(
        "msgid \"\"\nmsgstr \"Language: {lang}\\n\"\n\nmsgid \"Hello, {{}}!\"\nmsgstr \"{hello}\"\n"
    )
}

/// A folder of its own with the program and the tables.
fn setup(name: &str, expected: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("overrust-tr-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.ovr"), PROGRAM.replace("EXPECTED", expected)).unwrap();
    std::fs::write(dir.join("en.po"), po("en", "Hi, {}!")).unwrap();
    std::fs::write(dir.join("fr.po"), po("fr", "Bonjour, {} !")).unwrap();
    std::fs::write(dir.join("ko.po"), po("ko", "KO {}")).unwrap();
    std::fs::write(dir.join("nl.po"), po("nl", "Hallo, {}!")).unwrap();
    dir
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(EXE)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(o: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn the_simulator_sees_what_an_english_viewer_sees() {
    let dir = setup("sim-en", "Hi, 3!");
    let o = run(
        &dir,
        &[
            "test",
            "p.ovr",
            "--translation",
            "fr.po",
            "--translation",
            "en.po",
            "--per-player-language",
        ],
    );
    let (out, err) = text(&o);
    assert!(
        o.status.success() && out.contains("1 passed"),
        "{out}\n{err}"
    );
    // ko-KR players see the `en` table: said once.
    assert_eq!(err.matches("W0438").count(), 1, "{err}");
    let _ = std::fs::remove_dir_all(&dir);

    // Without an `en` table, the text as written.
    let dir = setup("sim-written", "Hello, 3!");
    let o = run(
        &dir,
        &[
            "test",
            "p.ovr",
            "--translation",
            "fr.po",
            "--per-player-language",
        ],
    );
    let (out, err) = text(&o);
    assert!(
        o.status.success() && out.contains("1 passed"),
        "{out}\n{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_choice_is_asked_for_and_checked() {
    let dir = setup("cli", "");
    let refused = |args: &[&str], want: &str| {
        let o = run(&dir, args);
        let (_, err) = text(&o);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {err}");
        assert!(err.contains(want), "{args:?}: {err}");
    };
    // Two tables are one build in one language only with the flag.
    refused(
        &[
            "compile",
            "p.ovr",
            "--translation",
            "fr.po",
            "--translation",
            "en.po",
        ],
        "add `--per-player-language`",
    );
    refused(
        &["compile", "p.ovr", "--per-player-language"],
        "none was given",
    );
    refused(
        &[
            "compile",
            "p.ovr",
            "--translation",
            "nl.po",
            "--per-player-language",
        ],
        "not one of the game's text languages",
    );
    refused(
        &[
            "compile",
            "p.ovr",
            "--translation",
            "en.po",
            "--translation",
            "en.po",
            "--per-player-language",
        ],
        "cannot be told apart",
    );
    // A ko table is never chosen.
    let o = run(
        &dir,
        &[
            "compile",
            "p.ovr",
            "--translation",
            "ko.po",
            "--translation",
            "fr.po",
            "--per-player-language",
        ],
    );
    let (out, err) = text(&o);
    assert!(o.status.success(), "{err}");
    assert!(err.contains("the `ko` table is not used"), "{err}");
    assert!(!out.contains("KO") && out.contains("Bonjour, 3 !"), "{out}");
    // One table without the flag: the build in its language, as before.
    let o = run(&dir, &["compile", "p.ovr", "--translation", "fr.po"]);
    let (out, _) = text(&o);
    assert!(
        o.status.success() && !out.contains("String Length"),
        "{out}"
    );
    assert!(out.contains("Bonjour, 3 !"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_new_findings_are_explained() {
    for code in ["W0438", "W0916"] {
        let o = Command::new(EXE)
            .args(["--explain", code])
            .output()
            .unwrap();
        assert!(o.status.success(), "{code}");
    }
}
