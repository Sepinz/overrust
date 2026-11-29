//! Checks the names in a `settings { ... }` block before it is pasted.
//!
//! The block is copied to the game verbatim, so a misspelt section, game
//! mode, map or hero would otherwise only show when the game refuses the
//! paste. Setting keys and values are not checked: the catalog does not
//! list them.
//!
//! Names are compared without regard to case: the game's own exports
//! write `NEON JUNCTION` for `Neon Junction` (seen in a 2026-10-30
//! snapshot). Every settings block of the real modes and the OverPy corpus
//! passes without a warning (tests below and `tests/settings_names.rs`).

use overrust_catalog::catalog;
use overrust_syntax::diag::suggest;
use overrust_syntax::{Diagnostic, Diagnostics, Span};

const SECTIONS: &[&str] = &["main", "lobby", "modes", "heroes", "workshop", "extensions"];
const HERO_GROUPS: &[&str] = &["General", "Team 1", "Team 2"];
const HERO_LISTS: &[&str] = &["enabled heroes", "disabled heroes"];
const MAP_LISTS: &[&str] = &["enabled maps", "disabled maps"];

/// The Workshop extensions, as `settings { extensions { ... } }` names them.
pub const EXTENSIONS: &[&str] = &[
    "Beam Effects",
    "Beam Sounds",
    "Buff and Debuff Sounds",
    "Buff Status Effects",
    "Debuff Status Effects",
    "Energy Explosion Effects",
    "Explosion Sounds",
    "Kinetic Explosion Effects",
    "Play More Effects",
    "Projectiles",
    "Spawn More Dummy Bots",
];

/// The extensions a settings block enables.
pub fn extensions(raw: &str) -> Vec<String> {
    names(raw, 0)
        .into_iter()
        .filter(|(path, n)| {
            !n.header
                && path
                    .last()
                    .is_some_and(|p| p.eq_ignore_ascii_case("extensions"))
        })
        .map(|(_, n)| n.text.to_string())
        .collect()
}

/// A bare name in the block (not a `Key: Value` line), with its span.
struct Name<'a> {
    text: &'a str,
    span: Span,
    /// Followed by `{`: a block header, not a list entry.
    header: bool,
}

type Found<'a> = Vec<(Vec<String>, Name<'a>)>;

/// Ends the text run `raw[from..to]`: a bare name becomes pending (until
/// it is known whether `{` follows), and the name pending before it is an
/// entry.
fn flush<'a>(
    raw: &'a str,
    lo: u32,
    from: usize,
    to: usize,
    pending: &mut Option<Name<'a>>,
    out: &mut Found<'a>,
    stack: &[String],
) {
    let piece = &raw[from..to];
    let text = piece.trim();
    if text.is_empty() {
        return;
    }
    if let Some(p) = pending.take() {
        out.push((stack.to_vec(), p));
    }
    if text.contains(':') || text.contains('"') {
        return;
    }
    let off = from + (piece.len() - piece.trim_start().len());
    *pending = Some(Name {
        text: &raw[off..off + text.len()],
        span: Span::new(lo + off as u32, lo + (off + text.len()) as u32),
        header: false,
    });
}

/// The bare names of `raw` (the block from `{` to `}`, at global offset
/// `lo`), each with the headers of the blocks around it.
fn names(raw: &str, lo: u32) -> Found<'_> {
    let bytes = raw.as_bytes();
    let mut out: Found = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    // The name waiting to learn whether a `{` follows it.
    let mut pending: Option<Name> = None;
    let mut start = 0;
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        let c = bytes[i];
        if in_str {
            match c {
                b'\\' => i += 1,
                b'"' => in_str = false,
                _ => {}
            }
            i += 1;
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'\n' => {
                flush(raw, lo, start, i, &mut pending, &mut out, &stack);
                start = i + 1;
            }
            b'{' | b'}' => {
                flush(raw, lo, start, i, &mut pending, &mut out, &stack);
                start = i + 1;
                if c == b'{' {
                    match pending.take() {
                        Some(mut p) => {
                            stack.push(p.text.to_string());
                            p.header = true;
                            let mut path = stack.clone();
                            path.pop();
                            out.push((path, p));
                        }
                        // The block's own `{`, or `{` after a key.
                        None => stack.push(String::new()),
                    }
                } else {
                    if let Some(p) = pending.take() {
                        out.push((stack.clone(), p));
                    }
                    stack.pop();
                }
            }
            _ => {}
        }
        i += 1;
    }
    if let Some(p) = pending.take() {
        out.push((stack.clone(), p));
    }
    out
}

fn wnames(enum_name: &str) -> Vec<&'static str> {
    let c = catalog();
    c.enum_by_name(enum_name)
        .map(|e| c.enum_(e).variants.iter().map(|v| v.wname).collect())
        .unwrap_or_default()
}

fn known(name: &str, list: &[&str]) -> bool {
    list.iter().any(|k| k.eq_ignore_ascii_case(name))
}

/// Whether a map entry names a map: the name may be followed by variant
/// ids (`Oasis 972777519512068292`), and a name may end in digits itself
/// (`Route 66`).
fn known_map(entry: &str, maps: &[&str]) -> bool {
    let mut s = entry.trim();
    loop {
        if known(s, maps) {
            return true;
        }
        match s.rsplit_once(' ') {
            Some((head, tail)) if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) => {
                s = head.trim_end();
            }
            _ => return false,
        }
    }
}

/// Lobby-only variants of game modes, absent from the Workshop's
/// `Game Mode` constants but written by the game in its exports.
const LOBBY_MODES: &[&str] = &["Clash 6v6"];

/// Warns (W0510) about names in `raw` the game would not know.
pub fn check(raw: &str, lo: u32, diags: &mut Diagnostics) {
    let modes = wnames("GameMode");
    let maps = wnames("Map");
    let heroes = wnames("Hero");
    for (path, n) in names(raw, lo) {
        // path[0] is the block's own (unnamed) brace.
        let path: Vec<&str> = path.iter().skip(1).map(String::as_str).collect();
        let lower: Vec<String> = path.iter().map(|p| p.to_ascii_lowercase()).collect();
        let lower: Vec<&str> = lower.iter().map(String::as_str).collect();
        let (what, cands): (&str, Vec<&str>) = match (lower.as_slice(), n.header) {
            ([], true) => ("settings section", SECTIONS.to_vec()),
            (["modes"], true) => {
                let mode = n.text.strip_prefix("disabled ").unwrap_or(n.text).trim();
                if mode.eq_ignore_ascii_case("General")
                    || known(mode, &modes)
                    || known(mode, LOBBY_MODES)
                {
                    continue;
                }
                let mut c = modes.clone();
                c.push("General");
                report(diags, "game mode", mode, n.span, &c);
                continue;
            }
            ([.., leaf], false) if known(leaf, MAP_LISTS) => {
                if known_map(n.text, &maps) {
                    continue;
                }
                report(diags, "map", n.text, n.span, &maps);
                continue;
            }
            (["heroes"], true) => ("hero group", HERO_GROUPS.to_vec()),
            (["heroes", _], true) => {
                if known(n.text, HERO_LISTS) || known(n.text, &heroes) {
                    continue;
                }
                let mut c = heroes.clone();
                c.extend(HERO_LISTS);
                report(diags, "hero", n.text, n.span, &c);
                continue;
            }
            ([.., leaf], false) if known(leaf, HERO_LISTS) => ("hero", heroes.clone()),
            (["extensions"], false) => ("extension", EXTENSIONS.to_vec()),
            _ => continue,
        };
        if !known(n.text, &cands) {
            report(diags, what, n.text, n.span, &cands);
        }
    }
}

fn report(diags: &mut Diagnostics, what: &str, name: &str, span: Span, cands: &[&str]) {
    let lower: Vec<String> = cands.iter().map(|c| c.to_ascii_lowercase()).collect();
    let pick = suggest(&name.to_ascii_lowercase(), lower.iter().map(String::as_str))
        .and_then(|s| lower.iter().position(|l| l == s))
        .map(|i| cands[i]);
    let mut d = Diagnostic::warning(
        "W0510",
        format!("unknown {what} `{name}` in `settings`"),
        span,
    )
    .with_note("the game refuses to paste settings it does not know");
    if let Some(s) = pick {
        d = d.with_help(format!("did you mean `{s}`?"));
    }
    diags.push(d);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn warnings(raw: &str) -> Vec<String> {
        let mut d = Diagnostics::new();
        check(raw, 0, &mut d);
        d.list
            .iter()
            .map(|x| {
                let s = &raw[x.span.lo as usize..x.span.hi as usize];
                format!("{} [{s}] {}", x.message, x.help.join("; "))
            })
            .collect()
    }

    #[test]
    fn real_export_settings_pass() {
        let raw = "{\n\tmain\n\t{\n\t\tDescription: \"a { b } c\"\n\t}\n\tlobby\n\t{\n\t\tMax Team 1 Players: 5\n\t}\n\tmodes\n\t{\n\t\tdisabled Clash 6v6\n\t\t{\n\t\t\tCapture Speed Modifier: 45%\n\t\t}\n\t\tControl\n\t\t{\n\t\t\tenabled maps\n\t\t\t{\n\t\t\t\tOasis 972777519512068292 972777519512068153\n\t\t\t\tNEON JUNCTION\n\t\t\t\tOasis City Center\n\t\t\t}\n\t\t}\n\t\tGeneral\n\t\t{\n\t\t\tGame Mode Start: Manual\n\t\t}\n\t}\n\theroes\n\t{\n\t\tGeneral\n\t\t{\n\t\t\tAna\n\t\t\t{\n\t\t\t\tDamage Dealt: 50%\n\t\t\t}\n\t\t\tdisabled heroes\n\t\t\t{\n\t\t\t\tHanzo\n\t\t\t}\n\t\t}\n\t}\n\textensions\n\t{\n\t\tBeam Effects\n\t\tSpawn More Dummy Bots\n\t}\n}";
        assert_eq!(warnings(raw), Vec::<String>::new());
        assert_eq!(extensions(raw), ["Beam Effects", "Spawn More Dummy Bots"]);
    }

    #[test]
    fn unknown_extensions_are_reported() {
        let w = warnings("{ extensions { Beam Efects } }");
        assert!(w.len() == 1 && w[0].contains("`Beam Effects`"), "{w:?}");
    }

    #[test]
    fn misspellings_are_reported_with_suggestions() {
        let raw = "{ lobbby { Max Spectators: 2 } modes { Deathmach { enabled maps { Ilios Ruinz \n Nepal } } } heroes { General { Anna { } disabled heroes { Hanzoo } } } }";
        let w = warnings(raw);
        assert_eq!(w.len(), 5, "{w:#?}");
        assert!(
            w[0].contains("settings section `lobbby`") && w[0].contains("`lobby`"),
            "{}",
            w[0]
        );
        assert!(
            w[1].contains("game mode `Deathmach`") && w[1].contains("`Deathmatch`"),
            "{}",
            w[1]
        );
        assert!(
            w[2].contains("map `Ilios Ruinz`") && w[2].contains("`Ilios Ruins`"),
            "{}",
            w[2]
        );
        assert!(
            w[3].contains("hero `Anna`") && w[3].contains("`Ana`"),
            "{}",
            w[3]
        );
        assert!(
            w[4].contains("hero `Hanzoo`") && w[4].contains("`Hanzo`"),
            "{}",
            w[4]
        );
    }
}
