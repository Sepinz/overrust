//! Constant arrays of plain strings written as one text and split when
//! the program runs (`--experimental pack-strings`), a prototype of the
//! size study (P1, `docs/research/phase3/size-study.md`).
//!
//! ```text
//! Array(Custom String("Alpha"), Custom String("Bravo"), ...)
//! =>  String Split(Custom String("Alpha0Bravo0..."), First Of(Null))
//! ```
//!
//! Each `Custom String("x")` is 5 elements (the value, its text and three
//! `Null` arguments); the separator `First Of(Null)` is the number 0 read
//! as a text, which `String Split` takes as the character `0`
//! (`render.ow` V14, measured 2026-12-05). The packed text is cut into
//! texts of at most 128 characters (check A15), joined with `Append To
//! Array` when there are several, as `compressed` (Phase II D4) does.
//!
//! Done only where every string is a literal without arguments, not
//! empty, and written with characters the game was seen to keep through
//! `String Split` and to tell apart: letters, the digits 1 to 9, the
//! space and the 26 marks of `docs/fidelity.md` (`text.punctuation`,
//! `compressed.ow` K2 to K8); no `0`, which separates, and none of
//! `{ } \ " < >`. Where the packed form is not smaller by the cost model
//! the array stays.
//!
//! What it assumes beyond those measurements: the parts `String Split`
//! gives are the same strings as the literals (equal, and shown alike),
//! including their letter case, spaces at either end and repeated
//! spaces; and that the server cost of splitting at each evaluation, which
//! is not measured, is acceptable (an array in a hot loop is built each
//! time either way).

use crate::serverload::living::{Memo, map_slots};
use overrust_catalog::{Tags, catalog};
use overrust_syntax::FxHashMap;
use overrust_workshop::Special;
use overrust_workshop::build::Builder;
use overrust_workshop::count::Counter;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Stmt};

/// A set of expressions.
type Set<T> = FxHashMap<T, ()>;

/// Characters in one text (check A15).
const CHUNK: usize = 128;

/// Marks measured through `Char In String`, `Index Of String Char` and
/// `String Split` (`text.punctuation`).
const MARKS: &str = "!?.,:;'()[]*+-/=^_#$%&@|~`";

fn allowed(c: char) -> bool {
    c.is_ascii_alphabetic() || ('1'..='9').contains(&c) || c == ' ' || MARKS.contains(c)
}

/// Rewrites `prog`; returns how many arrays were packed. Arguments of a
/// value the catalog marks `[literal]` (Workshop settings: the game wants
/// an array literal of Custom Strings for a combo's options, U3,
/// 2026-12-10) are left as written, with everything inside them.
///
/// With `skip_hot` (what `--goal size` asks for), an array that is
/// evaluated again and again stays as written: splitting the text costs
/// work at every evaluation, which nothing measured prices (the load of
/// `String Split` is not in the simulator's work model). That is any
/// expression inside a `While` or `For` (condition, bounds and body), a
/// closure of an array function (`Filtered Array`, `Mapped Array`, ...), a
/// rule that jumps back with `Loop` or `Loop If`, and, when any of these
/// calls or starts a subroutine, every subroutine's rules. An expression
/// shared between such a place and another stays as written in both.
pub fn run(prog: &mut Program, skip_hot: bool) -> usize {
    let hot = if skip_hot {
        hot_exprs(prog)
    } else {
        Set::default()
    };
    let mut packed = 0;
    map_slots(prog, |b, memo, e| walk(b, memo, &hot, e, &mut packed));
    packed
}

/// The expressions evaluated more than once per run of their rule (see
/// [`run`]), with everything under them.
fn hot_exprs(prog: &Program) -> Set<ExprId> {
    let cat = catalog();
    // Closure parameters: the catalog gives them `Current Array Element`.
    let closures: Vec<Vec<usize>> = cat
        .values
        .iter()
        .map(|f| {
            f.params
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    p.default
                        .is_some_and(|d| d.contains("Current Array Element"))
                })
                .map(|(i, _)| i)
                .collect()
        })
        .collect();
    let mut cx = Hot {
        prog,
        closures,
        hot: Set::default(),
        seen: Set::default(),
        calls: false,
    };
    for r in &prog.rules {
        let looping = has_loop(&r.actions);
        for &c in &r.conditions {
            cx.expr(c, false);
        }
        cx.block(&r.actions, looping);
    }
    if cx.calls {
        for r in &prog.rules {
            if matches!(r.event, EventHeader::Subroutine(_)) {
                cx.block(&r.actions, true);
            }
        }
    }
    cx.hot
}

fn has_loop(stmts: &[Stmt]) -> bool {
    let sp = Special::get();
    stmts.iter().any(|s| match s {
        Stmt::Action { id, .. } => {
            let c = catalog();
            [
                sp.r#loop,
                sp.loop_if,
                c.must_action("loop_if_condition_is_true"),
                c.must_action("loop_if_condition_is_false"),
            ]
            .contains(id)
        }
        Stmt::If {
            then, elifs, els, ..
        } => {
            has_loop(then)
                || elifs.iter().any(|(_, b)| has_loop(b))
                || els.as_ref().is_some_and(|e| has_loop(e))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => has_loop(body),
    })
}

struct Hot<'a> {
    prog: &'a Program,
    closures: Vec<Vec<usize>>,
    hot: Set<ExprId>,
    /// Visited as (expression, hot), so each is walked once each way.
    seen: Set<(ExprId, bool)>,
    calls: bool,
}

impl Hot<'_> {
    fn block(&mut self, stmts: &[Stmt], hot: bool) {
        let sp = Special::get();
        for s in stmts {
            match s {
                Stmt::Action { id, args, .. } => {
                    if hot && (*id == sp.call_subroutine || *id == sp.start_rule) {
                        self.calls = true;
                    }
                    for &a in args.iter() {
                        self.expr(a, hot);
                    }
                }
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    self.expr(*cond, hot);
                    self.block(then, hot);
                    for (c, body) in elifs {
                        self.expr(*c, hot);
                        self.block(body, hot);
                    }
                    if let Some(e) = els {
                        self.block(e, hot);
                    }
                }
                Stmt::While { cond, body, .. } => {
                    self.expr(*cond, true);
                    self.block(body, true);
                }
                Stmt::For {
                    player,
                    start,
                    stop,
                    step,
                    body,
                    ..
                } => {
                    for e in player.iter().chain([start, stop, step]) {
                        self.expr(*e, true);
                    }
                    self.block(body, true);
                }
            }
        }
    }

    fn expr(&mut self, e: ExprId, hot: bool) {
        if self.seen.insert((e, hot), ()).is_some() {
            return;
        }
        if hot {
            self.hot.insert(e, ());
        }
        match self.prog.expr(e) {
            Expr::Value(v, args) => {
                for (i, &a) in args.iter().enumerate() {
                    let closure = self.closures[usize::from(v.0)].contains(&i);
                    self.expr(a, hot || closure);
                }
            }
            Expr::Player(p, _) => self.expr(*p, hot),
            _ => {}
        }
    }
}

fn walk(
    b: &mut Builder,
    memo: &mut Memo,
    hot: &Set<ExprId>,
    e: ExprId,
    packed: &mut usize,
) -> ExprId {
    if hot.contains_key(&e) {
        return e;
    }
    if let Some(&n) = memo.get(&e) {
        return n;
    }
    let sp = Special::get();
    let out = match b.get(e).clone() {
        Expr::Value(v, _) if overrust_catalog::catalog().value(v).tags.has(Tags::LITERAL) => e,
        Expr::Value(v, args) => {
            let new: Vec<ExprId> = args
                .iter()
                .map(|&a| walk(b, memo, hot, a, packed))
                .collect();
            let node = if new[..] == args[..] {
                e
            } else {
                b.value(v, &new)
            };
            match (v == sp.array).then(|| pack(b, node)).flatten() {
                Some(n) => {
                    *packed += 1;
                    n
                }
                None => node,
            }
        }
        Expr::Player(p, v) => {
            let np = walk(b, memo, hot, p, packed);
            if np == p {
                e
            } else {
                b.add(Expr::Player(np, v))
            }
        }
        _ => e,
    };
    memo.insert(e, out);
    out
}

/// The packed form of the array `e`, if it is one and is smaller.
fn pack(b: &mut Builder, e: ExprId) -> Option<ExprId> {
    let sp = Special::get();
    let cat = overrust_catalog::catalog();
    let split = cat.must_value("string_split");
    let append = cat.must_value("append_to_array");
    {
        let Expr::Value(_, items) = b.get(e).clone() else {
            return None;
        };
        if items.len() < 2 {
            return None;
        }
        let texts: Vec<String> = items
            .iter()
            .map(|&i| plain(b, i))
            .collect::<Option<Vec<_>>>()?;
        // Texts of at most CHUNK characters, joined with the separator.
        let mut chunks: Vec<String> = Vec::new();
        for t in texts {
            match chunks.last_mut() {
                Some(c) if c.len() + 1 + t.len() <= CHUNK => {
                    c.push('0');
                    c.push_str(&t);
                }
                _ if t.len() <= CHUNK => chunks.push(t),
                _ => return None,
            }
        }
        let null = b.null();
        let delim = b.value(sp.first_of, &[null]);
        let mut out: Option<ExprId> = None;
        for c in chunks {
            let text = b.text(&c);
            let cs = b.value(sp.custom_string, &[text, null, null, null]);
            let s = b.value(split, &[cs, delim]);
            out = Some(match out {
                None => s,
                Some(so_far) => b.value(append, &[so_far, s]),
            });
        }
        let new = out?;
        let counter = Counter::new(&b.prog);
        (counter.expr(new) < counter.expr(e)).then_some(new)
    }
}

/// The text of `Custom String("text")` with no arguments, if it is one
/// written with the characters the packing keeps.
fn plain(b: &overrust_workshop::build::Builder, e: ExprId) -> Option<String> {
    let sp = Special::get();
    let Expr::Value(v, args) = b.get(e) else {
        return None;
    };
    if *v != sp.custom_string || args.len() != 4 {
        return None;
    }
    let Expr::Text(t) = b.get(args[0]) else {
        return None;
    };
    for &a in &args[1..] {
        match b.get(a) {
            Expr::Value(n, x) if *n == sp.null && x.is_empty() => {}
            _ => return None,
        }
    }
    (!t.is_empty() && t.chars().all(allowed)).then(|| t.to_string())
}
