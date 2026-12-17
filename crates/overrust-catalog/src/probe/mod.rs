//! The locale probe pastes (Phase II C1): Workshop text that uses every
//! action, value, enum constant and event of the catalog, one element per
//! rule, so that a copy of it taken from a client in another text language
//! can be aligned with the catalog by rule name (rule names are the
//! author's text and are never translated).
//!
//! Rules are named `<kind>:<key>`:
//!
//! * `a:<ident>`: action `ident`, written with distinct variables;
//! * `v:<ident>`: value `ident`, as `Set Global Variable(out, ...)`;
//! * `c:<Enum>:<Variant>`: a constant, inside the first element that takes
//!   its enum (or, for the event filters, in an event);
//! * `ev:<ident>`: event `ident`;
//! * `k:<name>`: the syntax every paste shares (blocks, comparisons,
//!   numbers, `disabled`, comments).
//!
//! Every argument that may be a variable is a distinct one (`Global.p0`,
//! `Global.p1`, ...), so only the element's own name is translated.
//! Arguments that must be written literally get literal text: enum
//! constants, `Custom String`'s text and the `Workshop Setting` values.

use crate::{BaseTy, Func, Tags, catalog};

mod align;
pub use align::{Aligned, align, to_table};
pub mod settings;
use std::collections::BTreeSet;
use std::fmt::Write;

/// One paste: the file it is written to under `verify/locale/`, and its
/// text.
pub struct Paste {
    pub file: &'static str,
    pub text: String,
}

/// Distinct argument variables each paste declares: as many as the most
/// parameters an element has (`Create Projectile`'s 18).
const VARS: usize = 18;

/// The constant written where an enum is needed and the probe does not
/// test it: its first constant that needs no Workshop Extension.
fn plain_constant(e: crate::EnumId) -> &'static str {
    let c = catalog();
    let en = c.enum_(e);
    (0..en.variants.len())
        .find(|&v| c.extension_of(e, v as u16).is_none())
        .map_or(en.variants[0].wname, |v| en.variants[v].wname)
}

/// A literal in place of a parameter of a `literal` value (the
/// `Workshop Setting` values): its default, or text of its type.
fn literal(p: &crate::Param, k: usize) -> String {
    if let Some(d) = p.default {
        return d.to_string();
    }
    match (p.ty.base, p.ty.depth) {
        (BaseTy::String, 0) => format!("Custom String(\"p{k}\")"),
        (BaseTy::String, 1) => "Array(Custom String(\"a\"), Custom String(\"b\"))".to_string(),
        (BaseTy::Bool, 0) => "True".to_string(),
        _ => "0".to_string(),
    }
}

/// A constant as Workshop text: the game's strings are quoted.
fn constant(e: crate::EnumId, wname: &str) -> String {
    if catalog().enum_(e).name == "LocalizedString" {
        format!("\"{wname}\"")
    } else {
        wname.to_string()
    }
}

fn args(f: &Func, lit: Option<(usize, &str)>) -> String {
    let mut s = Vec::new();
    for (k, p) in f.params.iter().enumerate() {
        s.push(match p.ty.base {
            BaseTy::Literal(e) if p.ty.depth == 0 => {
                let w = match lit {
                    Some((at, w)) if at == k => w,
                    // With an operator (`Add`) the game writes a
                    // modification infix (`Global.p0 += 1`) and shows no
                    // name: an operation with none shows the function's.
                    _ if f.ident.starts_with("modify_")
                        && catalog().enum_(e).name == "Operation" =>
                    {
                        "Append To Array"
                    }
                    // The game takes only an explosion sound here (it
                    // refused `Good Explosion`, sitting 2026-12-06 row 2h).
                    _ if p.name.ends_with("sound_effect") => p.default.unwrap_or(plain_constant(e)),
                    _ => plain_constant(e),
                };
                // `Team(..)` takes `All` for every team: it refused
                // `Team(All Teams)` (row 2h).
                if f.ident == "team" && w == "All Teams" {
                    "All".to_string()
                } else {
                    constant(e, w)
                }
            }
            // `Number(..)` takes only a literal (row 2h).
            _ if f.ident == "number" => "12345".to_string(),
            BaseTy::Var if matches!(f.ident, "call_subroutine" | "start_rule") => "p0".to_string(),
            BaseTy::Var => format!("p{k}"),
            _ if f.tags.has(Tags::LITERAL) => literal(p, k),
            _ if f.ident == "custom_string" && k == 0 => "\"p0\"".to_string(),
            _ => format!("Global.p{k}"),
        });
    }
    s.join(", ")
}

fn call(f: &Func, lit: Option<(usize, &str)>) -> String {
    if f.params.is_empty() {
        f.wname.to_string()
    } else {
        format!("{}({})", f.wname, args(f, lit))
    }
}

/// The element a constant of enum `e` is written in: the first value (else
/// action) with a parameter that takes it, whether it is a value, and that
/// parameter's index. `None` for the event filters (teams and slots).
pub(crate) fn host_of(e: crate::EnumId) -> Option<(&'static Func, bool, usize)> {
    let c = catalog();
    c.values
        .iter()
        .map(|f| (f, true))
        .chain(c.actions.iter().map(|f| (f, false)))
        // Player Stat refuses the hero statistics (row 2h): Player Hero
        // Stat hosts every statistic.
        .filter(|(f, _)| !(f.ident == "player_stat" && c.enums[e.0 as usize].name == "Statistic"))
        .find_map(|(f, is_value)| {
            f.params
                .iter()
                .position(|p| p.ty.base == BaseTy::Literal(e) && p.ty.depth == 0)
                .map(|k| (f, is_value, k))
        })
}

/// Which of [`action_lines`] is the action itself.
pub(crate) fn action_line(ident: &str) -> usize {
    match ident {
        "else_if" | "else" | "end" | "break" | "continue" => 1,
        _ => 0,
    }
}

/// An action as the actions of a rule: control flow inside a block the
/// game accepts (an `Else` needs its `If`, a `Break` its loop).
fn action_lines(f: &Func, lit: Option<(usize, &str)>) -> Vec<String> {
    let x = call(f, lit);
    let s = |v: &[&str]| v.iter().map(|l| l.to_string()).collect::<Vec<_>>();
    match f.ident {
        "if" | "while" | "for_global_var" | "for_player_var" => vec![x, "End".into()],
        "else_if" | "else" => s(&["If(Global.p0)"])
            .into_iter()
            .chain([x, "End".into()])
            .collect(),
        "end" => vec!["If(Global.p0)".into(), x],
        "break" | "continue" => s(&["While(Global.p0)"])
            .into_iter()
            .chain([x, "End".into()])
            .collect(),
        _ => vec![x],
    }
}

/// Keys whose rule name the game refuses, and the name the probe writes
/// instead. The game's text filter refuses a rule name that holds a word
/// it filters: `c:Statistic:ShotsHit` holds "sHit" (statistic sitting
/// 2026-12-08: "Invalid comment after 'rule('"; a HUD string showed
/// "SHOT****"). The aligner maps each name back to its key.
pub const RULE_NAMES: &[(&str, &str)] = &[("c:Statistic:ShotsHit", "c:Statistic:ShotsThatHit")];

/// The rule name the probe writes for `key`.
pub fn rule_name(key: &str) -> &str {
    RULE_NAMES
        .iter()
        .find(|(k, _)| *k == key)
        .map_or(key, |(_, n)| n)
}

/// The key of the rule the probe names `name`: the inverse of [`rule_name`].
pub fn rule_key(name: &str) -> &str {
    RULE_NAMES
        .iter()
        .find(|(_, n)| *n == name)
        .map_or(name, |(k, _)| k)
}

/// A rule with one event and its actions, as the game writes it.
fn rule(out: &mut String, name: &str, event: &[&str], conditions: &[String], actions: &[String]) {
    let name = rule_name(name);
    let _ = writeln!(out, "rule(\"{name}\")\n{{\n\tevent\n\t{{");
    for e in event {
        let _ = writeln!(out, "\t\t{e};");
    }
    let _ = writeln!(out, "\t}}");
    if !conditions.is_empty() {
        let _ = writeln!(out, "\n\tconditions\n\t{{");
        for c in conditions {
            let _ = writeln!(out, "\t\t{c};");
        }
        let _ = writeln!(out, "\t}}");
    }
    let _ = writeln!(out, "\n\tactions\n\t{{");
    for a in actions {
        if a.starts_with('"') {
            let _ = writeln!(out, "\t\t{a}");
        } else {
            let _ = writeln!(out, "\t\t{a};");
        }
    }
    let _ = writeln!(out, "\t}}\n}}\n");
}

const GLOBAL: &[&str] = &["Ongoing - Global"];

/// The variables and subroutine every paste declares, so its arguments
/// have names, and (for the extension constants) the extensions they need.
fn header(extensions: &BTreeSet<&str>) -> String {
    let mut out = String::new();
    if !extensions.is_empty() {
        let _ = writeln!(out, "settings\n{{\n\textensions\n\t{{");
        for e in extensions {
            let _ = writeln!(out, "\t\t{e}");
        }
        let _ = writeln!(out, "\t}}\n}}\n");
    }
    let _ = writeln!(out, "variables\n{{\n\tglobal:");
    for k in 0..VARS {
        let _ = writeln!(out, "\t\t{k}: p{k}");
    }
    let _ = writeln!(out, "\t\t{VARS}: out\n\n\tplayer:");
    for k in 0..VARS {
        let _ = writeln!(out, "\t\t{k}: p{k}");
    }
    let _ = writeln!(out, "}}\n\nsubroutines\n{{\n\t0: p0\n}}\n");
    out
}

fn actions() -> String {
    let mut out = header(&BTreeSet::new());
    for f in &catalog().actions {
        rule(
            &mut out,
            &format!("a:{}", f.ident),
            GLOBAL,
            &[],
            &action_lines(f, None),
        );
    }
    out
}

/// Values that read the event (`Event Player`, `Attacker`, ...) or not.
fn values(context: bool) -> String {
    let mut out = header(&BTreeSet::new());
    for f in catalog()
        .values
        .iter()
        // Values only tests use are no elements of the game.
        .filter(|f| f.tags.has(Tags::CTX) == context && !f.tags.has(Tags::TEST))
    {
        rule(
            &mut out,
            &format!("v:{}", f.ident),
            GLOBAL,
            &[],
            &[format!("Set Global Variable(out, {})", call(f, None))],
        );
    }
    out
}

/// Each enum constant, in the first value (else action) that takes its
/// enum; the event filters in an event. `extensions` chooses the constants
/// that need a Workshop Extension, or those that need none.
fn constants(extensions: bool) -> String {
    let c = catalog();
    let mut body = String::new();
    let mut needed = BTreeSet::new();
    for (i, e) in c.enums.iter().enumerate() {
        let id = crate::EnumId(i as u16);
        let host = host_of(id);
        for (j, v) in e.variants.iter().enumerate() {
            let ext = c.extension_of(id, j as u16);
            if ext.is_some() != extensions {
                continue;
            }
            needed.extend(ext);
            let name = format!("c:{}:{}", e.name, v.ident);
            match (host, e.name) {
                (Some((f, true, k)), _) => rule(
                    &mut body,
                    &name,
                    GLOBAL,
                    &[],
                    &[format!(
                        "Set Global Variable(out, {})",
                        call(f, Some((k, v.wname)))
                    )],
                ),
                (Some((f, false, k)), _) => {
                    rule(
                        &mut body,
                        &name,
                        GLOBAL,
                        &[],
                        &action_lines(f, Some((k, v.wname))),
                    );
                }
                (None, "EventTeam") => {
                    let ev = ["Ongoing - Each Player", v.wname, "All"];
                    rule(
                        &mut body,
                        &name,
                        &ev,
                        &[],
                        &["Wait(1, Ignore Condition)".into()],
                    );
                }
                (None, "PlayerSlot") => {
                    let ev = ["Ongoing - Each Player", "All", v.wname];
                    rule(
                        &mut body,
                        &name,
                        &ev,
                        &[],
                        &["Wait(1, Ignore Condition)".into()],
                    );
                }
                (None, _) => {}
            }
        }
    }
    header(&needed) + &body
}

fn events() -> String {
    let mut out = header(&BTreeSet::new());
    for e in &catalog().events {
        // A subroutine rule names its subroutine.
        let ev: Vec<&str> = if e.player {
            vec![e.wname, "All", "All"]
        } else if e.ident == "subroutine" {
            vec![e.wname, "p0"]
        } else {
            vec![e.wname]
        };
        rule(
            &mut out,
            &format!("ev:{}", e.ident),
            &ev,
            &[],
            &["Wait(1, Ignore Condition)".into()],
        );
    }
    out
}

/// What every paste shares besides elements: the condition block and its
/// comparisons, the Boolean and null constants, how numbers are written,
/// assignments and their compound forms, comments and disabled rules.
fn syntax() -> String {
    let mut out = header(&BTreeSet::new());
    let conditions: Vec<String> = [
        "Global.p0 == True",
        "Global.p1 != False",
        "Global.p2 < 1.5",
        "Global.p3 <= -0.25",
        "Global.p4 > 1000000",
        "Global.p5 >= 0.001",
        "Event Player.p6 == Null",
        // The same condition disabled: the difference is the keyword.
        "disabled Event Player.p6 == Null",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let actions: Vec<String> = [
        "\"k:comment\"",
        "Global.out = 12345.678",
        "Global.out += 1",
        "Global.out -= 2",
        "Global.out *= 3",
        "Global.out /= 4",
        // The same action disabled: the difference is the keyword.
        "disabled Global.out /= 4",
        "Event Player.p7 = Vector(1.5, -2.25, 3)",
        "Global.p8[2] = 0.5",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    rule(
        &mut out,
        "k:syntax",
        &["Ongoing - Each Player", "All", "All"],
        &conditions,
        &actions,
    );
    let _ = write!(out, "disabled ");
    rule(
        &mut out,
        "k:disabled",
        GLOBAL,
        &[],
        &["Global.out = 1".into()],
    );
    out
}

/// The values the game refuses outside an array callback.
pub(crate) const ARRAY_WRAPPED: &[&str] = &["current_array_element", "current_array_index"];

/// `paste` with the array values wrapped for a preset. A client in another
/// text language takes a mode only as a saved preset (it refuses Import
/// Settings and a Workshop paste of English text), and a mode with a
/// script error cannot be saved (sitting 2026-12-07, row 2h). The game
/// refuses `Current Array Element` and `Current Array Index` outside an
/// array, so each rule `Set Global Variable(out, <value>);` of theirs
/// becomes `Set Global Variable(out, Mapped Array(Global.p0, <value>));`;
/// [`align`] takes the value out of exactly that wrapper again. Nothing
/// else changes.
///
/// An error if the catalog has no `Mapped Array` or either value, or if
/// `paste` does not hold the rule of each value exactly once.
///
/// The mode pasted in that sitting was made by hand, not by this
/// function: besides this change it holds every paste in one mode, drops
/// the rules the game refused and adds events with the event values
/// (`C:\OverRust-durable\evidence\sitting-2026-12-05\variants\combined-rules-v7.ow`,
/// steps in `CHANGES.txt` beside it).
pub fn preset_variant(paste: &str) -> Result<String, String> {
    let c = catalog();
    let wname = |ident: &str| {
        c.values
            .iter()
            .find(|f| f.ident == ident)
            .map(|f| f.wname)
            .ok_or_else(|| format!("the catalog has no `{ident}`"))
    };
    let mapped = wname("mapped_array")?;
    let mut out = paste.to_string();
    for ident in ARRAY_WRAPPED {
        let v = wname(ident)?;
        let plain = format!("Set Global Variable(out, {v});");
        match out.matches(&plain).count() {
            1 => {}
            n => return Err(format!("the paste holds `{plain}` {n} times, not once")),
        }
        out = out.replace(
            &plain,
            &format!("Set Global Variable(out, {mapped}(Global.p0, {v}));"),
        );
    }
    Ok(out)
}

/// The probe pastes with [`preset_variant`] applied to the one that holds
/// the array values; the others are unchanged. An error unless exactly one
/// paste holds them.
pub fn preset_probes() -> Result<Vec<Paste>, String> {
    let mut pastes = locale_probes();
    let holds = |p: &Paste| preset_variant(&p.text).is_ok();
    let at: Vec<usize> = (0..pastes.len()).filter(|&i| holds(&pastes[i])).collect();
    let [i] = at[..] else {
        return Err(format!(
            "{} pastes hold the array values, not one",
            at.len()
        ));
    };
    pastes[i].text = preset_variant(&pastes[i].text)?;
    Ok(pastes)
}

/// Every probe paste, in the order the user pastes them.
pub fn locale_probes() -> Vec<Paste> {
    vec![
        Paste {
            file: "1-syntax.ow",
            text: syntax(),
        },
        Paste {
            file: "2-events.ow",
            text: events(),
        },
        Paste {
            file: "3-actions.ow",
            text: actions(),
        },
        Paste {
            file: "4-values.ow",
            text: values(false),
        },
        Paste {
            file: "5-event-values.ow",
            text: values(true),
        },
        Paste {
            file: "6-constants.ow",
            text: constants(false),
        },
        Paste {
            file: "7-extension-constants.ow",
            text: constants(true),
        },
    ]
}
