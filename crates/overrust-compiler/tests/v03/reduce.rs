//! Cuts a failing [`Prog`] down: removes statements, replaces compound
//! statements by their bodies, numbers by 0 or by one of their parts, and
//! struct values by the struct they start from, keeping each change after
//! which the program still fails the same way. The model recomputes every
//! expected value, so the smaller program is judged as strictly.

use super::{Arg, B, Base, E, Prog, S, SE};

/// Calls `f` on every number expression in preorder until it returns true.
fn walk_e(e: &mut E, f: &mut dyn FnMut(&mut E) -> bool) -> bool {
    if f(e) {
        return true;
    }
    match e {
        E::Const(_) | E::Len(_) | E::Query(..) => false,
        E::Read(p) => walk_base(&mut p.base, f),
        E::Bin(_, a, b) => walk_e(a, f) || walk_e(b, f),
        E::Scale(a, _) => walk_e(a, f),
        E::If(c, a, b) => walk_b(c, f) || walk_e(a, f) || walk_e(b, f),
        E::Fn(_, args) | E::Sub(_, args) => args.iter_mut().any(|a| walk_arg(a, f)),
        E::Get(s) | E::Field(s, _) => walk_se(s, f),
    }
}

fn walk_base(b: &mut Base, f: &mut dyn FnMut(&mut E) -> bool) -> bool {
    match b {
        Base::Var(_) => false,
        Base::Elem(_, i) => walk_e(i, f),
    }
}

fn walk_arg(a: &mut Arg, f: &mut dyn FnMut(&mut E) -> bool) -> bool {
    match a {
        Arg::N(e) => walk_e(e, f),
        Arg::S(s) => walk_se(s, f),
    }
}

fn walk_se(s: &mut SE, f: &mut dyn FnMut(&mut E) -> bool) -> bool {
    match s {
        SE::Read(p) => walk_base(&mut p.base, f),
        SE::Lit(_, fs) => fs.iter_mut().any(|(_, a)| walk_arg(a, f)),
        SE::Update(_, _, a, b) => walk_arg(a, f) || walk_se(b, f),
        SE::New(a, b) => walk_e(a, f) || walk_e(b, f),
        SE::Scaled(b, k) => walk_se(b, f) || walk_e(k, f),
        SE::Sub(_, args) => args.iter_mut().any(|a| walk_arg(a, f)),
    }
}

fn walk_b(b: &mut B, f: &mut dyn FnMut(&mut E) -> bool) -> bool {
    match b {
        B::Lit(_) => false,
        B::Lt(x, y) | B::Eq(x, y) => walk_e(x, f) || walk_e(y, f),
        B::SEq(_, x, y) => walk_se(x, f) || walk_se(y, f),
        B::Not(x) => walk_b(x, f),
        B::And(x, y) | B::Or(x, y) => walk_b(x, f) || walk_b(y, f),
    }
}

fn walk_s(s: &mut S, f: &mut dyn FnMut(&mut E) -> bool) -> bool {
    match s {
        S::Let(_, a) => walk_arg(a, f),
        S::Set(p, a) => walk_arg(a, f) || walk_base(&mut p.base, f),
        S::Add(p, e) | S::MutCall(p, e) => walk_e(e, f) || walk_base(&mut p.base, f),
        S::Push(_, v) => walk_se(v, f),
        S::RemoveAt(..) | S::Wait => false,
        S::If(c, t, e) => walk_b(c, f) || walk_ss(t, f) || walk_ss(e, f),
        S::While(_, _, b) | S::ForIn(_, _, b) => walk_ss(b, f),
        S::Break(c) | S::Continue(c, _) => walk_b(c, f),
        S::Call(_, args) => args.iter_mut().any(|a| walk_arg(a, f)),
        S::Return(c, v) => walk_b(c, f) || v.as_mut().is_some_and(|a| walk_arg(a, f)),
    }
}

fn walk_ss(v: &mut [S], f: &mut dyn FnMut(&mut E) -> bool) -> bool {
    v.iter_mut().any(|s| walk_s(s, f))
}

/// Struct expressions, for the struct-value reductions.
fn walk_se_sites(v: &mut [S], f: &mut dyn FnMut(&mut SE) -> bool) -> bool {
    fn arg(a: &mut Arg, f: &mut dyn FnMut(&mut SE) -> bool) -> bool {
        match a {
            Arg::S(s) => se(s, f),
            Arg::N(_) => false,
        }
    }
    fn se(s: &mut SE, f: &mut dyn FnMut(&mut SE) -> bool) -> bool {
        if f(s) {
            return true;
        }
        match s {
            SE::Lit(_, fs) => fs.iter_mut().any(|(_, a)| arg(a, f)),
            SE::Update(_, _, a, b) => arg(a, f) || se(b, f),
            SE::Scaled(b, _) => se(b, f),
            SE::Sub(_, args) => args.iter_mut().any(|a| arg(a, f)),
            SE::Read(_) | SE::New(..) => false,
        }
    }
    v.iter_mut().any(|s| match s {
        S::Let(_, a) | S::Set(_, a) => arg(a, f),
        S::Push(_, x) => se(x, f),
        S::If(_, t, e) => walk_se_sites(t, f) || walk_se_sites(e, f),
        S::While(_, _, b) | S::ForIn(_, _, b) => walk_se_sites(b, f),
        S::Call(_, args) => args.iter_mut().any(|a| arg(a, f)),
        S::Return(_, Some(a)) => arg(a, f),
        _ => false,
    })
}

fn blocks_mut(s: &mut S) -> Vec<&mut Vec<S>> {
    match s {
        S::If(_, t, e) => vec![t, e],
        S::While(_, _, b) | S::ForIn(_, _, b) => vec![b],
        _ => Vec::new(),
    }
}

/// Replaces the `k`-th statement (preorder) by what `f` makes of it.
fn at_stmt(v: &mut Vec<S>, k: &mut usize, f: &mut dyn FnMut(S) -> Vec<S>) -> bool {
    let mut i = 0;
    while i < v.len() {
        if *k == 0 {
            let s = v.remove(i);
            let new = f(s);
            v.splice(i..i, new);
            return true;
        }
        *k -= 1;
        for b in blocks_mut(&mut v[i]) {
            if at_stmt(b, k, f) {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Every statement list of the program.
fn lists(p: &mut Prog) -> Vec<&mut Vec<S>> {
    let mut out: Vec<&mut Vec<S>> = p.methods.mutate.iter_mut().collect();
    for r in &mut p.rules {
        out.push(&mut r.body);
        for f in r.subs.iter_mut().chain(r.fns.iter_mut()) {
            out.push(&mut f.body);
        }
    }
    out
}

/// The kinds of reduction tried in turn.
pub const PASSES: usize = 6;

/// Applies reduction `pass` at site `k`; false when there is no site `k`.
pub fn reduce(p: &mut Prog, pass: usize, k: usize) -> bool {
    let mut k = k;
    match pass {
        0 | 1 => {
            let mut f = |s: S| -> Vec<S> {
                if pass == 0 {
                    return Vec::new();
                }
                let mut s = s;
                let inner: Vec<S> = blocks_mut(&mut s)
                    .into_iter()
                    .flat_map(std::mem::take)
                    .collect();
                if matches!(s, S::If(..) | S::While(..) | S::ForIn(..)) {
                    inner
                } else {
                    vec![s]
                }
            };
            lists(p).into_iter().any(|v| at_stmt(v, &mut k, &mut f))
        }
        2..=4 => {
            let mut f = |e: &mut E| {
                if k > 0 {
                    k -= 1;
                    return false;
                }
                let old = std::mem::replace(e, E::Const(0));
                if pass > 2 {
                    let parts: Vec<E> = match old {
                        E::Bin(_, a, b) | E::If(_, a, b) => vec![*a, *b],
                        E::Scale(a, _) => vec![*a],
                        _ => Vec::new(),
                    };
                    if let Some(x) = parts.into_iter().nth(pass - 3) {
                        *e = x;
                    }
                }
                true
            };
            let mut found = false;
            for v in lists(p) {
                if walk_ss(v, &mut f) {
                    found = true;
                    break;
                }
            }
            if !found {
                for r in &mut p.rules {
                    for func in r.subs.iter_mut().chain(r.fns.iter_mut()) {
                        if let Some((_, a)) = &mut func.result
                            && walk_arg(a, &mut f)
                        {
                            return true;
                        }
                    }
                }
            }
            found
        }
        _ => {
            let mut f = |s: &mut SE| {
                if !matches!(s, SE::Update(..) | SE::Scaled(..)) {
                    return false;
                }
                if k > 0 {
                    k -= 1;
                    return false;
                }
                let old =
                    std::mem::replace(s, SE::New(Box::new(E::Const(0)), Box::new(E::Const(0))));
                *s = match old {
                    SE::Update(_, _, _, b) | SE::Scaled(b, _) => *b,
                    other => other,
                };
                true
            };
            lists(p).into_iter().any(|v| walk_se_sites(v, &mut f))
        }
    }
}
