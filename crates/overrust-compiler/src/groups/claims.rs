//! W0116: what the source declares `Player` holds several players.
//!
//! An `Any` may be given where a `Player` is declared, and a cast makes a
//! `Player` of anything. What is lowered for one player only is then wrong:
//! `p.k = p.k + 5` adds to each player's own, a call in the value is worked
//! out for each, and a changed row goes to all of them. Lowering notes such
//! assignments ([`Claim`]); here those are kept whose target the program
//! itself gives several players, somewhere. Where nothing shows it, the
//! source is believed.
//!
//! This is evidence and not the proof [`Shapes`](super::Shapes) has: what may
//! be anything is no evidence.

use super::{How, ROUNDS, Var, appends, each, ids, one_by_kind, write};
use overrust_catalog::{BaseTy, ValueId, catalog};
use overrust_syntax::{FxHashMap, Span};
use overrust_workshop::ir::{Expr, ExprId, Program, Rule, Stmt, VarScope};
use overrust_workshop::special::Special;
use std::cell::RefCell;
use std::sync::OnceLock;

/// An assignment that is right if `who`, a `Player` in the source, is one.
#[derive(Clone, Copy, Debug)]
pub struct Claim {
    pub who: ExprId,
    pub span: Span,
}

/// What a value is somewhere seen to be.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
struct Seen {
    several: bool,
    /// An array with several players as one element.
    nested: bool,
}

impl Seen {
    fn or(self, o: Seen) -> Seen {
        Seen {
            several: self.several || o.several,
            nested: self.nested || o.nested,
        }
    }

    fn array(nested: bool) -> Seen {
        Seen {
            several: true,
            nested,
        }
    }

    fn element(self) -> Seen {
        Seen {
            several: self.nested,
            nested: false,
        }
    }
}

/// The claims of `claims` the program shows to be wrong, one for each place.
pub(crate) fn wrong(p: &Program, rules: &[Rule], claims: &[Claim]) -> Vec<Span> {
    let open: Vec<&Claim> = claims.iter().filter(|c| !one_by_kind(p, c.who)).collect();
    if open.is_empty() {
        return Vec::new();
    }
    let found = Found::of(p, rules);
    let mut spans: Vec<Span> = open
        .iter()
        .filter(|c| found.seen(p, c.who, Seen::default()).several)
        .map(|c| c.span)
        .collect();
    spans.sort_unstable_by_key(|s| (s.lo, s.hi));
    spans.dedup();
    spans
}

/// What the writes of a program put in each variable.
#[derive(Default)]
struct Found {
    vars: FxHashMap<Var, Seen>,
    memo: RefCell<FxHashMap<(ExprId, Seen), Seen>>,
}

impl Found {
    fn of(p: &Program, rules: &[Rule]) -> Found {
        let mut writes = Vec::new();
        for r in rules {
            each(&r.actions, &mut |s| {
                writes.extend(write(p, s).map(|(var, how, value)| (var, how, value, joins(p, s))));
            });
        }
        let mut found = Found::default();
        // Evidence only grows, so stopping early misses some and invents none.
        for _ in 0..ROUNDS {
            let mut changed = false;
            for &(var, how, value, joins) in &writes {
                let v = found.seen(p, value, Seen::default());
                let new = match how {
                    How::Whole => v,
                    How::Joined if joins => Seen::array(v.nested),
                    How::Joined => Seen::default(),
                    How::Element => Seen::array(v.several),
                    How::Nested => Seen::array(true),
                };
                let old = found.var(var);
                if old.or(new) != old {
                    found.vars.insert(var, old.or(new));
                    changed = true;
                }
            }
            found.memo.borrow_mut().clear();
            if !changed {
                break;
            }
        }
        found
    }

    fn var(&self, v: Var) -> Seen {
        self.vars.get(&v).copied().unwrap_or_default()
    }

    /// What `e` is; `element`: what `Current Array Element` is there.
    fn seen(&self, p: &Program, e: ExprId, element: Seen) -> Seen {
        match p.expr(e) {
            Expr::Global(v) => self.var((VarScope::Global, v.0)),
            Expr::Player(_, v) => self.var((VarScope::Player, v.0)),
            Expr::Value(v, args) => {
                if let Some(&s) = self.memo.borrow().get(&(e, element)) {
                    return s;
                }
                let s = self.value(p, *v, args, element);
                self.memo.borrow_mut().insert((e, element), s);
                s
            }
            _ => Seen::default(),
        }
    }

    fn value(&self, p: &Program, v: ValueId, args: &[ExprId], element: Seen) -> Seen {
        let (sp, ids) = (Special::get(), ids());
        let of = |k: usize| {
            args.get(k)
                .map_or(Seen::default(), |&a| self.seen(p, a, element))
        };
        if v == sp.current_array_element {
            element
        } else if v == sp.null || v == sp.empty_array {
            Seen::default()
        } else if ids.element.contains(&v) {
            of(0).element()
        } else if ids.same_elements.contains(&v) {
            Seen::array(of(0).nested)
        } else if v == sp.append_to_array {
            Seen::array(of(0).nested || of(1).nested)
        } else if v == sp.array {
            Seen::array((0..args.len()).any(|k| of(k).several))
        } else if v == sp.mapped_array {
            let body = args.get(1).copied();
            let one = of(0).element();
            Seen::array(body.is_some_and(|b| self.seen(p, b, one).several))
        } else if v == sp.if_then_else {
            of(1).or(of(2))
        } else {
            let ret = catalog().value(v).ret;
            // A slot of one team is one player.
            let slot = ret.base == BaseTy::Players && args.iter().any(|&a| is_both_teams(p, a));
            Seen {
                several: ret.depth > 0 || slot,
                nested: false,
            }
        }
    }
}

/// Whether `s`, a `Modify` of a whole variable, appends to it.
fn joins(p: &Program, s: &Stmt) -> bool {
    let Stmt::Action { args, .. } = s else {
        return false;
    };
    args.iter()
        .any(|&a| matches!(p.expr(a), Expr::Literal(..)) && appends(p, a))
}

/// `All Teams`, as it is or in the value a constant is written with.
fn is_both_teams(p: &Program, e: ExprId) -> bool {
    match p.expr(e) {
        Expr::Value(_, args) if args.len() == 1 => p.expr(args[0]) == both_teams(),
        x => x == both_teams(),
    }
}

/// The constant `All Teams`.
fn both_teams() -> &'static Expr {
    static ALL: OnceLock<Expr> = OnceLock::new();
    ALL.get_or_init(|| {
        let c = catalog();
        let team = c.enum_by_name("Team").expect("Team");
        let all = c.enum_(team).variant_by_wname("All Teams");
        Expr::Literal(team, all.expect("All Teams"))
    })
}
