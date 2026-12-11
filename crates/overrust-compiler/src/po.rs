//! Translation tables: gettext `.po` files, read for `tr!` and OverPy's
//! translated strings (`_("...")`, `t"..."`).
//!
//! A table maps a source text (`msgid`) to its translation (`msgstr`).
//! What is read: the header's `Language:`, `msgctxt`, `msgid`, `msgstr`,
//! strings continued on the following lines, and the `fuzzy` flag (a fuzzy
//! entry is left out, as gettext leaves it out). An entry whose `msgstr`
//! is empty is untranslated. Plural forms are refused: `tr!` has none.

use overrust_syntax::FxHashMap;
use std::fmt;

/// One language's translations.
#[derive(Debug, Default)]
pub struct Translation {
    /// The header's `Language:`, else the name the caller gave.
    pub language: String,
    /// By [`key`]: the text and the line of its `msgid`.
    entries: FxHashMap<String, Entry>,
    /// Whether the header (`msgid ""`) was read.
    header_seen: bool,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub text: String,
    /// The line of the entry's `msgid` (from 1).
    pub line: u32,
}

/// A line of the file that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoError {
    pub line: u32,
    pub message: String,
}

impl fmt::Display for PoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for PoError {}

/// gettext's key: the context, `\u{4}`, the text; the text alone without a
/// context.
fn key(context: Option<&str>, id: &str) -> String {
    match context {
        Some(c) => format!("{c}\u{4}{id}"),
        None => id.to_string(),
    }
}

/// Which field the strings on the following lines continue.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    None,
    Context,
    Id,
    Str,
}

/// The entry being read.
#[derive(Default)]
struct Pending {
    context: Option<String>,
    id: Option<String>,
    text: Option<String>,
    fuzzy: bool,
    line: u32,
}

impl Translation {
    /// Reads a `.po` file. `language` names the table when the header
    /// gives no `Language:` (the file's name, say).
    pub fn parse(text: &str, language: &str) -> Result<Translation, PoError> {
        let mut t = Translation {
            language: language.to_string(),
            entries: FxHashMap::default(),
            header_seen: false,
        };
        let mut header_language = None;
        let mut cur = Pending::default();
        let mut field = Field::None;
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        for (i, raw) in text.lines().enumerate() {
            let n = i as u32 + 1;
            let line = raw.trim();
            let err = |message: String| PoError { line: n, message };
            if line.is_empty() {
                field = Field::None;
                continue;
            }
            if let Some(flags) = line.strip_prefix("#,") {
                if cur.id.is_some() && cur.text.is_some() {
                    t.flush(&mut cur, &mut header_language)?;
                }
                if flags.split(',').any(|f| f.trim() == "fuzzy") {
                    cur.fuzzy = true;
                }
                continue;
            }
            if line.starts_with('#') {
                // Comments, references and obsolete (`#~`) entries.
                continue;
            }
            let (word, rest) = match line.find(|c: char| c == '"' || c.is_whitespace()) {
                Some(k) => (&line[..k], line[k..].trim_start()),
                None => (line, ""),
            };
            if word.is_empty() {
                // A string continuing the field above.
                let s = unquote(line).map_err(err)?;
                let slot = match field {
                    Field::Context => cur.context.as_mut(),
                    Field::Id => cur.id.as_mut(),
                    Field::Str => cur.text.as_mut(),
                    Field::None => None,
                };
                match slot {
                    Some(v) => v.push_str(&s),
                    None => return Err(err("a string that continues no field".into())),
                }
                continue;
            }
            match word {
                "msgctxt" | "msgid" => {
                    if cur.text.is_some() {
                        t.flush(&mut cur, &mut header_language)?;
                    }
                    let s = unquote(rest).map_err(err)?;
                    if word == "msgctxt" {
                        if cur.context.is_some() || cur.id.is_some() {
                            return Err(err("`msgctxt` after the entry began".into()));
                        }
                        cur.context = Some(s);
                        field = Field::Context;
                    } else {
                        if cur.id.is_some() {
                            return Err(err("an entry with two `msgid`s".into()));
                        }
                        cur.id = Some(s);
                        cur.line = n;
                        field = Field::Id;
                    }
                }
                "msgstr" => {
                    if cur.text.is_some() {
                        return Err(err("an entry with two `msgstr`s".into()));
                    }
                    if cur.id.is_none() {
                        return Err(err("`msgstr` without a `msgid` before it".into()));
                    }
                    cur.text = Some(unquote(rest).map_err(err)?);
                    field = Field::Str;
                }
                w if w == "msgid_plural" || w.starts_with("msgstr[") => {
                    return Err(err(format!(
                        "plural forms (`{w}`) are not supported: `tr!` has none"
                    )));
                }
                w => return Err(err(format!("unknown keyword `{w}`"))),
            }
        }
        if cur.id.is_some() || cur.context.is_some() {
            if cur.text.is_none() {
                let line = cur.line.max(1);
                return Err(PoError {
                    line,
                    message: "an entry without a `msgstr`".into(),
                });
            }
            t.flush(&mut cur, &mut header_language)?;
        }
        if let Some(l) = header_language {
            t.language = l;
        }
        Ok(t)
    }

    /// Ends the entry read so far: the header, a translation, or nothing
    /// (fuzzy or untranslated).
    fn flush(
        &mut self,
        cur: &mut Pending,
        header_language: &mut Option<String>,
    ) -> Result<(), PoError> {
        let p = std::mem::take(cur);
        let (Some(id), Some(text)) = (p.id, p.text) else {
            return Err(PoError {
                line: p.line,
                message: "an entry without a `msgid` and a `msgstr`".into(),
            });
        };
        if id.is_empty() && p.context.is_none() {
            if self.header_seen {
                return Err(PoError {
                    line: p.line,
                    message: "a second header (`msgid \"\"`)".into(),
                });
            }
            self.header_seen = true;
            *header_language = header_field(&text, "Language")
                .filter(|l| !l.is_empty())
                .map(str::to_string);
            return Ok(());
        }
        if p.fuzzy || text.is_empty() {
            return Ok(());
        }
        let k = key(p.context.as_deref(), &id);
        if let Some(e) = self.entries.get(&k) {
            return Err(PoError {
                line: p.line,
                message: format!("`{id}` is translated twice (first at line {})", e.line),
            });
        }
        self.entries.insert(k, Entry { text, line: p.line });
        Ok(())
    }

    /// The translation of `id` (with no context).
    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.get(id)
    }

    /// The translation of `id` in `context` (`msgctxt`), or with none.
    pub fn get_in(&self, context: Option<&str>, id: &str) -> Option<&Entry> {
        match context {
            None => self.get(id),
            Some(_) => self.entries.get(&key(context, id)),
        }
    }

    /// How many texts are translated.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// A `Name: value` line of the header.
fn header_field<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == name).then(|| v.trim())
    })
}

/// The text of a `"..."` string, with C escapes.
fn unquote(s: &str) -> Result<String, String> {
    let inner = s
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .filter(|_| s.len() >= 2)
        .ok_or_else(|| format!("expected a string in double quotes, found `{s}`"))?;
    let mut out = String::with_capacity(inner.len());
    let mut it = inner.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => {
                let e = it.next().ok_or("a `\\` at the end of a string")?;
                out.push(match e {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    '"' => '"',
                    '\\' => '\\',
                    e => return Err(format!("unknown escape `\\{e}`")),
                });
            }
            '"' => return Err("a `\"` inside a string must be written `\\\"`".into()),
            c => out.push(c),
        }
    }
    Ok(out)
}

/// The arguments a format string shows: `{}` counts up from 0, `{n}` is
/// argument `n`, `{name}` a variable; `{{` and `}}` are braces. What is
/// between braces is taken as written (`{ 0 }` is not `{0}`). `None` for
/// a text `format!` refuses: a `{` without its `}`, or a lone `}`.
pub fn placeholders(text: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut next = 0usize;
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '{' if it.peek().map(|p| p.1) == Some('{') => {
                it.next();
            }
            '}' if it.peek().map(|p| p.1) == Some('}') => {
                it.next();
            }
            '}' => return None,
            '{' => {
                let close = i + 1 + text[i + 1..].find('}')?;
                let inner = &text[i + 1..close];
                out.push(if inner.is_empty() {
                    next += 1;
                    (next - 1).to_string()
                } else {
                    inner.to_string()
                });
                while it.peek().is_some_and(|p| p.0 <= close) {
                    it.next();
                }
            }
            _ => {}
        }
    }
    out.sort();
    out.dedup();
    Some(out)
}

/// Whether `translation` may stand for `source`: both are well-formed
/// format strings that show the same arguments.
pub fn same_placeholders(translation: &str, source: &str) -> bool {
    match (placeholders(translation), placeholders(source)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FR: &str = r#"# A comment
msgid ""
msgstr ""
"Project-Id-Version: test\n"
"Language: fr\n"

#: main.ovr:3
msgid "Hello"
msgstr "Bonjour"

msgid "Score: {}"
msgstr "Points : {}"

msgid "Two "
"lines"
msgstr "Deux "
"lignes"

#, fuzzy
msgid "Guess"
msgstr "Devine"

msgid "Untranslated"
msgstr ""

msgctxt "menu"
msgid "Hello"
msgstr "Salut"

msgid "Quote \"x\"\n"
msgstr "Citation « x »\n"
"#;

    #[test]
    fn reads_entries() {
        let t = Translation::parse(FR, "xx").unwrap();
        assert_eq!(t.language, "fr");
        assert_eq!(t.get("Hello").unwrap().text, "Bonjour");
        assert_eq!(t.get("Hello").unwrap().line, 8);
        assert_eq!(t.get("Score: {}").unwrap().text, "Points : {}");
        assert_eq!(t.get("Two lines").unwrap().text, "Deux lignes");
        assert!(t.get("Guess").is_none(), "fuzzy entries are left out");
        assert!(t.get("Untranslated").is_none());
        assert_eq!(t.get("Quote \"x\"\n").unwrap().text, "Citation « x »\n");
        // The entry with a context is not the one `tr!` reads.
        assert_eq!(t.len(), 5);
    }

    #[test]
    fn language_from_the_caller_without_a_header() {
        let t = Translation::parse("msgid \"a\"\nmsgstr \"b\"\n", "de").unwrap();
        assert_eq!(t.language, "de");
        assert_eq!(t.get("a").unwrap().text, "b");
        let t = Translation::parse("\u{feff}msgid \"a\"\nmsgstr \"b\"", "de").unwrap();
        assert_eq!(t.get("a").unwrap().text, "b");
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        let e = |s: &str| Translation::parse(s, "xx").unwrap_err();
        assert_eq!(e("msgid \"a\"\nmsgid_plural \"as\"\n").line, 2);
        assert!(
            e("msgid \"a\"\nmsgstr[0] \"b\"\n")
                .message
                .contains("plural")
        );
        assert_eq!(e("msgid \"a\"\n").message, "an entry without a `msgstr`");
        assert!(
            e("msgid \"a\nmsgstr \"b\"\n")
                .message
                .contains("double quotes")
        );
        assert!(
            e("msgid \"a\\q\"\nmsgstr \"b\"\n")
                .message
                .contains("escape")
        );
        assert!(e("msgstr \"b\"\n").message.contains("without a `msgid`"));
        assert!(e("\"b\"\n").message.contains("continues no field"));
        assert!(e("msgidx \"a\"\n").message.contains("unknown keyword"));
        let d = e("msgid \"a\"\nmsgstr \"b\"\n\nmsgid \"a\"\nmsgstr \"c\"\n");
        assert_eq!((d.line, d.message.contains("first at line 1")), (4, true));
    }

    #[test]
    fn placeholder_sets() {
        let p = |s: &str| placeholders(s).unwrap();
        assert_eq!(p("{} and {}"), ["0", "1"]);
        assert_eq!(p("{1} et {0}"), ["0", "1"]);
        assert_eq!(p("{{literal}} {score}"), ["score"]);
        assert_eq!(p("{0} {0}"), ["0"]);
        assert!(p("none").is_empty());
        // Malformed: `format!` would refuse them.
        assert_eq!(placeholders("Points } {}"), None);
        assert_eq!(placeholders("open {"), None);
        assert!(same_placeholders("{1} {0}", "{} {}"));
        assert!(!same_placeholders("Points } {}", "Score: {}"));
        assert!(!same_placeholders("{ 0 }", "{0}"));
        assert!(!same_placeholders("{00}", "{0}"));
    }

    #[test]
    fn refuses_two_headers_and_two_msgstrs() {
        let e = |s: &str| Translation::parse(s, "xx").unwrap_err();
        let d = e("msgid \"\"\nmsgstr \"\"\n\nmsgid \"\"\nmsgstr \"\"\n");
        assert_eq!((d.line, d.message.contains("second header")), (4, true));
        let d = e("msgid \"a\"\nmsgstr \"b\"\nmsgstr \"c\"\n");
        assert_eq!((d.line, d.message.contains("two `msgstr`s")), (3, true));
        // A fuzzy entry right after another, a context at the end.
        let t = Translation::parse(
            "msgid \"a\"\nmsgstr \"b\"\n#, fuzzy\nmsgid \"c\"\nmsgstr \"d\"\nmsgctxt \"k\"\nmsgid \"e\"\nmsgstr \"f\"",
            "xx",
        )
        .unwrap();
        assert_eq!(t.get("a").unwrap().text, "b");
        assert!(t.get("c").is_none());
        assert_eq!(t.get_in(Some("k"), "e").unwrap().text, "f");
    }
}
