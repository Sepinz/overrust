//! Until where a variable the debugger shows in a name's place still holds
//! the name's value.
//!
//! `inline-locals` reads `g` where the source reads `t` (`let t = g;`), and
//! an inlined function reads the variable its parameter was given. The
//! debugger then shows `t` in `g`: right until `g` changes, which it may do
//! while `t` is in scope. So the range ends at the first statement after
//! `t`'s start that may change `g`: one that writes or names it, or one
//! where other rules may run, if any rule changes `g`. A loop may come round
//! to a statement before the change, so the range ends before the loop. So
//! does a line that calls an inlined function which changes `g`: what is
//! left of the line runs after the function, and while the program is in
//! the function, the line is where the debugger shows the caller. And so
//! does an `if` around the change: its `End` is at the line of the `if`.
//!
//! Asked of the finished program, and only for debug information. A doubt
//! ends the range: the name then shows as not live, never with a wrong
//! value.

use super::shown::{Place, places};
use super::{FxHashSet, Var, ids, vars_in, write_of};
use crate::lower::Lowered;
use overrust_syntax::FxHashMap;
use overrust_workshop::VarScope;
use overrust_workshop::ir::{Program, Stmt};
use overrust_workshop::special::Special;

/// A statement that may change variables.
struct Change {
    lo: u32,
    hi: u32,
    /// The variable it may write; `None` if other rules may run there.
    var: Option<Var>,
    /// The innermost loop it is in (an index into [`Held::loops`]).
    inside: Option<usize>,
    /// The positions of earlier statements the program may be at once it
    /// has run: the calls it was inlined through, its own if it calls a
    /// subroutine, and the `if`s it is in, whose `End` comes after it.
    around: Vec<u32>,
}

struct Loop {
    lo: u32,
    /// The loop around it.
    outer: Option<usize>,
}

/// Where a name gets its value.
#[derive(Clone, Copy)]
pub(crate) struct Start {
    pub owner: u32,
    /// The name holds its value after this position.
    pub at: u32,
}

/// Where the variables of the finished program may change, by body.
pub(crate) struct Held {
    changes: FxHashMap<u32, Vec<Change>>,
    loops: Vec<Loop>,
    written: FxHashSet<Var>,
}

impl Held {
    pub fn new(l: &Lowered, prog: &Program) -> Self {
        let places = places(l);
        let mut held = Held {
            changes: FxHashMap::default(),
            loops: Vec::new(),
            written: FxHashSet::default(),
        };
        for r in &prog.rules {
            let mut w = Walk {
                prog,
                places: &places,
                held: &mut held,
                at: Vec::new(),
                src: None,
                found: Vec::new(),
                early: Vec::new(),
                ifs: Vec::new(),
            };
            w.block(&r.actions, None);
            let Walk {
                at, found, early, ..
            } = w;
            // A rule with no place is the compiler's own (what sets the
            // variables' first values): it runs before the others.
            if !at.is_empty() {
                held.written.extend(early);
                for (owner, c) in found {
                    held.written.extend(c.var);
                    held.changes.entry(owner).or_default().push(c);
                }
            }
        }
        held
    }

    /// The last position at which `v` surely holds what it held at `start`;
    /// `None` if it never changes after it.
    pub fn until(&self, v: Var, start: Start) -> Option<u32> {
        let others = self.written.contains(&v);
        self.changes
            .get(&start.owner)?
            .iter()
            .filter(|c| c.var.map_or(others, |x| x == v))
            .filter_map(|c| self.last_before(c, start))
            .min()
    }

    /// The last position before `c` that no loop brings after it; `None`
    /// if `c` is not after `start`.
    fn last_before(&self, c: &Change, start: Start) -> Option<u32> {
        if c.hi <= start.at {
            return None;
        }
        // Before a loop or call the name is bound outside of.
        let mut last = c.lo;
        let mut around = |lo: u32| {
            if lo > start.at {
                last = last.min(lo - 1);
            }
        };
        c.around.iter().for_each(|&lo| around(lo));
        let mut at = c.inside.map(|i| &self.loops[i]);
        while let Some(l) = at {
            around(l.lo);
            at = l.outer.map(|i| &self.loops[i]);
        }
        Some(last.max(start.at))
    }
}

struct Walk<'a> {
    prog: &'a Program,
    places: &'a FxHashMap<usize, Place>,
    held: &'a mut Held,
    /// Of each body met in the rule, the place of its last statement; the
    /// body the walk is in comes last. `--goal size` puts a subroutine
    /// called once into its caller. A statement of the compiler's own runs
    /// right after the one before it.
    at: Vec<Place>,
    /// The origin of the last statement whose origin has a place.
    src: Option<usize>,
    /// Each with the body it is a change for.
    found: Vec<(u32, Change)>,
    /// The variables written before any statement with a place.
    early: Vec<Var>,
    /// The positions of the `if`s the walk is in.
    ifs: Vec<u32>,
}

impl Walk<'_> {
    fn block(&mut self, stmts: &[Stmt], inside: Option<usize>) {
        for s in stmts {
            if let Some(&p) = s.src().index().and_then(|k| self.places.get(&k)) {
                self.at.retain(|x| x.owner != p.owner);
                self.at.push(p);
            }
            let src = s.src().index().filter(|k| self.places.contains_key(k));
            if src.is_some() {
                self.src = src;
            }
            match s {
                Stmt::Action { id, args, .. } => {
                    if let Some(w) = write_of(self.prog, s) {
                        self.note(Some(w.var), inside, false);
                    } else {
                        // An action that names a variable may write it
                        // (a chase).
                        let mut named = Vec::new();
                        for &a in args {
                            vars_in(self.prog, a, &mut |v, read| {
                                if !read {
                                    named.push(v);
                                }
                            });
                        }
                        for v in named {
                            self.note(Some(v), inside, false);
                        }
                        if !ids().quiet.contains(id) {
                            self.note(None, inside, *id == Special::get().call_subroutine);
                        }
                    }
                }
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    self.ifs.push(self.at.last().map_or(0, |p| p.lo));
                    self.block(then, inside);
                    for (_, body) in elifs {
                        self.block(body, inside);
                    }
                    if let Some(body) = els {
                        self.block(body, inside);
                    }
                    self.ifs.pop();
                }
                Stmt::While { body, .. } => {
                    let i = self.enter(inside);
                    self.block(body, i);
                }
                Stmt::For {
                    player, var, body, ..
                } => {
                    let i = self.enter(inside);
                    let scope = match player {
                        Some(_) => VarScope::Player,
                        None => VarScope::Global,
                    };
                    self.note(Some((scope, var.0)), i, false);
                    self.block(body, i);
                }
            }
        }
    }

    fn enter(&mut self, outer: Option<usize>) -> Option<usize> {
        self.held.loops.push(Loop {
            lo: self.at.last().map_or(0, |p| p.lo),
            outer,
        });
        Some(self.held.loops.len() - 1)
    }

    /// Notes a change here: for the body it is in, and for the others of
    /// the rule right after the statement each is at. `subroutine`: it is a
    /// call of one, where the caller stays while that runs.
    fn note(&mut self, var: Option<Var>, inside: Option<usize>, subroutine: bool) {
        let Some((here, others)) = self.at.split_last() else {
            self.early.extend(var);
            return;
        };
        let change = |p: &Place, around| Change {
            lo: p.lo,
            hi: p.hi,
            var,
            inside,
            around,
        };
        let mut around = self.ifs.clone();
        if subroutine {
            around.push(here.lo);
        }
        let mut call = self.src;
        while let Some(k) = call {
            call = self.prog.origins.get(k).and_then(|o| o.parent.index());
            let place = call.and_then(|k| self.places.get(&k));
            around.extend(place.map(|p| p.lo));
        }
        self.found.push((here.owner, change(here, around)));
        for p in others {
            self.found.push((p.owner, change(p, self.ifs.clone())));
        }
    }
}
