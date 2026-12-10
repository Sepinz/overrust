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
    /// Every name's key, whatever its class, for telling apart languages
    /// whose keywords are the same.
    known: FxHashMap<String, ()>,
    /// What cannot be written so that it reads back, and why: by class
    /// (0 action, 1 value, 2 constant), enum and element.
    refused: FxHashMap<(u8, u16, u16), String>,
    /// The most tokens any name or keyword spans.
    longest: usize,
}

impl Reader {
    pub fn new(lang: Lang) -> Reader {
        let c = catalog();
        let mut longest = 1;
        let mut known: FxHashMap<String, ()> = FxHashMap::default();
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
        // A variant the game holds as another (`same`) that shares that
        // one's name here: the name reads as the one the game holds, and the
        // variant itself is refused when written (below), since its name
        // would read back as the other.
        let mut aliased: Vec<(u16, u16, u16)> = Vec::new();
        let variants: Vec<Lookup<u16>> = c
            .enums
            .iter()
            .enumerate()
            .map(|(e, en)| {
                let mut m: Lookup<u16> = FxHashMap::default();
                let id = overrust_catalog::EnumId(e as u16);
                // The game's strings are read from quotes, whole.
                let quoted = en.name == "LocalizedString";
                for v in 0..en.variants.len() {
                    // A name the table does not give yet reads as nothing.
                    if lang.not_yet_named(id, v as u16).is_some() {
                        continue;
                    }
                    let name = lang.variant(id, v as u16);
                    let key = if quoted {
                        name.to_lowercase()
                    } else {
                        add(key_of(name))
                    };
                    m.entry(key).or_default().push(v as u16);
                }
                for vs in m.values_mut() {
                    let held: Vec<(u16, u16)> = vs
                        .iter()
                        .filter_map(|&v| en.same_as(v).map(|b| (v, b)))
                        .filter(|(_, b)| vs.contains(b))
                        .collect();
                    for (v, b) in held {
                        vs.retain(|&x| x != v);
                        aliased.push((e as u16, v, b));
                    }
                }
                m
            })
            .collect();
        // A shared name the game was seen to read as one of its elements:
        // it reads as that one, and the others are refused (below).
        let mut variants = variants;
        let mut read_as: Vec<ReadAs> = Vec::new();
        for &(l, key, why) in overrust_catalog::locale::READ_AS {
            if l != lang.code {
                continue;
            }
            if let Some(id) = key.strip_prefix("v:").and_then(|i| c.value_by_ident(i)) {
                for ids in values.values_mut().filter(|ids| ids.contains(&id)) {
                    for &o in ids.iter().filter(|&&o| o != id) {
                        let n = lang.value(o).unwrap_or_default().to_string();
                        read_as.push(((1, 0, o.0), n, c.value(id).wname, why));
                    }
                    ids.retain(|&o| o == id);
                }
            } else if let Some((e, v)) = key.strip_prefix("c:").and_then(|r| {
                let (en, var) = r.split_once(':')?;
                let e = c.enum_by_name(en)?;
                let v = c.enum_(e).variants.iter().position(|x| x.ident == var)?;
                Some((e, v as u16))
            }) {
                for vs in variants[e.0 as usize]
                    .values_mut()
                    .filter(|vs| vs.contains(&v))
                {
                    for &o in vs.iter().filter(|&&o| o != v) {
                        let n = lang.variant(e, o).to_string();
                        read_as.push(((2, e.0, o), n, c.enum_(e).variants[v as usize].wname, why));
                    }
                    vs.retain(|&o| o == v);
                }
            }
        }
        for k in actions.keys().chain(values.keys()).chain(events.keys()) {
            known.insert(k.clone(), ());
        }
        for (en, m) in c.enums.iter().zip(&variants) {
            if en.name != "LocalizedString" {
                known.extend(m.keys().map(|k: &String| (k.clone(), ())));
            }
        }
        let mut refused = FxHashMap::default();
        let code = lang.code.clone();
        refusals(
            Class {
                lookup: &actions,
                key: (0, 0),
                id: |i: ActionId| i.0,
                english: &|i| c.action(i).wname,
                name: &|i| lang.action(i).unwrap_or_default().to_string(),
                apart: &|a, b| told_apart(&c.action(a).params, &c.action(b).params),
            },
            &code,
            &mut refused,
        );
        refusals(
            Class {
                lookup: &values,
                key: (1, 0),
                id: |i: ValueId| i.0,
                english: &|i| c.value(i).wname,
                name: &|i| lang.value(i).unwrap_or_default().to_string(),
                apart: &|a, b| told_apart(&c.value(a).params, &c.value(b).params),
            },
            &code,
            &mut refused,
        );
        for (e, (en, m)) in c.enums.iter().zip(&variants).enumerate() {
            if en.name == "LocalizedString" {
                continue;
            }
            let id = overrust_catalog::EnumId(e as u16);
            refusals(
                Class {
                    lookup: m,
                    key: (2, e as u16),
                    id: |v: u16| v,
                    english: &|v| en.variants[v as usize].wname,
                    name: &|v| lang.variant(id, v).to_string(),
                    apart: &|_, _| false,
                },
                &code,
                &mut refused,
            );
        }
        // A variant held as another whose name it shares here: it would
        // read back as that one, so it is refused, and the message says to
        // write that one, unless that one is refused too.
        for &(e, v, b) in &aliased {
            let en = &c.enums[e as usize];
            let id = overrust_catalog::EnumId(e);
            let (held, base) = (&en.variants[v as usize], &en.variants[b as usize]);
            let then = if refused.contains_key(&(2, e, b)) {
                format!("{} cannot be written in {code} either", base.ident)
            } else {
                format!("write {} instead", base.ident)
            };
            let why = format!(
                "{}: `{}` is also the {code} name of {}, and the game reads {} back as {}, so it would not stay {}; {then}",
                held.wname,
                lang.variant(id, v),
                base.wname,
                held.wname,
                base.wname,
                held.wname,
            );
            refused.insert((2, e, v), why);
        }
        // A variant the table does not name yet cannot be written.
        for (e, en) in c.enums.iter().enumerate() {
            let id = overrust_catalog::EnumId(e as u16);
            for (v, var) in en.variants.iter().enumerate() {
                if let Some(why) = lang.not_yet_named(id, v as u16) {
                    refused.insert(
                        (2, e as u16, v as u16),
                        format!("{} has no {code} name yet: {why}", var.wname),
                    );
                }
            }
        }
        for (k, name, held, why) in read_as {
            let en = match k {
                (1, _, i) => c.value(ValueId(i)).wname,
                (_, e, v) => c.enums[e as usize].variants[v as usize].wname,
            };
            refused.insert(
                k,
                format!(
                    "{en}: `{name}` is also the {code} name of {held}, and the game reads it as {held} ({why}), so it would not stay {en}"
                ),
            );
        }
        Reader {
            lang,
            kws,
            actions,
            values,
            events,
            variants,
            known,
            refused,
            longest,
        }
    }

    /// English, prepared once.
    pub fn english() -> &'static Reader {
        static R: OnceLock<Reader> = OnceLock::new();
        R.get_or_init(|| Reader::new(Lang::english()))
    }

    /// The reader of a language held for the whole run, prepared once.
    pub fn of(lang: &'static Lang) -> &'static Reader {
        use std::sync::Mutex;
        static ALL: OnceLock<Mutex<FxHashMap<usize, &'static Reader>>> = OnceLock::new();
        let all = ALL.get_or_init(Default::default);
        let mut all = all.lock().unwrap_or_else(|e| e.into_inner());
        all.entry(lang as *const Lang as usize)
            .or_insert_with(|| Box::leak(Box::new(Reader::new(lang.clone()))))
    }

    /// Why action `id` cannot be written in this language so that it reads
    /// back: another action has its name and nothing written in a call
    /// tells them apart ([`told_apart`]). Values and constants likewise.
    pub(crate) fn action_clash(&self, id: ActionId) -> Option<&str> {
        self.refused.get(&(0, 0, id.0)).map(String::as_str)
    }

    pub(crate) fn value_clash(&self, id: ValueId) -> Option<&str> {
        self.refused.get(&(1, 0, id.0)).map(String::as_str)
    }

    /// A constant has no arguments to tell it apart: any other constant of
    /// its enum with the same name is a clash.
    pub(crate) fn variant_clash(&self, e: overrust_catalog::EnumId, v: u16) -> Option<&str> {
        self.refused.get(&(2, e.0, v)).map(String::as_str)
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
    /// Whether `key` names anything in this language.
    pub(crate) fn knows(&self, key: &str) -> bool {
        self.known.contains_key(key)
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
    /// The constants of enum `e` that the name with key `key` reads as
    /// ([`key`] makes the key of a name). For tests and tools.
    #[doc(hidden)]
    pub fn variant_of(&self, e: overrust_catalog::EnumId, key: &str) -> Option<&[u16]> {
        self.variant(e, key)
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

/// Whether a call says which of two elements of one name it is, as the
/// parser tells them apart (`fitting`): by how many arguments are written
/// (all are), or by a constant's slot, which takes only that enum's
/// constants, where the other takes something else.
fn told_apart(a: &[overrust_catalog::Param], b: &[overrust_catalog::Param]) -> bool {
    let lit = |p: &overrust_catalog::Param| match p.ty.base {
        overrust_catalog::BaseTy::Literal(e) => Some(e),
        _ => None,
    };
    a.len() != b.len() || a.iter().zip(b).any(|(x, y)| lit(x) != lit(y))
}

/// A name refused because the game reads it as another element: under
/// (class, enum, element), its text, the English name of the one it reads
/// as, and the evidence.
type ReadAs = ((u8, u16, u16), String, &'static str, &'static str);

/// What one class's lookup holds that cannot be written so that it reads
/// back.
struct Class<'a, I> {
    lookup: &'a Lookup<I>,
    /// The class (0 action, 1 value, 2 constant) and the enum.
    key: (u8, u16),
    id: fn(I) -> u16,
    english: &'a dyn Fn(I) -> &'static str,
    name: &'a dyn Fn(I) -> String,
    apart: &'a dyn Fn(I, I) -> bool,
}

/// The elements of one class sharing a name that no call tells apart,
/// each with why, under (class, enum, element).
fn refusals<I: Copy>(k: Class<'_, I>, code: &str, out: &mut FxHashMap<(u8, u16, u16), String>) {
    for ids in k.lookup.values().filter(|ids| ids.len() > 1) {
        for &a in ids {
            let others: Vec<&str> = ids
                .iter()
                .filter(|&&b| (k.id)(b) != (k.id)(a) && !(k.apart)(a, b))
                .map(|&b| (k.english)(b))
                .collect();
            if !others.is_empty() {
                let why = format!(
                    "{}: `{}` is also the {code} name of {}, and nothing written with it \
                     tells them apart, so a paste could not say which",
                    (k.english)(a),
                    (k.name)(a),
                    others.join(" and ")
                );
                out.insert((k.key.0, k.key.1, (k.id)(a)), why);
            }
        }
    }
}

/// The key under which a name is looked up. For tests and tools.
#[doc(hidden)]
pub fn key(name: &str) -> String {
    key_of(name).0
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
    /// Every reader as good on keywords, best on names first: the ones to
    /// try, in turn, where the first does not read the text.
    pub(crate) order: Vec<usize>,
}

/// Scores each reader by the block keywords it finds where blocks open
/// (`rule(`, `variables {`, and `event {`, `conditions {`, `actions {` in
/// a rule) and the event names it knows, and takes the best. Languages
/// may write all of these alike (ru-RU and es-ES write the English
/// keywords, es-ES the English event names): among the best, the one
/// knowing the most of the text's names wins, so `Todos` or `Ана` is read
/// in the language that names it. A tie still goes to the earlier reader
/// (English first).
pub(crate) fn detect(src: &str, toks: &[Tok], readers: &[&Reader]) -> Detected {
    let scores: Vec<usize> = readers.iter().map(|r| score(src, toks, r)).collect();
    let best = scores.iter().copied().max().unwrap_or(0);
    let tied: Vec<usize> = (0..readers.len()).filter(|&i| scores[i] == best).collect();
    let mut order: Vec<(usize, usize)> = if best > 0 && tied.len() > 1 {
        tied.iter()
            .map(|&i| (i, names_known(src, toks, readers[i])))
            .collect()
    } else {
        tied.iter().map(|&i| (i, 0)).collect()
    };
    // Stable: equal names keep the readers' order.
    order.sort_by_key(|a| std::cmp::Reverse(a.1));
    let index = order.first().map_or(0, |o| o.0);
    let top = order.first().map_or(0, |o| o.1);
    let also = if best == 0 {
        Vec::new()
    } else {
        order
            .iter()
            .filter(|o| o.0 != index && o.1 == top)
            .map(|o| o.0)
            .collect()
    };
    Detected {
        index,
        also,
        order: order.into_iter().map(|o| o.0).collect(),
    }
}

/// How many of the text's tokens lie in names `r` knows: at each token the
/// longest such name is taken and passed over. The text's own names are
/// not counted: variable names (after `.`), the names its variables and
/// subroutines blocks declare (after `:`) and every later use of those
/// (`Call Subroutine(Todos)`, `Set Global Variable(Todos, 1)`); nor
/// anything in quotes. So English text naming a subroutine `Todos` knows
/// as many names in English as in es-ES, and is read as English.
fn names_known(src: &str, toks: &[Tok], r: &Reader) -> usize {
    let text = |t: &Tok| &src[t.lo as usize..t.hi as usize];
    let own: FxHashMap<&str, ()> = toks
        .windows(2)
        .filter(|w| w[0].t == T::Colon && w[1].t == T::Word)
        .map(|w| (text(&w[1]), ()))
        .collect();
    let mut covered = 0;
    let mut i = 0;
    while i < toks.len() {
        let after_name = i > 0 && matches!(toks[i - 1].t, T::Dot | T::Colon);
        let num = toks[i].t == T::Num;
        let user = toks[i].t == T::Word && own.contains_key(text(&toks[i]));
        let hit = (!after_name && !user)
            .then(|| {
                keys_at(src, toks, i, r.longest())
                    .into_iter()
                    .rev()
                    .find(|(k, n)| (*n > 1 || !num) && r.knows(k))
            })
            .flatten();
        match hit {
            Some((_, n)) => {
                covered += n;
                i += n;
            }
            None => i += 1,
        }
    }
    covered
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
