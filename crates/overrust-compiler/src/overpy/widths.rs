//! The width of each character in the game's HUD text font, and padding
//! built from blank characters (Phase II D4, second half).
//!
//! The widths are the readings of 2026-12-11 (`verify/widths/observed/
//! widths.tsv`, from `verify/widths.ow`): 368 characters, each in 1/512 of
//! the font's em space (U+2003 is 512), the unit OverPy's `strVisualLength`,
//! `spacesForLength` and `spacesForString` use. Nothing here is guessed: a
//! character the table lacks has no width, and the functions that need it
//! say which character it is.
//!
//! What the readings cover, and what they do not, is in
//! `docs/qualification/phase2-D4-widths.md`: the HUD text font (and, scaled
//! by 0.745, the subheader font) but not the header font, in-world text or
//! kerning between different characters.

use overrust_syntax::FxHashMap;
use std::sync::OnceLock;

/// The table, embedded when compiling: one row per character, `U+XXXX`,
/// the width in units of 1/512 em, and in pixels at 2560x1440.
const TABLE: &str = include_str!("../../../../verify/widths/observed/widths.tsv");

/// The font's em space, in the unit of the table.
pub const EM: f64 = 512.0;

/// The em space padding is built from: U+2003 (the canonical form of U+2001).
const EM_SPACE: char = '\u{2003}';

/// The smaller blank characters padding may use, widest first. All are
/// Unicode space characters (not fillers), and their measured widths agree
/// with their definitions: the figure space is a digit wide, the
/// punctuation space as wide as `.`, the hair space a sixteenth of the em.
/// U+2002 stands for the en quad U+2000 (the same width, and what
/// normalisation turns it into). Their widths are read from the table.
const SMALL: [char; 11] = [
    '\u{2007}', // figure space
    '\u{2002}', // en space
    '\u{2004}', // three-per-em space
    '\u{2005}', // four-per-em space
    '\u{0020}', // space
    '\u{2008}', // punctuation space
    '\u{205F}', // medium mathematical space
    '\u{2009}', // thin space
    '\u{2006}', // six-per-em space
    '\u{202F}', // narrow no-break space
    '\u{200A}', // hair space
];

/// At most this many characters other than the em space make up a padding.
/// Three already bring the error under 16 units (see [`pad_error_bound`]);
/// a fourth would not lower the worst case.
const MAX_SMALL: usize = 3;

/// Errors closer than this are equal.
const TIE: f64 = 1e-9;

/// A padding is refused above this many characters.
pub const MAX_PADDING: usize = 2000;

fn table() -> &'static FxHashMap<char, f64> {
    static T: OnceLock<FxHashMap<char, f64>> = OnceLock::new();
    T.get_or_init(|| parse(TABLE))
}

/// Reads rows `U+XXXX<TAB>units<TAB>pixels`; `#` lines and anything that is
/// not a row are skipped.
fn parse(text: &str) -> FxHashMap<char, f64> {
    let mut m = FxHashMap::default();
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        let mut f = line.split('\t');
        let (Some(code), Some(units)) = (f.next(), f.next()) else {
            continue;
        };
        let Some(hex) = code.strip_prefix("U+") else {
            continue;
        };
        if let (Ok(cp), Ok(w)) = (u32::from_str_radix(hex, 16), units.trim().parse::<f64>())
            && let Some(c) = char::from_u32(cp)
        {
            // A character that draws nothing reads as -0.0.
            m.insert(c, w.max(0.0));
        }
    }
    m
}

/// How many characters the table has.
pub fn len() -> usize {
    table().len()
}

/// The width of `c` in 1/512 em, if it was measured.
pub fn char_width(c: char) -> Option<f64> {
    table().get(&c).copied()
}

/// The width of `text`: the sum of its characters' widths (each in the HUD
/// text font, no kerning between different characters). The first character
/// with no measured width is the error.
pub fn visual_length(text: &str) -> Result<f64, char> {
    text.chars()
        .try_fold(0.0, |sum, c| char_width(c).map(|w| sum + w).ok_or(c))
}

/// What a width is written as: a whole number of 1/512 em, as OverPy's
/// functions give them.
pub fn rounded(width: f64) -> f64 {
    width.round()
}

/// The small blank characters with their measured widths, widest first.
fn small() -> Vec<(char, f64)> {
    SMALL
        .iter()
        .map(|&c| {
            (
                c,
                char_width(c).expect("a padding character is in the table"),
            )
        })
        .collect()
}

/// The padding chosen for a width: its characters, the sum of their widths,
/// and how far that is from the width asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Padding {
    pub text: String,
    pub width: f64,
    pub error: f64,
}

/// Blank characters whose widths add up as near to `target` (1/512 em) as
/// they can: em spaces, then at most three smaller spaces.
///
/// The rule: over every choice of up to three smaller spaces (with
/// repeats), the em spaces fill what is left, rounded to the nearest whole
/// em; the choice with the least error wins, and among errors that are equal
/// to within 1e-9 of a unit (rounding of the sums), the one with the fewest characters, then the
/// first in the order of [`SMALL`] (wider characters first). A target of 0
/// or less, or under half a hair space, is the empty string. The error is
/// at most [`pad_error_bound`].
pub fn pad_for_length(target: f64) -> Padding {
    let t = if target.is_finite() {
        target.max(0.0)
    } else {
        0.0
    };
    let small = small();
    let mut best: Option<(f64, usize, Vec<usize>, usize, f64)> = None;
    let mut pick = vec![];
    search(&small, t, 0, &mut pick, &mut best);
    let (_, _, idx, ems, width) = best.expect("the empty choice always exists");
    let mut text = EM_SPACE.to_string().repeat(ems);
    for i in idx {
        text.push(small[i].0);
    }
    Padding {
        error: (width - t).abs(),
        text,
        width,
    }
}

/// Tries every choice of `<= MAX_SMALL` indices at or above the last one,
/// keeping the best in `best` as (error, characters, choice,
/// em spaces, width).
fn search(
    small: &[(char, f64)],
    t: f64,
    from: usize,
    pick: &mut Vec<usize>,
    best: &mut Option<(f64, usize, Vec<usize>, usize, f64)>,
) {
    let sum: f64 = pick.iter().map(|&i| small[i].1).sum();
    let ems = ((t - sum) / EM).round().max(0.0);
    let width = sum + ems * EM;
    let err = (width - t).abs();
    let chars = pick.len() + ems as usize;
    let better = match best {
        None => true,
        Some((e, c, ..)) => err < *e - TIE || (err <= *e + TIE && chars < *c),
    };
    if better {
        *best = Some((err, chars, pick.clone(), ems as usize, width));
    }
    if pick.len() < MAX_SMALL {
        for i in from..small.len() {
            pick.push(i);
            search(small, t, i, pick, best);
            pick.pop();
        }
    }
}

/// The most [`pad_for_length`] can be off by, for any target: half the
/// hair space, the smallest blank, for a target near it. 16 units is 1/32
/// em, one pixel at the 2560x1440 the table was read at.
pub fn pad_error_bound() -> f64 {
    char_width('\u{200A}').expect("the hair space is in the table") / 2.0
}

/// Padding as wide as `text` (`spacesForString`).
pub fn pad_for_string(text: &str) -> Result<Padding, char> {
    visual_length(text).map(pad_for_length)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table in the repository, read again here, so that what is
    /// embedded is the file and nothing else.
    fn file() -> String {
        let p = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../verify/widths/observed/widths.tsv"
        );
        std::fs::read_to_string(p).unwrap()
    }

    #[test]
    fn the_embedded_table_is_the_file() {
        assert_eq!(TABLE, file());
    }

    #[test]
    fn every_row_of_the_file_is_in_the_table() {
        let rows: Vec<&str> = TABLE.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(rows.len(), 368);
        assert_eq!(len(), 368);
        for r in rows {
            let mut f = r.split('\t');
            let cp =
                u32::from_str_radix(f.next().unwrap().strip_prefix("U+").unwrap(), 16).unwrap();
            let w: f64 = f.next().unwrap().parse().unwrap();
            let c = char::from_u32(cp).unwrap();
            assert_eq!(char_width(c), Some(w.max(0.0)), "U+{cp:04X}");
        }
    }

    #[test]
    fn known_widths() {
        // The unit is 1/512 of the em space.
        assert_eq!(char_width('\u{2003}'), Some(512.0));
        assert_eq!(char_width('\u{2002}'), Some(256.0));
        assert_eq!(char_width('\u{200A}'), Some(32.0));
        assert_eq!(char_width('\u{3000}'), Some(512.0));
        // Both cases were measured, and read as the same width to within
        // the noise of the readings (a tenth of a unit): the HUD font
        // draws a letter as its capital. Each is its own entry, though:
        // nothing is folded.
        let near = |a: char, b: char| (char_width(a).unwrap() - char_width(b).unwrap()).abs() < 0.5;
        assert!(near('a', 'A') && near('z', 'Z') && near('\u{e9}', '\u{c9}'));
        // These draw nothing.
        assert_eq!(char_width('\u{200b}'), Some(0.0));
        assert_eq!(char_width('\u{ad}'), Some(0.0));
        // Not measured.
        assert_eq!(char_width('\u{ff41}'), None);
        assert_eq!(char_width('\t'), None);
    }

    #[test]
    fn the_length_of_a_text_is_the_sum_of_its_characters() {
        assert_eq!(visual_length(""), Ok(0.0));
        let a = char_width('H').unwrap();
        let b = char_width('i').unwrap();
        assert_eq!(visual_length("Hi"), Ok(a + b));
        assert_eq!(visual_length("H\u{200b}\u{ad}i"), Ok(a + b));
        assert_eq!(visual_length("H\tI"), Err('\t'));
        assert_eq!(visual_length("ab\u{ff41}\u{ff42}"), Err('\u{ff41}'));
    }

    #[test]
    fn the_padding_characters_are_blank_spaces_of_the_table() {
        for c in SMALL.iter().copied().chain([EM_SPACE]) {
            assert!(c.is_whitespace(), "U+{:04X}", c as u32);
            assert!(char_width(c).is_some_and(|w| w > 0.0));
        }
        // Widest first, so that equal choices come out in one order.
        let w: Vec<f64> = small().iter().map(|x| x.1).collect();
        assert!(w.windows(2).all(|p| p[0] >= p[1]), "{w:?}");
    }

    #[test]
    fn padding_is_exact_where_the_blanks_add_up() {
        assert_eq!(pad_for_length(512.0).text, "\u{2003}");
        assert_eq!(pad_for_length(1024.0).text, "\u{2003}\u{2003}");
        assert_eq!(pad_for_length(256.0).text, "\u{2002}");
        assert_eq!(pad_for_length(32.0).text, "\u{200a}");
        let p = pad_for_length(768.0);
        assert_eq!(p.text, "\u{2003}\u{2002}");
        assert_eq!(p.error, 0.0);
    }

    #[test]
    fn padding_of_nothing_is_nothing() {
        for t in [0.0, -5.0, 5.0, 15.9, f64::NAN, f64::NEG_INFINITY] {
            assert_eq!(pad_for_length(t).text, "", "{t}");
        }
        assert_eq!(pad_for_string("").unwrap().text, "");
        // Zero-width characters are as wide as nothing.
        assert_eq!(pad_for_string("\u{200b}\u{ad}").unwrap().text, "");
    }

    #[test]
    fn padding_below_the_smallest_blank_rounds_to_it_or_to_nothing() {
        assert_eq!(pad_for_length(16.1).text, "\u{200a}");
        assert_eq!(pad_for_length(15.9).text, "");
        assert_eq!(pad_for_length(16.1).error, 32.0 - 16.1);
        // Exact: the bound of 16 holds to the last digit.
        assert_eq!(pad_for_length(16.004).text, "\u{200a}");
        assert!(pad_for_length(16.004).error < 16.0);
        assert_eq!(pad_for_length(16.0).text, "");
    }

    #[test]
    fn the_error_of_a_padding_is_what_it_says_and_within_the_bound() {
        let bound = pad_error_bound();
        assert_eq!(bound, 16.0);
        let mut worst: f64 = 0.0;
        let mut at = 0.0;
        let mut t = 0.0;
        while t <= 6000.0 {
            let p = pad_for_length(t);
            // What it says: the width of its characters, and the distance.
            assert!(
                (visual_length(&p.text).unwrap() - p.width).abs() < 1e-6,
                "{t}"
            );
            assert!((p.error - (p.width - t).abs()).abs() < 1e-9);
            assert!(p.text.chars().filter(|&c| c != EM_SPACE).count() <= MAX_SMALL);
            if p.error > worst {
                worst = p.error;
                at = t;
            }
            t += 0.25;
        }
        assert!(worst <= bound, "worst {worst} at {at}");
        // The error falls as the target grows: measured over the grid,
        // at most 14.5 from 32 up, 10.5 from 64, 5.6 from 128.
        for (from, most) in [(32.0, 14.6), (64.0, 10.6), (128.0, 5.7)] {
            let mut t = from;
            while t <= 6000.0 {
                assert!(pad_for_length(t).error <= most, "{t}");
                t += 0.25;
            }
        }
    }

    #[test]
    fn the_nearest_choice_has_the_fewest_characters() {
        // 122.6 is a space: one character, not a thin space and more.
        assert_eq!(pad_for_length(122.6).text, " ");
        // A whole em plus a space is two characters.
        assert_eq!(pad_for_length(512.0 + 122.6).text, "\u{2003} ");
    }

    #[test]
    fn padding_for_a_string_is_as_wide_as_the_string() {
        let w = visual_length("HELLO").unwrap();
        let p = pad_for_string("HELLO").unwrap();
        assert!((p.width - w).abs() <= pad_error_bound());
        assert_eq!(pad_for_string("a\u{ff41}"), Err('\u{ff41}'));
    }
}
