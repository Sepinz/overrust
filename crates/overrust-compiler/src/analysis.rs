//! The static analysis (`overrust_workshop::analysis`) as diagnostics.
//!
//! `compile` runs it on the final program and reports proven and possible
//! findings as warnings; heuristic ones only when asked (`analyze --all`,
//! the language server as hints). `#[allow(W06xx)]` on a rule or function
//! silences a code inside it.

use overrust_syntax::{Diagnostic, Diagnostics, Severity, Span};
use overrust_workshop::Program;
use overrust_workshop::analysis::{self, Confidence, Finding};

/// Which findings `compile` reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Level {
    /// None (and the analysis does not run).
    Off,
    /// Proven and possible findings.
    #[default]
    Default,
    /// Heuristic findings too.
    All,
}

/// What the analysis was given and found, for `analyze`.
#[derive(Clone, Debug, Default)]
pub struct Summary {
    /// Rules analysed.
    pub rules: usize,
    /// Each rule's heaviest wait-free stretch, heaviest first: rule name,
    /// work units (infinite when a loop's length is unknown), where.
    pub stretches: Vec<(String, f64, Span)>,
}

/// A code silenced over a span (`#[allow(...)]` on the item there).
pub type Allow = (Span, &'static str);

pub struct Input<'a> {
    pub level: Level,
    pub tick_budget: f64,
    pub simulate: Option<analysis::Simulate>,
    pub user_globals: Option<Vec<bool>>,
    pub user_players: Option<Vec<bool>>,
    pub allows: &'a [Allow],
    /// Measure the heaviest stretches (`analyze` lists them).
    pub stretches: bool,
}

pub fn run(p: &Program, input: Input<'_>, diags: &mut Diagnostics) -> Summary {
    if input.level == Level::Off {
        return Summary::default();
    }
    let opts = analysis::Options {
        tick_budget: input.tick_budget,
        user_globals: input.user_globals,
        user_players: input.user_players,
        simulate: input.simulate,
        heuristics: input.level == Level::All,
        stretches: input.stretches,
        ..analysis::Options::default()
    };
    let report = analysis::analyze(p, &opts);
    for f in &report.findings {
        if f.confidence == Confidence::Heuristic && input.level != Level::All {
            continue;
        }
        let d = diagnostic(p, f);
        // Inside the item, or in code inlined into a rule it covers.
        let rule = p.rules.get(f.rule).and_then(|r| r.origin);
        let allowed = input.allows.iter().any(|&(sp, code)| {
            let covers = |lo: u32| sp.lo <= lo && lo < sp.hi;
            code == f.code && (covers(d.span.lo) || rule.is_some_and(|o| covers(o.lo)))
        });
        if !allowed {
            diags.push(d);
        }
    }
    Summary {
        rules: p.rules.iter().filter(|r| !r.disabled).count(),
        stretches: report
            .stretches
            .iter()
            .map(|s| {
                (
                    p.rules[s.rule].name.clone(),
                    s.work,
                    span_of(p, s.rule, s.at),
                )
            })
            .collect(),
    }
}

fn span_of(p: &Program, rule: usize, at: overrust_workshop::Src) -> Span {
    p.origin_of(at)
        .map(|o| o.span)
        .or(p.rules.get(rule).and_then(|r| r.origin))
        .unwrap_or(Span::DUMMY)
}

fn diagnostic(p: &Program, f: &Finding) -> Diagnostic {
    let severity = if f.confidence == Confidence::Heuristic {
        Severity::Note
    } else {
        Severity::Warning
    };
    let span = span_of(p, f.rule, f.at);
    let mut d = Diagnostic::new(severity, f.code, f.message.clone(), span)
        .with_confidence(f.confidence.name());
    if span == Span::DUMMY {
        d = d.with_note(format!("in rule `{}`", p.rules[f.rule].name));
    }
    for r in &f.related {
        let s = span_of(p, r.rule, r.at);
        if s != Span::DUMMY && s != span {
            d = d.with_secondary(s, r.label.clone());
        } else {
            d = d.with_note(r.label.clone());
        }
    }
    for n in &f.notes {
        d = d.with_note(n.clone());
    }
    for h in &f.help {
        d = d.with_help(h.clone());
    }
    d
}
