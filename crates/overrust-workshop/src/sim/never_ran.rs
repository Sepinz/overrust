//! The rules a run says nothing about: their event never happened in it.
//!
//! The default world has no bots and nobody leaves it, so a rule on
//! `Player Left Match` never runs there, and a comparison of two programs
//! that differ only in such a rule finds them the same. A run cannot tell
//! the user that the rule is right; it can say that it did not look.

use super::Outcome;
use crate::ir::{EventHeader, Program};

/// A rule whose event never happened (or, for an `Ongoing - Each Player`
/// rule, whose filter no player matched).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeverRan {
    /// Its place in the program's rules.
    pub index: usize,
    pub rule: String,
    /// The event, as the game names it.
    pub event: &'static str,
    /// Whether the rule has a team, slot or hero filter, which may be why.
    pub filtered: bool,
}

/// The enabled player rules of `p` that were never checked in any of its
/// runs `outs`, in list order. Every event that reaches a rule makes it
/// check its conditions, so no check means no event. A rule whose event
/// happened but whose conditions were false is not listed.
pub fn never_ran(p: &Program, outs: &[&Outcome]) -> Vec<NeverRan> {
    let catalog = overrust_catalog::catalog();
    p.rules
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.disabled && !r.actions.is_empty())
        .filter(|&(i, _)| {
            outs.iter()
                .all(|o| o.rules.get(i).is_none_or(|w| w.condition_checks == 0))
        })
        .filter_map(|(index, r)| match &r.event {
            EventHeader::Player {
                event,
                team,
                player,
            } => Some(NeverRan {
                index,
                rule: r.name.to_string(),
                event: catalog.event(*event).wname,
                filtered: &**team != "All" || &**player != "All",
            }),
            _ => None,
        })
        .collect()
}

/// The note the reports print (on standard error, so that the report
/// itself is what it was), or `None` if every rule's event happened.
/// `limit` rules are named.
pub fn note(rules: &[NeverRan], limit: usize) -> Option<String> {
    let first = rules.len().min(limit);
    if first == 0 {
        return None;
    }
    let named: Vec<String> = rules[..first]
        .iter()
        .map(|r| {
            let filter = if r.filtered { ", filtered" } else { "" };
            format!("\"{}\" ({}{filter})", r.rule, r.event)
        })
        .collect();
    let more = match rules.len() - first {
        0 => String::new(),
        n => format!(", {n} more"),
    };
    let (rule, its) = if rules.len() == 1 {
        ("rule's", "it")
    } else {
        ("rules'", "them")
    };
    Some(format!(
        "{} {rule} event never happened, so the run says nothing about {its}: {}{more}",
        rules.len(),
        named.join(", ")
    ))
}
