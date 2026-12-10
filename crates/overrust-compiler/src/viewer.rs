//! Choosing a translation for each player at run time (Phase II C4).
//!
//! With `--per-player-language`, every translated text (`tr!`, OverPy's
//! `_("...")` and `t"..."`) is written as a choice among its translations:
//! `If-Then-Else(<test of the viewer's language>, <translation>, ...)`,
//! ending with the text as written. The test reads the viewer's language
//! from the game's own strings: `String Length(String("Defeat")) == 6`.
//!
//! What it rests on is row 2j of the locale sitting (2026-12-07, game
//! 2.25.1.0.155284, `verify/language-detect.ow`, every one of the 15 text
//! languages, host alone):
//!
//! * `String("Hello")`, `"Goodbye"`, `"Victory"` and `"Defeat"` are written
//!   in the viewer's text language, and `String Length` computes on that
//!   text in a HUD text (D2), as does a choice made in the HUD (D6). The
//!   lengths of each language are [`MEASURED`].
//! * ko-KR writes those strings in English: every row reads as in en-US.
//!   Nothing measured tells a ko-KR viewer from an en-US one, so a ko-KR
//!   table is never chosen, and ko-KR players see what en-US players see
//!   (W0438).
//! * es-ES and es-MX have the same strings, and zh-CN and zh-TW the same
//!   lengths: each pair is one choice, so one table serves both and two
//!   tables for one pair are refused.
//!
//! A choice is evaluated where the text is: in a HUD or in-world text it
//! is evaluated for each viewer (D2, D6, D7). Everywhere else (a message,
//! a variable) which language it is evaluated in, with several players of
//! different languages, has not been measured; row 2p of the sitting
//! (`verify/translations.ow`) shows it. Nothing is computed when a player
//! joins: a value stored then is computed on the server (D3, D4), and the
//! join rule runs before the initialisation rule (D4 0 0 0 0).

use crate::po::Translation;
use overrust_catalog::catalog;
use overrust_workshop::build::Builder;
use overrust_workshop::ir::ExprId;

/// The game strings the test reads, in the order of [`Measured::lengths`].
pub const WORDS: [&str; 4] = ["Hello", "Goodbye", "Victory", "Defeat"];

/// A text language's game strings, as measured.
#[derive(Debug, Clone, Copy)]
pub struct Measured {
    pub code: &'static str,
    /// `String Length` of each of [`WORDS`] in a HUD text (row 2j, D2).
    pub lengths: [u8; 4],
    /// Whether the language writes the game strings in a language of its
    /// own: ko-KR writes them in English (row 2j, D1 and D6).
    pub own_words: bool,
}

const fn m(code: &'static str, lengths: [u8; 4]) -> Measured {
    Measured {
        code,
        lengths,
        own_words: true,
    }
}

/// Row 2j, D2, in every text language of the game (2026-12-07, game
/// 2.25.1.0.155284; `C:\OverRust-durable\evidence\sitting-2026-12-05\
/// observed\2j`). Lengths count UTF-16 code units.
pub const MEASURED: [Measured; 15] = [
    m("en-US", [5, 7, 7, 6]),
    m("de-DE", [5, 7, 4, 10]),
    m("fr-FR", [7, 9, 8, 7]),
    m("es-ES", [4, 5, 8, 7]),
    m("es-MX", [4, 5, 8, 7]),
    m("it-IT", [4, 11, 8, 9]),
    m("ru-RU", [6, 11, 6, 9]),
    m("pl-PL", [5, 8, 10, 9]),
    m("pt-BR", [3, 5, 7, 7]),
    m("tr-TR", [7, 9, 5, 7]),
    m("ja-JP", [5, 5, 2, 2]),
    Measured {
        code: "ko-KR",
        lengths: [5, 7, 7, 6],
        own_words: false,
    },
    m("th-TH", [5, 6, 6, 3]),
    m("zh-TW", [2, 2, 2, 2]),
    m("zh-CN", [2, 2, 2, 2]),
];

/// The game's text languages a table's language code names: the one it
/// names exactly (`fr-FR`, `fr_FR`, any case), else every one of its
/// language (`fr`, `es`: es-ES and es-MX, `en_GB`: en-US). Empty for a
/// language the game does not have.
pub fn game_languages(code: &str) -> Vec<&'static str> {
    let norm = |s: &str| s.trim().to_ascii_lowercase().replace('_', "-");
    let code = norm(code);
    if let Some(x) = MEASURED.iter().find(|x| norm(x.code) == code) {
        return vec![x.code];
    }
    let primary = code.split('-').next().unwrap_or("");
    MEASURED
        .iter()
        .filter(|x| !primary.is_empty() && norm(x.code).split('-').next() == Some(primary))
        .map(|x| x.code)
        .collect()
}

/// The languages a viewer's test cannot tell from `code`'s (`code` too).
fn alike(code: &str) -> Vec<&'static str> {
    let l = lengths(code);
    MEASURED
        .iter()
        .filter(|x| x.lengths == l)
        .map(|x| x.code)
        .collect()
}

fn lengths(code: &str) -> [u8; 4] {
    MEASURED
        .iter()
        .find(|x| x.code == code)
        .map(|x| x.lengths)
        .expect("a measured language")
}

/// One translation and the viewers who see it.
#[derive(Debug, Clone)]
pub struct Choice {
    pub table: &'static Translation,
    /// Which of [`WORDS`] the test reads and the length each must have:
    /// the fewest that tell these viewers from every other language.
    pub test: Vec<(usize, u8)>,
    /// The game languages whose viewers see this table.
    pub shown_to: Vec<&'static str>,
}

/// The translations a program chooses among for each player.
#[derive(Debug, Clone, Default)]
pub struct PerPlayer {
    /// In the order the tables were given; at most one holds for a viewer.
    pub choices: Vec<Choice>,
    /// Tables never chosen: ko-KR's, which the test cannot tell from
    /// en-US's (W0438).
    pub unused: Vec<&'static Translation>,
    /// What the choice cannot do as the tables say (W0438), once per
    /// program.
    pub notes: Vec<String>,
}

impl PerPlayer {
    /// The choice among `tables` (`--translation`, in order). Refused: a
    /// language the game does not have, and two tables for viewers the
    /// test cannot tell apart.
    pub fn plan(tables: &[&'static Translation]) -> Result<PerPlayer, String> {
        let mut out = PerPlayer::default();
        let mut not_chosen: Vec<&'static Translation> = Vec::new();
        for &t in tables {
            let langs = game_languages(&t.language);
            if langs.is_empty() {
                return Err(format!(
                    "the `{}` table: `{}` is not one of the game's text languages ({})",
                    t.language,
                    t.language,
                    MEASURED.map(|x| x.code).join(", ")
                ));
            }
            let own: Vec<&str> = langs
                .iter()
                .copied()
                .filter(|l| MEASURED.iter().any(|x| x.code == *l && x.own_words))
                .collect();
            let Some(&first) = own.first() else {
                not_chosen.push(t);
                continue;
            };
            let shown_to = alike(first);
            if let Some(c) = out
                .choices
                .iter()
                .find(|c| c.shown_to.iter().any(|l| shown_to.contains(l)))
            {
                return Err(format!(
                    "the `{}` and `{}` tables: {} players cannot be told apart at run time (the \
                     game's strings have the same lengths for them, row 2j of the locale \
                     sitting); give one table for them",
                    c.table.language,
                    t.language,
                    shown_to.join(" and ")
                ));
            }
            let test = separating_test(first);
            let others: Vec<&str> = shown_to
                .iter()
                .copied()
                .filter(|l| !langs.contains(l))
                .collect();
            if !others.is_empty() {
                out.notes.push(format!(
                    "{} players see the `{}` table: the run-time test cannot tell them from {} \
                     players (row 2j of the locale sitting{})",
                    others.join(" and "),
                    t.language,
                    langs.join(" and "),
                    if others.contains(&"ko-KR") {
                        ": ko-KR writes the game's strings in English"
                    } else {
                        ""
                    }
                ));
            }
            out.choices.push(Choice {
                table: t,
                test,
                shown_to,
            });
        }
        for &t in &not_chosen {
            let instead = out
                .choices
                .iter()
                .find(|c| c.shown_to.contains(&"en-US"))
                .map_or("the text as written".to_string(), |c| {
                    format!("the `{}` table", c.table.language)
                });
            out.notes.push(format!(
                "the `{}` table is not used: ko-KR writes the game's strings in English, so the \
                 run-time test cannot tell ko-KR players from en-US players (row 2j of the \
                 locale sitting); ko-KR players see {instead}",
                t.language
            ));
        }
        out.unused = not_chosen;
        Ok(out)
    }

    /// The choice that holds for a viewer whose game strings have these
    /// lengths, as the game would evaluate the tests.
    pub fn chosen(&self, lengths: [u8; 4]) -> Option<usize> {
        let holds = |c: &Choice| c.test.iter().all(|&(w, n)| lengths[w] == n);
        let mut it = self.choices.iter().enumerate().filter(|(_, c)| holds(c));
        let first = it.next().map(|(i, _)| i);
        debug_assert!(it.next().is_none(), "two choices hold");
        first
    }
}

/// The fewest words (the first such set, in the order of [`WORDS`]) whose
/// lengths tell `code`'s viewers from every language with other lengths.
fn separating_test(code: &str) -> Vec<(usize, u8)> {
    let own = lengths(code);
    let mut sets: Vec<u8> = (1u8..16).collect();
    sets.sort_by_key(|s| (s.count_ones(), *s));
    for set in sets {
        let words: Vec<usize> = (0..4).filter(|w| set & (1 << w) != 0).collect();
        let separates = MEASURED
            .iter()
            .filter(|x| x.lengths != own)
            .all(|x| words.iter().any(|&w| x.lengths[w] != own[w]));
        if separates {
            return words.into_iter().map(|w| (w, own[w])).collect();
        }
    }
    unreachable!("all four lengths tell apart languages whose lengths differ")
}

/// `String Length(String("Defeat")) == 6`, and-ed over the choice's test.
pub fn test_expr(b: &mut Builder, choice: &Choice) -> ExprId {
    let len = catalog().must_value("string_length");
    let mut out: Option<ExprId> = None;
    for &(w, n) in &choice.test {
        let word = game_string(b, WORDS[w]);
        let l = b.value(len, &[word]);
        let k = b.num(f64::from(n));
        let c = b.compare(l, "Eq", k);
        out = Some(match out {
            None => c,
            Some(a) => {
                let and = b.sp.and;
                b.binary(and, a, c)
            }
        });
    }
    out.expect("a test reads at least one word")
}

/// `String("Defeat")`.
fn game_string(b: &mut Builder, word: &str) -> ExprId {
    let s = b.sp.string;
    let arity = catalog().value(s).params.len();
    let mut args = vec![b.text(word)];
    while args.len() < arity {
        args.push(b.null());
    }
    b.value(s, &args)
}

/// The text each viewer sees: `texts[k]` (the text in `choices[k]`'s
/// table, `None` where it is the text as written) for the viewers of
/// choice `k`, `written` for every other viewer.
pub fn select(
    b: &mut Builder,
    choices: &[Choice],
    texts: &[Option<ExprId>],
    written: ExprId,
) -> ExprId {
    let mut out = written;
    for (c, t) in choices.iter().zip(texts).rev() {
        let Some(t) = *t else { continue };
        if t == written {
            continue;
        }
        let test = test_expr(b, c);
        let ite = b.sp.if_then_else;
        out = b.value(ite, &[test, t, out]);
    }
    out
}

/// How translated texts are written.
#[derive(Debug, Clone, Copy, Default)]
pub enum Tables<'a> {
    /// As written.
    #[default]
    None,
    /// In one language (`--translation FILE.po`).
    One(&'a Translation),
    /// Chosen for each player (`--per-player-language`).
    PerPlayer(&'a PerPlayer),
}

impl<'a> From<Option<&'a Translation>> for Tables<'a> {
    fn from(t: Option<&'a Translation>) -> Self {
        t.map_or(Tables::None, Tables::One)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(lang: &str) -> &'static Translation {
        let text = format!("msgid \"\"\nmsgstr \"Language: {lang}\\n\"\n");
        Box::leak(Box::new(Translation::parse(&text, "x").unwrap()))
    }

    fn plan(langs: &[&str]) -> Result<PerPlayer, String> {
        let tables: Vec<_> = langs.iter().map(|l| table(l)).collect();
        PerPlayer::plan(&tables)
    }

    /// Which table each measured language sees: its language code, or
    /// `-` for the text as written.
    fn seen(p: &PerPlayer) -> Vec<(&'static str, String)> {
        MEASURED
            .iter()
            .map(|x| {
                let t = p
                    .chosen(x.lengths)
                    .map_or("-".to_string(), |i| p.choices[i].table.language.clone());
                (x.code, t)
            })
            .collect()
    }

    #[test]
    fn codes_name_game_languages() {
        assert_eq!(game_languages("fr"), ["fr-FR"]);
        assert_eq!(game_languages("fr_FR"), ["fr-FR"]);
        assert_eq!(game_languages("FR-fr"), ["fr-FR"]);
        assert_eq!(game_languages("es"), ["es-ES", "es-MX"]);
        assert_eq!(game_languages("es_MX"), ["es-MX"]);
        assert_eq!(game_languages("zh_cn"), ["zh-CN"]);
        assert_eq!(game_languages("zh"), ["zh-TW", "zh-CN"]);
        assert_eq!(game_languages("en_GB"), ["en-US"]);
        assert_eq!(game_languages("pt"), ["pt-BR"]);
        assert!(game_languages("nl").is_empty());
        assert!(game_languages("").is_empty());
    }

    #[test]
    fn every_measured_language_sees_its_own_table() {
        let all = [
            "en", "de", "fr", "es", "it", "ru", "pl", "pt", "tr", "ja", "th", "zh",
        ];
        let p = plan(&all).unwrap();
        assert!(p.notes.iter().all(|n| !n.contains("not used")));
        for (code, t) in seen(&p) {
            let want = match code {
                "ko-KR" => "en",
                c => &c[..2],
            };
            assert_eq!(t, want, "{code}");
        }
    }

    #[test]
    fn a_language_without_a_table_sees_the_text_as_written() {
        let p = plan(&["fr", "de"]).unwrap();
        for (code, t) in seen(&p) {
            let want = match code {
                "fr-FR" => "fr",
                "de-DE" => "de",
                _ => "-",
            };
            assert_eq!(t, want, "{code}");
        }
        assert!(p.notes.is_empty(), "{:?}", p.notes);
    }

    #[test]
    fn ko_kr_reads_as_english() {
        // A ko table alone: never chosen (en-US players would see it).
        let p = plan(&["ko"]).unwrap();
        assert!(p.choices.is_empty());
        assert!(seen(&p).iter().all(|(_, t)| t == "-"));
        assert_eq!(p.notes.len(), 1);
        assert!(p.notes[0].contains("not used"), "{}", p.notes[0]);
        assert!(p.notes[0].contains("the text as written"), "{}", p.notes[0]);
        // With an en table, ko-KR players see it, which both notes say.
        let p = plan(&["ko", "en"]).unwrap();
        let s = seen(&p);
        assert!(s.contains(&("ko-KR", "en".into())));
        assert!(s.contains(&("en-US", "en".into())));
        assert_eq!(p.notes.len(), 2, "{:?}", p.notes);
        assert!(p.notes.iter().any(|n| n.contains("see the `en` table")));
    }

    #[test]
    fn regional_pairs_share_one_table() {
        let p = plan(&["es_MX", "zh_CN"]).unwrap();
        let s = seen(&p);
        assert!(s.contains(&("es-ES", "es_MX".into())));
        assert!(s.contains(&("zh-TW", "zh_CN".into())));
        assert_eq!(p.notes.len(), 2, "{:?}", p.notes);
        for pair in [["es_ES", "es_MX"], ["zh_CN", "zh_TW"], ["fr", "fr_FR"]] {
            let e = plan(&pair).unwrap_err();
            assert!(e.contains("cannot be told apart"), "{e}");
        }
        let e = plan(&["nl"]).unwrap_err();
        assert!(e.contains("not one of the game's text languages"), "{e}");
    }

    #[test]
    fn each_test_reads_the_fewest_words() {
        let p = plan(&["en", "fr", "ja"]).unwrap();
        let t: Vec<_> = p.choices.iter().map(|c| c.test.clone()).collect();
        // en: Defeat is 6 only in en-US (and ko-KR); fr: Hello 7 and
        // Victory 8; ja: Hello 5 and Goodbye 5.
        assert_eq!(
            t,
            [vec![(3, 6)], vec![(0, 7), (2, 8)], vec![(0, 5), (1, 5)]]
        );
        for c in &p.choices {
            assert!(c.test.len() <= 2);
        }
    }
}
