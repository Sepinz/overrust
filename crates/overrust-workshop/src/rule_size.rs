//! The size of a rule as the game measures it (Script Diagnostics, "size of
//! largest rule"), which the game limits to under 98 KB per rule.
//!
//! The game's figure is not the rule's text (29,025 bytes of text measured
//! 72 KB) and not the element count (two rules of 2,611 and 2,654 elements
//! measured 78 and 72 KB, one of 5,546 measured 101). It follows what the
//! rule is made of, by kind: a number literal, a variable read, a call of a
//! value, an enum literal, a string, and an action each cost their own
//! number of bytes.
//!
//! **This model is provisional.** It is fitted (non-negative least squares
//! on relative error, see `evidence/rsize-2026-12-12/fit4.py`) to 22
//! readings of the game: the five large pastes of [`POINTS`] A to D and G,
//! and the 17 probes of [`PROBES`] (`verify/rulesize/k-*.ow`, one kind
//! each, two sizes, read 2026-12-12), and checked against rules the game
//! accepted (E, F) and probes it refused (a lower bound). Its residuals
//! are within 2%. What the readings cannot separate has a wider error: the
//! cost of a global variable read rests on points A, B, C and G and on the
//! refused probes (which give only a lower bound), and no reading isolates
//! a bare variable name. Whether a "KB" is 1000 or 1024 bytes, and how the
//! game rounds the figure, are not known: the model is in the game's own
//! displayed unit. The game's refusal of a rule too large is the message
//! "CUSTOM GAME SETTINGS TOO LARGE" on import; Script Diagnostics then
//! repeats it, with no figure.
//!
//! Leaving one reading out of the fit, the prediction for it lands within
//! 0.979 to 1.023; leaving out a whole kind it can be 15% under the game's
//! figure (see [`MARGIN`]).
//!
//! History: a first model by elements and actions fitted four readings but
//! called `promo-o9`'s rule 139 KB (it measured 95); the second fitted
//! numbers, values and enum literals to the four readings and guessed the
//! rest, and was 40% to 3x off for references and actions (probe readings,
//! 2026-12-12). This third model has a cost for each kind.

use crate::count::Counter;
use crate::graph::Memo;
use crate::ir::{Expr, ExprId, Program, Rule, Stmt};

/// The game refuses a rule of this size (in the game's KB) or more. Read
/// from the diagnostics page: "Each rule must be less than 98 KB". A rule
/// of 101 KB was refused (2026-12-11); one of 78 KB loaded.
pub const RULE_LIMIT_KB: f64 = 98.0;

/// Bytes per number literal.
pub const BYTES_PER_NUMBER: f64 = 30.3;
/// Bytes per call of a value, `Array(..)`, `Add(..)`, `Event Player`.
pub const BYTES_PER_VALUE: f64 = 16.2;
/// Bytes per bare enum literal (`All Teams`, `Ignore Condition`).
pub const BYTES_PER_LITERAL: f64 = 23.2;
/// Bytes per global variable read (`Global.x`).
pub const BYTES_PER_GLOBAL: f64 = 37.5;
/// Bytes per player variable read (`p.x`, without the player expression).
pub const BYTES_PER_PLAYER_VARIABLE: f64 = 30.8;
/// Bytes per bare variable or subroutine name (an assignment's target).
pub const BYTES_PER_REFERENCE: f64 = 34.4;
/// Bytes per custom string, and per byte of its text.
pub const BYTES_PER_TEXT: f64 = 13.3;
pub const BYTES_PER_TEXT_BYTE: f64 = 1.0;
/// Bytes per byte of an action comment.
pub const BYTES_PER_COMMENT_BYTE: f64 = 0.95;
/// Bytes per action or condition itself.
pub const BYTES_PER_STEP: f64 = 9.6;

/// The code of the warning; `#[allow(W0503)]` on a rule silences it (the
/// only warning outside the static analysis that `#[allow]` takes).
pub const WARNING_CODE: &str = "W0503";

/// The factor between the estimate and the figure the warning compares with
/// the limit. The fit's residuals are within 2% (the largest shortfall is
/// 2%, point A); leaving out one reading, the predictions land within
/// 0.979 to 1.023 of it; and if the game truncates the figure it shows
/// instead of rounding it, point A is about 3% under. The margin is 5%.
/// It does NOT cover a kind of rule with few readings: leaving out a whole
/// kind (`scripts/loo.py` in the review), the prediction for the rules of
/// that kind is up to 15% over the estimate (disabled actions 0.845; the
/// large pastes C and D 0.91). Global reads, player reads, comments and
/// bare names rest on one reading or on mixed pastes, so a rule dominated by
/// one of them (about 2,500 global reads, or 2,150 `Call Subroutine`) can be
/// refused without a warning until the `k2-*` readings arrive.
/// `promo-o9`'s rule (point G) loaded at 95 KB, estimate 95.5: it is
/// flagged, as near the limit.
pub const MARGIN: f64 = 1.05;

/// What a rule is made of, as far as the model tells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    /// Number literals.
    pub numbers: u32,
    /// Calls of a value.
    pub values: u32,
    /// Bare enum literals.
    pub literals: u32,
    /// Global variable reads (`Global.x`, 2 elements in the game's count).
    pub globals: u32,
    /// Player variable reads (`p.x`, not counting the player expression).
    pub players: u32,
    /// Bare variable and subroutine names (the target of an assignment).
    pub references: u32,
    /// Custom strings and the bytes of their text.
    pub texts: u32,
    pub text_bytes: u32,
    /// Bytes of action comments.
    pub comment_bytes: u32,
    /// Actions and conditions, as [`crate::count`] counts them (an `End` or
    /// `Else` is an action).
    pub steps: u32,
}

impl Shape {
    /// The shape of `r`, an expression counted where it is used (an
    /// expression held once and used twice is two).
    #[must_use]
    pub fn of(p: &Program, r: &Rule) -> Shape {
        let mut s = Shape::default();
        let c = Counter::new(p).rule(r);
        s.steps = c.actions + c.conditions;
        for &cond in &r.conditions {
            s.expr(p, cond);
        }
        s.block(p, &r.actions);
        s
    }

    fn expr(&mut self, p: &Program, id: ExprId) {
        *self = self.plus(&Shape::within(p, id, &mut Memo::default()));
    }

    /// The shape of one expression; no count goes past `u32::MAX`.
    fn within(p: &Program, id: ExprId, known: &mut Memo<ExprId, Shape>) -> Shape {
        if let Some(s) = known.get(id) {
            return s;
        }
        let mut s = Shape::default();
        match p.expr(id) {
            Expr::Num(_) => s.numbers = 1,
            Expr::Text(t) => {
                s.texts = 1;
                s.text_bytes = u32::try_from(t.len()).unwrap_or(u32::MAX);
            }
            Expr::Value(_, args) => {
                s.values = 1;
                for &a in args.iter() {
                    s = s.plus(&Shape::within(p, a, known));
                }
            }
            Expr::Literal(..) => s.literals = 1,
            Expr::VarRef(..) | Expr::SubRef(_) => s.references = 1,
            Expr::Global(_) => s.globals = 1,
            Expr::Player(pl, _) => {
                s.players = 1;
                s = s.plus(&Shape::within(p, *pl, known));
            }
        }
        known.keep(id, s)
    }

    fn plus(&self, o: &Shape) -> Shape {
        Shape {
            numbers: self.numbers.saturating_add(o.numbers),
            values: self.values.saturating_add(o.values),
            literals: self.literals.saturating_add(o.literals),
            globals: self.globals.saturating_add(o.globals),
            players: self.players.saturating_add(o.players),
            references: self.references.saturating_add(o.references),
            texts: self.texts.saturating_add(o.texts),
            text_bytes: self.text_bytes.saturating_add(o.text_bytes),
            comment_bytes: self.comment_bytes.saturating_add(o.comment_bytes),
            steps: self.steps.saturating_add(o.steps),
        }
    }

    fn block(&mut self, p: &Program, b: &[Stmt]) {
        for s in b {
            match s {
                Stmt::Action { args, comment, .. } => {
                    if let Some(c) = comment {
                        self.comment_bytes += u32::try_from(c.len()).unwrap_or(u32::MAX);
                    }
                    for &a in args.iter() {
                        self.expr(p, a);
                    }
                }
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    self.expr(p, *cond);
                    self.block(p, then);
                    for (e, body) in elifs {
                        self.expr(p, *e);
                        self.block(p, body);
                    }
                    if let Some(body) = els {
                        self.block(p, body);
                    }
                }
                Stmt::While { cond, body, .. } => {
                    self.expr(p, *cond);
                    self.block(p, body);
                }
                Stmt::For {
                    player,
                    start,
                    stop,
                    step,
                    body,
                    ..
                } => {
                    for &e in [start, stop, step].into_iter().chain(player.as_ref()) {
                        self.expr(p, e);
                    }
                    self.block(p, body);
                }
            }
        }
    }
}

/// The model's figure for a rule of shape `s`, in the game's KB.
#[must_use]
pub fn estimate_kb(s: &Shape) -> f64 {
    (f64::from(s.numbers) * BYTES_PER_NUMBER
        + f64::from(s.values) * BYTES_PER_VALUE
        + f64::from(s.literals) * BYTES_PER_LITERAL
        + f64::from(s.globals) * BYTES_PER_GLOBAL
        + f64::from(s.players) * BYTES_PER_PLAYER_VARIABLE
        + f64::from(s.references) * BYTES_PER_REFERENCE
        + f64::from(s.texts) * BYTES_PER_TEXT
        + f64::from(s.text_bytes) * BYTES_PER_TEXT_BYTE
        + f64::from(s.comment_bytes) * BYTES_PER_COMMENT_BYTE
        + f64::from(s.steps) * BYTES_PER_STEP)
        / 1000.0
}

/// Each rule's [`estimate_kb`], largest first (ties in the program's
/// order): what `overrust stats` lists against [`RULE_LIMIT_KB`].
#[must_use]
pub fn by_rule(p: &Program) -> Vec<(String, f64)> {
    let mut v: Vec<(String, f64)> = p
        .rules
        .iter()
        .map(|r| (r.name.to_string(), estimate_kb(&Shape::of(p, r))))
        .collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    v
}

/// The estimate with the [`MARGIN`], which the warning compares with the
/// limit. Provisional: not an upper bound for rules of kinds the readings
/// do not cover.
#[must_use]
pub fn bound_kb(s: &Shape) -> f64 {
    estimate_kb(s) * MARGIN
}

/// Whether the rule may be refused for its size: the estimate with the
/// margin reaches the limit. A rule it flags may still load, and one it
/// does not flag may still be refused.
#[must_use]
pub fn may_exceed_limit(s: &Shape) -> bool {
    bound_kb(s) >= RULE_LIMIT_KB
}

/// One reading of the game: a rule that was pasted, with its shape and
/// what the game said.
#[derive(Debug)]
pub struct Point {
    pub id: &'static str,
    /// The paste, and where the reading is recorded.
    pub source: &'static str,
    pub rule: &'static str,
    /// Elements of the rule as [`crate::count`] counts them, for reference;
    /// the model does not use them.
    pub elements: u32,
    pub shape: Shape,
    pub game: Reading,
}

/// What the game said of a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// The paste's largest rule measured this many KB (a whole number, as
    /// the game shows it; whether it rounds or cuts is not known).
    Largest(u32),
    /// The rule was accepted: its figure is below the limit.
    Accepted,
    /// The game refused the paste ("CUSTOM GAME SETTINGS TOO LARGE") and
    /// gave no figure: the rule is at least the limit (assumed: the
    /// refusal is for the rule's size).
    Refused,
}

/// A shape from its counts, in the order of [`Shape`]'s fields
/// (numbers, values, literals, globals, players, references, texts,
/// text bytes, comment bytes, steps).
#[allow(clippy::too_many_arguments)]
const fn shape(
    numbers: u32,
    values: u32,
    literals: u32,
    globals: u32,
    players: u32,
    references: u32,
    texts: u32,
    text_bytes: u32,
    comment_bytes: u32,
    steps: u32,
) -> Shape {
    Shape {
        numbers,
        values,
        literals,
        globals,
        players,
        references,
        texts,
        text_bytes,
        comment_bytes,
        steps,
    }
}

/// The large pastes, with the pastes in `verify/rulesize/points/`. Each
/// rule is the largest of its paste, counted by [`Shape::of`]; each paste's
/// total element count was checked against Script Diagnostics' in the
/// evidence the point cites.
pub static POINTS: &[Point] = &[
    Point {
        id: "A",
        source: "verify/verify.ow at fdafb58 (2713 elements, as Script Diagnostics counted them), row 1 of sitting 2026-12-09: evidence/sitting-2026-12-09/NOTES.md; the same 78 KB on 2026-12-05 (evidence/sitting-2026-12-05/observed/row1-verify.txt)",
        rule: "OverRust verification",
        elements: 2611,
        shape: shape(313, 1206, 713, 348, 3, 228, 139, 4278, 0, 434),
        game: Reading::Largest(78),
    },
    Point {
        id: "B",
        source: "bench/ingame/outline/outline.ow at 4506f20 (phase3/bench), sitting 2026-12-12 (evidence/sitting-2026-12-12/NOTES.md: largest rule 72 KB; the README had estimated 29 KB, the rule's text)",
        rule: "OverRust outline verification",
        elements: 2654,
        shape: shape(401, 1066, 606, 343, 0, 174, 110, 4921, 0, 360),
        game: Reading::Largest(72),
    },
    Point {
        id: "C",
        source: "compressed.ow at a368301 (6423 elements), follow-up 2026-12-11: evidence/followup-2026-12-11/NOTES.md (101 KB, refused: \"custom game settings too large\")",
        rule: "Rows",
        elements: 5546,
        shape: shape(2172, 985, 19, 66, 0, 103, 104, 8925, 0, 123),
        game: Reading::Largest(101),
    },
    Point {
        id: "D",
        source: "compressed.ow split at 739dd15 (6443 elements, sha256 693727ab...), rerun 2026-12-11: evidence/followup-2026-12-11/rerun-2s/NOTES.md (largest rule 43 KB; which of Rows 1 to 3 is the largest is not shown: the model says Rows 3)",
        rule: "Rows 3",
        elements: 2631,
        shape: shape(1189, 188, 4, 26, 0, 23, 16, 1439, 0, 26),
        game: Reading::Largest(43),
    },
    Point {
        id: "E",
        source: "verify/widths.ow (6906 elements) imported 2026-12-10 (evidence/followup-2026-12-11/NOTES.md: 55.7 KB paste imported fine); the figure was not read",
        rule: "OverRust: initialize globals",
        elements: 2445,
        shape: shape(0, 1849, 0, 66, 0, 9, 462, 25151, 0, 9),
        game: Reading::Accepted,
    },
    Point {
        id: "F",
        source: "debug.ow at a368301 (5029 elements) ran 2026-12-11 (evidence/followup-2026-12-11/NOTES.md, 2q D10); the figure was not read",
        rule: "Lists",
        elements: 4843,
        shape: shape(395, 2562, 307, 400, 0, 1, 514, 2401, 0, 16),
        game: Reading::Accepted,
    },
    Point {
        id: "G",
        source: "promo-o9 (3,924 elements; sitting 2026-12-12 r1/promo-o9.ow, which read 95 KB and loaded: coordinator's message with the probe readings; also loaded 2026-12-10 in the German client, evidence/batch-2026-12-09b/NOTES.md). The paste kept is the English control of 5bd6247 (3,923 elements, the same rule)",
        rule: "OverRust v0.9 promotion audit O9",
        elements: 3553,
        shape: shape(451, 975, 485, 704, 0, 485, 36, 1828, 0, 989),
        game: Reading::Largest(95),
    },
];

/// The probes of `verify/rulesize/k-*.ow`, read in game 2026-12-12
/// (evidence/sitting-2026-12-12/pastes/rulesize/READINGS.tsv, all 23
/// hashes equal to MANIFEST.tsv 6991d378): the file, and what the game
/// said. `k-dcond-*` (disabled conditions, which the reader drops) read 38
/// and 81 KB, about what a condition of that shape costs as modelled (a
/// condition is a step, a call, a read, a number and an enum literal), so
/// disabled conditions of written text cost as the model says; compiled
/// output has none, so it matters only for a future check of `.ow` text. A probe the game refused ("CUSTOM GAME
/// SETTINGS TOO LARGE") gave no figure: it is a lower bound of 98.
pub static PROBES: &[(&str, Reading)] = &[
    ("k-empty.ow", Reading::Largest(0)),
    ("k-acts-a.ow", Reading::Largest(13)),
    ("k-acts-b.ow", Reading::Largest(27)),
    ("k-vals-a.ow", Reading::Largest(35)),
    ("k-vals-b.ow", Reading::Largest(75)),
    ("k-lits-a.ow", Reading::Largest(32)),
    ("k-lits-b.ow", Reading::Largest(70)),
    ("k-strs-a.ow", Reading::Largest(39)),
    ("k-strs-b.ow", Reading::Largest(82)),
    ("k-strl-a.ow", Reading::Largest(39)),
    ("k-strl-b.ow", Reading::Largest(83)),
    ("k-deep-a.ow", Reading::Largest(39)),
    ("k-deep-b.ow", Reading::Largest(83)),
    ("k-cmt-a.ow", Reading::Largest(40)),
    ("k-cmt-b.ow", Reading::Largest(86)),
    ("k-dact-a.ow", Reading::Largest(42)),
    ("k-dact-b.ow", Reading::Largest(89)),
    ("k-refp-a.ow", Reading::Largest(63)),
    ("k-refp-b.ow", Reading::Refused),
    ("k-refg-a.ow", Reading::Refused),
    ("k-refg-b.ow", Reading::Refused),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The estimate is within the fit's residual of each reading, and the
    /// figure the warning compares (with the margin) is not under it.
    ///
    /// Self-referential: the model was fitted to these points, so this
    /// shows that the table and the model agree and what the residuals
    /// are, not that the model predicts.
    #[test]
    fn the_estimate_is_within_the_residual_of_each_reading() {
        for p in POINTS {
            if let Reading::Largest(kb) = p.game {
                let (kb, e) = (f64::from(kb), estimate_kb(&p.shape));
                assert!(
                    (e - kb).abs() <= (0.03 * kb).max(1.0),
                    "{}: {e:.1} vs {kb}",
                    p.id
                );
                assert!(bound_kb(&p.shape) >= kb, "{}: {e:.1} vs {kb}", p.id);
            }
        }
    }

    /// A rule the game accepted is not estimated over the limit.
    ///
    /// Self-referential: these rules were constraints of the fit.
    #[test]
    fn an_accepted_rule_is_not_estimated_over_the_limit() {
        for p in POINTS {
            if p.game == Reading::Accepted {
                assert!(estimate_kb(&p.shape) < RULE_LIMIT_KB, "{}", p.id);
            }
        }
    }

    /// Self-referential (the points are the fit's own): the threshold, a
    /// rule the game refused, rules it loaded far from the limit, and G
    /// (`promo-o9`, 95 KB, loaded), which is flagged as near the limit.
    #[test]
    fn the_warning_starts_at_the_threshold() {
        let by_id = |id: &str| POINTS.iter().find(|p| p.id == id).unwrap();
        assert!(may_exceed_limit(&by_id("C").shape));
        for id in ["A", "B", "D", "E", "F"] {
            assert!(!may_exceed_limit(&by_id(id).shape), "{id}");
        }
        assert!(may_exceed_limit(&by_id("G").shape));
        // The warning starts at the limit divided by the margin.
        let at = |kb: f64| Shape {
            numbers: (kb * 1000.0 / BYTES_PER_NUMBER) as u32,
            ..Shape::default()
        };
        assert!(!may_exceed_limit(&at(RULE_LIMIT_KB / MARGIN - 1.0)));
        assert!(may_exceed_limit(&at(RULE_LIMIT_KB / MARGIN + 0.5)));
    }
}
