//! Workshop names: ASCII letters, digits and `_`, at most
//! [`MAX_NAME_LEN`] of them (E0302). OverRust names may hold any letter;
//! a name the compiler makes from one (a variable's, a function made a
//! subroutine) keeps only what the Workshop accepts.

use crate::lower::MAX_NAME_LEN;

/// Whether the Workshop accepts `name` as a variable's or a subroutine's.
pub(crate) fn is_workshop_name(name: &str) -> bool {
    name.len() <= MAX_NAME_LEN && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `name` without what a Workshop name may not hold (`größe` gives
/// `gre`), led by `_` where nothing is left or it would start with a
/// digit. Not cut to a length: the caller knows what it adds.
pub(crate) fn ascii_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if s.is_empty() || s.as_bytes()[0].is_ascii_digit() {
        s.insert(0, '_');
    }
    s
}

/// `s` cut to at most `n` bytes, at a character's start.
pub(crate) fn cut(s: &mut String, n: usize) {
    let mut n = n.min(s.len());
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    s.truncate(n);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ascii_letters_digits_and_underscores_are_kept() {
        assert_eq!(ascii_name("größe"), "gre");
        assert_eq!(ascii_name("café"), "caf");
        assert_eq!(ascii_name("Zähler_add"), "Zhler_add");
        assert_eq!(ascii_name("plain_name2"), "plain_name2");
        assert_eq!(ascii_name("ß"), "_");
        assert_eq!(ascii_name(""), "_");
        assert_eq!(ascii_name("é1x"), "_1x");
    }

    #[test]
    fn a_name_is_cut_at_a_character_s_start() {
        let mut s = String::from("abü");
        cut(&mut s, 3);
        assert_eq!(s, "ab");
        let mut s = String::from("abc");
        cut(&mut s, 8);
        assert_eq!(s, "abc");
    }

    #[test]
    fn a_workshop_name_is_ascii_and_short_enough() {
        assert!(is_workshop_name("note_left2"));
        assert!(is_workshop_name(&"a".repeat(MAX_NAME_LEN)));
        assert!(!is_workshop_name(&"a".repeat(MAX_NAME_LEN + 1)));
        assert!(!is_workshop_name("café"));
        assert!(!is_workshop_name("a-b"));
        for n in ["größe", "café", "Zähler_add", "ß", ""] {
            assert!(is_workshop_name(&ascii_name(n)), "{n}");
        }
    }
}
