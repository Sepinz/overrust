//! Where the statements of an outlined subroutine came from, at each place
//! that calls it: for the debugger, which shows the place that runs.
//!
//! The one body carries the origins of the first occurrence. Outlining only
//! moves statements, so each rule, read with its calls to the new
//! subroutines written out, is the rule as it was: the two are walked side
//! by side, and a body's statement stands for the one met beside it.

use super::kinds::Kinds;
use super::weights::blocks_of;
use overrust_syntax::FxHashMap;
use overrust_workshop::ir::{EventHeader, Program, Rule, Shared, SharedCopy, Src, Stmt};
use overrust_workshop::ir::{Expr, SubIdx};

/// The copies of the subroutines outlining added to `p`, whose rules were
/// `before`.
pub fn find(p: &Program, kinds: &Kinds, before: &[Rule]) -> Shared {
    let added = p.rules.iter().enumerate().skip(before.len());
    let bodies: FxHashMap<u8, usize> = added
        .filter_map(|(i, r)| match r.event {
            EventHeader::Subroutine(s) => Some((s.0, i)),
            _ => None,
        })
        .collect();
    let mut walk = Walk {
        p,
        kinds,
        bodies: &bodies,
        path: Vec::new(),
        copies: Vec::new(),
    };
    for (i, (now, was)) in p.rules.iter().zip(before).enumerate() {
        let from = walk.copies.len();
        let used = walk.block(&now.actions, &was.actions, i, &mut 0, &mut None);
        debug_assert_eq!(used, Some(was.actions.len()), "{}", now.name);
        if used != Some(was.actions.len()) {
            // Not the rule as it was: say nothing of it.
            walk.copies.truncate(from);
            walk.path.clear();
        }
    }
    let copies = walk.copies;
    let mut bodies: Vec<u32> = bodies.into_values().map(|i| i as u32).collect();
    bodies.sort_unstable();
    Shared { bodies, copies }
}

/// By origin of a body's statement, the one it stands for at a place: none
/// where the body has the origin twice and the place has two for it.
type Stands = FxHashMap<usize, (Src, Src)>;

struct Walk<'a> {
    p: &'a Program,
    kinds: &'a Kinds,
    /// The rule of each added subroutine.
    bodies: &'a FxHashMap<u8, usize>,
    path: Vec<(u32, u32)>,
    copies: Vec<SharedCopy>,
}

impl Walk<'_> {
    /// Reads `now`, a block of rule `rule`, beside the start of `was`:
    /// how many statements of `was` it is. `nth` counts the rule's calls.
    fn block(
        &mut self,
        now: &[Stmt],
        was: &[Stmt],
        rule: usize,
        nth: &mut u32,
        stands: &mut Option<Stands>,
    ) -> Option<usize> {
        let mut at = 0;
        for s in now {
            let old = was.get(at)?;
            if let Some(m) = stands {
                note(m, s.src(), old.src());
            }
            let Some(callee) = self.callee(s) else {
                let (new, old) = (blocks_of(s), blocks_of(old));
                if new.len() != old.len() {
                    return None;
                }
                for (n, o) in new.into_iter().zip(old) {
                    if self.block(n, o, rule, nth, stands)? != o.len() {
                        return None;
                    }
                }
                at += 1;
                continue;
            };
            let call = *nth;
            *nth += 1;
            let Some(&body) = callee.and_then(|c| self.bodies.get(&c.0)) else {
                at += 1;
                continue;
            };
            self.path.push((rule as u32, call));
            let mut inner = Some(Stands::default());
            let p = self.p;
            let actions = &p.rules[body].actions;
            at += self.block(actions, &was[at..], body, &mut 0, &mut inner)?;
            let mut stands: Vec<(Src, Src)> = inner.into_iter().flatten().map(|x| x.1).collect();
            stands.sort_unstable_by_key(|x| x.0.index());
            self.copies.push(SharedCopy {
                path: self.path.clone(),
                body: body as u32,
                stands,
            });
            self.path.pop();
        }
        Some(at)
    }

    /// For a `Call Subroutine` that runs, its subroutine.
    #[allow(clippy::option_option)]
    fn callee(&self, s: &Stmt) -> Option<Option<SubIdx>> {
        match s {
            Stmt::Action {
                id,
                args,
                disabled: false,
                ..
            } if *id == self.kinds.call => {
                Some(args.first().and_then(|&x| match *self.p.expr(x) {
                    Expr::SubRef(sub) => Some(sub),
                    _ => None,
                }))
            }
            _ => None,
        }
    }
}

fn note(m: &mut Stands, body: Src, place: Src) {
    let Some(k) = body.index() else { return };
    m.entry(k)
        .and_modify(|x| {
            if x.1.index() != place.index() {
                x.1 = Src::NONE;
            }
        })
        .or_insert((body, place));
}
