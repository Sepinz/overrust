//! Reading Workshop text written in another text language (Phase II C3).
//!
//! A [`Reader`] is a [`Lang`] prepared for reading: every keyword and every
//! name, by class (actions, values, events, the constants of each enum),
//! under a key that ignores case (Unicode lowercase) and the amount of
//! white space between words. [`detect`] decides which of several readers
//! a text is written in from its block keywords and event names.
//!
//! English is read by the parser's own path, which predates this module
//! and is unchanged; a reader is used only for another language. There a
//! name is matched per class, longest first, over the source's tokens, so
//! a name may hold any punctuation the language writes (`«`, `・`, `'`)
//! and the same words may name an action in one place and a value in
//! another. Two elements of one class with the same name in a language
//! cannot be told apart: reading that name is an error that lists them.

use crate::parse::{T, Tok, lex};
use overrust_catalog::locale::{KEYWORDS, Kw, Lang};
use overrust_catalog::{ActionId, EventId, ValueId, catalog};
use overrust_syntax::FxHashMap;
use std::sync::OnceLock;

/// Names of one class by key; more than one element under a key is a
/// collision in that language.
type Lookup<I> = FxHashMap<String, Vec<I>>;

/// A text language prepared for reading.
pub struct Reader {
    lang: Lang,
    /// Per [`Kw`]: its key and how many tokens it spans.
    kws: Vec<(String, usize)>,
    actions: Lookup<ActionId>,
    values: Lookup<ValueId>,
    events: Lookup<EventId>,
    /// Per enum.
    variants: Vec<Lookup<u16>>,
    /// The most tokens any name or keyword spans.
    longest: usize,
}

impl Reader {
    pub fn new(lang: Lang) -> Reader {
        let c = catalog();
        let mut longest = 1;
        let mut add = |key: (String, usize)| {
            longest = longest.max(key.1);
            key.0
        };
        let kws: Vec<(String, usize)> = KEYWORDS
            .iter()
            .map(|k| {
                let key = key_of(lang.kw(k.0));
                add(key.clone());
                key
            })
            .collect();
        let mut actions: Lookup<ActionId> = FxHashMap::default();
        for i in 0..c.actions.len() {
            let id = ActionId(i as u16);
            if let Some(n) = lang.action(id) {
                actions.entry(add(key_of(n))).or_default().push(id);
            }
        }
        let mut values: Lookup<ValueId> = FxHashMap::default();
        for i in 0..c.values.len() {
            let id = ValueId(i as u16);
            if let Some(n) = lang.value(id) {
                values.entry(add(key_of(n))).or_default().push(id);
            }
        }
        let mut events: Lookup<EventId> = FxHashMap::default();
        for i in 0..c.events.len() {
            let id = EventId(i as u16);
            events
                .entry(add(key_of(lang.event(id))))
                .or_default()
                .push(id);
        }
        let variants = c
            .enums
            .iter()
            .enumerate()
            .map(|(e, en)| {
                let mut m: Lookup<u16> = FxHashMap::default();
                let id = overrust_catalog::EnumId(e as u16);
                // The game's strings are read from quotes, whole.
                let quoted = en.name == "LocalizedString";
                for v in 0..en.variants.len() {
                    let name = lang.variant(id, v as u16);
                    let key = if quoted {
                        name.to_lowercase()
                    } else {
                        add(key_of(name))
                    };
                    m.entry(key).or_default().push(v as u16);
                }
                m
            })
            .collect();
        Reader {
            lang,
            kws,
            actions,
            values,
            events,
            variants,
            longest,
        }
    }

    /// English, prepared once.
    pub fn english() -> &'static Reader {
        static R: OnceLock<Reader> = OnceLock::new();
        R.get_or_init(|| Reader::new(Lang::english()))
    }

    pub fn lang(&self) -> &Lang {
        &self.lang
    }

    pub(crate) fn kw(&self, k: Kw) -> &(String, usize) {
        &self.kws[k as usize]
    }
    pub(crate) fn longest(&self) -> usize {
        self.longest
    }
    pub(crate) fn action(&self, key: &str) -> Option<&[ActionId]> {
        self.actions.get(key).map(Vec::as_slice)
    }
    pub(crate) fn value(&self, key: &str) -> Option<&[ValueId]> {
        self.values.get(key).map(Vec::as_slice)
    }
    pub(crate) fn event(&self, key: &str) -> Option<&[EventId]> {
        self.events.get(key).map(Vec::as_slice)
    }
    pub(crate) fn variant(&self, e: overrust_catalog::EnumId, key: &str) -> Option<&[u16]> {
        self.variants[e.0 as usize].get(key).map(Vec::as_slice)
    }

    /// The names in this language that stand for more than one element of
    /// one class, as `class: name (English, English)` lines. Reading such a
    /// name is an error; everything else reads.
    pub fn collisions(&self) -> Vec<String> {
        let c = catalog();
        let mut out = Vec::new();
        let mut report = |class: &str, key: &str, names: Vec<&str>| {
            if names.len() > 1 {
                out.push(format!("{class}: {key} ({})", names.join(", ")));
            }
        };
        for (k, ids) in &self.actions {
            report(
                "action",
                k,
                ids.iter().map(|i| c.action(*i).wname).collect(),
            );
        }
        for (k, ids) in &self.values {
            report("value", k, ids.iter().map(|i| c.value(*i).wname).collect());
        }
        for (k, ids) in &self.events {
            report("event", k, ids.iter().map(|i| c.event(*i).wname).collect());
        }
        for (e, m) in c.enums.iter().zip(&self.variants) {
            for (k, vs) in m {
                let names = vs.iter().map(|v| e.variants[*v as usize].wname).collect();
                report(e.name, k, names);
            }
        }
        out.sort();
        out
    }
}

/// The key of a name: its tokens, lowercased, joined by one space where
/// white space separates them and by nothing where they touch.
pub(crate) fn key_of(name: &str) -> (String, usize) {
    let toks = lex(name);
    let toks = &toks[..toks.len() - 1];
    let mut key = String::new();
    for (i, t) in toks.iter().enumerate() {
        if i > 0 && t.lo > toks[i - 1].hi {
            key.push(' ');
        }
        key.push_str(&name[t.lo as usize..t.hi as usize].to_lowercase());
    }
    (key, toks.len())
}

/// The keys of the names that may start at `toks[at]`, one per length,
/// shortest first: a name never crosses a line end, a comment, a string,
/// a bracket, `,` or `;`.
pub(crate) fn keys_at(src: &str, toks: &[Tok], at: usize, most: usize) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    let mut key = String::new();
    for n in 0..most {
        let Some(t) = toks.get(at + n) else { break };
        if matches!(
            t.t,
            T::Eof
                | T::Str
                | T::LParen
                | T::RParen
                | T::LBrace
                | T::RBrace
                | T::LBracket
                | T::RBracket
                | T::Comma
                | T::Semi
        ) {
            break;
        }
        if n > 0 {
            let gap = &src[toks[at + n - 1].hi as usize..t.lo as usize];
            if !gap.is_empty() {
                // The lexer skips ASCII white space only; a line end or a
                // comment ends a name.
                if gap
                    .bytes()
                    .all(|c| c.is_ascii_whitespace() && c != b'\n' && c != b'\r')
                {
                    key.push(' ');
                } else {
                    break;
                }
            }
        }
        key.push_str(&src[t.lo as usize..t.hi as usize].to_lowercase());
        out.push((key.clone(), n + 1));
    }
    out
}

/// Which reader a text is written in, and the readers that fit it as well.
pub(crate) struct Detected {
    pub(crate) index: usize,
    pub(crate) also: Vec<usize>,
}

/// Scores each reader by the block keywords it finds where blocks open
/// (`rule(`, `variables {`, and `event {`, `conditions {`, `actions {` in
/// a rule) and the event names it knows, and takes the best; a tie goes to
/// the earlier reader (English first).
pub(crate) fn detect(src: &str, toks: &[Tok], readers: &[&Reader]) -> Detected {
    let scores: Vec<usize> = readers.iter().map(|r| score(src, toks, r)).collect();
    let best = scores.iter().copied().max().unwrap_or(0);
    let index = scores.iter().position(|&s| s == best).unwrap_or(0);
    let also = if best == 0 {
        Vec::new()
    } else {
        (0..readers.len())
            .filter(|&i| i != index && scores[i] == best)
            .collect()
    };
    Detected { index, also }
}

fn score(src: &str, toks: &[Tok], r: &Reader) -> usize {
    let top = [
        (Kw::Settings, T::LBrace),
        (Kw::Variables, T::LBrace),
        (Kw::Subroutines, T::LBrace),
        (Kw::Rule, T::LParen),
        (Kw::DisabledRule, T::LParen),
    ];
    let inner = [
        (Kw::Event, T::LBrace),
        (Kw::Conditions, T::LBrace),
        (Kw::Actions, T::LBrace),
    ];
    let most = r.kws.iter().map(|k| k.1).max().unwrap_or(1);
    let mut depth = 0u32;
    let mut score = 0;
    let mut i = 0;
    while i < toks.len() {
        match toks[i].t {
            T::LBrace => depth += 1,
            T::RBrace => depth = depth.saturating_sub(1),
            _ => {}
        }
        let set: &[(Kw, T)] = match depth {
            0 => &top,
            1 => &inner,
            _ => &[],
        };
        if !set.is_empty() && !matches!(toks[i].t, T::LBrace | T::RBrace) {
            let keys = keys_at(src, toks, i, most);
            for &(k, opens) in set {
                let (want, n) = r.kw(k);
                let hit = keys.iter().any(|(key, len)| len == n && key == want);
                if hit && toks.get(i + n).is_some_and(|t| t.t == opens) {
                    score += 1;
                    if k == Kw::Event {
                        score += event_name(src, toks, i + n + 1, r) as usize;
                    }
                    // On to the bracket, which the next round counts.
                    i += n - 1;
                    break;
                }
            }
        }
        i += 1;
    }
    score
}

/// Whether the text after `event {` starts with an event this reader knows.
fn event_name(src: &str, toks: &[Tok], at: usize, r: &Reader) -> bool {
    keys_at(src, toks, at, r.longest())
        .iter()
        .any(|(k, n)| r.event(k).is_some() && toks.get(at + n).is_some_and(|t| t.t == T::Semi))
}
