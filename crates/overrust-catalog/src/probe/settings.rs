//! Finds what one text language calls each setting: the settings half of
//! Phase II C1.
//!
//! The game writes a copied settings block in the client's text language
//! with each block's entries sorted by their translated names, so neither
//! order nor position pairs a translated line with an English one. What
//! does is evidence the pair alone fits: the aligner takes several copies
//! of the same presets (an English copy and the language's copy of each),
//! and matches an English entry with a translated one only when, in every
//! copy, both are absent or both present with compatible values (the same
//! number, the same string, or both words), and neither has another such
//! partner in its block. `bench/settings_presets.py` writes presets in
//! which no two entries of a block are present in the same copies.
//!
//! A pair rests on one assumption: an English copy and a translated copy
//! of the same preset list the same entries. Otherwise a translated line
//! missing from one copy, or a name the language gives two settings that
//! never share a copy, could leave a wrong partner as the only fit. The
//! aligner checks what it can: a block is not matched when any copy's two
//! sides hold different numbers of entries, and a name written twice in a
//! block is set aside. Each pair is direct (each fits only the other in
//! its block); nothing is proved by elimination.
//!
//! Nothing is inferred across blocks: a key is matched in each block on
//! its own evidence, so a language that names one English setting two
//! ways in two blocks is recorded as it is.
//!
//! Blocks are matched by name: a mode or a hero by the language's table
//! (`c:GameMode:*`, `c:Hero:*`), with the word the copy writes before a
//! disabled mode learned from the copy; the top-level sections by their
//! order, when both copies have the same number of them; any other block
//! when it is the only one left unpaired on both sides (blocks, unlike
//! entries, are paired by elimination).

use crate::catalog;
use crate::locale::Lang;
use crate::locale_settings::SettingsTable;
use std::collections::{BTreeMap, BTreeSet};

/// A block of a settings copy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub header: String,
    pub entries: Vec<Entry>,
    pub blocks: Vec<Block>,
}

/// A line of a block that is not a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// `Key: Value`. A key may hold `: ` (hero ability names), so the value
    /// is what follows the last one; the game writes some with no value.
    Pair(String, String),
    /// A bare name: a hero or map of a list.
    Name(String),
}

/// The settings block of a copy (its first block), or `None`.
pub fn parse(src: &str) -> Option<Block> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let lines: Vec<&str> = src
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let mut stack: Vec<Block> = vec![Block::default()];
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if lines.get(i + 1) == Some(&"{") && l != "{" && l != "}" {
            stack.push(Block {
                header: l.to_string(),
                ..Block::default()
            });
            i += 2;
            continue;
        }
        if l == "}" {
            let mut b = stack.pop()?;
            if stack.len() == 2 {
                bare_blocks(&mut b);
            }
            let parent = stack.last_mut()?;
            parent.blocks.push(b);
            if stack.len() == 1 {
                return stack.pop()?.blocks.pop();
            }
        } else if stack.len() > 1
            && let Some(top) = stack.last_mut()
        {
            top.entries.push(entry(l));
        }
        i += 1;
    }
    None
}

/// A top-level section (`modes`) writes a mode with no settings as a bare
/// line, `Skirmish` with no braces: no list sits directly in a section, so
/// a bare name there is read as the empty block it stands for.
fn bare_blocks(section: &mut Block) {
    let (names, rest): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut section.entries)
        .into_iter()
        .partition(|e| matches!(e, Entry::Name(n) if !n.starts_with('"')));
    section.entries = rest;
    for e in names {
        if let Entry::Name(header) = e {
            section.blocks.push(Block {
                header,
                ..Block::default()
            });
        }
    }
}

fn entry(l: &str) -> Entry {
    if l.starts_with('"') {
        return Entry::Name(l.to_string());
    }
    if let Some(k) = l.strip_suffix(':') {
        return Entry::Pair(k.to_string(), String::new());
    }
    match split(l) {
        Some((k, v)) => Entry::Pair(k.to_string(), v.to_string()),
        None => Entry::Name(l.to_string()),
    }
}

/// A `Key: Value` line's key and value. A string value may hold `: `, a
/// key never holds `"`; otherwise the value follows the last `: ` (hero
/// ability names hold `: `).
pub fn split(l: &str) -> Option<(&str, &str)> {
    if l.ends_with('"')
        && let Some(k) = l.find(": \"")
        && k > 0
    {
        return Some((&l[..k], &l[k + 2..]));
    }
    match l.rfind(": ") {
        Some(k) if k > 0 => Some((&l[..k], &l[k + 2..])),
        _ => None,
    }
}

/// What the aligner found for one language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// English block path (headers joined by `/`, `disabled` left out) to
    /// the language's header.
    pub headers: BTreeMap<String, String>,
    /// (English block path, English key) to the language's key.
    pub keys: BTreeMap<(String, String), String>,
    /// (English block path, English key, English value) to the language's
    /// value, for word values.
    pub values: BTreeMap<(String, String, String), String>,
    /// English list name (a hero, a map without its number) to the
    /// language's.
    pub names: BTreeMap<String, String>,
    /// (English block path, English key) of the settings the English
    /// copies gave a decimal.
    pub decimal_keys: BTreeSet<(String, String)>,
    /// What the copy writes before a disabled mode.
    pub disabled: Option<String>,
    /// Whether the copy keeps a number's decimal point (`Some(false)`: it
    /// drops it, `6.8` is written `68`).
    pub decimal_point: Option<bool>,
    /// How the copy writes a percentage (`n%`, `n\u{a0}%`, `%n`).
    pub percent: Option<String>,
    /// What could not be matched, one line each.
    pub problems: Vec<String>,
}

const DISABLED_EN: &str = "disabled ";

/// The blocks whose lines are names (heroes, maps), which may hold `: `
/// (`Soldier: 76`, pl-PL `Warsztat: Przestwór`).
pub const LISTS: &[&str] = &[
    "enabled heroes",
    "disabled heroes",
    "enabled maps",
    "disabled maps",
];

fn is_list(path: &str) -> bool {
    let last = path.rsplit('/').next().unwrap_or(path);
    LISTS.iter().any(|l| l.eq_ignore_ascii_case(last))
}

/// The number a value writes, without its percent sign (`n%`, `n\u{a0}%`,
/// `%n`), and the percent form (`n%`, ... with `n` for the number), or
/// `None` for a plain number: `None` if it is not a number.
pub(crate) fn number(v: &str) -> Option<(&str, Option<String>)> {
    let (n, form) = if let Some(n) = v.strip_prefix('%') {
        (n, Some("%n".to_string()))
    } else if let Some(n) = v.strip_suffix('%') {
        let digits = n.trim_end_matches([' ', '\u{a0}', '\u{202f}']);
        (digits, Some(format!("n{}%", &n[digits.len()..])))
    } else {
        (v, None)
    };
    let digits = n.strip_prefix('-').unwrap_or(n);
    let ok = !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        && digits.chars().filter(|&c| c == '.').count() <= 1
        && !digits.starts_with('.')
        && !digits.ends_with('.');
    ok.then_some((n, form))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Empty,
    Str,
    Num,
    Word,
}

fn kind(v: &str) -> Kind {
    if v.is_empty() {
        Kind::Empty
    } else if v.starts_with('"') {
        Kind::Str
    } else if number(v).is_some() {
        Kind::Num
    } else {
        Kind::Word
    }
}

/// Whether an English value and a translated one can be the same setting's.
fn fits(en: &str, lo: &str) -> bool {
    match (kind(en), kind(lo)) {
        (Kind::Empty, Kind::Empty) | (Kind::Word, Kind::Word) => true,
        (Kind::Str, Kind::Str) => en == lo,
        (Kind::Num, Kind::Num) => {
            let (a, ap) = number(en).unwrap_or_default();
            let (b, bp) = number(lo).unwrap_or_default();
            ap.is_some() == bp.is_some()
                && (a == b || (a.contains('.') && !b.contains('.') && a.replace('.', "") == b))
        }
        _ => false,
    }
}

/// The variants of `GameMode` and `Hero`: English name to the language's.
fn table_names(lang: &Lang) -> Vec<(String, String)> {
    let c = catalog();
    let mut out = Vec::new();
    for name in ["GameMode", "Hero"] {
        if let Some(e) = c.enum_by_name(name) {
            for (i, v) in c.enums[e.0 as usize].variants.iter().enumerate() {
                if lang.not_yet_named(e, i as u16).is_some() {
                    continue;
                }
                out.push((v.wname.to_string(), lang.variant(e, i as u16).to_string()));
            }
        }
    }
    out
}

/// The English path element of a header: `disabled` left out (only modes
/// are disabled this way; `disabled heroes` is a list).
fn core_en<'h>(h: &'h str, parent: &str) -> (&'h str, bool) {
    if parent != "modes" {
        return (h, false);
    }
    match h.strip_prefix(DISABLED_EN) {
        Some(c) => (c, true),
        None => (h, false),
    }
}

/// A list name without the number the game writes after a map.
fn name_core(n: &str) -> &str {
    match n.rsplit_once(' ') {
        Some((a, b)) if !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()) => a,
        _ => n,
    }
}

struct Aligner<'a> {
    /// Modes and heroes: English name to the language's.
    known: Vec<(String, String)>,
    /// Maps: English name to the language's.
    maps: Vec<(String, String)>,
    out: &'a mut Settings,
    /// English path to, for each copy, the pair of blocks.
    blocks: BTreeMap<String, Vec<Option<(&'a Block, &'a Block)>>>,
    /// English path to, for each copy, the blocks under it left unpaired:
    /// (copy, English, the language's).
    left: BTreeMap<String, Vec<Left<'a>>>,
    copies: usize,
}

type Left<'a> = (usize, Vec<&'a Block>, Vec<&'a Block>);

impl<'a> Aligner<'a> {
    /// Matches the blocks under `en` and `lo` (copy `i`), recursively.
    fn walk(&mut self, i: usize, path: &str, en: &'a Block, lo: &'a Block) {
        let slot = self
            .blocks
            .entry(path.to_string())
            .or_insert_with(|| vec![None; self.copies]);
        slot[i] = Some((en, lo));
        let mut free: Vec<&'a Block> = lo.blocks.iter().collect();
        let mut pending: Vec<&'a Block> = Vec::new();
        let mut pairs: Vec<(&'a Block, &'a Block)> = Vec::new();
        for (n, e) in en.blocks.iter().enumerate() {
            let (core, disabled) = core_en(&e.header, path);
            let hit = if path.is_empty() {
                // The sections, by their order.
                (en.blocks.len() == lo.blocks.len()).then(|| &lo.blocks[n])
            } else {
                self.by_table(core, disabled, &free)
            };
            match hit {
                Some(l) => {
                    free.retain(|f| !std::ptr::eq(*f, l));
                    pairs.push((e, l));
                }
                None => pending.push(e),
            }
        }
        if pending.len() == 1 && free.len() == 1 {
            pairs.push((pending[0], free[0]));
        } else if !pending.is_empty() {
            self.left
                .entry(path.to_string())
                .or_default()
                .push((i, pending, free));
        }
        self.descend(i, path, pairs);
    }

    fn descend(&mut self, i: usize, path: &str, pairs: Vec<(&'a Block, &'a Block)>) {
        for (e, l) in pairs {
            let (core, disabled) = core_en(&e.header, path);
            let lcore = self.lo_core(&l.header, disabled);
            let p = if path.is_empty() {
                core.to_string()
            } else {
                format!("{path}/{core}")
            };
            self.note_header(&p, lcore);
            self.walk(i, &p, e, l);
        }
    }

    /// Pairs the blocks no copy could pair on its own (a mode the element
    /// tables do not name) by the copies they are in: an English block and
    /// a translated one are paired when, wherever either is present, both
    /// are, both left unpaired, and no other block of either side is in
    /// exactly those copies. As with entries, each pair is direct.
    fn by_presence(&mut self) {
        let left = std::mem::take(&mut self.left);
        for (path, mut rows) in left {
            // First by a name another copy already showed the block has.
            for (i, pending, free) in &mut rows {
                let mut found = Vec::new();
                pending.retain(|e| {
                    let (core, disabled) = core_en(&e.header, &path);
                    let p = format!("{path}/{core}");
                    let hit = (!disabled)
                        .then(|| self.out.headers.get(&p))
                        .flatten()
                        .and_then(|h| {
                            let f: Vec<_> = free.iter().filter(|b| &b.header == h).collect();
                            (f.len() == 1).then(|| *f[0])
                        });
                    match hit {
                        Some(l) => {
                            found.push((*e, l));
                            false
                        }
                        None => true,
                    }
                });
                free.retain(|f| !found.iter().any(|(_, l)| std::ptr::eq(*l, *f)));
                self.descend(*i, &path, found);
            }
            // Header to the copies it is present in, and those it was left in.
            type Seen = BTreeMap<String, (BTreeSet<usize>, BTreeSet<usize>)>;
            let (mut en, mut lo): (Seen, Seen) = Default::default();
            for (i, slot) in self.blocks.get(&path).into_iter().flatten().enumerate() {
                if let Some((e, l)) = slot {
                    for b in &e.blocks {
                        en.entry(b.header.clone()).or_default().0.insert(i);
                    }
                    for b in &l.blocks {
                        lo.entry(b.header.clone()).or_default().0.insert(i);
                    }
                }
            }
            for (i, pending, free) in &rows {
                for b in pending {
                    en.entry(b.header.clone()).or_default().1.insert(*i);
                }
                for b in free {
                    lo.entry(b.header.clone()).or_default().1.insert(*i);
                }
            }
            // Only blocks left in every copy they are in, written once a copy.
            let once =
                |side: &[&Block], h: &str| side.iter().filter(|b| b.header == h).count() == 1;
            let usable = |seen: &Seen| -> Vec<(String, BTreeSet<usize>)> {
                seen.iter()
                    .filter(|(_, (at, left))| !left.is_empty() && at == left)
                    .map(|(h, (at, _))| (h.clone(), at.clone()))
                    .collect()
            };
            let (en_u, lo_u) = (usable(&en), usable(&lo));
            let mut paired = BTreeSet::new();
            for (h, at) in &en_u {
                if core_en(h, &path).1 {
                    continue;
                }
                let l: Vec<_> = lo_u.iter().filter(|(_, a)| a == at).collect();
                let e_same = en_u.iter().filter(|(_, a)| a == at).count();
                if l.len() != 1 || e_same != 1 {
                    continue;
                }
                let lh = &l[0].0;
                let ok = rows.iter().all(|(_, p, f)| {
                    (!p.iter().any(|b| &b.header == h) || once(p, h))
                        && (!f.iter().any(|b| &b.header == lh) || once(f, lh))
                });
                if !ok {
                    continue;
                }
                paired.insert(h.clone());
                for (i, p, f) in &rows {
                    let e = p.iter().find(|b| &b.header == h);
                    let l = f.iter().find(|b| &b.header == lh);
                    if let (Some(e), Some(l)) = (e, l) {
                        self.descend(*i, &path, vec![(*e, *l)]);
                    }
                }
            }
            for (_, pending, _) in &rows {
                for e in pending {
                    if !paired.contains(&e.header) {
                        self.out
                            .problems
                            .push(format!("{path}: no block for `{}`", e.header));
                    }
                }
            }
        }
    }

    /// The block in `free` that the language's table names `core`.
    fn by_table(&mut self, core: &str, disabled: bool, free: &[&'a Block]) -> Option<&'a Block> {
        let want: Vec<&String> = self
            .known
            .iter()
            .filter(|(e, _)| e.eq_ignore_ascii_case(core))
            .map(|(_, l)| l)
            .collect();
        if want.is_empty() {
            return None;
        }
        let hits: Vec<&'a Block> = free
            .iter()
            .copied()
            .filter(|b| {
                let h = b.header.as_str();
                want.iter().any(|w| {
                    if disabled {
                        h.len() > w.len()
                            && h.to_lowercase().ends_with(&w.to_lowercase())
                            && h[..h.len() - w.len()].ends_with(' ')
                    } else {
                        h.eq_ignore_ascii_case(w) || h.to_lowercase() == w.to_lowercase()
                    }
                })
            })
            .collect();
        if hits.len() != 1 {
            return None;
        }
        if disabled {
            let h = &hits[0].header;
            let w = want
                .iter()
                .find(|w| h.to_lowercase().ends_with(&w.to_lowercase()))?;
            let word = h[..h.len() - w.len()].trim_end().to_string();
            match &self.out.disabled {
                Some(d) if *d != word => self
                    .out
                    .problems
                    .push(format!("`disabled` written both `{d}` and `{word}`")),
                _ => self.out.disabled = Some(word),
            }
        }
        Some(hits[0])
    }

    fn lo_core<'h>(&self, h: &'h str, disabled: bool) -> &'h str {
        match (&self.out.disabled, disabled) {
            (Some(d), true) => h.strip_prefix(d.as_str()).map(str::trim_start).unwrap_or(h),
            _ => h,
        }
    }

    fn note_header(&mut self, path: &str, lo: &str) {
        match self.out.headers.get(path) {
            Some(h) if h != lo => self
                .out
                .problems
                .push(format!("{path}: header written `{h}` and `{lo}`")),
            _ => {
                self.out.headers.insert(path.to_string(), lo.to_string());
            }
        }
    }

    /// Matches the entries of every block, over all copies.
    fn entries(&mut self) {
        let blocks = std::mem::take(&mut self.blocks);
        for (path, copies) in &blocks {
            if is_list(path) {
                self.lists(path, copies);
            } else {
                self.pairs(path, copies);
            }
        }
    }

    fn pairs(&mut self, path: &str, copies: &[Option<(&Block, &Block)>]) {
        type Seen = BTreeMap<String, Vec<Option<String>>>;
        let n = copies.len();
        // Every pair below assumes the two copies of a preset list the same
        // entries; a block where a copy breaks that is not matched at all.
        let count = |b: &Block| {
            b.entries
                .iter()
                .filter(|e| matches!(e, Entry::Pair(..)))
                .count()
        };
        let uneven: Vec<String> = copies
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.map(|(e, l)| (i, count(e), count(l))))
            .filter(|(_, e, l)| e != l)
            .map(|(i, e, l)| format!("copy {} has {e} English and {l} translated", i + 1))
            .collect();
        if !uneven.is_empty() {
            self.out.problems.push(format!(
                "{path}: not matched, the copies list different entries ({})",
                uneven.join("; ")
            ));
            return;
        }
        // A name written twice in one block names two settings (it-IT
        // `Propulsori` is both of Pharah's jets): it cannot be read back as
        // either, so it is set aside, and so is whatever it would pair with.
        let collect = |side: usize| -> (Seen, BTreeSet<String>) {
            let mut m: Seen = BTreeMap::new();
            let mut twice = BTreeSet::new();
            for (i, c) in copies.iter().enumerate() {
                let Some(c) = c else { continue };
                let b = if side == 0 { c.0 } else { c.1 };
                for e in &b.entries {
                    if let Entry::Pair(k, v) = e {
                        let slot = &mut m.entry(k.clone()).or_insert_with(|| vec![None; n])[i];
                        if slot.is_some() {
                            twice.insert(k.clone());
                        }
                        *slot = Some(v.clone());
                    }
                }
            }
            for k in &twice {
                m.remove(k);
            }
            (m, twice)
        };
        let (mut en, en_twice) = collect(0);
        let (mut lo, lo_twice) = collect(1);
        for (k, side) in en_twice
            .iter()
            .map(|k| (k, ""))
            .chain(lo_twice.iter().map(|k| (k, " (translated)")))
        {
            self.out
                .problems
                .push(format!("{path}: `{k}`{side} names more than one setting"));
        }
        let fit = |a: &[Option<String>], b: &[Option<String>]| {
            (0..n).all(|i| match (&a[i], &b[i]) {
                (None, None) => true,
                (Some(x), Some(y)) => fits(x, y),
                _ => false,
            }) && (0..n).any(|i| a[i].is_some())
        };
        // A pair is made only when each fits the other and nothing else in
        // its block. Taking such a pair out leaves every other entry's
        // candidates as they were, so one pass finds them all: nothing is
        // proved by elimination.
        let found: Vec<(String, String)> = en
            .iter()
            .filter_map(|(ek, ev)| {
                let mut c = lo.iter().filter(|(_, lv)| fit(ev, lv));
                let (lk, lv) = c.next()?;
                if c.next().is_some() || en.values().filter(|v| fit(v, lv)).count() != 1 {
                    return None;
                }
                Some((ek.clone(), lk.clone()))
            })
            .collect();
        for (ek, lk) in found {
            let ev = en.remove(&ek).unwrap_or_default();
            let lv = lo.remove(&lk).unwrap_or_default();
            for (a, b) in ev.iter().zip(&lv) {
                if let (Some(a), Some(b)) = (a, b) {
                    self.note_value(path, &ek, a, b);
                }
            }
            self.out.keys.insert((path.to_string(), ek), lk);
        }
        for k in en.keys() {
            self.out.problems.push(format!("{path}: `{k}` not matched"));
        }
        for k in lo.keys() {
            self.out
                .problems
                .push(format!("{path}: `{k}` (translated) not matched"));
        }
    }

    fn note_value(&mut self, path: &str, key: &str, en: &str, lo: &str) {
        match kind(en) {
            Kind::Word => {
                let k = (path.to_string(), key.to_string(), en.to_string());
                match self.out.values.get(&k) {
                    Some(v) if v != lo => self
                        .out
                        .problems
                        .push(format!("{path}: `{key}: {en}` written `{v}` and `{lo}`")),
                    _ => {
                        self.out.values.insert(k, lo.to_string());
                    }
                }
            }
            Kind::Num if number(lo).is_some_and(|(_, f)| f.is_some()) => {
                let form = number(lo).and_then(|(_, f)| f).unwrap_or_default();
                match &self.out.percent {
                    Some(f) if *f != form => self.out.problems.push(format!(
                        "{path}: `{key}` percent written `{f}` and `{form}`"
                    )),
                    _ => self.out.percent = Some(form),
                }
                self.note_decimal(path, key, en, lo);
            }
            Kind::Num => self.note_decimal(path, key, en, lo),
            _ => {}
        }
    }

    /// Whether the copy kept the point of an English decimal (plain or
    /// percentage).
    fn note_decimal(&mut self, path: &str, key: &str, en: &str, lo: &str) {
        if !en.contains('.') {
            return;
        }
        self.out
            .decimal_keys
            .insert((path.to_string(), key.to_string()));
        let kept = lo.contains('.');
        match self.out.decimal_point {
            Some(d) if d != kept => self.out.problems.push(format!(
                "{path}: `{key}` decimal point both kept and dropped"
            )),
            _ => self.out.decimal_point = Some(kept),
        }
    }

    /// The bare names of a block (hero and map lists), by the tables.
    fn lists(&mut self, path: &str, copies: &[Option<(&Block, &Block)>]) {
        for (e, l) in copies.iter().flatten() {
            let names = |b: &Block| -> Vec<String> {
                b.entries
                    .iter()
                    .map(|x| match x {
                        Entry::Name(n) => n.clone(),
                        Entry::Pair(k, v) => format!("{k}: {v}"),
                    })
                    .collect()
            };
            let (en, mut lo) = (names(e), names(l));
            let mut left = Vec::new();
            for full in en {
                // Whole (`Soldier: 76`), or a map without its number.
                let mut hit = None;
                for n in [full.as_str(), name_core(&full)] {
                    let want = self
                        .known
                        .iter()
                        .chain(&self.maps)
                        .find(|(a, _)| a.eq_ignore_ascii_case(n))
                        .map(|(_, b)| b.clone());
                    let at = want.as_ref().and_then(|w| {
                        lo.iter().position(|x| {
                            x.eq_ignore_ascii_case(w) || name_core(x).eq_ignore_ascii_case(w)
                        })
                    });
                    if let (Some(p), Some(w)) = (at, want) {
                        hit = Some((p, n.to_string(), w));
                        break;
                    }
                }
                match hit {
                    Some((p, n, w)) => {
                        lo.remove(p);
                        self.out.names.insert(n, w);
                    }
                    None => left.push(full),
                }
            }
            if left.len() == 1 && lo.len() == 1 {
                let (e, l) = (left.remove(0), lo.remove(0));
                // A map's number is the same in both: keep the names alone.
                let (ec, lc) = (name_core(&e), name_core(&l));
                if ec != e && e[ec.len()..] == l[lc.len()..] {
                    self.out.names.insert(ec.to_string(), lc.to_string());
                } else {
                    self.out.names.insert(e, l);
                }
            }
            for n in left {
                self.out
                    .problems
                    .push(format!("{path}: list name `{n}` not matched"));
            }
        }
    }
}

impl Settings {
    /// The names found, as a settings table.
    pub fn table(&self) -> SettingsTable {
        SettingsTable::new(
            self.headers.clone(),
            self.keys.clone(),
            self.values.clone(),
            self.names.clone(),
            self.decimal_keys.clone(),
            self.disabled.clone(),
            self.decimal_point,
            self.percent.clone(),
        )
    }
}

/// Aligns pairs of copies (`(English, language)`, each a Copy Settings
/// text of the same preset) for `lang`.
pub fn align(lang: &Lang, copies: &[(&str, &str)]) -> Settings {
    let mut out = Settings::default();
    let trees: Vec<(Block, Block)> = copies
        .iter()
        .enumerate()
        .filter_map(|(i, (e, l))| match (parse(e), parse(l)) {
            (Some(e), Some(l)) => Some((e, l)),
            _ => {
                out.problems
                    .push(format!("copy {}: no settings block", i + 1));
                None
            }
        })
        .collect();
    let mut known = table_names(lang);
    let c = catalog();
    let mut maps = Vec::new();
    if let Some(e) = c.enum_by_name("Map") {
        for (i, v) in c.enums[e.0 as usize].variants.iter().enumerate() {
            if lang.not_yet_named(e, i as u16).is_some() {
                continue;
            }
            maps.push((v.wname.to_string(), lang.variant(e, i as u16).to_string()));
        }
    }
    known.sort();
    let mut a = Aligner {
        known,
        maps,
        out: &mut out,
        blocks: BTreeMap::new(),
        left: BTreeMap::new(),
        copies: trees.len(),
    };
    for (i, (e, l)) in trees.iter().enumerate() {
        a.walk(i, "", e, l);
    }
    // A pair found by presence may hold blocks of its own left unpaired.
    while !a.left.is_empty() {
        a.by_presence();
    }
    a.entries();
    let mut seen = BTreeSet::new();
    out.problems.retain(|p| seen.insert(p.clone()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy of `entries` (block, key, value) with the blocks of a
    /// language that writes `T-<key>` and `T-<value>` and sorts each
    /// block's entries by the translated key, backwards.
    fn copy(entries: &[(&str, &str, &str)], translate: bool) -> String {
        let mut blocks: BTreeMap<&str, Vec<(String, String)>> = BTreeMap::new();
        for (b, k, v) in entries {
            let (k, v) = if translate && !v.starts_with(|c: char| c.is_ascii_digit()) {
                (format!("T-{k}"), format!("T-{v}"))
            } else if translate {
                (format!("T-{k}"), v.to_string())
            } else {
                (k.to_string(), v.to_string())
            };
            blocks.entry(b).or_default().push((k, v));
        }
        let mut s = String::from("settings\n{\n");
        for (b, mut es) in blocks {
            es.sort();
            if translate {
                es.reverse();
            }
            s.push_str(&format!("\t{b}\n\t{{\n"));
            for (k, v) in es {
                s.push_str(&format!("\t\t{k}: {v}\n"));
            }
            s.push_str("\t}\n");
        }
        s.push_str("}\n");
        s
    }

    const ENTRIES: &[(&str, &str, &str)] = &[
        ("lobby", "Max Team 1 Players", "6"),
        ("lobby", "Max Team 2 Players", "6"),
        ("lobby", "Pause Game On Player Disconnect", "Yes"),
        ("lobby", "Swap Teams After Match", "No"),
        ("lobby", "Allow Players Who Are In Queue", "Yes"),
        ("lobby", "Max Spectators", "3"),
    ];

    #[test]
    fn one_copy_matches_only_what_it_proves() {
        let en = copy(ENTRIES, false);
        let lo = copy(ENTRIES, true);
        let s = align(&Lang::english(), &[(&en, &lo)]);
        // `Max Spectators` alone has a 3; the two `6` and the three words
        // could each be any of the others.
        let keys: Vec<_> = s
            .keys
            .iter()
            .map(|((_, e), l)| (e.as_str(), l.as_str()))
            .collect();
        assert_eq!(keys, vec![("Max Spectators", "T-Max Spectators")]);
        assert!(s.problems.iter().any(|p| p.contains("Max Team 1 Players")));
    }

    #[test]
    fn presets_that_leave_entries_out_tell_them_apart() {
        // Entry k (from 1) in preset i when bit i of k is set.
        let presets: Vec<Vec<(&str, &str, &str)>> = (0..3)
            .map(|i| {
                ENTRIES
                    .iter()
                    .enumerate()
                    .filter(|(k, _)| ((k + 1) >> i) & 1 == 1)
                    .map(|(_, e)| *e)
                    .collect()
            })
            .collect();
        let texts: Vec<(String, String)> = presets
            .iter()
            .map(|p| (copy(p, false), copy(p, true)))
            .collect();
        let pairs: Vec<(&str, &str)> = texts
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let s = align(&Lang::english(), &pairs);
        assert!(s.problems.is_empty(), "{:?}", s.problems);
        assert_eq!(s.keys.len(), ENTRIES.len());
        for ((_, e), l) in &s.keys {
            assert_eq!(l, &format!("T-{e}"));
        }
        assert_eq!(
            s.values
                .get(&("lobby".into(), "Swap Teams After Match".into(), "No".into())),
            Some(&"T-No".to_string())
        );
    }

    #[test]
    fn a_name_given_to_two_settings_is_left_out() {
        // As it-IT names both of Pharah's jets `Propulsori`: the copies
        // prove what each is written as, but a copy cannot be read back.
        let presets: Vec<Vec<(&str, &str, &str)>> = (0..3)
            .map(|i| {
                ENTRIES
                    .iter()
                    .enumerate()
                    .filter(|(k, _)| ((k + 1) >> i) & 1 == 1)
                    .map(|(_, e)| *e)
                    .collect()
            })
            .collect();
        // Entry 4 is in preset 2; entry 5 in presets 0 and 2. Merged, the
        // shared name would look like entry 5 alone.
        let shared = |t: String| {
            t.replace("T-Swap Teams After Match", "T-Team Rules")
                .replace("T-Allow Players Who Are In Queue", "T-Team Rules")
        };
        let texts: Vec<(String, String)> = presets
            .iter()
            .map(|p| (copy(p, false), shared(copy(p, true))))
            .collect();
        let pairs: Vec<(&str, &str)> = texts
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let s = align(&Lang::english(), &pairs);
        assert!(s.keys.values().all(|l| l != "T-Team Rules"), "{:?}", s.keys);
        assert_eq!(s.keys.len(), ENTRIES.len() - 2, "{:?}", s.keys);
        assert!(
            s.problems
                .iter()
                .any(|p| p.contains("`T-Team Rules` (translated) names more than one setting"))
        );
        for k in ["Swap Teams After Match", "Allow Players Who Are In Queue"] {
            assert!(
                s.problems
                    .iter()
                    .any(|p| p.contains(&format!("`{k}` not matched")))
            );
        }
    }

    /// The presence presets of `ENTRIES`, English and translated, with
    /// `edit` applied to each translated copy.
    fn presence_copies(edit: impl Fn(usize, String) -> String) -> Vec<(String, String)> {
        (0..3)
            .map(|i| {
                let p: Vec<_> = ENTRIES
                    .iter()
                    .enumerate()
                    .filter(|(k, _)| ((k + 1) >> i) & 1 == 1)
                    .map(|(_, e)| *e)
                    .collect();
                (copy(&p, false), edit(i, copy(&p, true)))
            })
            .collect()
    }

    fn align_texts(texts: &[(String, String)]) -> Settings {
        let pairs: Vec<(&str, &str)> = texts
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        align(&Lang::english(), &pairs)
    }

    #[test]
    fn a_name_shared_by_settings_never_in_one_copy_pairs_with_nothing() {
        // Entries 1 and 2 are never in the same preset; merged, the shared
        // name is present in presets 0 and 1 like entry 3, whose own name
        // still fits it, so neither pairs with entry 3.
        let texts = presence_copies(|_, t| {
            t.replace("T-Max Team 1 Players", "T-Max Players")
                .replace("T-Max Team 2 Players", "T-Max Players")
        });
        let s = align_texts(&texts);
        assert!(
            s.keys.values().all(|l| l != "T-Max Players"),
            "{:?}",
            s.keys
        );
        assert_eq!(s.keys.len(), ENTRIES.len() - 2, "{:?}", s.keys);
    }

    #[test]
    fn a_block_whose_copies_list_different_entries_is_not_matched() {
        // A translated copy missing a line breaks the assumption every pair
        // rests on.
        let texts = presence_copies(|i, t| {
            if i == 1 {
                t.replace("\t\tT-Max Team 2 Players: 6\n", "")
            } else {
                t
            }
        });
        let s = align_texts(&texts);
        assert!(s.keys.is_empty(), "{:?}", s.keys);
        assert!(
            s.problems
                .iter()
                .any(|p| p.contains("copy 2 has 3 English and 2 translated")),
            "{:?}",
            s.problems
        );
    }

    #[test]
    fn a_line_is_split_at_its_last_colon_unless_its_value_is_a_string() {
        assert_eq!(
            split("Configuration: Artillery: Disabled"),
            Some(("Configuration: Artillery", "Disabled"))
        );
        assert_eq!(
            split("Description: \"a: b\""),
            Some(("Description", "\"a: b\""))
        );
        assert_eq!(
            entry("Soaring Slice Distance:"),
            Entry::Pair("Soaring Slice Distance".into(), String::new())
        );
        assert_eq!(number("222\u{a0}%"), Some(("222", Some("n\u{a0}%".into()))));
        assert_eq!(number("%222"), Some(("222", Some("%n".into()))));
        assert!(fits("6.8", "68") && !fits("6.8", "69") && !fits("6", "6%"));
    }

    #[test]
    fn blocks_the_tables_do_not_name_pair_by_the_copies_they_are_in() {
        // Two modes no element table names, as `OR MODES` wrote them: `Zed`
        // in both copies, `Yon` in the second only.
        let mk = |modes: &[&str]| {
            let body: String = modes
                .iter()
                .map(|m| {
                    format!(
                        "		{m}
"
                    )
                })
                .collect();
            format!(
                "settings
{{
	modes
	{{
{body}	}}
}}
"
            )
        };
        let (e1, l1) = (mk(&["Zed"]), mk(&["T-Zed"]));
        let (e2, l2) = (mk(&["Yon", "Zed"]), mk(&["T-Zed", "T-Yon"]));
        let s = align(&Lang::english(), &[(&e1, &l1), (&e2, &l2)]);
        assert!(s.problems.is_empty(), "{:?}", s.problems);
        assert_eq!(
            s.headers.get("modes/Zed").map(String::as_str),
            Some("T-Zed")
        );
        assert_eq!(
            s.headers.get("modes/Yon").map(String::as_str),
            Some("T-Yon")
        );
        // The second copy alone cannot tell them apart.
        let s = align(&Lang::english(), &[(&e2, &l2)]);
        assert!(!s.headers.contains_key("modes/Zed") && !s.headers.contains_key("modes/Yon"));
        assert_eq!(s.problems.len(), 2, "{:?}", s.problems);
    }

    #[test]
    fn a_bare_mode_is_an_empty_block() {
        // How the game copies modes with no settings (2026-12-09).
        let en = "settings
{
	modes
	{
		Assault

		Skirmish
		{
			Kill Cam: Off
		}
	}
}
";
        let b = parse(en).unwrap();
        let modes = &b.blocks[0];
        assert!(modes.entries.is_empty(), "{:?}", modes.entries);
        let heads: Vec<_> = modes.blocks.iter().map(|b| b.header.as_str()).collect();
        assert_eq!(heads, ["Skirmish", "Assault"]);
        assert!(modes.blocks[1].entries.is_empty() && modes.blocks[1].blocks.is_empty());
        // A list deeper down keeps its names.
        let l = "settings
{
	modes
	{
		Skirmish
		{
			enabled maps
			{
				Ayutthaya 0
			}
		}
	}
}
";
        let maps = &parse(l).unwrap().blocks[0].blocks[0].blocks[0];
        assert_eq!(maps.entries, [Entry::Name("Ayutthaya 0".into())]);
        // Aligned in de-DE by the element table's mode names alone.
        let de = Lang::builtin("de-DE").unwrap();
        let lo = en
            .replace("settings", "einstellungen")
            .replace("modes", "modi")
            .replace("Assault", "Angriff")
            .replace("Skirmish", "Übungsgefecht")
            .replace("Kill Cam: Off", "Killcam: Aus");
        let s = align(&de, &[(en, &lo)]);
        assert_eq!(
            s.headers.get("modes/Assault").map(String::as_str),
            Some("Angriff")
        );
    }
}
