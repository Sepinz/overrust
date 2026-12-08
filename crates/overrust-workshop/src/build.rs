//! Hash-consing expression builder.
//!
//! Structurally identical expressions share one arena node. This makes the
//! arena smaller, makes equality of IR subtrees an integer comparison (used by
//! the optimiser), and costs one hash lookup per node.

use crate::ir::*;
use crate::special::Special;
use overrust_catalog::{EnumId, ValueId};
use overrust_syntax::FxHashMap;

pub struct Builder {
    pub prog: Program,
    map: FxHashMap<Expr, ExprId>,
    pub sp: &'static Special,
}

impl Default for Builder {
    fn default() -> Self {
        Self::new()
    }
}

impl Builder {
    pub fn new() -> Builder {
        Builder {
            prog: Program::default(),
            map: FxHashMap::default(),
            sp: Special::get(),
        }
    }

    /// A builder over an existing program: structurally equal nodes it
    /// already holds are shared from then on.
    pub fn from_program(prog: Program) -> Builder {
        let mut map = FxHashMap::default();
        for (i, e) in prog.exprs.iter().enumerate() {
            map.entry(e.clone()).or_insert(ExprId(i as u32));
        }
        Builder {
            prog,
            map,
            sp: Special::get(),
        }
    }

    pub fn add(&mut self, e: Expr) -> ExprId {
        if let Some(&id) = self.map.get(&e) {
            return id;
        }
        let id = self.prog.add(e.clone());
        self.map.insert(e, id);
        id
    }

    /// A point [`Self::undo`] goes back to.
    pub(crate) fn mark(&self) -> (usize, usize, usize) {
        let p = &self.prog;
        (p.exprs.len(), p.origins.len(), p.rules.len())
    }

    /// Forgets everything built since `mark`: in time to what was built,
    /// not to the whole program. `prog.settings` is not rolled back: it is
    /// set only by the settings block, never inside a call's arguments,
    /// where marks are taken.
    pub(crate) fn undo(&mut self, mark: (usize, usize, usize)) {
        while self.prog.exprs.len() > mark.0 {
            let id = ExprId((self.prog.exprs.len() - 1) as u32);
            if let Some(e) = self.prog.exprs.pop()
                && self.map.get(&e) == Some(&id)
            {
                self.map.remove(&e);
            }
        }
        self.prog.origins.truncate(mark.1);
        self.prog.rules.truncate(mark.2);
    }

    #[inline]
    pub fn get(&self, id: ExprId) -> &Expr {
        self.prog.expr(id)
    }

    pub fn num(&mut self, n: f64) -> ExprId {
        // Normalise -0 so that hash-consing and printing agree.
        self.add(Expr::Num(if n == 0.0 { 0.0 } else { n }))
    }
    pub fn value(&mut self, v: ValueId, args: &[ExprId]) -> ExprId {
        self.add(Expr::Value(v, args.into()))
    }
    pub fn value0(&mut self, v: ValueId) -> ExprId {
        self.value(v, &[])
    }
    pub fn literal(&mut self, e: EnumId, variant: u16) -> ExprId {
        self.add(Expr::Literal(e, variant))
    }
    pub fn text(&mut self, s: &str) -> ExprId {
        self.add(Expr::Text(s.into()))
    }
    pub fn bool(&mut self, b: bool) -> ExprId {
        let v = if b { self.sp.r#true } else { self.sp.r#false };
        self.value0(v)
    }
    pub fn null(&mut self) -> ExprId {
        let v = self.sp.null;
        self.value0(v)
    }
    pub fn binary(&mut self, v: ValueId, l: ExprId, r: ExprId) -> ExprId {
        self.value(v, &[l, r])
    }
    /// `Compare(l, op, r)` with `op` a variant ident of the Operator enum (`Eq`, `Lt`, ...).
    pub fn compare(&mut self, l: ExprId, op: &str, r: ExprId) -> ExprId {
        let opid = self.sp.operator;
        let idx = overrust_catalog::catalog()
            .enum_(opid)
            .variant(op)
            .expect("operator variant");
        let lit = self.literal(opid, idx);
        let c = self.sp.compare;
        self.value(c, &[l, lit, r])
    }
}
