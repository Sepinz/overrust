//! Whole programs written in each of the 15 text languages and read back
//! (Phase II C1/C3): the language is told from the text among all 14
//! tables, and the program read is the one written, event filters and
//! all. What a language cannot write so that it reads back (two elements
//! the game names alike, with nothing in the call to tell them apart) is
//! refused when writing (E0520), never written to be misread.

use overrust_catalog::locale::Lang;
use overrust_catalog::probe::locale_probes;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::{Diagnostics, Severity};
use overrust_workshop::emit::emit_checked;
use overrust_workshop::{EmitOptions, Program, Reader, emit, parse_workshop, parse_workshop_in};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

/// The 14 text languages besides English.
const LANGS: [&str; 14] = [
    "de-DE", "es-ES", "es-MX", "fr-FR", "it-IT", "ja-JP", "ko-KR", "pl-PL", "pt-BR", "ru-RU",
    "th-TH", "tr-TR", "zh-CN", "zh-TW",
];

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn lang(code: &str) -> &'static Lang {
    static ALL: OnceLock<Vec<&'static Lang>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        LANGS
            .iter()
            .map(|c| {
                let p = root().join(format!("catalog/locales/{c}.tsv"));
                let t = std::fs::read_to_string(&p).unwrap();
                let l = Lang::from_table(c, &t).unwrap_or_else(|e| panic!("{c}: {e:?}"));
                &*Box::leak(Box::new(l))
            })
            .collect()
    });
    match LANGS.iter().position(|c| *c == code) {
        Some(i) => all[i],
        None => {
            static EN: OnceLock<Lang> = OnceLock::new();
            EN.get_or_init(Lang::english)
        }
    }
}

/// Every table's reader, in [`LANGS`] order: what a copy is read with.
fn readers() -> Vec<&'static Reader> {
    LANGS.iter().map(|c| Reader::of(lang(c))).collect()
}

/// English first, then the 14 tables.
fn all_codes() -> impl Iterator<Item = &'static str> {
    std::iter::once("en-US").chain(LANGS)
}

fn emit_options(code: &str) -> EmitOptions {
    EmitOptions {
        lang: (code != "en-US").then(|| lang(code)),
        ..EmitOptions::default()
    }
}

/// Reads `text`, written in `code`, with every table, and returns the
/// program. It must read as `code`; or as a language it fits as well,
/// which W0710 names; or as English where `code` writes it as English
/// does, word for word (`english`, the program written in English: ru-RU
/// writes the event values in English, for one).
fn read_back(text: &str, code: &str, what: &str, english: &str) -> Program {
    let rs = readers();
    let mut d = Diagnostics::new();
    let (prog, read_as) = parse_workshop_in(text, 0, &rs, &mut d);
    // Each error with the text around it.
    let errors: Vec<String> = d
        .list
        .iter()
        .filter(|x| x.severity == Severity::Error)
        .map(|x| {
            let at = x.span.lo as usize;
            let lo = text.floor_char_boundary(at.saturating_sub(120));
            let hi = text.ceil_char_boundary((at + 60).min(text.len()));
            format!("{}\n---\n{}\n---", x.message, &text[lo..hi])
        })
        .collect();
    assert!(
        errors.is_empty(),
        "{what} in {code}:\n{}",
        errors.join("\n")
    );
    if read_as != code {
        let tie = d
            .list
            .iter()
            .any(|x| x.code == "W0710" && x.message.contains(code));
        // English is never read as another language.
        assert_ne!(code, "en-US", "{what}: read as {read_as}, {:?}", d.list);
        let as_english = read_as == "en-US" && text == english;
        assert!(
            tie || as_english,
            "{what} in {code}: read as {read_as}, {:?}",
            d.list
        );
    }
    prog
}

/// The probe pastes, which hold every action, value, constant and event:
/// each language writes them (but the rules it refuses) and reads them
/// back to the same program.
#[test]
fn every_element_reads_back_in_every_language() {
    let mut refused: BTreeSet<String> = BTreeSet::new();
    for p in locale_probes() {
        let mut d = Diagnostics::new();
        let mut prog = parse_workshop(&p.text, 0, &mut d);
        assert!(!d.has_errors(), "{}: {:?}", p.file, d.list);
        // Settings names are not in the tables: checked on their own.
        prog.settings = None;
        for code in all_codes() {
            let opts = emit_options(code);
            let (_, _, problems) = emit_checked(&prog, opts);
            // The rules this language cannot write are left out, and
            // listed: one rule per element, so each is one element.
            let mut kept = prog.clone();
            if !problems.is_empty() {
                let mut one = prog.clone();
                kept.rules = prog
                    .rules
                    .iter()
                    .filter(|r| {
                        one.rules = vec![(*r).clone()];
                        let (_, _, pr) = emit_checked(&one, opts);
                        for x in &pr {
                            refused.insert(format!("{code}\t{x}"));
                        }
                        pr.is_empty()
                    })
                    .cloned()
                    .collect();
            }
            let (text, _, problems) = emit_checked(&kept, opts);
            assert!(problems.is_empty(), "{} in {code}: {problems:?}", p.file);
            let mut english = emit(&kept, EmitOptions::default());
            if code != "en-US" && p.file == "4-values.ow" {
                // No table names Number: the game writes `Number(12345)`
                // as `12345`, and so does every other language.
                assert!(text.contains("out = 12345;"), "{code}");
                english = english.replace("Number(12345)", "12345");
            }
            let back = read_back(&text, code, p.file, &english);
            assert_eq!(
                emit(&back, EmitOptions::default()),
                english,
                "{} in {code}",
                p.file
            );
        }
    }
    // Exactly the names each language gives two elements alike, with
    // nothing to tell them apart, are refused.
    let refused: Vec<String> = refused.into_iter().collect();
    let file = root().join("crates/overrust-compiler/tests/data/locale-refused.txt");
    if std::env::var_os("OVERRUST_BLESS").is_some() {
        let mut t = String::from(
            "# What each language refuses to write (E0520), from\n\
             # locale_roundtrip.rs; OVERRUST_BLESS=1 rewrites it.\n",
        );
        for r in &refused {
            t.push_str(r);
            t.push('\n');
        }
        std::fs::write(&file, t).unwrap();
    }
    let expected: Vec<String> = std::fs::read_to_string(&file)
        .unwrap()
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect();
    assert_eq!(refused, expected, "refused names changed");
}

/// The names every table gives two elements of one class: each either
/// reads by its call (the elements take different parameters) or is
/// refused when written; nothing else collides.
#[test]
fn every_collision_is_read_by_context_or_refused() {
    let mut out = Vec::new();
    for code in LANGS {
        for c in Reader::of(lang(code)).collisions() {
            out.push(format!("{code}\t{c}"));
        }
    }
    let expected = [
        // Told apart by their parameters: a player or a hero; a player
        // and a name or a player alone.
        "de-DE\taction: start forcing dummy bot name (Start Forcing Dummy Bot Name, Stop Forcing Dummy Bot Name)",
        "tr-TR\tvalue: kahraman (Hero Of, Hero)",
    ];
    let resolved: Vec<&String> = out
        .iter()
        .filter(|c| expected.contains(&c.as_str()))
        .collect();
    assert_eq!(resolved.len(), expected.len(), "{out:#?}");
    // 7 names: the 2 above, read by context, and 5 pairs refused (tr-TR's
    // `Hız` and `Küre` read as the one the game was seen to read them as,
    // `a_name_the_game_reads_as_one_element_is_that_one`). A
    // Balanced Overwatch mode sharing its base mode's name is not a
    // collision: the name reads as the base mode, which the game holds it
    // as (`a_mode_the_game_holds_as_another_reads_as_that_one`).
    assert_eq!(out.len(), 7, "{out:#?}");
    // No event or block keyword is shared: the emitter checks only
    // actions, values and constants, so a shared event name would be
    // written and fail to read.
    assert!(!out.iter().any(|c| c.contains("\tevent:")), "{out:#?}");
    // Every element of the other 5 is refused, and nothing else: the
    // pinned list `every_element_reads_back_in_every_language` checks.
    let mut want: Vec<String> = Vec::new();
    for c in out.iter().filter(|c| !expected.contains(&c.as_str())) {
        let (code, rest) = c.split_once('\t').unwrap();
        let names = &rest[rest.rfind('(').unwrap() + 1..rest.len() - 1];
        for n in names.split(", ") {
            want.push(format!("{code}\t{n}"));
        }
    }
    want.sort();
    let mut refused: Vec<String> = std::fs::read_to_string(
        root().join("crates/overrust-compiler/tests/data/locale-refused.txt"),
    )
    .unwrap()
    .lines()
    // Refused for a shared name; the others have no name yet, or are
    // held by the game as the variant whose name they share.
    .filter(|l| {
        !l.starts_with('#') && l.contains(" is also the ") && !l.contains("and the game reads")
    })
    .map(|l| {
        let (code, why) = l.split_once('\t').unwrap();
        format!("{code}\t{}", why.split_once(':').unwrap().0)
    })
    .collect();
    refused.sort();
    assert_eq!(refused, want);
}

/// The game writes team constants bare where a value goes (`Team 1`):
/// no language may give one the name of a value, which would be read
/// instead.
#[test]
fn no_bare_team_is_named_like_a_value() {
    let c = overrust_catalog::catalog();
    let team = c.enum_by_name("Team").unwrap();
    for code in LANGS {
        let l = lang(code);
        let values: std::collections::HashSet<String> = (0..c.values.len())
            .filter_map(|i| l.value(overrust_catalog::ValueId(i as u16)))
            .map(|n| n.to_lowercase())
            .collect();
        for v in 0..c.enum_(team).variants.len() {
            let n = l.variant(team, v as u16).to_lowercase();
            assert!(!values.contains(&n), "{code}: `{n}`");
        }
    }
}

/// A shared name nested in itself is read in time linear in the text,
/// not in the number of ways to read it.
#[test]
fn nested_shared_names_read_quickly() {
    let mut e = "Event Player".to_string();
    for _ in 0..40 {
        e = format!("Hero Of({e})");
    }
    let text = format!(
        "rule(\"a\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n\t\tGlobal.a = {e};\n\t}}\n}}\n"
    );
    let mut d = Diagnostics::new();
    let prog = parse_workshop(&text, 0, &mut d);
    let (written, _, problems) = emit_checked(&prog, emit_options("tr-TR"));
    assert!(problems.is_empty(), "{problems:?}");
    let t = std::time::Instant::now();
    let english = emit(&prog, EmitOptions::default());
    let back = read_back(&written, "tr-TR", "nested", &english);
    // Linear takes milliseconds; one reading per way to read the whole
    // (2^40) would never end. The bound is loose for a loaded machine.
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
    assert_eq!(emit(&back, EmitOptions::default()), english);
}

/// English text with a word another language knows (here a subroutine
/// named as ru-RU names Ana) is still read as English: where the
/// language with more names does not read the text, the next does.
#[test]
fn a_stray_foreign_name_does_not_change_the_language() {
    let text = "subroutines\n{\n\t0: Ана\n}\n\nrule(\"a\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\t\tCall Subroutine(Ана);\n\t\tGlobal.h = Hero(Ana);\n\t}\n}\n";
    let mut d = Diagnostics::new();
    let (_, read_as) = parse_workshop_in(text, 0, &readers(), &mut d);
    assert_eq!(read_as, "en-US", "{:?}", d.list);
    assert!(!d.has_errors(), "{:?}", d.list);
}

/// Compiles `src` in English and in `code`; the text written in `code`
/// reads back to the English output, whole.
fn round_trip(name: &str, src: &str, code: &str) {
    let d = Options::default();
    let english = compile_str(name, src, d).0;
    let english = english
        .output
        .unwrap_or_else(|| panic!("{name}: {:?}", english.diags.list));
    let opts = Options {
        emit: emit_options(code),
        ..d
    };
    let c = compile_str(name, src, opts).0;
    let written = c
        .output
        .unwrap_or_else(|| panic!("{name} in {code}: {:?}", c.diags.list));
    let back = read_back(&written, code, name, &english);
    assert_eq!(
        emit(&back, EmitOptions::default()),
        english,
        "{name} in {code}"
    );
}

#[test]
fn the_examples_read_back_in_every_language() {
    for f in ["examples/hello.ovr", "examples/streaks.ovr"] {
        let src = std::fs::read_to_string(root().join(f)).unwrap();
        for code in all_codes() {
            round_trip(f, &src, code);
        }
    }
}

/// The three defects the statistic sitting found (2026-12-08): ru-RU
/// read as English, so not its hero names; es-ES read as English, so
/// its event filter kept as written; tr-TR's `Kahraman`, both Hero and
/// Hero Of.
#[test]
fn heroes_and_filters_read_back_in_every_language() {
    let src = r#"global a: Number = 0;
global h: Hero = Hero::Ana;

rule "heroes" on each_player(team: Team1, player: Slot0) {
    h = hero_of(event_player());
    h = Hero::Ana;
    h = all_heroes()[0];
    if hero_of(event_player()) == Hero::Mercy {
        a = player_hero_stat(event_player(), Hero::Ana, Statistic::ShotsFired);
    }
}

rule "teams" on each_player(team: All, player: All) {
    a = player_stat(event_player(), Statistic::Eliminations);
}
"#;
    for code in all_codes() {
        round_trip("heroes.ovr", src, code);
    }
}

/// `Kahraman(...)` is Hero or Hero Of by what it is given; de-DE's one
/// name for Start and Stop Forcing Dummy Bot Name, by how many.
#[test]
fn a_shared_name_is_read_by_its_arguments() {
    let text = "rule(\"a\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\t\t\
                Global.a = Hero Of(Event Player);\n\t\tGlobal.b = Hero(Ana);\n\t\t\
                Global.c = Hero Of(Hero Of(Global.p));\n\t\t\
                Start Forcing Dummy Bot Name(Global.p, Custom String(\"x\"));\n\t\t\
                Stop Forcing Dummy Bot Name(Global.p);\n\t}\n}\n";
    let mut d = Diagnostics::new();
    let prog = parse_workshop(text, 0, &mut d);
    let english = emit(&prog, EmitOptions::default());
    for (code, shared, n) in [
        ("tr-TR", "Kahraman(", 4),
        ("de-DE", "Start Forcing Dummy Bot Name(", 2),
    ] {
        let (written, _, problems) = emit_checked(&prog, emit_options(code));
        assert!(problems.is_empty(), "{code}: {problems:?}");
        assert_eq!(written.matches(shared).count(), n, "{code}: {written}");
        let back = read_back(&written, code, code, &english);
        assert_eq!(emit(&back, EmitOptions::default()), english, "{code}");
    }
}

/// A name with nothing to tell its elements apart is refused when
/// written: never written to be read back as the other.
#[test]
fn a_name_that_cannot_be_read_back_is_refused() {
    // From the compiler: E0520, and no output.
    let src = "global a: Number = 0;\nrule \"r\" on each_player(team: All, player: All) {\n    a = magnitude_of(velocity_of(event_player()));\n}\n";
    let c = compile_str("a.ovr", src, Options::default()).0;
    assert!(c.output.is_some(), "{:?}", c.diags.list);
    let opts = Options {
        emit: emit_options("tr-TR"),
        ..Options::default()
    };
    let c = compile_str("a.ovr", src, opts).0;
    let e: Vec<_> = c.diags.list.iter().filter(|d| d.code == "E0520").collect();
    assert!(
        e.iter().any(
            |d| d.message.contains("Velocity Of") && d.message.contains("reads it as Speed Of")
        ),
        "{:?}",
        c.diags.list
    );
    assert!(c.output.is_none());
    // A value, an action and a constant, each written alike in th-TH.
    let text = "rule(\"a\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\t\t\
                Enable Game Mode In-World UI;\n\t\tGlobal.a = Color(Purple);\n\t}\n}\n";
    let mut d = Diagnostics::new();
    let prog = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let (_, _, problems) = emit_checked(&prog, emit_options("th-TH"));
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems
            .iter()
            .any(|p| p.contains("Disable Game Mode In-World UI"))
    );
    assert!(problems.iter().any(|p| p.contains("Violet")));
}

/// The tables are built in: each loads by its code, case aside, and is
/// the table file, with the language's settings table besides.
#[test]
fn every_table_is_built_in() {
    assert_eq!(Lang::builtins().len(), 14);
    for (b, code) in Lang::builtins().iter().zip(LANGS) {
        assert_eq!(b.code, code);
        assert_eq!(b.to_table(), lang(code).to_table());
        assert!(b.settings().is_some(), "{code}");
        assert_eq!(Lang::builtin(&code.to_lowercase()).as_ref(), Some(b));
    }
    assert!(Lang::builtin("en").is_some_and(|l| l.is_english()));
    assert!(Lang::builtin("xx-XX").is_none());
}

/// The game writes `x += 1` for these, so the first copies never showed
/// their names, which the operations with no operator need
/// (`Modify Player Variable(p, x, Append To Array, 1)`). The sitting of
/// 2026-12-08 copied them: every language writes all four and reads them
/// back to the same program.
#[test]
fn modifications_with_no_operator_read_back_in_every_language() {
    let text = "rule(\"a\")\n{\n\tevent\n\t{\n\t\tOngoing - Each Player;\n\t\tAll;\n\t\tAll;\n\t}\n\n\tactions\n\t{\n\t\t\
                Modify Global Variable(a, Append To Array, 1);\n\t\t\
                Modify Player Variable(Event Player, b, Append To Array, 1);\n\t\t\
                Modify Global Variable At Index(a, 0, Append To Array, 1);\n\t\t\
                Modify Player Variable At Index(Event Player, b, 0, Append To Array, 1);\n\t}\n}\n";
    let mut d = Diagnostics::new();
    let prog = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let english = emit(&prog, EmitOptions::default());
    for code in LANGS {
        let (written, _, problems) = emit_checked(&prog, emit_options(code));
        assert!(problems.is_empty(), "{code}: {problems:?}");
        let back = read_back(&written, code, "modifications", &english);
        assert_eq!(emit(&back, EmitOptions::default()), english, "{code}");
    }
}

/// English text reads with all 15 languages offered exactly as with
/// English alone (as `decompile` read it before the tables): the same
/// program and the same diagnostics. Names the text gives its own
/// variables and subroutines do not count towards a language, though
/// es-ES or ru-RU names an element so (`Todos`, `Ана`); English with a
/// mistake is told of it in English.
#[test]
fn english_reads_as_with_english_alone() {
    let rule = |body: &str| {
        format!(
            "rule(\"a\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n{body}\t}}\n}}\n"
        )
    };
    let mut texts: Vec<(String, String)> = Vec::new();
    for (name, decl, body) in [
        (
            "subroutine Todos",
            "subroutines\n{\n\t0: Todos\n}\n\n",
            "\t\tCall Subroutine(Todos);\n\t\tStart Rule(Todos, Restart Rule);\n",
        ),
        (
            "variable Todos",
            "variables\n{\n\tglobal:\n\t\t0: Todos\n}\n\n",
            "\t\tGlobal.Todos = 1;\n\t\tSet Global Variable(Todos, 2);\n\t\tModify Global Variable(Todos, Add, 3);\n",
        ),
        (
            "player variable and subroutine Ана",
            "variables\n{\n\tplayer:\n\t\t0: Ана\n}\n\nsubroutines\n{\n\t0: Ана\n}\n\n",
            "\t\tEvent Player.Ана = 1;\n\t\tSet Player Variable(Event Player, Ана, 2);\n\t\tCall Subroutine(Ана);\n",
        ),
        (
            "a mistake",
            "variables\n{\n\tglobal:\n\t\t0: Todos\n}\n\n",
            "\t\tGlobal.Todos = Absolute Valu(1);\n",
        ),
        ("an unknown element", "", "\t\tGlobal.a = Todos;\n"),
    ] {
        texts.push((name.to_string(), format!("{decl}{}", rule(body))));
    }
    for p in locale_probes() {
        texts.push((p.file.to_string(), p.text.to_string()));
    }
    for f in ["examples/hello.ovr", "examples/streaks.ovr"] {
        let src = std::fs::read_to_string(root().join(f)).unwrap();
        let out = compile_str(f, &src, Options::default()).0.output.unwrap();
        texts.push((f.to_string(), out));
    }
    let rs = readers();
    for (name, text) in &texts {
        let mut alone = Diagnostics::new();
        let want = parse_workshop(text, 0, &mut alone);
        let mut d = Diagnostics::new();
        let (got, read_as) = parse_workshop_in(text, 0, &rs, &mut d);
        assert_eq!(read_as, "en-US", "{name}: {:?}", d.list);
        assert_eq!(
            format!("{:?}", d.list),
            format!("{:?}", alone.list),
            "{name}"
        );
        assert_eq!(
            emit(&got, EmitOptions::default()),
            emit(&want, EmitOptions::default()),
            "{name}"
        );
    }
    // The mistake is reported, in English.
    let mut d = Diagnostics::new();
    parse_workshop_in(&texts[3].1, 0, &rs, &mut d);
    assert!(
        d.list
            .iter()
            .any(|x| x.message == "unknown value `Absolute`"),
        "{:?}",
        d.list
    );
}

/// A Balanced Overwatch mode is accepted by the game and read back as its
/// base mode (sitting 2026-12-06 row 2h). Where a language gives both one
/// name, the name reads as the base mode and the base mode is written; the
/// Balanced mode alone is refused, since it would read back as the base.
#[test]
fn a_mode_the_game_holds_as_another_reads_as_that_one() {
    let c = overrust_catalog::catalog();
    let (e, en) = c
        .enums
        .iter()
        .enumerate()
        .find(|(_, en)| en.name == "GameMode")
        .unwrap();
    let e = overrust_catalog::EnumId(e as u16);
    let pairs: Vec<(u16, u16)> = (0..en.variants.len() as u16)
        .filter_map(|v| en.same_as(v).map(|b| (v, b)))
        .collect();
    assert_eq!(pairs.len(), 4, "the four Balanced Overwatch modes");
    let mut shared = 0;
    for code in LANGS {
        let l = lang(code);
        let r = Reader::of(l);
        for &(v, b) in &pairs {
            let (alias, base) = (l.variant(e, v), l.variant(e, b));
            let key = |n: &str| overrust_workshop::read::key(n);
            if key(alias) != key(base) {
                // Names apart: both read and are written.
                assert_eq!(r.variant_of(e, &key(alias)), Some(&[v][..]), "{code}");
                continue;
            }
            shared += 1;
            assert_eq!(r.variant_of(e, &key(base)), Some(&[b][..]), "{code} {base}");
        }
    }
    // Each of the 54 refused Balanced Overwatch names of the refused list.
    assert_eq!(shared, 54);
    let refused = std::fs::read_to_string(
        root().join("crates/overrust-compiler/tests/data/locale-refused.txt"),
    )
    .unwrap();
    // Exactly those 54 are refused as held, each a Balanced Overwatch mode
    // told to write its base mode instead.
    let held: Vec<&str> = refused
        .lines()
        // (A name the game was seen to read as another element says
        // "reads it as", not "reads ... back as".)
        .filter(|l| l.contains("and the game reads") && l.contains(" back as "))
        .collect();
    assert_eq!(held.len(), 54, "{held:#?}");
    for l in &held {
        let (_, why) = l.split_once('\t').unwrap();
        assert!(why.contains("Balanced Overwatch: "), "{l}");
        assert!(why.ends_with(" instead"), "{l}");
    }
    for m in ["Control", "Escort", "Hybrid", "Push"] {
        let written = !refused
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .any(|(_, why)| why.starts_with(&format!("{m}:")));
        assert!(written, "{m} is written");
    }
}

/// In de-DE, where Control and Control Balanced Overwatch are both
/// `Kontrolle`, a program comparing the game mode with Control compiles
/// and reads back; one naming the Balanced mode is refused (E0520) and
/// told to write Control.
#[test]
fn de_de_writes_control_and_refuses_its_balanced_mode() {
    let src = |m: &str| {
        format!(
            "global hit: Number = 0;\nrule \"m\" {{ if current_game_mode() == GameMode::{m} {{ hit = 1; }} }}\n"
        )
    };
    round_trip("m.ovr", &src("Control"), "de-DE");
    let opts = || Options {
        emit: emit_options("de-DE"),
        ..Options::default()
    };
    let (c, _) = compile_str("m.ovr", &src("Control"), opts());
    assert!(c.output.expect("de-DE output").contains("Kontrolle"));
    let (c, _) = compile_str("m.ovr", &src("ControlBalancedOverwatch"), opts());
    let e0520: Vec<_> = c.diags.list.iter().filter(|d| d.code == "E0520").collect();
    assert_eq!(e0520.len(), 1, "{:?}", c.diags.list);
    assert!(
        e0520[0].message.contains("write Control instead"),
        "{}",
        e0520[0].message
    );
}

/// A name two elements share that the game was seen to read as one of
/// them (tr-TR `Hız` as `Speed Of`, `Küre` as `Orb`, sitting 2026-12-09):
/// written for that one and read back as it; the other is refused.
#[test]
fn a_name_the_game_reads_as_one_element_is_that_one() {
    let src = "global a: Number = 0;\nrule \"r\" on each_player(team: All, player: All) {\n    a = speed_of(event_player());\n    create_effect(visible_to: null, type: Effect::Orb, color: Color::Red, position: vector(0, 0, 0), radius: 1, reevaluation: EffectReevaluation::None);\n}\n";
    let opts = Options {
        emit: emit_options("tr-TR"),
        ..Options::default()
    };
    let c = compile_str("a.ovr", src, opts).0;
    let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
    assert!(out.contains("Hız(") && out.contains("Küre"), "{out}");
    // Read back as written: Speed Of and Orb.
    round_trip("a.ovr", src, "tr-TR");
    let sphere = src.replace("Effect::Orb", "Effect::Sphere");
    let opts = Options {
        emit: emit_options("tr-TR"),
        ..Options::default()
    };
    let c = compile_str("a.ovr", &sphere, opts).0;
    assert!(c.output.is_none());
    assert!(
        c.diags
            .list
            .iter()
            .any(|d| d.code == "E0520" && d.message.contains("reads it as Orb")),
        "{:?}",
        c.diags.list
    );
}

/// Hudson (sitting 2026-12-09, row 2g) is in the game's hero list, but no
/// copy in another language has shown his name: English writes him, every
/// other language refuses (E0520) rather than guess, and nothing reads as him.
#[test]
fn hudson_is_written_in_english_and_refused_where_no_name_is_known() {
    let src = "global h: Hero = Hero::Hudson;\nrule \"r\" on each_player(team: All, player: All) {\n    h = Hero::Hudson;\n}\n";
    let c = compile_str("h.ovr", src, Options::default()).0;
    assert!(
        c.diags.list.iter().all(|d| d.code != "E0520"),
        "{:?}",
        c.diags.list
    );
    assert!(c.output.expect("English output").contains("Hero(Hudson)"));
    for code in LANGS {
        let opts = Options {
            emit: emit_options(code),
            ..Options::default()
        };
        let c = compile_str("h.ovr", src, opts).0;
        let want = format!(
            "Hudson has no {code} name yet: no copy of the game in that language has shown it"
        );
        assert!(
            c.diags
                .list
                .iter()
                .any(|d| d.code == "E0520" && d.message.contains(&want)),
            "{code}: {:?}",
            c.diags.list
        );
        assert!(c.output.is_none(), "{code}");
        // The table names him nowhere, so no non-English name reads as him.
        let cat = overrust_catalog::catalog();
        let e = cat.enum_by_name("Hero").unwrap();
        let v = cat.enum_(e).variant("Hudson").unwrap();
        assert!(lang(code).not_yet_named(e, v).is_some(), "{code}");
        assert_eq!(lang(code).variant(e, v), "", "{code}");
        let r = Reader::of(lang(code));
        assert!(
            r.variant_of(e, &overrust_workshop::read::key("Hudson"))
                .is_none(),
            "{code}"
        );
        assert!(
            r.variant_of(e, &overrust_workshop::read::key("")).is_none(),
            "{code}"
        );
    }
}

/// A hero filter on an event is written in the language too: Hudson is
/// refused there, through the filter path of the emitter.
#[test]
fn hudson_in_an_event_filter_is_refused_where_no_name_is_known() {
    let src = "rule \"r\" on final_blow(team: All, player: Hero::Hudson) { wait(1); }
";
    let c = compile_str("f.ovr", src, Options::default()).0;
    assert!(c.output.is_some(), "{:?}", c.diags.list);
    for code in ["de-DE", "ja-JP"] {
        let opts = Options {
            emit: emit_options(code),
            ..Options::default()
        };
        let c = compile_str("f.ovr", src, opts).0;
        let want = format!("Hudson has no {code} name yet");
        assert!(
            c.diags
                .list
                .iter()
                .any(|d| d.code == "E0520" && d.message.contains(&want)),
            "{code}: {:?}",
            c.diags.list
        );
        assert!(c.output.is_none(), "{code}");
    }
}

/// A settings block listing Hudson (`disabled heroes`) is refused in a
/// language that has no name for him, and nothing is written.
#[test]
fn a_settings_block_listing_hudson_is_refused_where_no_name_is_known() {
    let src = "settings {
	heroes {
		General {
			disabled heroes {
				Hudson
			}
		}
	}
}
rule \"a\" { wait(1); }
";
    let c = compile_str("s.ovr", src, Options::default()).0;
    assert!(c.output.is_some(), "{:?}", c.diags.list);
    let opts = Options {
        emit: emit_options("de-DE"),
        ..Options::default()
    };
    let c = compile_str("s.ovr", src, opts).0;
    assert!(
        c.diags.list.iter().any(|d| d.code == "E0520"),
        "{:?}",
        c.diags.list
    );
    assert!(c.output.is_none());
}

/// A user's own table (`--workshop-language x.tsv`) is not a built-in one:
/// it may leave Hudson out (he is then refused when written) or name him
/// (the user's own copy), whatever its code; every other key is needed.
#[test]
fn a_custom_table_may_omit_or_name_hudson() {
    let de = std::fs::read_to_string(root().join("catalog/locales/de-DE.tsv")).unwrap();
    let key = "c:Hero:Hudson";
    assert!(!de.contains(key));
    let named = format!(
        "{de}{key}	Hudson-DE
"
    );
    let cat = overrust_catalog::catalog();
    let e = cat.enum_by_name("Hero").unwrap();
    let v = cat.enum_(e).variant("Hudson").unwrap();
    // A custom code omitting him: fine, and he is refused.
    let omitted = Lang::from_custom_table("mein-de", &de).unwrap();
    assert!(omitted.not_yet_named(e, v).is_some());
    // The built-in code naming him: fine as a custom table.
    let own = Lang::from_custom_table("de-DE", &named).unwrap();
    assert!(own.not_yet_named(e, v).is_none());
    assert_eq!(own.variant(e, v), "Hudson-DE");
    // ... and a complete table (every key) under any other file name.
    assert!(Lang::from_custom_table("mein-de", &named).is_ok());
    // The built-in reading stays strict both ways.
    assert!(Lang::from_table("de-DE", &named).is_err());
    assert!(Lang::from_table("mein-de", &de).is_err());
    // Any other missing key is still a problem.
    let broken = de.replace("c:Hero:Ana	", "c:Hero:Ana-gone	");
    assert!(Lang::from_custom_table("mein-de", &broken).is_err());
    // Writing: refused where omitted, written where named.
    let src = "global h: Hero = Hero::Hudson;
rule \"r\" on each_player(team: All, player: All) {
    h = Hero::Hudson;
}
";
    let run = |l: &'static Lang| {
        let opts = Options {
            emit: EmitOptions {
                lang: Some(l),
                ..EmitOptions::default()
            },
            ..Options::default()
        };
        compile_str("h.ovr", src, opts).0
    };
    let c = run(Box::leak(Box::new(omitted)));
    assert!(c.output.is_none());
    assert!(
        c.diags
            .list
            .iter()
            .any(|d| d.code == "E0520" && d.message.contains("Hudson has no mein-de name yet")),
        "{:?}",
        c.diags.list
    );
    let c = run(Box::leak(Box::new(own)));
    assert!(c.output.expect("written").contains("Hudson-DE"));
}

/// English reads his name.
#[test]
fn hudson_reads_in_english() {
    let text = "rule(\"a\")
{
	event
	{
		Ongoing - Global;
	}

	actions
	{
		Global.a = Hero(Hudson);
	}
}
";
    let mut d = Diagnostics::new();
    let prog = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let cat = overrust_catalog::catalog();
    let e = cat.enum_by_name("Hero").unwrap();
    let v = cat.enum_(e).variant("Hudson").unwrap();
    assert!(
        prog.exprs.iter().any(|x| matches!(
            x,
            overrust_workshop::ir::Expr::Literal(le, lv) if *le == e && *lv == v
        )),
        "the program holds Hero::Hudson"
    );
    assert!(emit(&prog, EmitOptions::default()).contains("Hero(Hudson)"));
}
