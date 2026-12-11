//! Generates well-typed v0.3 programs.
//!
//! What it aims at: subroutine calls nested in arguments and operands
//! (shared parameter and result variables), subroutines and inline
//! functions that change the globals an expression already read, `&mut
//! self` methods reached through fields and array elements whose index
//! has effects, struct copies, literals written in any field order, `..base`
//! updates, struct `==`, arrays of structs changed while a loop runs over
//! them, waits inside subroutines (locals live across them), tail
//! recursion and early returns.

use super::model::V;
use super::{
    Arg, B, Base, E, Func, Kind, Meth, Methods, Op, Place, Prog, Q, Rng, Rule, S, SE, T, Ty,
};

#[derive(Clone)]
struct Var {
    name: String,
    kind: Kind,
    write: bool,
}

#[derive(Clone)]
struct Sig {
    params: Vec<Ty>,
    result: Option<Ty>,
    tail: bool,
    /// An inline function whose body calls a subroutine.
    calls_sub: bool,
}

#[derive(Clone)]
struct Ctx {
    vars: Vec<Var>,
    /// Inline functions it may call: `fns[..fns]`.
    fns: usize,
    /// Subroutines it may call: `subs[..subs]`.
    subs: usize,
    /// In a method of this type: only `self`, `k`, and smaller types.
    method: Option<T>,
    /// `return` allowed here, with a value of this type (`Some(None)`: no
    /// value).
    ret: Option<Option<Ty>>,
    /// In a loop: its counter (`""` in a `for`).
    lp: Option<String>,
    waits: bool,
}

struct Gen<'a> {
    r: &'a mut Rng,
    prefix: String,
    names: usize,
    fns: Vec<Sig>,
    subs: Vec<Sig>,
}

/// All paths from a struct type to fields of type `want`.
fn paths(t: T, want: Ty) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    if Ty::S(t) == want {
        out.push(Vec::new());
    }
    for (i, (_, ty)) in t.fields().iter().enumerate() {
        match ty {
            Ty::Num if want == Ty::Num => out.push(vec![i]),
            Ty::S(inner) => {
                for mut p in paths(*inner, want) {
                    p.insert(0, i);
                    out.push(p);
                }
            }
            Ty::Num => {}
        }
    }
    out
}

impl Gen<'_> {
    fn fresh(&mut self, kind: &str) -> String {
        self.names += 1;
        format!("{}{kind}{}", self.prefix, self.names)
    }

    /// Struct types usable here.
    fn types(c: &Ctx) -> Vec<T> {
        T::ALL
            .into_iter()
            .filter(|t| c.method.is_none_or(|m| (*t as usize) < (m as usize)))
            .collect()
    }

    /// Places of type `want`: `(place-maker, writable)`.
    fn places(&mut self, c: &Ctx, want: Ty, write: bool) -> Vec<Place> {
        let mut out = Vec::new();
        for v in &c.vars {
            if write && !v.write {
                continue;
            }
            match v.kind {
                Kind::Num if want == Ty::Num => out.push(Place::var(&v.name)),
                Kind::Num => {}
                Kind::S(t) => {
                    for p in paths(t, want) {
                        out.push(Place {
                            base: Base::Var(v.name.clone()),
                            t: Some(t),
                            path: p,
                        });
                    }
                }
                Kind::Arr(t) => {
                    for p in paths(t, want) {
                        out.push(Place {
                            base: Base::Elem(v.name.clone(), Box::new(E::Const(0))),
                            t: Some(t),
                            path: p,
                        });
                    }
                }
            }
        }
        out
    }

    fn pick_place(&mut self, c: &Ctx, want: Ty, write: bool, live: bool, d: u32) -> Option<Place> {
        let mut ps = self.places(c, want, write);
        if ps.is_empty() {
            return None;
        }
        let i = self.r.below(ps.len());
        let mut p = ps.swap_remove(i);
        // An element place gets its index expression now: it may have
        // effects of its own.
        if let Base::Elem(_, idx) = &mut p.base {
            **idx = if d == 0 || self.r.one_in(2) {
                E::Const(self.r.below(3) as i64)
            } else {
                self.num(c, d - 1, live)
            };
        }
        Some(p)
    }

    fn arrays(c: &Ctx) -> Vec<(String, T)> {
        c.vars
            .iter()
            .filter_map(|v| match v.kind {
                Kind::Arr(t) if v.write => Some((v.name.clone(), t)),
                _ => None,
            })
            .collect()
    }

    fn args(&mut self, c: &Ctx, params: &[Ty], d: u32, live: bool) -> Vec<Arg> {
        params.iter().map(|&t| self.arg(c, t, d, live)).collect()
    }

    fn arg(&mut self, c: &Ctx, ty: Ty, d: u32, live: bool) -> Arg {
        match ty {
            Ty::Num => Arg::N(self.num(c, d, live)),
            Ty::S(t) => Arg::S(self.st(c, t, d, live)),
        }
    }

    /// A number. `live`: subroutine calls allowed (always-evaluated
    /// position).
    fn num(&mut self, c: &Ctx, d: u32, live: bool) -> E {
        if d == 0 || self.r.one_in(4) {
            if self.r.one_in(3) {
                return E::Const(self.r.small());
            }
            return match self.pick_place(c, Ty::Num, false, live, 0) {
                Some(p) => E::Read(p),
                None => E::Const(self.r.small()),
            };
        }
        let d = d - 1;
        for _ in 0..8 {
            match self.r.below(11) {
                0 => {
                    let op = if self.r.one_in(2) { Op::Add } else { Op::Sub };
                    return E::Bin(
                        op,
                        Box::new(self.num(c, d, live)),
                        Box::new(self.num(c, d, live)),
                    );
                }
                1 => {
                    let k = [-1, 2, 3][self.r.below(3)];
                    return E::Scale(Box::new(self.num(c, d, live)), k);
                }
                2 => {
                    return E::If(
                        Box::new(self.cond(c, d, live)),
                        Box::new(self.num(c, d, false)),
                        Box::new(self.num(c, d, false)),
                    );
                }
                3 if c.fns > 0 => {
                    let k = self.r.below(c.fns);
                    let sig = self.fns[k].clone();
                    if sig.calls_sub && !live {
                        continue;
                    }
                    return E::Fn(k, self.args(c, &sig.params, d, live));
                }
                4 | 5 if live && c.subs > 0 => {
                    let k = self.r.below(c.subs);
                    let sig = self.subs[k].clone();
                    if sig.result != Some(Ty::Num) {
                        continue;
                    }
                    return E::Sub(k, self.args(c, &sig.params, d, live));
                }
                6 | 7 => {
                    let ts = Self::types(c);
                    if ts.is_empty() {
                        continue;
                    }
                    let t = ts[self.r.below(ts.len())];
                    let s = self.st(c, t, d, live);
                    if self.r.one_in(2) {
                        return E::Get(Box::new(s));
                    }
                    let ps = paths(t, Ty::Num);
                    let p = ps[self.r.below(ps.len())].clone();
                    return E::Field(Box::new(s), p);
                }
                8 => {
                    let arrs = Self::arrays(c);
                    if arrs.is_empty() {
                        continue;
                    }
                    let (a, t) = arrs[self.r.below(arrs.len())].clone();
                    if self.r.one_in(2) {
                        return E::Len(a);
                    }
                    let ps = paths(t, Ty::Num);
                    let p = ps[self.r.below(ps.len())].clone();
                    let k = self.r.small();
                    let q = match self.r.below(7) {
                        0 => Q::CountBelow(p, k),
                        1 => Q::MapAt(p, self.r.below(4)),
                        2 => {
                            let g = ps[self.r.below(ps.len())].clone();
                            Q::PickBelow(p, k, self.r.one_in(2), g)
                        }
                        3 => Q::AnyBelow(p, k),
                        4 => {
                            let g = ps[self.r.below(ps.len())].clone();
                            Q::SumBelow(p, k, g)
                        }
                        5 => Q::SumWithIndex(p),
                        _ => Q::IndexOfAt(self.r.below(4)),
                    };
                    return E::Query(a, t, q);
                }
                _ => {
                    if let Some(p) = self.pick_place(c, Ty::Num, false, live, d) {
                        return E::Read(p);
                    }
                }
            }
        }
        E::Const(self.r.small())
    }

    fn st(&mut self, c: &Ctx, t: T, d: u32, live: bool) -> SE {
        if d == 0 || self.r.one_in(3) {
            if let Some(p) = self.pick_place(c, Ty::S(t), false, live, d) {
                return SE::Read(p);
            }
            if d == 0 {
                return self.lit(c, t, 0, live);
            }
        }
        let d = d - 1;
        for _ in 0..6 {
            match self.r.below(7) {
                0 | 1 => return self.lit(c, t, d, live),
                2 => {
                    let fs = t.fields();
                    let i = self.r.below(fs.len());
                    let v = self.arg(c, fs[i].1, d, live);
                    return SE::Update(t, i, Box::new(v), Box::new(self.st(c, t, d, live)));
                }
                3 if t == T::P => {
                    return SE::New(
                        Box::new(self.num(c, d, live)),
                        Box::new(self.num(c, d, live)),
                    );
                }
                4 if t == T::P && c.method.is_none() => {
                    return SE::Scaled(
                        Box::new(self.st(c, t, d, live)),
                        Box::new(self.num(c, d, live)),
                    );
                }
                5 if live && c.subs > 0 => {
                    let k = self.r.below(c.subs);
                    let sig = self.subs[k].clone();
                    if sig.result == Some(Ty::S(t)) {
                        return SE::Sub(k, self.args(c, &sig.params, d, live));
                    }
                }
                _ => {
                    if let Some(p) = self.pick_place(c, Ty::S(t), false, live, d) {
                        return SE::Read(p);
                    }
                }
            }
        }
        self.lit(c, t, d, live)
    }

    /// A literal with its fields in a random order.
    fn lit(&mut self, c: &Ctx, t: T, d: u32, live: bool) -> SE {
        let mut order: Vec<usize> = (0..t.fields().len()).collect();
        if self.r.one_in(2) {
            order.reverse();
        }
        let fields = order
            .into_iter()
            .map(|i| (i, self.arg(c, t.fields()[i].1, d, live)))
            .collect();
        SE::Lit(t, fields)
    }

    fn cond(&mut self, c: &Ctx, d: u32, live: bool) -> B {
        if d == 0 {
            return B::Lt(self.num(c, 0, live), self.num(c, 0, live));
        }
        let d = d - 1;
        match self.r.below(8) {
            0 => B::Lit(self.r.one_in(2)),
            1 | 2 => B::Lt(self.num(c, d, live), self.num(c, d, live)),
            3 => B::Eq(self.num(c, d, live), self.num(c, d, live)),
            4 => {
                let ts = Self::types(c);
                if ts.is_empty() {
                    return B::Lt(self.num(c, d, live), self.num(c, d, live));
                }
                let t = ts[self.r.below(ts.len())];
                B::SEq(
                    self.r.one_in(2),
                    self.st(c, t, d, live),
                    self.st(c, t, d, live),
                )
            }
            5 => B::Not(Box::new(self.cond(c, d, live))),
            6 => B::And(
                Box::new(self.cond(c, d, live)),
                Box::new(self.cond(c, d, false)),
            ),
            _ => B::Or(
                Box::new(self.cond(c, d, live)),
                Box::new(self.cond(c, d, false)),
            ),
        }
    }

    fn block(&mut self, c: &Ctx, n: usize, d: u32) -> Vec<S> {
        let mut c = c.clone();
        (0..n).map(|_| self.stmt(&mut c, d)).collect()
    }

    fn stmt(&mut self, c: &mut Ctx, d: u32) -> S {
        let live = true;
        let inner = Ctx {
            ret: None,
            ..c.clone()
        };
        for _ in 0..16 {
            match self.r.below(20) {
                0 | 1 if c.method.is_none() => {
                    let name = self.fresh("l");
                    let ts = Self::types(c);
                    let (kind, a) = if self.r.one_in(2) || ts.is_empty() {
                        (Kind::Num, Arg::N(self.num(c, d + 1, live)))
                    } else {
                        let t = ts[self.r.below(ts.len())];
                        (Kind::S(t), Arg::S(self.st(c, t, d + 1, live)))
                    };
                    c.vars.push(Var {
                        name: name.clone(),
                        kind,
                        write: true,
                    });
                    return S::Let(name, a);
                }
                2..=4 => {
                    if let Some(p) = self.pick_place(c, Ty::Num, true, live, d) {
                        let v = self.num(c, d + 1, live);
                        return if self.r.one_in(2) {
                            S::Add(p, v)
                        } else {
                            S::Set(p, Arg::N(v))
                        };
                    }
                }
                5 | 6 => {
                    let ts = Self::types(c);
                    if ts.is_empty() {
                        continue;
                    }
                    let t = ts[self.r.below(ts.len())];
                    if let Some(p) = self.pick_place(c, Ty::S(t), true, live, d) {
                        return S::Set(p, Arg::S(self.st(c, t, d + 1, live)));
                    }
                }
                7 | 8 => {
                    let ts = Self::types(c);
                    if ts.is_empty() {
                        continue;
                    }
                    let t = ts[self.r.below(ts.len())];
                    if let Some(p) = self.pick_place(c, Ty::S(t), true, live, d) {
                        return S::MutCall(p, self.num(c, d, live));
                    }
                }
                9 => {
                    let arrs = Self::arrays(c);
                    if arrs.is_empty() {
                        continue;
                    }
                    let (a, t) = arrs[self.r.below(arrs.len())].clone();
                    if self.r.one_in(3) {
                        return S::RemoveAt(a, self.r.below(2));
                    }
                    return S::Push(a, self.st(c, t, d, live));
                }
                10 | 11 if d > 0 => {
                    let b = self.cond(c, d, live);
                    let t = {
                        let n = 1 + self.r.below(2);
                        self.block(&inner, n, d - 1)
                    };
                    let e = if self.r.one_in(2) {
                        {
                            let n = 1 + self.r.below(2);
                            self.block(&inner, n, d - 1)
                        }
                    } else {
                        Vec::new()
                    };
                    return S::If(b, t, e);
                }
                12 if d > 0 && c.method.is_none() => {
                    let counter = self.fresh("i");
                    let mut body = Ctx {
                        lp: Some(counter.clone()),
                        ..inner.clone()
                    };
                    body.vars.push(Var {
                        name: counter.clone(),
                        kind: Kind::Num,
                        write: false,
                    });
                    let n = 1 + self.r.below(3) as i64;
                    return S::While(counter, n, {
                        let n = 1 + self.r.below(3);
                        self.block(&body, n, d - 1)
                    });
                }
                13 if d > 0 && c.method.is_none() => {
                    let arrs = Self::arrays(c);
                    if arrs.is_empty() {
                        continue;
                    }
                    let (a, t) = arrs[self.r.below(arrs.len())].clone();
                    let v = self.fresh("e");
                    let mut body = Ctx {
                        lp: Some(String::new()),
                        ..inner.clone()
                    };
                    body.vars.push(Var {
                        name: v.clone(),
                        kind: Kind::S(t),
                        write: false,
                    });
                    return S::ForIn(v, a, {
                        let n = 1 + self.r.below(2);
                        self.block(&body, n, d - 1)
                    });
                }
                14 => {
                    if let Some(lp) = c.lp.clone() {
                        let b = self.cond(c, 1, live);
                        return if self.r.one_in(2) {
                            S::Break(b)
                        } else {
                            S::Continue(b, lp)
                        };
                    }
                }
                15 | 16 if c.subs > 0 => {
                    let k = self.r.below(c.subs);
                    let sig = self.subs[k].clone();
                    let args = if sig.tail {
                        vec![Arg::N(E::Const(self.r.below(4) as i64))]
                    } else {
                        self.args(c, &sig.params, d + 1, live)
                    };
                    return S::Call(k, args);
                }
                17 => {
                    if let Some(ret) = c.ret {
                        let b = self.cond(c, 1, live);
                        let v = ret.map(|t| self.arg(c, t, 1, live));
                        return S::Return(b, v);
                    }
                }
                18 if c.waits => return S::Wait,
                _ => {}
            }
        }
        // Something always possible: a number place, or `self.k`-free work.
        match self.pick_place(c, Ty::Num, true, live, 0) {
            Some(p) => S::Add(p, E::Const(self.r.small())),
            None => S::Wait,
        }
    }
}

fn value(r: &mut Rng, ty: Ty) -> V {
    match ty {
        Ty::Num => V::N(r.small()),
        Ty::S(t) => V::S(t.fields().iter().map(|f| value(r, f.1)).collect()),
    }
}

/// The method bodies, the same for every rule of the program.
pub fn methods(r: &mut Rng) -> Methods {
    let mut g = Gen {
        r,
        prefix: String::new(),
        names: 0,
        fns: Vec::new(),
        subs: Vec::new(),
    };
    let ctx = |t: T, write: bool, k: bool| {
        let mut vars = vec![Var {
            name: "self".into(),
            kind: Kind::S(t),
            write,
        }];
        if k {
            vars.push(Var {
                name: "k".into(),
                kind: Kind::Num,
                write: false,
            });
        }
        Ctx {
            vars,
            fns: 0,
            subs: 0,
            method: Some(t),
            ret: None,
            lp: None,
            waits: false,
        }
    };
    let get = T::ALL.map(|t| g.num(&ctx(t, false, false), 2, false));
    let mutate = T::ALL.map(|t| {
        let n = 1 + g.r.below(3);
        g.block(&ctx(t, true, true), n, 1)
    });
    let field = g.r.below(2);
    let scaled = (field, g.num(&ctx(T::P, false, true), 2, false));
    let _ = Meth::Get;
    Methods {
        get,
        mutate,
        scaled,
    }
}

/// One rule: globals, subroutines (each may call the ones before it),
/// inline functions (which may call any subroutine) and the body.
pub fn rule(r: &mut Rng, idx: usize) -> Rule {
    let mut g = Gen {
        r,
        prefix: format!("r{idx}_"),
        names: 0,
        fns: Vec::new(),
        subs: Vec::new(),
    };
    let mut globals: Vec<(String, Kind)> = Vec::new();
    for _ in 0..2 {
        let n = g.fresh("g");
        globals.push((n, Kind::Num));
    }
    for _ in 0..1 + g.r.below(2) {
        let t = T::ALL[g.r.below(3)];
        let n = g.fresh("g");
        globals.push((n, Kind::S(t)));
    }
    let t = T::ALL[g.r.below(3)];
    let n = g.fresh("g");
    globals.push((n, Kind::Arr(t)));
    let init: Vec<V> = globals
        .iter()
        .map(|(_, k)| match k {
            Kind::Num => value(g.r, Ty::Num),
            Kind::S(t) => value(g.r, Ty::S(*t)),
            Kind::Arr(t) => V::A(
                (0..1 + g.r.below(2))
                    .map(|_| value(g.r, Ty::S(*t)))
                    .collect(),
            ),
        })
        .collect();
    let gvars: Vec<Var> = globals
        .iter()
        .map(|(n, k)| Var {
            name: n.clone(),
            kind: *k,
            write: true,
        })
        .collect();
    let base = Ctx {
        vars: gvars,
        fns: 0,
        subs: 0,
        method: None,
        ret: None,
        lp: None,
        waits: false,
    };

    // Subroutines.
    let mut subs = Vec::new();
    for k in 0..1 + g.r.below(3) {
        let tail = g.r.one_in(5);
        let (params, result): (Vec<Ty>, Option<Ty>) = if tail {
            (vec![Ty::Num], None)
        } else {
            let params = (0..g.r.below(3))
                .map(|_| {
                    if g.r.one_in(2) {
                        Ty::Num
                    } else {
                        Ty::S(T::ALL[g.r.below(3)])
                    }
                })
                .collect();
            let result = match g.r.below(4) {
                0 => None,
                1 => Some(Ty::S(T::ALL[g.r.below(3)])),
                _ => Some(Ty::Num),
            };
            (params, result)
        };
        let pnames: Vec<(String, Ty)> = if tail {
            vec![("n".into(), Ty::Num)]
        } else {
            params
                .iter()
                .enumerate()
                .map(|(i, t)| (format!("a{i}"), *t))
                .collect()
        };
        let mut c = Ctx {
            subs: k,
            ret: if tail { None } else { Some(result) },
            waits: g.r.one_in(4),
            ..base.clone()
        };
        for (n, t) in &pnames {
            c.vars.push(Var {
                name: n.clone(),
                kind: match t {
                    Ty::Num => Kind::Num,
                    Ty::S(t) => Kind::S(*t),
                },
                write: false,
            });
        }
        let n = 1 + g.r.below(4);
        let body = g.block(&c, n, 2);
        let res = result.map(|t| {
            let mut c2 = c.clone();
            c2.ret = None;
            (t, g.arg(&c2, t, 2, true))
        });
        g.subs.push(Sig {
            params: params.clone(),
            result,
            tail,
            calls_sub: false,
        });
        subs.push(Func {
            params: pnames,
            body,
            result: res,
            tail,
        });
    }

    // Inline functions.
    let mut fns = Vec::new();
    for k in 0..g.r.below(3) {
        let params: Vec<Ty> = (0..1 + g.r.below(2))
            .map(|_| {
                if g.r.one_in(3) {
                    Ty::S(T::ALL[g.r.below(3)])
                } else {
                    Ty::Num
                }
            })
            .collect();
        let pnames: Vec<(String, Ty)> = params
            .iter()
            .enumerate()
            .map(|(i, t)| (format!("a{i}"), *t))
            .collect();
        let calls_sub = g.r.one_in(2);
        let mut c = Ctx {
            fns: k,
            subs: if calls_sub { subs.len() } else { 0 },
            ret: Some(Some(Ty::Num)),
            ..base.clone()
        };
        for (n, t) in &pnames {
            c.vars.push(Var {
                name: n.clone(),
                kind: match t {
                    Ty::Num => Kind::Num,
                    Ty::S(t) => Kind::S(*t),
                },
                write: false,
            });
        }
        let n = 1 + g.r.below(3);
        let body = g.block(&c, n, 1);
        let mut c2 = c.clone();
        c2.ret = None;
        let res = g.num(&c2, 2, true);
        // The rest of the generator only needs to know whether a call
        // might run a subroutine.
        let calls = mentions_sub(&body, &res, &g.fns);
        g.fns.push(Sig {
            params,
            result: Some(Ty::Num),
            tail: false,
            calls_sub: calls,
        });
        fns.push(Func {
            params: pnames,
            body,
            result: Some((Ty::Num, Arg::N(res))),
            tail: false,
        });
    }

    let c = Ctx {
        fns: fns.len(),
        subs: subs.len(),
        waits: true,
        ..base
    };
    let n = 8 + g.r.below(6);
    let body = g.block(&c, n, 2);
    let player = idx == 1 && g.r.one_in(2);
    Rule {
        idx,
        player,
        globals,
        init,
        fns,
        subs,
        body,
    }
}

/// Whether a function body or result may call a subroutine (directly).
/// True if `body` or `res` may run a subroutine: directly, or through an
/// inline function that does.
fn mentions_sub(body: &[S], res: &E, fns: &[Sig]) -> bool {
    let text = format!("{body:?}{res:?}");
    text.contains("Sub(")
        || text.contains("Call(")
        || fns
            .iter()
            .enumerate()
            .any(|(k, f)| f.calls_sub && text.contains(&format!("Fn({k}, ")))
}

pub fn program(seed: u64) -> Prog {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15 ^ seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
    let methods = methods(&mut r);
    let rules = (0..2).map(|i| rule(&mut r, i)).collect();
    Prog { methods, rules }
}
