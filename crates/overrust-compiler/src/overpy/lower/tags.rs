//! `#!setupTags`: text tags (`<fg…>`, `<tx…>`) in string literals.
//!
//! The game removes `<` from typed text, so a tag cannot be written
//! directly. With the directive, OverPy obtains the character at run time
//! with a setup rule (the community dummy-bot-name technique, documented on
//! workshop.codes), keeps it in the global `__holygrail__`, and writes each
//! tag's `<` as that variable. This module produces the same elements as
//! OverPy 9.7 does (observed with `bench/opy_eval.js`); its code is ours.

use super::Lower;
use crate::lower::strings::Piece;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Rule, Stmt, VarIdx};

/// The global variable the setup rule writes.
pub(super) const VAR: &str = "__holygrail__";

/// The underscores before the probe character in a forced bot name.
const PAD: usize = 126;

impl Lower<'_> {
    fn call(&mut self, ident: &str, args: &[ExprId]) -> ExprId {
        let v = self.val(ident);
        self.b.value(v, args)
    }

    /// `Custom String("____…c")`.
    fn padded(&mut self, c: char) -> ExprId {
        let s = format!("{}{c}", "_".repeat(PAD));
        let t = self.b.text(&s);
        let n = self.b.null();
        let cs = self.sp.custom_string;
        self.b.value(cs, &[t, n, n, n])
    }

    /// The rule that stores `<` in `__holygrail__`; first in the program.
    pub(super) fn setup_tags_rule(&mut self) -> Option<Rule> {
        let var = *self.globals.get(VAR)?;
        let event = *self.n.events.get("global")?;
        let team = |l: &mut Self, t: &str| {
            let lit = l.lit("Team", t);
            l.call("team", &[lit])
        };
        // Create Dummy Bot(All Heroes, the first team with slots, False, Null, Null)
        let heroes = self.call("all_heroes", &[]);
        let t1 = team(self, "Team1");
        let t2 = team(self, "Team2");
        let s1 = self.call("number_of_slots", &[t1]);
        let s2 = self.call("number_of_slots", &[t2]);
        let t = self.b.bool(true);
        let t1 = team(self, "Team1");
        let t2 = team(self, "Team2");
        let ite = self.sp.if_then_else;
        let inner = self.b.value(ite, &[s2, t2, t]);
        let which = self.b.value(ite, &[s1, t1, inner]);
        let f = self.b.bool(false);
        let n = self.b.null();
        let mut actions = vec![self.named_action("create_dummy_bot", vec![heroes, which, f, n, n])];
        // The bot name, truncated by the game, gives the character back.
        let last = self.call("last_created_entity", &[]);
        let name = self.padded('\u{303c}');
        actions.push(self.named_action("start_forcing_dummy_bot_name", vec![last, name]));
        let last = self.call("last_created_entity", &[]);
        let first = self.call("first_of", &[last]);
        let empty = self.call("empty_array", &[]);
        let split = self.call("string_split", &[first, empty]);
        actions.push(self.set_global(var, split));
        let last = self.call("last_created_entity", &[]);
        let name = self.padded('\u{0840}');
        actions.push(self.named_action("start_forcing_dummy_bot_name", vec![last, name]));
        let pad = self.padded('\u{303c}');
        let g = self.b.add(Expr::Global(var));
        let last = self.call("last_created_entity", &[]);
        let first = self.call("first_of", &[last]);
        let replaced = self.call("string_replace", &[pad, g, first]);
        let start = self.b.num(PAD as f64);
        let t = self.b.bool(true);
        let slice = self.call("string_slice", &[replaced, start, t]);
        actions.push(self.set_global(var, slice));
        actions.push(self.named_action("destroy_all_dummy_bots", vec![]));
        Some(Rule {
            name: "OverPy <\u{ad}tx> / <\u{ad}fg> setup code".into(),
            event: EventHeader::Global(event),
            conditions: Vec::new(),
            actions,
            disabled: false,
            origin: None,
        })
    }

    fn set_global(&mut self, var: VarIdx, value: ExprId) -> Stmt {
        let r = self.var_ref(false, var);
        let id = self.sp.set_global_var;
        self.action(id, vec![r, value])
    }

    /// Writes the `<` of each text tag as `__holygrail__` (with
    /// `#!setupTags`; otherwise the pieces are unchanged).
    pub(super) fn tag_pieces(&mut self, pieces: Vec<Piece>) -> Vec<Piece> {
        let Some(&var) = self.globals.get(VAR) else {
            return pieces;
        };
        if !self.setup_tags {
            return pieces;
        }
        let mut out = Vec::with_capacity(pieces.len());
        // One expression for every tag, so the string reuses its field.
        let lt = self.b.add(Expr::Global(var));
        for p in pieces {
            let Piece::Text(t) = p else {
                out.push(p);
                continue;
            };
            let mut rest = t.as_str();
            while let Some((k, tag)) = next_tag(rest) {
                if k > 0 {
                    out.push(Piece::Text(rest[..k].to_string()));
                }
                out.push(Piece::Arg(lt));
                out.push(Piece::Text(tag.text));
                rest = &rest[k + 1 + tag.len..];
            }
            if !rest.is_empty() {
                out.push(Piece::Text(rest.to_string()));
            }
            // A tag's text and the text after it are one piece.
            let mut merged: Vec<Piece> = Vec::with_capacity(out.len());
            for p in out.drain(..) {
                match (merged.last_mut(), p) {
                    (Some(Piece::Text(a)), Piece::Text(b)) => a.push_str(&b),
                    (_, p) => merged.push(p),
                }
            }
            out = merged;
        }
        out
    }
}

/// A text tag after its `<`: how many bytes it spans and what is written
/// for them.
struct Tag {
    len: usize,
    text: String,
}

/// The next `<` that opens a tag and the tag after it. As in OverPy 9.7
/// (observed), a tag is `<fgHEX>`, `</fg>` or `<txHEX>` (any case), or
/// `<fg`/`<tx` and hex digits up to the end of the text, where a format
/// field follows. A texture id of fewer than 14 digits is written in full,
/// `C` and the id padded with zeros (`<tx2DD21>` is `<txC0000000002DD21>`).
fn next_tag(s: &str) -> Option<(usize, Tag)> {
    s.match_indices('<')
        .find_map(|(k, _)| tag_at(&s[k + 1..]).map(|t| (k, t)))
}

fn tag_at(after: &str) -> Option<Tag> {
    let b = after.as_bytes();
    let keep = |len: usize| Tag {
        len,
        text: after[..len].to_string(),
    };
    if b.len() >= 4 && after[..4].eq_ignore_ascii_case("/fg>") {
        return Some(keep(3));
    }
    if b.len() < 2 {
        return None;
    }
    let kind = &after[..2];
    let tx = kind.eq_ignore_ascii_case("tx");
    if !tx && !kind.eq_ignore_ascii_case("fg") {
        return None;
    }
    let hex = b[2..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
    let end = 2 + hex;
    if end == b.len() {
        // A format field follows: the tag is completed at run time.
        return Some(keep(end));
    }
    if b[end] != b'>' || hex == 0 {
        return None;
    }
    if tx && hex < 14 {
        let id = &after[2..end];
        return Some(Tag {
            len: end,
            text: format!("txC{id:0>14}"),
        });
    }
    Some(keep(end))
}

#[cfg(test)]
mod tests {
    use super::next_tag;

    fn tag(s: &str) -> Option<(usize, String)> {
        next_tag(s).map(|(k, t)| (k, t.text))
    }

    #[test]
    fn finds_only_tags_as_overpy_does() {
        assert_eq!(tag("a < b <fgFF>"), Some((6, "fgFF".into())));
        assert_eq!(tag("</fg>"), Some((0, "/fg".into())));
        assert_eq!(tag("1 < 2"), None);
        assert_eq!(tag("<fg> <fgZZ> </fgX> <tx> <tx12 > <txG1>"), None);
        assert_eq!(tag("<FG00FF00FF>"), Some((0, "FG00FF00FF".into())));
        assert_eq!(tag("x<tx"), Some((1, "tx".into())));
    }

    #[test]
    fn short_texture_ids_are_written_in_full() {
        assert_eq!(tag("<tx2DD21>").unwrap().1, "txC0000000002DD21");
        assert_eq!(tag("<TX12>").unwrap().1, "txC00000000000012");
        assert_eq!(tag("<tx0>").unwrap().1, "txC00000000000000");
        assert_eq!(tag("<txC0000000002DD21>").unwrap().1, "txC0000000002DD21");
        assert_eq!(tag("<tx12345678901234>").unwrap().1, "tx12345678901234");
    }
}
