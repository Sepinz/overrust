//! Writes to a player variable of several players at once.
//!
//! In game, `Set Player Variable(players, n, E)` with several players does
//! not give all of them one value if `E` reads `n` (E16 and E17, 2026-12-23:
//! from 100 / 200 / 400, the last being first in the group, `E` being
//! `players.n + 5`, they got 410 / 410 / 405). It fits `E` being worked out
//! again for each of them in turn, after the write to the one before. So a
//! value that reads `n` is not the same there as in a statement before, and
//! no pass may move one in. A random value is drawn for each of them; no pass
//! moves one. Any other value that does not read `n` is the same for every
//! player.
//!
//! Read in game: a whole variable and an element, `E` reading the variable
//! through the group or of one named player. An index that reads the
//! variable was not, nor the value of a `Modify` but for `Add` of the group's
//! own variable, which did not see the writes; both are taken to
//! change on the way too.
//!
//! Whether a target is one player is proved from what the program writes to
//! its variables, not taken from the source's types: `gs as Any` may be
//! passed where a `Player` is declared.

pub(crate) mod claims;

use overrust_catalog::{ActionId, BaseTy, Ty, ValueId, catalog};
use overrust_syntax::FxHashMap;
use overrust_workshop::ir::{Expr, ExprId, Program, Rule, Stmt, VarScope};
use overrust_workshop::special::Special;
use std::cell::RefCell;
use std::sync::OnceLock;

/// More rounds than this prove nothing. A round follows every copy made
/// further down in the program, so programs need two or three.
const ROUNDS: usize = 8;

struct Ids {
    /// Set, Modify, and both at an index: global, then player.
    writes: [ActionId; 8],
    /// Values with the elements of their first operand, or some of them.
    same_elements: [ValueId; 5],
    /// One element of the operand.
    element: [ValueId; 4],
    append: u16,
}

fn ids() -> &'static Ids {
    static I: OnceLock<Ids> = OnceLock::new();
    I.get_or_init(|| {
        let (sp, c) = (Special::get(), catalog());
        Ids {
            writes: [
                sp.set_global_var,
                sp.set_player_var,
                sp.set_global_var_at_index,
                sp.set_player_var_at_index,
                sp.modify_global_var,
                sp.modify_player_var,
                sp.modify_global_var_at_index,
                sp.modify_player_var_at_index,
            ],
            same_elements: [
                sp.filtered_array,
                sp.sorted_array,
                c.must_value("randomized_array"),
                c.must_value("array_slice"),
                c.must_value("remove_from_array"),
            ],
            element: [
                sp.first_of,
                sp.last_of,
                sp.value_in_array,
                sp.random_value_in_array,
            ],
            append: c
                .enum_(sp.operation)
                .variant("AppendToArray")
                .expect("Operation variant"),
        }
    })
}

type Var = (VarScope, u16);

/// The players and the variable `s` assigns to, if it assigns to a player
/// variable.
fn target(p: &Program, s: &Stmt) -> Option<(ExprId, u16)> {
    let Stmt::Action { id, args, .. } = s else {
        return None;
    };
    let k = ids().writes.iter().position(|w| w == id)?;
    match p.expr(*args.get(1)?) {
        Expr::VarRef(VarScope::Player, v) if k % 2 == 1 => Some((args[0], v.0)),
        _ => None,
    }
}

/// A value of the game that is one player: `Event Player`, `Host Player`.
fn one_by_kind(p: &Program, e: ExprId) -> bool {
    matches!(p.expr(e), Expr::Value(v, _) if catalog().value(*v).ret == Ty::PLAYER)
}

/// What a value can be.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Shape {
    /// Never an array.
    one: bool,
    /// If an array, never one with an array in it.
    flat: bool,
}

const ONE: Shape = Shape {
    one: true,
    flat: true,
};
const LIST: Shape = Shape {
    one: false,
    flat: true,
};
const UNKNOWN: Shape = Shape {
    one: false,
    flat: false,
};

impl Shape {
    fn and(self, other: Shape) -> Shape {
        Shape {
            one: self.one && other.one,
            flat: self.flat && other.flat,
        }
    }

    /// An element of it.
    fn element(self) -> Shape {
        if self.flat { ONE } else { UNKNOWN }
    }

    /// An array of such values.
    fn listed(self) -> Shape {
        Shape {
            one: false,
            flat: self.one,
        }
    }
}

/// What each variable of a program can hold, from every write to it. A
/// pass that only takes writes away, or moves values, keeps it true.
pub(crate) struct Shapes {
    vars: FxHashMap<Var, Shape>,
    memo: RefCell<FxHashMap<(ExprId, Shape), Shape>>,
}

impl Shapes {
    /// Of `rules`, whose expressions are in `p`. Nothing is worked out if
    /// they write to no player variable but of a value that is one player.
    pub(crate) fn of(p: &Program, rules: &[Rule]) -> Shapes {
        let mut writes = Vec::new();
        let mut asked = false;
        for r in rules {
            each(&r.actions, &mut |s| {
                asked |= target(p, s).is_some_and(|(who, _)| !one_by_kind(p, who));
                writes.extend(write(p, s));
            });
        }
        let mut shapes = Shapes {
            vars: FxHashMap::default(),
            memo: RefCell::default(),
        };
        if !asked {
            return shapes;
        }
        for _ in 0..ROUNDS {
            let mut changed = false;
            for &(var, how, value) in &writes {
                let new = how.holds(shapes.shape(p, value, UNKNOWN));
                let old = shapes.vars.get(&var).copied().unwrap_or(ONE);
                if old.and(new) != old {
                    shapes.vars.insert(var, old.and(new));
                    changed = true;
                }
            }
            shapes.memo.borrow_mut().clear();
            if !changed {
                return shapes;
            }
        }
        // Not settled: nothing is proved of any variable.
        shapes.vars = writes.iter().map(|&(var, ..)| (var, UNKNOWN)).collect();
        shapes
    }

    /// What `e` can be; `element`: what `Current Array Element` is there.
    fn shape(&self, p: &Program, e: ExprId, element: Shape) -> Shape {
        let var = |v: Var| self.vars.get(&v).copied().unwrap_or(ONE);
        let (v, args) = match p.expr(e) {
            Expr::Global(v) => return var((VarScope::Global, v.0)),
            // Of a group, the first player's.
            Expr::Player(_, v) => return var((VarScope::Player, v.0)),
            Expr::Value(v, args) => (*v, args),
            _ => return ONE,
        };
        if let Some(&s) = self.memo.borrow().get(&(e, element)) {
            return s;
        }
        let (sp, ids) = (Special::get(), ids());
        let of = |k: usize| match args.get(k) {
            Some(&a) => self.shape(p, a, element),
            None => UNKNOWN,
        };
        let s = if v == sp.current_array_element {
            element
        } else if v == sp.null || v == sp.empty_array {
            if v == sp.null { ONE } else { LIST }
        } else if ids.element.contains(&v) {
            of(0).element()
        } else if ids.same_elements.contains(&v) {
            LIST.and(of(0))
        } else if v == sp.append_to_array {
            // An array appended gives its elements.
            LIST.and(of(0)).and(of(1))
        } else if v == sp.array {
            (0..args.len()).fold(LIST, |s, k| s.and(of(k).listed()))
        } else if v == sp.mapped_array {
            match args.get(1) {
                Some(&body) => self.shape(p, body, of(0).element()).listed(),
                None => UNKNOWN,
            }
        } else if v == sp.if_then_else {
            of(1).and(of(2))
        } else if v == sp.global_var || v == sp.player_var {
            match args.last().map(|&a| p.expr(a)) {
                Some(Expr::VarRef(scope, x)) => var((*scope, x.0)),
                _ => UNKNOWN,
            }
        } else {
            by_type(catalog().value(v).ret)
        };
        self.memo.borrow_mut().insert((e, element), s);
        s
    }

    /// The variable `s` writes to what may be several players: a value that
    /// reads it, of any player, must not be moved into `s`.
    pub(crate) fn rereads(&self, p: &Program, s: &Stmt) -> Option<u16> {
        target(p, s)
            .filter(|&(who, _)| !one_by_kind(p, who) && !self.shape(p, who, UNKNOWN).one)
            .map(|(_, v)| v)
    }
}

fn by_type(t: Ty) -> Shape {
    match (t.base, t.depth) {
        (BaseTy::Any, _) => UNKNOWN,
        (BaseTy::Players, 0) => LIST,
        (BaseTy::Players, _) => UNKNOWN,
        (_, 0) => ONE,
        (_, 1) => LIST,
        _ => UNKNOWN,
    }
}

#[derive(Clone, Copy)]
enum How {
    /// The whole variable.
    Whole,
    /// `+=`, an append and the like: its own elements and the operand's.
    Joined,
    /// An element, which makes it an array.
    Element,
    /// An array in the array.
    Nested,
}

impl How {
    /// What the variable can hold after, besides what it held.
    fn holds(self, value: Shape) -> Shape {
        match self {
            How::Whole => value,
            How::Joined => LIST.and(value),
            How::Element => value.listed(),
            How::Nested => UNKNOWN,
        }
    }
}

/// The variable `s` assigns to, how, and the value.
fn write(p: &Program, s: &Stmt) -> Option<(Var, How, ExprId)> {
    let Stmt::Action { id, args, .. } = s else {
        return None;
    };
    let k = ids().writes.iter().position(|w| w == id)?;
    let (at_index, modify) = (k & 2 != 0, k & 4 != 0);
    let Expr::VarRef(scope, v) = p.expr(*args.get(k % 2)?) else {
        return None;
    };
    let how = match (at_index, modify) {
        (false, false) => How::Whole,
        (false, true) => How::Joined,
        (true, true) if appends(p, *args.get(k % 2 + 2)?) => How::Nested,
        (true, _) => How::Element,
    };
    Some(((*scope, v.0), how, *args.last()?))
}

/// Whether the operation `op` can be an append.
fn appends(p: &Program, op: ExprId) -> bool {
    match p.expr(op) {
        Expr::Literal(_, o) => *o == ids().append,
        _ => true,
    }
}

fn each(stmts: &[Stmt], f: &mut impl FnMut(&Stmt)) {
    for s in stmts {
        f(s);
        match s {
            Stmt::Action { .. } => {}
            Stmt::If {
                then, elifs, els, ..
            } => {
                each(then, f);
                elifs.iter().for_each(|(_, body)| each(body, f));
                els.iter().for_each(|body| each(body, f));
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => each(body, f),
        }
    }
}
