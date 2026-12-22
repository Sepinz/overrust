//! Who runs each subroutine, and what every call passes it.
//!
//! Where a subroutine keeps its locals, whether a `left` rule needs a copy
//! of it and which parameters are literals all depend on every call there
//! is, and calls are only resolved (methods by their receiver's type, type
//! parameters, defaults) while bodies are lowered. So the first lowering
//! goes by a guess, the calls the names show ([`Lowerer::guess_calls`]),
//! and records those it resolves ([`Lowerer::note_sub_call`]). If they
//! lead to another decision, the program is lowered again by what was
//! recorded ([`Lowerer::recorded_calls`]); a program whose guess was right,
//! which most are, is lowered once. From then on the record only grows,
//! so the lowering ends ([`MAX_LOWERINGS`]).
//!
//! A test is no caller when the mode itself is compiled: the mode is the
//! same with and without its tests. In a test's own run, and in the
//! initial value of a global variable, a call goes to a copy of what keeps
//! its locals on the player ([`Lowerer::own_copy`]), as in a `left` rule.

use super::subcall::{Passed, SUB_OWNER_BASE};
use super::*;
use overrust_syntax::ast::Arg;
use std::collections::BTreeSet;

/// What runs a body, as bits of [`Calls::roots`].
pub(crate) mod root {
    /// A global rule.
    pub const GLOBAL: u8 = 1;
    /// A player rule, or the player variables' initial values.
    pub const PLAYER: u8 = 2;
    /// A player rule on `left`.
    pub const LEFT: u8 = 4;
    /// The global variables' initial values, or the test being run. These
    /// leave a subroutine of player rules as it is, and run a copy.
    pub const ASIDE: u8 = 8;
}

/// Lowerings after which the record is taken to be at fault: more than any
/// program needs, since each adds to it and from [`VARIES_FROM`] on no
/// parameter is a literal.
pub(crate) const MAX_LOWERINGS: usize = 24;
const VARIES_FROM: usize = 8;

/// Every call of a subroutine, by function index.
#[derive(Clone, Debug, Default)]
pub(crate) struct Calls {
    /// Which kinds of rule call each one, not through another subroutine.
    roots: Vec<u8>,
    /// Calls of one subroutine by another: (caller, callee).
    edges: BTreeSet<(usize, usize)>,
    /// Whether each keeps anything in variables of its own.
    keeps: Vec<bool>,
    /// What every call passes for each parameter.
    pub(super) passed: Vec<Vec<Passed>>,
    /// How many lowerings were recorded; 0 for the guess.
    pub(super) round: usize,
}

/// What [`Calls`] say about one function.
#[derive(Clone, PartialEq, Debug)]
struct Decision {
    ctx: Context,
    mixed: bool,
    left_code: bool,
    player_code: bool,
    runs_on_left: bool,
}

impl Calls {
    /// The kinds of rule that run each function, directly or not.
    fn reached(&self) -> Vec<u8> {
        let mut bits = self.roots.clone();
        loop {
            let before = bits.clone();
            for &(f, g) in &self.edges {
                bits[g] |= bits[f];
            }
            if bits == before {
                return bits;
            }
        }
    }
}

impl<'a> Lowerer<'a> {
    /// The calls the names show. It may miss some and find some that are
    /// not there; the lowering tells.
    pub(crate) fn guess_calls(&self) -> Calls {
        let n = self.fns.len();
        let mut calls = Calls {
            roots: vec![0; n],
            edges: BTreeSet::new(),
            keeps: vec![true; n],
            passed: self.passed_literals(),
            round: 0,
        };
        if self.fns.iter().all(|f| f.sub.is_none()) {
            return calls;
        }
        for item in &self.ast.items {
            let mut found = Vec::new();
            let kind = match &item.kind {
                ItemKind::Rule(r) => {
                    self.scan_calls_block(&r.body, &mut found, &mut Vec::new());
                    if let Some(c) = r.cond {
                        self.scan_calls_expr(c, &mut found, &mut Vec::new());
                    }
                    match self.rule_context(r) {
                        Context::Global => root::GLOBAL,
                        Context::Player if self.is_left(r) => root::LEFT,
                        Context::Player => root::PLAYER,
                    }
                }
                ItemKind::Global(d) | ItemKind::Player(d) => {
                    if let Some(e) = d.init {
                        self.scan_calls_expr(e, &mut found, &mut Vec::new());
                    }
                    match item.kind {
                        ItemKind::Global(_) => root::ASIDE,
                        _ => root::PLAYER,
                    }
                }
                _ => continue,
            };
            for f in found {
                calls.roots[f] |= kind;
            }
        }
        for fi in (0..n).filter(|&fi| self.fns[fi].sub.is_some()) {
            let mut found = Vec::new();
            self.scan_calls_block(&self.fn_decl(fi).body, &mut found, &mut Vec::new());
            calls.edges.extend(found.into_iter().map(|g| (fi, g)));
        }
        calls
    }

    /// Records a call of subroutine `fi` the lowerer resolved, with its
    /// arguments (`None`: run by name, or as a method of a value).
    pub(crate) fn note_sub_call(&mut self, fi: usize, args: Option<&[Arg]>) {
        if (self.cur_sub.is_none() && self.root == 0) || self.testing {
            return; // a test: only checked, or run on copies of its own
        }
        let passed = match args {
            Some(args) => self.passed_by(fi, args),
            None => vec![Passed::Varies; self.fn_decl(fi).params.len()],
        };
        for (slot, p) in self.resolved.passed[fi].iter_mut().zip(passed) {
            *slot = slot.merge(p);
        }
        match self.cur_sub {
            Some(f) => {
                let f = self.fns[f].copy_of.unwrap_or(f);
                self.resolved.edges.insert((f, fi));
            }
            None => self.resolved.roots[fi] |= self.root,
        }
    }

    /// An empty record for [`Self::note_sub_call`].
    pub(crate) fn no_calls(&self) -> Calls {
        let n = self.fns.len();
        let passed = |fi| vec![Passed::Nothing; self.fn_decl(fi).params.len()];
        Calls {
            roots: vec![0; n],
            edges: BTreeSet::new(),
            keeps: vec![false; n],
            passed: (0..n).map(passed).collect(),
            round: 0,
        }
    }

    /// After lowering by `used`: the calls there are, if they call for
    /// another lowering. Once `used` is a record itself they are added to
    /// it, never taken from it: a lowering that met errors may have seen
    /// fewer.
    pub(crate) fn recorded_calls(&self, used: &Calls) -> Option<Calls> {
        let mut got = self.resolved.clone();
        let n = got.roots.len();
        for l in self.locals.iter().filter(|l| !l.removed) {
            let of = l.owner.checked_sub(SUB_OWNER_BASE).map(|f| f as usize);
            if let Some(f) = of.filter(|&f| f < self.fns.len() && !self.fns[f].for_test) {
                got.keeps[self.fns[f].copy_of.unwrap_or(f)] = true;
            }
        }
        got.round = used.round + 1;
        if used.round > 0 {
            for (g, u) in got.roots.iter_mut().zip(&used.roots) {
                *g |= u;
            }
            for (g, u) in got.keeps.iter_mut().zip(&used.keeps) {
                *g |= u;
            }
            got.edges.extend(used.edges.iter().copied());
        }
        for (g, u) in got.passed.iter_mut().zip(&used.passed) {
            for (a, b) in g.iter_mut().zip(u) {
                *a = a.merge(*b);
            }
        }
        let same = got.passed == used.passed && self.decide(&got, n) == self.decide(used, n);
        if got.round >= VARIES_FROM {
            for p in got.passed.iter_mut().flatten() {
                *p = Passed::Varies;
            }
        }
        (!same).then_some(got)
    }

    /// Settles where each subroutine stores its locals, by `calls`.
    pub(crate) fn apply_calls(&mut self, calls: &Calls) {
        for (fi, d) in self.decide(calls, self.fns.len()).into_iter().enumerate() {
            let f = &mut self.fns[fi];
            f.ctx = d.ctx;
            f.mixed = d.mixed;
            f.left_code = d.left_code;
            f.player_code = d.player_code;
            f.runs_on_left = d.runs_on_left;
        }
    }

    /// A subroutine only player rules run uses player variables.
    fn decide(&self, calls: &Calls, n: usize) -> Vec<Decision> {
        let bits = calls.reached();
        let mut out: Vec<Decision> = (0..n)
            .map(|fi| {
                let explicit = self.storage_attr(fi);
                let global = bits[fi] & root::GLOBAL != 0;
                let player = bits[fi] & (root::PLAYER | root::LEFT) != 0;
                Decision {
                    ctx: explicit.unwrap_or(if player && !global {
                        Context::Player
                    } else {
                        Context::Global
                    }),
                    mixed: explicit.is_none() && global && player,
                    left_code: bits[fi] & !root::ASIDE == root::LEFT,
                    player_code: false,
                    runs_on_left: bits[fi] & root::LEFT != 0,
                }
            })
            .collect();
        // Where there is no player to keep it on, a copy is needed of what
        // keeps something on the player, and of what runs such a one.
        let mut on_player: Vec<bool> = (0..n)
            .map(|fi| {
                self.fns[fi].sub.is_some()
                    && calls.keeps[fi]
                    && out[fi].ctx == Context::Player
                    && !out[fi].left_code
            })
            .collect();
        loop {
            let before = on_player.clone();
            for &(f, g) in &calls.edges {
                on_player[f] |= on_player[g];
            }
            if on_player == before {
                break;
            }
        }
        for (fi, d) in out.iter_mut().enumerate() {
            d.player_code = on_player[fi] && bits[fi] & (root::LEFT | root::ASIDE) != 0;
        }
        out
    }

    /// Every subroutine with its function ([`super::Lowered::sub_fns`]).
    pub(super) fn sub_fns(&self) -> Vec<super::SubFn> {
        (self.fns.iter().enumerate())
            .filter_map(|(fi, f)| {
                let of = f.copy_of.unwrap_or(fi);
                Some(super::SubFn {
                    sub: f.sub?,
                    of: self.fns[of].sub?,
                    name: self.name(self.fn_decl(fi).name.sym).to_string(),
                    on_player: self.storage_attr(fi) == Some(Context::Player),
                })
            })
            .collect()
    }

    /// `#[subroutine(player)]` or `#[subroutine(global)]`.
    fn storage_attr(&self, fi: usize) -> Option<Context> {
        let a = self.fn_item(fi).attr(self.sym.subroutine)?;
        match self.ast.expr(a.args.first()?.value).kind {
            ExprKind::Name(id) if id.sym == self.sym.player => Some(Context::Player),
            ExprKind::Name(id) if id.sym == self.sym.global => Some(Context::Global),
            _ => None,
        }
    }
}
