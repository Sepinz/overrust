//! What one text language calls each Workshop element (Phase II C2).
//!
//! A table is the `locale_align` output for a copy of the probe pastes
//! (`verify/locale/`): one `key<TAB>text` line per element, keyed by the
//! probe rule names (`a:wait`, `v:event_player`, `c:Hero:Ana`,
//! `ev:ongoing_global`) and the keyword keys in [`KEYWORDS`]. A table is
//! only accepted whole: every element of the catalog and every keyword
//! must be in it, so writing in a language never falls back to English.

use crate::{ActionId, EnumId, EventId, ValueId, catalog};
use std::collections::HashMap;

/// A keyword the emitter writes, as a table key and its English text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kw {
    Settings,
    Variables,
    Global,
    Player,
    Subroutines,
    Rule,
    DisabledRule,
    DisabledAction,
    Event,
    Conditions,
    Actions,
    /// `Global` in `Global.x`.
    GlobalPrefix,
}

/// Every keyword: its key and its English text, in [`Kw`] order.
pub const KEYWORDS: &[(Kw, &str, &str)] = &[
    (Kw::Settings, "k:settings", "settings"),
    (Kw::Variables, "k:variables", "variables"),
    (Kw::Global, "k:global", "global"),
    (Kw::Player, "k:player", "player"),
    (Kw::Subroutines, "k:subroutines", "subroutines"),
    (Kw::Rule, "k:rule", "rule"),
    (Kw::DisabledRule, "k:disabled_rule", "disabled rule"),
    (Kw::DisabledAction, "k:disabled_action", "disabled"),
    (Kw::Event, "k:event", "event"),
    (Kw::Conditions, "k:conditions", "conditions"),
    (Kw::Actions, "k:actions", "actions"),
    (Kw::GlobalPrefix, "k:global_prefix", "Global"),
];

/// The probe writes this number; a language that writes it otherwise
/// (a decimal comma) needs number support the emitter does not have.
pub const NUMBER_KEY: &str = "k:number";
const NUMBER: &str = "12345.678";

/// Evidence the aligner keeps that a table does not need.
const IGNORED: &[&str] = &["k:syntax:", "k:comment:"];

/// What an aligned value or action is when the game wrote it as an
/// operator: the language's name for it is not known.
const INFIX: &str = "infix: ";

/// The names of one text language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lang {
    pub code: String,
    /// `None` where the copy showed only an operator form.
    actions: Vec<Option<Box<str>>>,
    values: Vec<Option<Box<str>>>,
    events: Vec<Box<str>>,
    variants: Vec<Vec<Box<str>>>,
    keywords: Vec<Box<str>>,
}

impl Lang {
    /// English, from the catalog.
    pub fn english() -> Lang {
        let c = catalog();
        Lang {
            code: "en-US".into(),
            actions: c.actions.iter().map(|f| Some(f.wname.into())).collect(),
            values: c.values.iter().map(|f| Some(f.wname.into())).collect(),
            events: c.events.iter().map(|e| e.wname.into()).collect(),
            variants: c
                .enums
                .iter()
                .map(|e| e.variants.iter().map(|v| v.wname.into()).collect())
                .collect(),
            keywords: KEYWORDS.iter().map(|k| k.2.into()).collect(),
        }
    }

    /// A built-in language by its code.
    pub fn builtin(code: &str) -> Option<Lang> {
        match code {
            "en-US" | "en" => Some(Lang::english()),
            _ => None,
        }
    }

    /// Reads a table (`key<TAB>text` lines; `#` starts a comment line).
    /// Every problem is reported: a missing, unknown or repeated key, an
    /// operator form where a name is needed, an unsupported number form.
    pub fn from_table(code: &str, text: &str) -> Result<Lang, Vec<String>> {
        let mut problems = Vec::new();
        let mut map: HashMap<&str, &str> = HashMap::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('\t') else {
                problems.push(format!("line {}: no tab between key and text", n + 1));
                continue;
            };
            if IGNORED.iter().any(|p| key.starts_with(p)) {
                continue;
            }
            if map.insert(key, value).is_some() {
                problems.push(format!("{key}: given twice"));
            }
        }
        let mut take = |key: String| -> Option<&str> {
            match map.remove(key.as_str()) {
                Some(v) => Some(v),
                None => {
                    problems.push(format!("{key}: missing"));
                    None
                }
            }
        };
        let name = |v: Option<&str>| match v {
            Some(t) if t.starts_with(INFIX) => None,
            Some(t) => Some(Box::<str>::from(t)),
            None => None,
        };
        let c = catalog();
        let actions = c
            .actions
            .iter()
            .map(|f| name(take(format!("a:{}", f.ident))))
            .collect();
        let values = c
            .values
            .iter()
            .map(|f| name(take(format!("v:{}", f.ident))))
            .collect();
        let events = c
            .events
            .iter()
            .map(|e| take(format!("ev:{}", e.ident)).unwrap_or_default().into())
            .collect();
        let variants = c
            .enums
            .iter()
            .map(|e| {
                e.variants
                    .iter()
                    .map(|v| {
                        take(format!("c:{}:{}", e.name, v.ident))
                            .unwrap_or_default()
                            .into()
                    })
                    .collect()
            })
            .collect();
        let keywords = KEYWORDS
            .iter()
            .map(|k| take(k.1.to_string()).unwrap_or_default().into())
            .collect();
        let number = take(NUMBER_KEY.to_string());
        if number.is_some_and(|n| n != NUMBER) {
            problems.push(format!(
                "{NUMBER_KEY}: the language writes {NUMBER} as {:?}, which is not supported",
                number.unwrap_or_default()
            ));
        }
        let mut unknown: Vec<_> = map.keys().map(|k| format!("{k}: not a key")).collect();
        unknown.sort();
        problems.extend(unknown);
        if !problems.is_empty() {
            return Err(problems);
        }
        Ok(Lang {
            code: code.to_string(),
            actions,
            values,
            events,
            variants,
            keywords,
        })
    }

    /// The table this language reads from, in catalog order.
    pub fn to_table(&self) -> String {
        let c = catalog();
        let mut out = format!("# {}: key\ttext\n", self.code);
        let mut line = |k: String, v: &str| {
            out.push_str(&k);
            out.push('\t');
            out.push_str(v);
            out.push('\n');
        };
        for (k, kw) in KEYWORDS.iter().zip(&self.keywords) {
            line(k.1.into(), kw);
        }
        line(NUMBER_KEY.into(), NUMBER);
        for (e, t) in c.events.iter().zip(&self.events) {
            line(format!("ev:{}", e.ident), t);
        }
        for (f, t) in c.actions.iter().zip(&self.actions) {
            line(format!("a:{}", f.ident), t.as_deref().unwrap_or("infix: "));
        }
        for (f, t) in c.values.iter().zip(&self.values) {
            line(format!("v:{}", f.ident), t.as_deref().unwrap_or("infix: "));
        }
        for (e, ts) in c.enums.iter().zip(&self.variants) {
            for (v, t) in e.variants.iter().zip(ts) {
                line(format!("c:{}:{}", e.name, v.ident), t);
            }
        }
        out
    }

    /// Whether this is English, the language the source's `settings`
    /// block is written in.
    pub fn is_english(&self) -> bool {
        self.code == "en-US"
    }

    pub fn kw(&self, k: Kw) -> &str {
        &self.keywords[k as usize]
    }
    /// `None` where the language's name is not known (an operator form).
    pub fn action(&self, id: ActionId) -> Option<&str> {
        self.actions[id.0 as usize].as_deref()
    }
    pub fn value(&self, id: ValueId) -> Option<&str> {
        self.values[id.0 as usize].as_deref()
    }
    pub fn event(&self, id: EventId) -> &str {
        &self.events[id.0 as usize]
    }
    pub fn variant(&self, e: EnumId, v: u16) -> &str {
        &self.variants[e.0 as usize][v as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_are_in_kw_order() {
        for (i, k) in KEYWORDS.iter().enumerate() {
            assert_eq!(k.0 as usize, i, "{}", k.1);
        }
    }

    #[test]
    fn english_reads_back_from_its_table() {
        let en = Lang::english();
        assert_eq!(Lang::from_table("en-US", &en.to_table()), Ok(en));
    }

    #[test]
    fn a_table_with_a_gap_is_refused() {
        let table = Lang::english().to_table().replace("a:wait\tWait\n", "");
        let err = Lang::from_table("xx", &table).unwrap_err();
        assert_eq!(err, vec!["a:wait: missing".to_string()]);
        let table = Lang::english()
            .to_table()
            .replace("k:number\t12345.678", "k:number\t12345,678");
        let err = Lang::from_table("xx", &table).unwrap_err();
        assert_eq!(err.len(), 1, "{err:?}");
        let table = format!("{}x:y\tz\n", Lang::english().to_table());
        assert_eq!(
            Lang::from_table("xx", &table).unwrap_err(),
            vec!["x:y: not a key".to_string()]
        );
    }
}
