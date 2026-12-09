//! What one text language calls each setting, and the translation of a
//! settings block between English and that language (Phase II C2/C3,
//! settings).
//!
//! A table is `settings_align`'s output (`catalog/locales/settings/`),
//! one tab-separated row per name:
//!
//! * `head  <path>  <text>`: the block at `path` (English headers joined
//!   by `/`, `disabled` left out: `modes/Assault`, `heroes/General/Ana`);
//! * `key  <path>  <English>  <text>`: a setting of that block;
//! * `value  <path>|<key>  <English>  <text>`: a word value of that
//!   setting;
//! * `name  -  <English>  <text>`: a hero or map of a list;
//! * `dec  <path>  <English key>`: a setting the copies gave a decimal;
//! * `word  -  disabled  <text>`: what precedes a disabled mode;
//! * `word  -  decimal_point  yes|no`: whether the language's copies keep
//!   a number's decimal point (`no`: the game wrote `6.8` as `68`).
//!
//! Unlike the element tables, a settings table holds only what the copies
//! showed (how `probe::settings` pairs them, including by elimination, is
//! described there), so a translation is all or nothing: a block with a
//! name the table lacks is not translated, and the caller says so (E0520
//! when writing, W0708 when reading). A word value is translated only for
//! the setting the copies showed it on. Hero and map lists are translated
//! only for the names the copies matched, which today are few.
//!
//! Percentages are written `n%` in every language, the only form the game
//! imports; where numbers are read back at all (the point is kept), the
//! copies' own form (`word - percent`) is read back too. A mode or hero
//! switch (a setting the copies showed `Enabled`, `Disabled`, `Yes`, `No`,
//! `On` or `Off`; the game imports it only as `On` or `Off`) written `On`
//! or `Off` is given the language's word for it (the one text every
//! setting the copies showed with that word has) only in the languages of
//! [`SWITCH_IMPORTED`], where a paste with that word imported; elsewhere
//! it is refused both ways, even where the copies showed that setting
//! `On` or `Off` (a copy shows what the game writes, not what it imports).
//!
//! Numbers: where a language's copies drop the decimal point (`6.8`
//! copied as `68`), or are not known to keep it, a decimal is not written
//! and no number is read back, since any of them may have lost its point.
//!
//! Names and block headers match without regard to case, and read-back
//! writes the table's English spelling, so a key's case may change. Text
//! is compared as given, with no Unicode normalisation: a differently
//! composed name is refused, not guessed.

use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsTable {
    headers: BTreeMap<String, String>,
    keys: BTreeMap<(String, String), String>,
    values: BTreeMap<(String, String, String), String>,
    names: BTreeMap<String, String>,
    decimal_keys: BTreeSet<(String, String)>,
    disabled: Option<String>,
    decimal_point: Option<bool>,
    percent: Option<String>,
    /// The language's code, for a built-in table.
    code: Option<&'static str>,
    /// Whether a paste with a switch in the language's `On`/`Off` word is
    /// known to import (built-in tables of [`SWITCH_IMPORTED`]).
    switch_imported: bool,
}

/// The languages in which a settings paste with mode switches in the
/// language's `On`/`Off` word imported: fr-FR, it-IT, ko-KR, pl-PL and
/// ru-RU in the second presets sitting (2026-12-09; there the copies write
/// `Disabled` and `Off` alike, and fr-FR imported through the switches,
/// refused later at a percentage written as its copies write it), and the
/// other nine in import check C of the sitting of 2026-12-09 (row 2m,
/// `verify/locale/settings-import/c-<language>.ow`, each imported with no
/// message). A language not listed here would not write a switch (E0520).
pub const SWITCH_IMPORTED: [&str; 14] = [
    "de-DE", "es-ES", "es-MX", "fr-FR", "it-IT", "ja-JP", "ko-KR", "pl-PL", "pt-BR", "ru-RU",
    "th-TH", "tr-TR", "zh-CN", "zh-TW",
];

const DISABLED_EN: &str = "disabled";

/// The blocks that list a mode's maps.
const MAP_LISTS: [&str; 2] = ["enabled maps", "disabled maps"];

/// A mode setting whose `Enabled` and `Disabled` are choices of a list
/// (with `Determined By Mode`), not a switch: written as copied.
const NOT_SWITCH: &str = "Spawn Health Packs";

/// The cut after the last character.
const END: char = '\0';

fn fold(s: &str) -> String {
    s.to_lowercase()
}

/// A list name and the number the game writes after a map (` 9727...`).
fn split_number(n: &str) -> (&str, &str) {
    match n.rfind(' ') {
        Some(i) if i + 1 < n.len() && n[i + 1..].chars().all(|c| c.is_ascii_digit()) => {
            (&n[..i], &n[i..])
        }
        _ => (n, ""),
    }
}

/// A number and whether it is a percentage, in English (`n%`) or in the
/// form `form` (`n\u{a0}%`, `%n`).
fn number<'a>(v: &'a str, form: Option<&str>) -> Option<(&'a str, bool)> {
    let copied = form
        .and_then(|f| f.split_once('n'))
        .filter(|(pre, post)| !pre.is_empty() || !post.is_empty())
        .and_then(|(pre, post)| v.strip_prefix(pre).and_then(|x| x.strip_suffix(post)));
    let (n, pct) = match copied.or_else(|| v.strip_suffix('%')) {
        Some(n) => (n, true),
        None => (v, false),
    };
    let d = n.strip_prefix('-').unwrap_or(n);
    let (whole, frac) = d.split_once('.').unwrap_or((d, "0"));
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    (digits(whole) && digits(frac)).then_some((n, pct))
}

impl SettingsTable {
    /// Reads a table; every malformed or repeated row is reported.
    pub fn from_table(text: &str) -> Result<SettingsTable, Vec<String>> {
        let mut t = SettingsTable::default();
        let mut problems = Vec::new();
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        for (n, line) in text.lines().enumerate() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            let dup = match f.as_slice() {
                ["head", p, x] => t.headers.insert(p.to_string(), x.to_string()).is_some(),
                ["key", p, e, x] => t
                    .keys
                    .insert((p.to_string(), e.to_string()), x.to_string())
                    .is_some(),
                ["value", pk, e, x] => match pk.split_once('|') {
                    Some((p, k)) => t
                        .values
                        .insert((p.to_string(), k.to_string(), e.to_string()), x.to_string())
                        .is_some(),
                    None => {
                        problems.push(format!("line {}: a value row needs `path|key`", n + 1));
                        false
                    }
                },
                ["name", "-", e, x] => t.names.insert(e.to_string(), x.to_string()).is_some(),
                ["dec", p, e] => !t.decimal_keys.insert((p.to_string(), e.to_string())),
                ["word", "-", "disabled", x] => t.disabled.replace(x.to_string()).is_some(),
                ["word", "-", "decimal_point", x @ ("yes" | "no")] => {
                    t.decimal_point.replace(*x == "yes").is_some()
                }
                ["word", "-", "percent", x] if x.matches('n').count() == 1 => {
                    t.percent.replace(x.to_string()).is_some()
                }
                _ => {
                    problems.push(format!("line {}: not a settings row", n + 1));
                    false
                }
            };
            if dup {
                problems.push(format!("line {}: given twice", n + 1));
            }
            if f.iter().any(|x| x.is_empty()) {
                problems.push(format!("line {}: an empty field", n + 1));
            }
        }
        if problems.is_empty() {
            Ok(t)
        } else {
            Err(problems)
        }
    }

    /// How many settings (keys) the table names.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Whether the table names no setting.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// The language's text for a word value of `path`/`key`, only as the
    /// copies showed it for that setting: one setting's word is not taken
    /// as another's.
    fn value_to(&self, path: &str, key: &str, en: &str) -> Option<String> {
        self.values
            .get(&(path.into(), key.into(), en.into()))
            .cloned()
    }

    /// Whether `path`/`key` is a mode or hero switch: a setting of a mode or
    /// hero block the copies showed `Enabled`, `Disabled`, `Yes`, `No`, `On`
    /// or `Off` (`Spawn Health Packs`, a list of choices, aside). The game
    /// imports such a setting only as `On` or `Off`, whatever its copy
    /// writes.
    fn is_switch(&self, path: &str, key: &str) -> bool {
        (path.starts_with("modes/") || path.starts_with("heroes/"))
            && !key.eq_ignore_ascii_case(NOT_SWITCH)
            && self.values.keys().any(|(p, k, e)| {
                p == path
                    && k == key
                    && ["Enabled", "Disabled", "Yes", "No", "On", "Off"].contains(&e.as_str())
            })
    }

    /// The language's `On` or `Off`: the one text every setting the copies
    /// showed with that word writes it as, else none.
    fn on_off(&self, en: &str) -> Option<&String> {
        let mut words = self
            .values
            .iter()
            .filter(|((_, _, e), _)| e == en)
            .map(|(_, x)| x);
        let first = words.next()?;
        words.all(|w| w == first).then_some(first)
    }

    /// Whether `en` is `On` or `Off` of a switch in a language where no
    /// paste with its `On`/`Off` word has imported: then the word is
    /// neither written nor read back, even for a setting the copies showed
    /// `On` or `Off` (a copy shows what the game writes, not what it
    /// imports).
    fn unproven(&self, path: &str, key: &str, en: &str) -> bool {
        !self.switch_imported
            && ["On", "Off"].iter().any(|w| w.eq_ignore_ascii_case(en))
            && self.is_switch(path, key)
    }

    /// `On` or `Off` of a switch the copies did not show with it.
    fn switch_to(&self, path: &str, key: &str, en: &str) -> Option<String> {
        if !self.switch_imported {
            return None;
        }
        let en = ["On", "Off"]
            .into_iter()
            .find(|w| w.eq_ignore_ascii_case(en))?;
        if !self.is_switch(path, key) {
            return None;
        }
        self.on_off(en).cloned()
    }

    /// The English `On` or `Off` of a switch's text, when it is one of them.
    fn switch_from(&self, path: &str, key: &str, lo: &str) -> Option<String> {
        if !self.switch_imported || !self.is_switch(path, key) {
            return None;
        }
        let en: Vec<&str> = ["On", "Off"]
            .into_iter()
            .filter(|w| self.on_off(w).is_some_and(|x| fold(x) == fold(lo)))
            .collect();
        (en.len() == 1).then(|| en[0].to_string())
    }

    /// The English of a word value of `path`/`key`, when exactly one of
    /// the setting's observed words has that text.
    fn value_from(&self, path: &str, key: &str, lo: &str) -> Option<String> {
        let scoped: Vec<&String> = self
            .values
            .iter()
            .filter(|((p, k, _), v)| p == path && k == key && fold(v) == fold(lo))
            .map(|((_, _, e), _)| e)
            .collect();
        (scoped.len() == 1).then(|| scoped[0].clone())
    }

    /// The settings block `raw` (from `{` to `}`, English) in the
    /// language, or what the table cannot write.
    pub fn to_language(&self, raw: &str) -> Result<String, Vec<String>> {
        self.translate(raw, true)
    }

    /// The settings block `raw` (in the language) in English, or what the
    /// table cannot read.
    pub fn to_english(&self, raw: &str) -> Result<String, Vec<String>> {
        self.translate(raw, false)
    }

    fn translate(&self, raw: &str, out: bool) -> Result<String, Vec<String>> {
        // The text is cut at `{`, `}` and line ends (outside strings); a
        // run of text followed by `{` is a block header, any other a line.
        let mut path: Vec<String> = Vec::new();
        // Blocks opened: whether each pushed onto `path`.
        let mut opened: Vec<bool> = Vec::new();
        let mut pending: Option<String> = None;
        let mut res = String::new();
        let mut problems = Vec::new();
        let mut start = 0;
        let (mut in_str, mut esc) = (false, false);
        let cuts: Vec<(usize, char)> = raw
            .char_indices()
            .filter(|&(_, c)| {
                if in_str {
                    match (esc, c) {
                        (true, _) => esc = false,
                        (false, '\\') => esc = true,
                        (false, '"') => in_str = false,
                        _ => {}
                    }
                    return false;
                }
                if c == '"' {
                    in_str = true;
                }
                matches!(c, '{' | '}' | '\n')
            })
            .chain(std::iter::once((raw.len(), END)))
            .collect();
        for (n, &(at, c)) in cuts.iter().enumerate() {
            let run = &raw[start..at];
            let t = run.trim();
            if !t.is_empty() {
                let lead = &run[..run.len() - run.trim_start().len()];
                let trail = &run[run.trim_end().len()..];
                // A header: the next cut that is not a line end is `{`,
                // with only blank space between.
                let header = cuts[n..]
                    .iter()
                    .scan(at, |from, &(to, c2)| {
                        let gap = raw[*from..to].trim().is_empty();
                        *from = to + c2.len_utf8();
                        Some((gap, c2))
                    })
                    .take_while(|(gap, _)| *gap)
                    .find(|(_, c2)| *c2 != '\n')
                    .is_some_and(|(_, c2)| c2 == '{');
                let here = path.join("/");
                let text = if header {
                    match self.header(&here, t, out) {
                        Ok((core, text)) => {
                            pending = Some(core);
                            text
                        }
                        Err(p) => {
                            problems.push(p);
                            pending = Some(t.to_string());
                            t.to_string()
                        }
                    }
                } else {
                    self.line(&here, t, out).unwrap_or_else(|p| {
                        problems.push(p);
                        t.to_string()
                    })
                };
                res.push_str(lead);
                res.push_str(&text);
                res.push_str(trail);
            } else {
                res.push_str(run);
            }
            match c {
                '{' => {
                    opened.push(pending.is_some());
                    if let Some(p) = pending.take() {
                        path.push(p);
                    }
                }
                '}' if opened.pop() == Some(true) => {
                    path.pop();
                }
                _ => {}
            }
            if c != END {
                res.push(c);
            }
            start = at + c.len_utf8().min(raw.len() - at);
        }
        if problems.is_empty() {
            Ok(res)
        } else {
            Err(problems)
        }
    }

    /// A mode's map list (`enabled maps` or `disabled maps`, as `list`)
    /// the copies did not show for that mode: the word the copies wrote for
    /// that list under every mode they did show it for, if they all wrote
    /// the same one (sitting 2026-12-09: each language writes one word per
    /// list, whatever the mode). The English name and the text.
    fn map_list(&self, parent: &str, list: &str) -> Option<(String, String)> {
        let mode = parent.strip_prefix("modes/")?;
        if mode.contains('/') || !MAP_LISTS.iter().any(|l| fold(l) == fold(list)) {
            return None;
        }
        let words: BTreeSet<&String> = self
            .headers
            .iter()
            .filter(|(p, _)| {
                p.strip_prefix("modes/")
                    .and_then(|r| r.split_once('/'))
                    .is_some_and(|(m, l)| !m.contains('/') && fold(l) == fold(list))
            })
            .map(|(_, x)| x)
            .collect();
        match words.len() {
            1 => {
                let en = MAP_LISTS.iter().find(|l| fold(l) == fold(list))?;
                Some((en.to_string(), words.into_iter().next()?.clone()))
            }
            _ => None,
        }
    }

    /// A block header at `parent`: its English path element and its text.
    fn header(&self, parent: &str, h: &str, out: bool) -> Result<(String, String), String> {
        let join = |c: &str| {
            if parent.is_empty() {
                c.to_string()
            } else {
                format!("{parent}/{c}")
            }
        };
        let not = || format!("settings: the block `{h}` is not in the table");
        if out {
            let (core, disabled) = match h.strip_prefix(DISABLED_EN) {
                Some(c) if c.starts_with(' ') && parent == "modes" => (c.trim_start(), true),
                _ => (h, false),
            };
            let (core, text) = self
                .headers
                .iter()
                .find(|(p, _)| fold(p) == fold(&join(core)))
                .map(|(p, x)| (p.rsplit('/').next().unwrap_or(p).to_string(), x.clone()))
                .or_else(|| self.map_list(parent, core))
                .ok_or_else(not)?;
            if disabled {
                let d = self.disabled.as_ref().ok_or_else(not)?;
                return Ok((core, format!("{d} {text}")));
            }
            return Ok((core, text));
        }
        let children = self.headers.iter().filter(|(p, _)| {
            let (par, _) = p.rsplit_once('/').unwrap_or(("", p));
            par == parent
        });
        let mut forms: Vec<(String, String)> = Vec::new();
        for (p, x) in children {
            let core = p.rsplit('/').next().unwrap_or(p).to_string();
            if fold(h) == fold(x) {
                forms.push((core.clone(), core.clone()));
            }
            if let Some(d) = self.disabled.as_ref().filter(|_| parent == "modes")
                && fold(h) == fold(&format!("{d} {x}"))
            {
                forms.push((core.clone(), format!("{DISABLED_EN} {core}")));
            }
        }
        if forms.is_empty()
            && let Some((core, text)) = MAP_LISTS
                .iter()
                .find_map(|l| self.map_list(parent, l))
                .filter(|(_, x)| fold(h) == fold(x))
        {
            forms.push((core.clone(), core));
            // The other list's word may be the same text: then it is ambiguous.
            if MAP_LISTS
                .iter()
                .filter_map(|l| self.map_list(parent, l))
                .filter(|(_, x)| fold(x) == fold(&text))
                .count()
                > 1
            {
                forms.push((String::new(), String::new()));
            }
        }
        match forms.len() {
            1 => Ok(forms.remove(0)),
            0 => Err(not()),
            _ => Err(format!(
                "settings: the block `{h}` names more than one block"
            )),
        }
    }

    /// A line that is not a block header, in block `path`.
    fn line(&self, path: &str, t: &str, out: bool) -> Result<String, String> {
        if t.starts_with('"') {
            return Ok(t.to_string());
        }
        let list = {
            let last = path.rsplit('/').next().unwrap_or(path);
            crate::probe::settings::LISTS
                .iter()
                .any(|l| l.eq_ignore_ascii_case(last))
        };
        let (k, v) = if list {
            ("", None)
        } else if let Some(k) = t.strip_suffix(':') {
            (k, None)
        } else if let Some((k, v)) = crate::probe::settings::split(t) {
            (k, Some(v))
        } else {
            (t, None)
        };
        if list || (v.is_none() && !t.ends_with(':')) {
            // A list name: whole (`Soldier: 76`), or a map and its number.
            let find = |n: &str| -> Option<String> {
                if out {
                    self.names
                        .iter()
                        .find(|(e, _)| fold(e) == fold(n))
                        .map(|(_, x)| x.clone())
                } else {
                    let en: Vec<&String> = self
                        .names
                        .iter()
                        .filter(|(_, x)| fold(x) == fold(n))
                        .map(|(e, _)| e)
                        .collect();
                    (en.len() == 1).then(|| en[0].clone())
                }
            };
            let (n, num) = split_number(t);
            let found = find(t).or_else(|| find(n).map(|x| format!("{x}{num}")));
            return found.ok_or_else(|| format!("settings: `{t}` ({path}) is not in the table"));
        };
        let not = || format!("settings: `{k}` ({path}) is not in the table");
        let (key_en, key_text) = if out {
            self.keys
                .iter()
                .find(|((p, e), _)| p == path && fold(e) == fold(k))
                .map(|((_, e), x)| (e.clone(), x.clone()))
                .ok_or_else(not)?
        } else {
            let en: Vec<&String> = self
                .keys
                .iter()
                .filter(|((p, _), x)| p == path && fold(x) == fold(k))
                .map(|((_, e), _)| e)
                .collect();
            match en.as_slice() {
                [e] => ((*e).clone(), (*e).clone()),
                [] => return Err(not()),
                _ => {
                    return Err(format!(
                        "settings: `{k}` ({path}) names more than one setting"
                    ));
                }
            }
        };
        let Some(v) = v else {
            return Ok(format!("{key_text}:"));
        };
        let value = if v.starts_with('"') {
            v.to_string()
        } else if let Some((num, pct)) = number(v, if out { None } else { self.percent.as_deref() })
        {
            // A percentage is written `n%` in every language: the game
            // imports only that (fr-FR `58\u{a0}%` and tr-TR `%58`, as
            // their copies write it, were refused; `58%` imported in all
            // 14). Read back, either form gives `n%`.
            let v = if pct {
                format!("{num}%")
            } else {
                num.to_string()
            };
            let v = v.as_str();
            match (out, self.decimal_point) {
                (_, Some(true)) => v.to_string(),
                (true, _) if v.contains('.') => {
                    return Err(format!(
                        "settings: `{k}: {v}` ({path}): the language's copies drop the decimal \
                         point (or are not known to keep it), so how it writes a decimal is \
                         not known"
                    ));
                }
                (true, _) => v.to_string(),
                // Any number may have lost its point (`15` for 1.5): no
                // setting is proven to take whole numbers only.
                (false, _) => {
                    return Err(format!(
                        "settings: `{k}: {v}` ({path}): the language's copies drop the decimal \
                         point (or are not known to keep it), so the number may have lost one \
                         and is not read back"
                    ));
                }
            }
        } else {
            let en_key = key_en.as_str();
            // The English value: given (out) or as the copies showed it (in).
            let (raw, en_value) = if out {
                (self.value_to(path, en_key, v), Some(v.to_string()))
            } else {
                let r = self.value_from(path, en_key, v);
                (r.clone(), r)
            };
            let blocked = en_value
                .as_deref()
                .is_some_and(|e| self.unproven(path, en_key, e));
            let found = if blocked {
                None
            } else if out {
                raw.or_else(|| self.switch_to(path, en_key, v))
            } else {
                raw.or_else(|| self.switch_from(path, en_key, v))
            };
            found.ok_or_else(|| {
                if blocked {
                    let lang = self.code.unwrap_or("this language");
                    format!(
                        "settings: `{k}: {v}` ({path}): the switch word is not proven to import in \
                         {lang} (a paste with it has not been imported)"
                    )
                } else {
                    format!("settings: `{k}: {v}` ({path}): the value is not in the table")
                }
            })?
        };
        Ok(format!("{key_text}: {value}"))
    }

    /// The table as rows, in a fixed order.
    pub fn to_table(&self, comment: &str) -> String {
        let mut s = String::new();
        for c in comment.lines() {
            s.push_str("# ");
            s.push_str(c);
            s.push('\n');
        }
        if let Some(d) = &self.disabled {
            s.push_str(&format!("word\t-\tdisabled\t{d}\n"));
        }
        if let Some(d) = self.decimal_point {
            s.push_str(&format!(
                "word\t-\tdecimal_point\t{}\n",
                if d { "yes" } else { "no" }
            ));
        }
        if let Some(p) = &self.percent {
            s.push_str(&format!("word\t-\tpercent\t{p}\n"));
        }
        for (p, x) in &self.headers {
            s.push_str(&format!("head\t{p}\t{x}\n"));
        }
        for ((p, e), x) in &self.keys {
            s.push_str(&format!("key\t{p}\t{e}\t{x}\n"));
        }
        for ((p, k, e), x) in &self.values {
            s.push_str(&format!("value\t{p}|{k}\t{e}\t{x}\n"));
        }
        for (p, e) in &self.decimal_keys {
            s.push_str(&format!("dec\t{p}\t{e}\n"));
        }
        for (e, x) in &self.names {
            s.push_str(&format!("name\t-\t{e}\t{x}\n"));
        }
        s
    }

    /// Builds a table from aligned names (the aligner's output, one field
    /// per kind of row).
    #[allow(clippy::too_many_arguments)] // one argument per kind of row; only the aligner calls it
    pub fn new(
        headers: BTreeMap<String, String>,
        keys: BTreeMap<(String, String), String>,
        values: BTreeMap<(String, String, String), String>,
        names: BTreeMap<String, String>,
        decimal_keys: BTreeSet<(String, String)>,
        disabled: Option<String>,
        decimal_point: Option<bool>,
        percent: Option<String>,
    ) -> SettingsTable {
        SettingsTable {
            headers,
            keys,
            values,
            names,
            decimal_keys,
            disabled,
            decimal_point,
            percent,
            code: None,
            switch_imported: false,
        }
    }
}

/// The built-in settings tables, by language code.
pub const SETTINGS_TABLES: [(&str, &str); 14] = [
    (
        "de-DE",
        include_str!("../../../catalog/locales/settings/de-DE.tsv"),
    ),
    (
        "es-ES",
        include_str!("../../../catalog/locales/settings/es-ES.tsv"),
    ),
    (
        "es-MX",
        include_str!("../../../catalog/locales/settings/es-MX.tsv"),
    ),
    (
        "fr-FR",
        include_str!("../../../catalog/locales/settings/fr-FR.tsv"),
    ),
    (
        "it-IT",
        include_str!("../../../catalog/locales/settings/it-IT.tsv"),
    ),
    (
        "ja-JP",
        include_str!("../../../catalog/locales/settings/ja-JP.tsv"),
    ),
    (
        "ko-KR",
        include_str!("../../../catalog/locales/settings/ko-KR.tsv"),
    ),
    (
        "pl-PL",
        include_str!("../../../catalog/locales/settings/pl-PL.tsv"),
    ),
    (
        "pt-BR",
        include_str!("../../../catalog/locales/settings/pt-BR.tsv"),
    ),
    (
        "ru-RU",
        include_str!("../../../catalog/locales/settings/ru-RU.tsv"),
    ),
    (
        "th-TH",
        include_str!("../../../catalog/locales/settings/th-TH.tsv"),
    ),
    (
        "tr-TR",
        include_str!("../../../catalog/locales/settings/tr-TR.tsv"),
    ),
    (
        "zh-CN",
        include_str!("../../../catalog/locales/settings/zh-CN.tsv"),
    ),
    (
        "zh-TW",
        include_str!("../../../catalog/locales/settings/zh-TW.tsv"),
    ),
];

/// The built-in settings table of a language, if it has one. A built-in
/// table that does not read is left out rather than failing every build;
/// the tests (`locale_settings.rs`, `locale_roundtrip.rs`) check that
/// every one reads.
pub fn builtin(code: &str) -> Option<&'static SettingsTable> {
    static ALL: std::sync::OnceLock<HashMap<&'static str, SettingsTable>> =
        std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        SETTINGS_TABLES
            .iter()
            .filter_map(|(c, t)| {
                SettingsTable::from_table(t).ok().map(|t| {
                    let t = SettingsTable {
                        code: Some(*c),
                        switch_imported: SWITCH_IMPORTED.contains(c),
                        ..t
                    };
                    (*c, t)
                })
            })
            .collect()
    })
    .iter()
    .find(|(c, _)| c.eq_ignore_ascii_case(code))
    .map(|(_, t)| t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up language: French-like percentages, a dropped decimal
    /// point, `off` before a disabled mode.
    const TABLE: &str = "# test\n\
word\t-\tdisabled\toff\n\
word\t-\tdecimal_point\tno\n\
word\t-\tpercent\tn\u{a0}%\n\
head\tlobby\tSalon\n\
head\tmodes\tModi\n\
head\tmodes/Assault\tAttaque\n\
head\tmodes/Capture the Flag\tDrapeau\n\
head\theroes\tHeros\n\
head\theroes/General\tGeneral\n\
head\theroes/General/disabled heroes\theros off\n\
key\tlobby\tMax Team 1 Players\tMax equipe 1\n\
key\tlobby\tMap Rotation\tRotation\n\
key\tmodes/Assault\tCapture Speed Modifier\tVitesse\n\
key\tmodes/Capture the Flag\tFlag Pickup Time\tRamassage\n\
key\tmodes/Capture the Flag\tFlag Carrier Abilities\tCapacites: porteur\n\
value\tlobby|Map Rotation\tPaused\tEn pause\n\
value\tmodes/Capture the Flag|Flag Carrier Abilities\tNone\tAucune\n\
name\t-\tSoldier: 76\tSoldat: 76\n\
name\t-\tWorkshop Expanse\tAtelier: plaine\n";

    fn table() -> SettingsTable {
        SettingsTable::from_table(TABLE).unwrap_or_else(|e| panic!("{e:?}"))
    }

    const EN: &str = "{\n\tlobby\n\t{\n\t\tMap Rotation: Paused\n\t\tMax Team 1 Players: 6\n\t}\n\n\tmodes\n\t{\n\t\tAssault\n\t\t{\n\t\t\tCapture Speed Modifier: 222%\n\t\t}\n\n\t\tdisabled Capture the Flag\n\t\t{\n\t\t\tFlag Carrier Abilities: None\n\t\t\tFlag Pickup Time: 2\n\t\t}\n\t}\n\n\theroes\n\t{\n\t\tGeneral\n\t\t{\n\t\t\tdisabled heroes\n\t\t\t{\n\t\t\t\tSoldier: 76\n\t\t\t}\n\t\t}\n\t}\n}";
    const LO: &str = "{\n\tSalon\n\t{\n\t\tRotation: En pause\n\t\tMax equipe 1: 6\n\t}\n\n\tModi\n\t{\n\t\tAttaque\n\t\t{\n\t\t\tVitesse: 222\u{a0}%\n\t\t}\n\n\t\toff Drapeau\n\t\t{\n\t\t\tCapacites: porteur: Aucune\n\t\t\tRamassage: 2\n\t\t}\n\t}\n\n\tHeros\n\t{\n\t\tGeneral\n\t\t{\n\t\t\theros off\n\t\t\t{\n\t\t\t\tSoldat: 76\n\t\t\t}\n\t\t}\n\t}\n}";

    /// The same language, had its copies kept the decimal point.
    fn kept() -> SettingsTable {
        SettingsTable {
            decimal_point: Some(true),
            ..table()
        }
    }

    #[test]
    fn a_block_goes_out_and_comes_back() {
        // A percentage goes out as `n%`, the only form the game imports,
        // and comes back from that or the copies' own form.
        let written = LO.replace("222\u{a0}%", "222%");
        let t = table();
        assert_eq!(t.to_language(EN).as_deref(), Ok(written.as_str()));
        assert_eq!(kept().to_english(LO).as_deref(), Ok(EN));
        assert_eq!(kept().to_english(&written).as_deref(), Ok(EN));
    }

    /// A table whose copies showed `Kill Cam` only as `Disabled`, and
    /// `On`/`Off` on two other settings with one word each, in a language
    /// where a paste of its `On`/`Off` imported.
    fn switches() -> SettingsTable {
        SettingsTable {
            switch_imported: true,
            ..unproven()
        }
    }

    /// The same, where no such paste has imported.
    fn unproven() -> SettingsTable {
        SettingsTable::from_table(
            "head\tmodes\tModi\n\
             head\tmodes/General\tAllgemein\n\
             head\tlobby\tSalon\n\
             key\tmodes/General\tKill Cam\tKillcam\n\
             key\tmodes/General\tSpawn Health Packs\tMedikits\n\
             key\tmodes/General\tGame Mode Start\tStart\n\
             key\tmodes/General\tEnable Perks\tPerks\n\
             key\tlobby\tReturn To Lobby\tZurueck\n\
             value\tmodes/General|Kill Cam\tDisabled\tDeaktiviert\n\
             value\tmodes/General|Spawn Health Packs\tDisabled\tDeaktiviert\n\
             value\tmodes/General|Game Mode Start\tImmediately\tSofort\n\
             value\tmodes/General|Enable Perks\tOn\tEin\n\
             value\tmodes/General|Enable Perks\tOff\tAus\n\
             value\tlobby|Return To Lobby\tNever\tNie\n",
        )
        .expect("reads")
    }

    #[test]
    fn a_switch_is_written_with_the_languages_on_and_off() {
        let t = switches();
        let en = "{\n\tmodes\n\t{\n\t\tGeneral\n\t\t{\n\t\t\tKill Cam: Off\n\t\t}\n\t}\n}";
        let lo = "{\n\tModi\n\t{\n\t\tAllgemein\n\t\t{\n\t\t\tKillcam: Aus\n\t\t}\n\t}\n}";
        assert_eq!(t.to_language(en).as_deref(), Ok(lo));
        assert_eq!(t.to_english(lo).as_deref(), Ok(en));
        // Where no paste of the word has imported, the switch is refused,
        // saying why, and the word is not read back.
        let e = unproven().to_language(en).expect_err("unproven");
        assert!(e[0].contains("not proven to import"), "{e:?}");
        assert!(unproven().to_english(lo).is_err());
        // So is a switch its copies showed `Off`: a copy proves what the
        // game writes, not what it imports. Where the word is proven, the
        // copied word goes out and comes back.
        let pen = en.replace("Kill Cam: Off", "Enable Perks: Off");
        let plo = lo.replace("Killcam: Aus", "Perks: Aus");
        let e = unproven().to_language(&pen).expect_err("unproven");
        assert!(e[0].contains("not proven to import"), "{e:?}");
        let e = unproven().to_english(&plo).expect_err("unproven");
        assert!(e[0].contains("not proven to import"), "{e:?}");
        assert_eq!(t.to_language(&pen).as_deref(), Ok(plo.as_str()));
        assert_eq!(t.to_english(&plo).as_deref(), Ok(pen.as_str()));
        // The copied word still goes out and comes back as it was.
        let copied = en.replace("Kill Cam: Off", "Kill Cam: Disabled");
        let back = t.to_language(&copied).expect("writes");
        assert!(back.contains("Killcam: Deaktiviert"), "{back}");
        assert_eq!(t.to_english(&back).as_deref(), Ok(copied.as_str()));
        // A list of choices, a setting no copy showed as a switch, and the
        // lobby take no `On`/`Off` they were not shown with.
        for line in ["Spawn Health Packs: Off", "Game Mode Start: Off"] {
            let src = en.replace("Kill Cam: Off", line);
            assert!(t.to_language(&src).is_err(), "{line}");
        }
        let lobby = "{\n\tlobby\n\t{\n\t\tReturn To Lobby: Off\n\t}\n}";
        assert!(t.to_language(lobby).is_err());
    }

    #[test]
    fn on_and_off_are_known_only_when_every_copy_agrees() {
        let mut t = switches();
        let en = "{\n\tmodes\n\t{\n\t\tGeneral\n\t\t{\n\t\t\tKill Cam: Off\n\t\t}\n\t}\n}";
        assert!(t.to_language(en).is_ok());
        // Another setting's copy writes `Off` differently: no one word.
        t.values.insert(
            (
                "modes/General".into(),
                "Spawn Health Packs".into(),
                "Off".into(),
            ),
            "Abgeschaltet".into(),
        );
        assert_eq!(t.on_off("Off"), None);
        assert_eq!(t.on_off("On").map(String::as_str), Some("Ein"));
        assert!(
            t.to_language(en).is_err(),
            "Kill Cam was shown only as Disabled"
        );
        let perks = en.replace("Kill Cam", "Enable Perks");
        assert!(t.to_language(&perks).is_ok(), "shown with Off itself");
    }

    #[test]
    fn the_table_writes_itself_back() {
        let mut t = table();
        t.decimal_keys
            .insert(("lobby".into(), "Max Team 1 Players".into()));
        let again = SettingsTable::from_table(&t.to_table("test")).expect("reads");
        assert_eq!(again, t);
    }

    #[test]
    fn a_name_the_table_lacks_is_refused_whole() {
        let t = table();
        let en = EN.replace("Max Team 1 Players: 6", "Max Team 2 Players: 6");
        let e = t.to_language(&en).unwrap_err();
        assert_eq!(e.len(), 1, "{e:?}");
        assert!(e[0].contains("Max Team 2 Players"), "{e:?}");
        let e = t.to_english(&LO.replace("Attaque", "Escorte")).unwrap_err();
        assert!(e.iter().any(|p| p.contains("Escorte")), "{e:?}");
        let e = t
            .to_language(&EN.replace("Paused", "After A Game"))
            .unwrap_err();
        assert!(e[0].contains("After A Game"), "{e:?}");
    }

    #[test]
    fn a_decimal_is_not_written_where_the_point_is_dropped_or_unknown() {
        let en = EN.replace("Flag Pickup Time: 2", "Flag Pickup Time: 1.3");
        for t in [
            table(),
            SettingsTable {
                decimal_point: None,
                ..table()
            },
        ] {
            let e = t.to_language(&en).unwrap_err();
            assert_eq!(e.len(), 1, "{e:?}");
            assert!(e[0].contains("decimal"), "{e:?}");
        }
        let lo = kept().to_language(&en).expect("the point is kept");
        assert!(lo.contains("Ramassage: 1.3"), "{lo}");
    }

    #[test]
    fn no_number_is_read_back_where_the_point_is_dropped_or_unknown() {
        // `1255 %` may be 125.5%, `15` may be 1.5: neither is read, for
        // any setting, whether or not the copies gave it a decimal.
        let lo = LO
            .replace("Vitesse: 222\u{a0}%", "Vitesse: 1255\u{a0}%")
            .replace("Max equipe 1: 6", "Max equipe 1: 15");
        for t in [
            table(),
            SettingsTable {
                decimal_point: None,
                ..table()
            },
        ] {
            let e = t.to_english(&lo).unwrap_err();
            assert_eq!(e.len(), 3, "{e:?}");
            assert!(e.iter().all(|p| p.contains("decimal point")), "{e:?}");
            assert!(e.iter().any(|p| p.contains("1255")), "{e:?}");
        }
        let en = kept().to_english(&lo).expect("the point is kept");
        assert!(en.contains("Capture Speed Modifier: 1255%"), "{en}");
        // Words and strings still read back where the point is dropped.
        let words = "{\n\tSalon\n\t{\n\t\tRotation: En pause\n\t}\n}";
        assert_eq!(
            table().to_english(words).as_deref(),
            Ok("{\n\tlobby\n\t{\n\t\tMap Rotation: Paused\n\t}\n}")
        );
    }

    #[test]
    fn a_number_is_a_number_only_with_one_point() {
        assert!(number("1.2.3", None).is_none());
        assert!(number("1.", None).is_none());
        assert!(number(".5", None).is_none());
        assert_eq!(number("-1.5%", None), Some(("-1.5", true)));
    }

    #[test]
    fn a_word_value_is_taken_only_from_its_own_setting() {
        let mut t = kept();
        t.keys
            .insert(("lobby".into(), "Return To Lobby".into()), "Retour".into());
        // `Paused` was seen on Map Rotation only: not taken for another.
        let en = EN.replace("Max Team 1 Players: 6", "Return To Lobby: Paused");
        let e = t.to_language(&en).unwrap_err();
        assert!(e[0].contains("Return To Lobby: Paused"), "{e:?}");
        let lo = LO.replace("Max equipe 1: 6", "Retour: En pause");
        let e = t.to_english(&lo).unwrap_err();
        assert!(e[0].contains("Retour: En pause"), "{e:?}");
    }

    #[test]
    fn a_partial_block_goes_out_and_comes_back() {
        // Only some of a block's settings, and an empty block.
        let en = "{\n\tlobby\n\t{\n\t\tMap Rotation: Paused\n\t}\n\n\tmodes\n\t{\n\t\tAssault\n\t\t{\n\t\t}\n\t}\n}";
        let lo = "{\n\tSalon\n\t{\n\t\tRotation: En pause\n\t}\n\n\tModi\n\t{\n\t\tAttaque\n\t\t{\n\t\t}\n\t}\n}";
        assert_eq!(table().to_language(en).as_deref(), Ok(lo));
        assert_eq!(table().to_english(lo).as_deref(), Ok(en));
    }

    #[test]
    fn malformed_text_is_refused_not_guessed() {
        let t = kept();
        for bad in [
            "{ lobby { Max Team 1 Players 6 } }",
            "{ nowhere { Max Team 1 Players: 6 } }",
            "{ lobby { Max Team 1 Players: six } }",
        ] {
            assert!(t.to_language(bad).is_err(), "{bad}");
        }
        // Unbalanced braces and an open string are kept as they are.
        for odd in ["{ lobby { ", "}}", "{ lobby { \"open }"] {
            assert!(t.to_language(odd).is_ok(), "{odd}");
        }
    }

    #[test]
    fn a_block_on_one_line_is_translated_too() {
        let t = kept();
        let en = "{ lobby { Max Team 1 Players: 6 Map Rotation: Paused } }";
        // Two settings on one line are not told apart: refused, not guessed.
        assert!(t.to_language(en).is_err());
        let en = "{ lobby { Max Team 1 Players: 6 } modes { disabled Assault { } } }";
        let lo = "{ Salon { Max equipe 1: 6 } Modi { off Attaque { } } }";
        assert_eq!(t.to_language(en).as_deref(), Ok(lo));
        assert_eq!(t.to_english(lo).as_deref(), Ok(en));
    }

    #[test]
    fn a_malformed_row_is_reported() {
        let e = SettingsTable::from_table("key\tlobby\tx\nhead\tlobby\tA\nhead\tlobby\tB\n")
            .unwrap_err();
        assert_eq!(e.len(), 2, "{e:?}");
    }
}
