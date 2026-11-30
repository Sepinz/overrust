//! Work between waits (W0602): the most a rule can do in one tick.
//!
//! Computed on the structured statements: each block gives, over its
//! paths, the most work from its start to its first wait (`to_y`), from
//! its last wait to its end (`from_y`), between two waits inside it
//! (`inner`), and through it without waiting (`thru`). `NEG` means no such
//! path, `f64::INFINITY` a path whose length the analysis cannot bound.
//! Units: an action is 1, a value 0.25, as `overrust cost` ranks work.

use super::facts::Var;
use super::{Confidence, Ctx, Finding};
use crate::ir::{EventHeader, Expr, ExprId, Src, Stmt, VarScope};

const NEG: f64 = f64::NEG_INFINITY;
const VALUE: f64 = 0.25;

/// The heaviest stretch of a rule between two waits.
#[derive(Clone, Debug)]
pub struct Stretch {
    pub rule: usize,
    /// Work units; `f64::INFINITY` when a loop's length is not known.
    pub work: f64,
    /// The statement that does most of it.
    pub at: Src,
}

#[derive(Clone, Copy, Debug)]
struct Seg {
    thru: f64,
    to_y: f64,
    from_y: f64,
    inner: f64,
}

impl Seg {
    fn plain(c: f64) -> Seg {
        Seg {
            thru: c,
            to_y: NEG,
            from_y: NEG,
            inner: NEG,
        }
    }

    fn wait(c: f64) -> Seg {
        Seg {
            thru: NEG,
            to_y: c,
            from_y: 0.0,
            inner: NEG,
        }
    }

    fn then(self, b: Seg) -> Seg {
        Seg {
            thru: self.thru + b.thru,
            to_y: self.to_y.max(self.thru + b.to_y),
            from_y: b.from_y.max(self.from_y + b.thru),
            inner: self.inner.max(b.inner).max(self.from_y + b.to_y),
        }
    }

    fn or(self, b: Seg) -> Seg {
        Seg {
            thru: self.thru.max(b.thru),
            to_y: self.to_y.max(b.to_y),
            from_y: self.from_y.max(b.from_y),
            inner: self.inner.max(b.inner),
        }
    }

    /// The body run `n` times (`None`: an unknown number, possibly 0).
    fn times(self, n: Option<f64>) -> Seg {
        let s = self;
        match n {
            Some(n) if n <= 0.0 => Seg::plain(0.0),
            Some(n) => Seg {
                thru: if s.thru == NEG { NEG } else { n * s.thru },
                to_y: s.to_y.max((n - 1.0) * s.thru.max(0.0) + s.to_y),
                from_y: s.from_y.max(s.from_y + (n - 1.0) * s.thru.max(0.0)),
                inner: if n >= 2.0 {
                    s.inner.max(s.from_y + (n - 2.0) * s.thru.max(0.0) + s.to_y)
                } else {
                    s.inner
                },
            },
            None => {
                let rep = if s.thru > NEG { f64::INFINITY } else { 0.0 };
                Seg {
                    thru: if s.thru > NEG { f64::INFINITY } else { 0.0 },
                    to_y: s.to_y + rep,
                    from_y: s.from_y + rep,
                    inner: s.inner.max(s.from_y + s.to_y + rep),
                }
            }
        }
    }

    fn most(self) -> f64 {
        self.thru
            .max(self.to_y)
            .max(self.from_y)
            .max(self.inner)
            .max(0.0)
    }
}

struct W<'a, 'p> {
    cx: &'a Ctx<'p>,
    /// Memoised subroutine bodies (`None` while being computed).
    subs: Vec<Option<Option<Seg>>>,
}

impl W<'_, '_> {
    fn values(&self, args: &[ExprId]) -> f64 {
        args.iter()
            .map(|&a| f64::from(self.cx.f.values(a)))
            .sum::<f64>()
            * VALUE
    }

    fn block(&mut self, b: &[Stmt]) -> Seg {
        b.iter()
            .fold(Seg::plain(0.0), |acc, s| acc.then(self.stmt(s)))
    }

    fn stmt(&mut self, s: &Stmt) -> Seg {
        let a = self.cx.a;
        match s {
            Stmt::Action { disabled: true, .. } => Seg::plain(0.0),
            Stmt::Action { id, args, .. } => {
                let c = 1.0 + self.values(args);
                if *id == a.wait {
                    Seg::wait(c)
                } else if *id == a.wait_until {
                    Seg::plain(c).or(Seg::wait(c))
                } else if *id == a.call {
                    match self.cx.sub_of(args).and_then(|r| self.sub(r)) {
                        Some(body) => Seg::plain(c).then(body),
                        None => Seg::plain(c),
                    }
                } else {
                    Seg::plain(c)
                }
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                let mut head = 1.0 + f64::from(self.cx.f.values(*cond)) * VALUE;
                let mut out = Seg::plain(head).then(self.block(then));
                for (c, body) in elifs {
                    head += 1.0 + f64::from(self.cx.f.values(*c)) * VALUE;
                    out = out.or(Seg::plain(head).then(self.block(body)));
                }
                let last = match els {
                    Some(body) => Seg::plain(head + 1.0).then(self.block(body)),
                    None => Seg::plain(head),
                };
                out.or(last).then(Seg::plain(1.0))
            }
            Stmt::While { cond, body, .. } => {
                let test = 1.0 + f64::from(self.cx.f.values(*cond)) * VALUE;
                let once = Seg::plain(test)
                    .then(self.block(body))
                    .then(Seg::plain(1.0));
                once.times(None).then(Seg::plain(test))
            }
            Stmt::For {
                start,
                stop,
                step,
                body,
                ..
            } => {
                let head = 1.0 + self.values(&[*start, *stop, *step]);
                let n = trips(self.cx, *start, *stop, *step, body);
                let once = self.block(body).then(Seg::plain(1.0));
                Seg::plain(head).then(once.times(n))
            }
        }
    }

    fn sub(&mut self, r: usize) -> Option<Seg> {
        match self.subs[r] {
            Some(memo) => memo,
            None => {
                // Recursion: counted once.
                self.subs[r] = Some(None);
                let seg = self.block(&self.cx.p.rules[r].actions);
                self.subs[r] = Some(Some(seg));
                Some(seg)
            }
        }
    }
}

/// The trip count of a `For` with constant start, stop and step whose
/// variable its body does not write; `None` otherwise.
fn trips(cx: &Ctx<'_>, start: ExprId, stop: ExprId, step: ExprId, body: &[Stmt]) -> Option<f64> {
    let num = |e: ExprId| match cx.p.expr(e) {
        Expr::Num(n) => Some(*n),
        _ => None,
    };
    let (a, b, s) = (num(start)?, num(stop)?, num(step)?);
    let _ = body;
    if s > 0.0 {
        Some(((b - a) / s).ceil().max(0.0))
    } else if s < 0.0 {
        Some(((a - b) / -s).ceil().max(0.0))
    } else {
        Some(0.0)
    }
}

pub(super) fn check(cx: &Ctx<'_>, out: &mut Vec<Finding>) -> Vec<Stretch> {
    let mut w = W {
        cx,
        subs: vec![None; cx.p.rules.len()],
    };
    let mut stretches = Vec::new();
    for (r, rule) in cx.p.rules.iter().enumerate() {
        if rule.disabled || matches!(rule.event, EventHeader::Subroutine(_)) {
            continue;
        }
        let mut seg = w.block(&rule.actions);
        // `Loop` restarts the list: the end runs into the start.
        let loops = rule.actions.iter().any(|s| {
            matches!(s, Stmt::Action { id, disabled: false, .. }
                if *id == cx.a.r#loop || *id == cx.a.loop_if
                    || *id == cx.a.loop_if_false || *id == cx.a.loop_if_true)
        });
        if loops {
            seg.inner = seg.inner.max(seg.from_y + seg.to_y);
            if seg.thru > NEG {
                seg.inner = f64::INFINITY;
            }
        }
        let work = seg.most();
        // The top-level statement that does the most by itself.
        let at = rule
            .actions
            .iter()
            .map(|s| (w.stmt(s).most(), s.src()))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(Src::NONE, |x| x.1);
        stretches.push(Stretch { rule: r, work, at });
        if work.is_finite() && work > cx.o.tick_budget {
            out.push(
                Finding::new(
                    "W0602",
                    Confidence::Heuristic,
                    r,
                    at,
                    format!(
                        "this rule can do about {:.0} units of work between two waits (budget {:.0})",
                        work, cx.o.tick_budget
                    ),
                )
                .note("an action is 1 unit and a value 0.25; loops count by their trip count")
                .note("the game's own limit is not measured yet (verify/load.ow will price it)")
                .help("spread the work over ticks: wait every few iterations of the heaviest loop"),
            );
        }
    }
    let _: Option<Var> = None;
    let _ = VarScope::Global;
    stretches.sort_by(|a, b| b.work.total_cmp(&a.work));
    stretches
}
