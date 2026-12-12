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
use overrust_catalog::Tags;
use overrust_workshop::Special;
use overrust_workshop::build::Builder;
use overrust_workshop::count::Counter;
use overrust_workshop::ir::{Expr, ExprId, Program};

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
pub fn run(prog: &mut Program) -> usize {
    let mut packed = 0;
    map_slots(prog, |b, memo, e| walk(b, memo, e, &mut packed));
    packed
}

fn walk(b: &mut Builder, memo: &mut Memo, e: ExprId, packed: &mut usize) -> ExprId {
    if let Some(&n) = memo.get(&e) {
        return n;
    }
    let sp = Special::get();
    let out = match b.get(e).clone() {
        Expr::Value(v, _) if overrust_catalog::catalog().value(v).tags.has(Tags::LITERAL) => e,
        Expr::Value(v, args) => {
            let new: Vec<ExprId> = args.iter().map(|&a| walk(b, memo, a, packed)).collect();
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
            let np = walk(b, memo, p, packed);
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
