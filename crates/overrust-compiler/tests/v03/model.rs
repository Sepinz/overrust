//! Runs a [`Prog`] the way Rust would. Programs Rust would reject at run
//! time (a number too large to stay exact, an index out of range, too
//! many steps) make the model `invalid`; the generator then tries again.

use std::collections::HashMap;

use super::{Arg, B, Base, E, Func, Op, Place, Prog, Q, Rule, S, SE, T, Ty};

#[derive(Clone, PartialEq, Debug)]
pub enum V {
    N(i64),
    S(Vec<V>),
    A(Vec<V>),
}

impl V {
    /// The number; 0 for a value that is not one (only in a program the
    /// model already found invalid).
    pub fn num(&self) -> i64 {
        match self {
            V::N(n) => *n,
            _ => 0,
        }
    }

    /// The field at `path`; a value that is not a struct (left by a
    /// program the model already found invalid) stands for itself.
    fn at(&self, path: &[usize]) -> &V {
        let mut v = self;
        for &i in path {
            match v {
                V::S(fs) if i < fs.len() => v = &fs[i],
                _ => return v,
            }
        }
        v
    }

    fn at_mut(&mut self, path: &[usize]) -> &mut V {
        match path.split_first() {
            Some((&i, rest)) if matches!(self, V::S(fs) if i < fs.len()) => {
                let V::S(fs) = self else { unreachable!() };
                fs[i].at_mut(rest)
            }
            _ => self,
        }
    }

    /// The zero value of a type.
    pub fn zero(ty: Ty) -> V {
        match ty {
            Ty::Num => V::N(0),
            Ty::S(t) => V::S(t.fields().iter().map(|f| V::zero(f.1)).collect()),
        }
    }
}

/// Values beyond this stop being exact in 32-bit floating point.
const MAX_NUM: i64 = 1 << 20;
const MAX_STEPS: u64 = 4000;
const MAX_LEN: usize = 12;

enum Flow {
    Normal,
    Break,
    Continue,
    Return(Option<V>),
}

/// A place with its index resolved.
struct At {
    var: String,
    elem: Option<usize>,
    path: Vec<usize>,
}

pub struct Model<'a> {
    prog: &'a Prog,
    rule: &'a Rule,
    pub globals: HashMap<String, V>,
    frames: Vec<HashMap<String, V>>,
    pub invalid: bool,
    steps: u64,
}

impl<'a> Model<'a> {
    pub fn new(prog: &'a Prog, rule: &'a Rule) -> Self {
        let globals = rule
            .globals
            .iter()
            .zip(&rule.init)
            .map(|((n, _), v)| (n.clone(), v.clone()))
            .collect();
        Model {
            prog,
            rule,
            globals,
            frames: vec![HashMap::new()],
            invalid: false,
            steps: 0,
        }
    }

    /// Runs the rule body; returns its top-level locals.
    pub fn run(&mut self) -> HashMap<String, V> {
        let body = &self.rule.body;
        self.block(body);
        self.frames.pop().unwrap_or_default()
    }

    fn lookup(&self, name: &str) -> Option<&V> {
        self.frames
            .last()
            .and_then(|f| f.get(name))
            .or_else(|| self.globals.get(name))
    }

    fn slot(&mut self, name: &str) -> Option<&mut V> {
        if self.frames.last().is_some_and(|f| f.contains_key(name)) {
            return self.frames.last_mut().unwrap().get_mut(name);
        }
        self.globals.get_mut(name)
    }

    fn fail(&mut self) {
        self.invalid = true;
    }

    fn checked(&mut self, n: i64) -> i64 {
        if n.abs() > MAX_NUM {
            self.fail();
            0
        } else {
            n
        }
    }

    fn resolve(&mut self, p: &Place) -> Option<At> {
        match &p.base {
            Base::Var(v) => Some(At {
                var: v.clone(),
                elem: None,
                path: p.path.clone(),
            }),
            Base::Elem(a, i) => {
                let i = self.num(i);
                let len = match self.lookup(a) {
                    Some(V::A(xs)) => xs.len(),
                    _ => 0,
                };
                if len == 0 || self.invalid {
                    self.fail();
                    return None;
                }
                Some(At {
                    var: a.clone(),
                    elem: Some(i.unsigned_abs() as usize % len),
                    path: p.path.clone(),
                })
            }
        }
    }

    fn read(&mut self, at: &At) -> V {
        let Some(v) = self.lookup(&at.var).cloned() else {
            self.fail();
            return V::N(0);
        };
        let v = match (at.elem, v) {
            (None, v) => v,
            (Some(i), V::A(xs)) => match xs.get(i) {
                Some(x) => x.clone(),
                None => {
                    self.fail();
                    return V::N(0);
                }
            },
            _ => {
                self.fail();
                return V::N(0);
            }
        };
        v.at(&at.path).clone()
    }

    fn write(&mut self, at: &At, new: V) {
        let Some(v) = self.slot(&at.var) else {
            self.invalid = true;
            return;
        };
        let target = match at.elem {
            None => v,
            Some(i) => match v {
                V::A(xs) if i < xs.len() => &mut xs[i],
                _ => {
                    self.invalid = true;
                    return;
                }
            },
        };
        *target.at_mut(&at.path) = new;
    }

    fn read_place(&mut self, p: &Place) -> V {
        match self.resolve(p) {
            Some(at) => self.read(&at),
            None => V::N(0),
        }
    }

    fn arg(&mut self, a: &Arg) -> V {
        match a {
            Arg::N(e) => V::N(self.num(e)),
            Arg::S(s) => self.st(s),
        }
    }

    pub fn num(&mut self, e: &E) -> i64 {
        if self.invalid {
            return 0;
        }
        let n = match e {
            E::Const(n) => *n,
            E::Read(p) => match self.read_place(p) {
                V::N(n) => n,
                _ => {
                    self.fail();
                    0
                }
            },
            E::Bin(op, a, b) => {
                let x = self.num(a);
                let y = self.num(b);
                match op {
                    Op::Add => x + y,
                    Op::Sub => x - y,
                }
            }
            E::Scale(a, k) => self.num(a) * k,
            E::If(c, a, b) => {
                if self.test(c) {
                    self.num(a)
                } else {
                    self.num(b)
                }
            }
            E::Fn(k, args) => {
                let f = &self.rule.fns[*k];
                self.call(f, args).map_or(0, |v| v.num())
            }
            E::Sub(k, args) => {
                let f = &self.rule.subs[*k];
                self.call(f, args).map_or(0, |v| v.num())
            }
            E::Get(s) => {
                let t = self.type_of(s);
                let v = self.st(s);
                self.get(t, v)
            }
            E::Field(s, path) => {
                let v = self.st(s);
                v.at(path).num()
            }
            E::Len(a) => match self.lookup(a) {
                Some(V::A(xs)) => xs.len() as i64,
                _ => {
                    self.fail();
                    0
                }
            },
            E::Query(a, _, q) => match self.lookup(a) {
                Some(V::A(xs)) => query(xs, q),
                _ => {
                    self.fail();
                    0
                }
            },
        };
        if self.invalid { 0 } else { self.checked(n) }
    }

    /// The type of a struct expression.
    fn type_of(&self, s: &SE) -> T {
        match s {
            SE::Lit(t, _) | SE::Update(t, ..) => *t,
            SE::New(..) | SE::Scaled(..) => T::P,
            SE::Sub(k, _) => match self.rule.subs[*k].result {
                Some((Ty::S(t), _)) => t,
                _ => panic!("struct result of a non-struct subroutine"),
            },
            SE::Read(p) => match p.ty() {
                Ty::S(t) => t,
                Ty::Num => panic!("struct read of a number"),
            },
        }
    }

    fn get(&mut self, t: T, v: V) -> i64 {
        let e = &self.prog.methods.get[t as usize];
        self.frames.push(HashMap::from([("self".to_string(), v)]));
        let n = self.num(e);
        self.frames.pop();
        n
    }

    pub fn st(&mut self, s: &SE) -> V {
        if self.invalid {
            return V::N(0);
        }
        match s {
            SE::Read(p) => self.read_place(p),
            SE::Lit(t, fields) => {
                let mut out: Vec<V> = t.fields().iter().map(|f| V::zero(f.1)).collect();
                for (i, a) in fields {
                    out[*i] = self.arg(a);
                }
                V::S(out)
            }
            SE::Update(_, i, a, base) => {
                let x = self.arg(a);
                let mut b = self.st(base);
                if let V::S(fs) = &mut b {
                    fs[*i] = x;
                }
                b
            }
            SE::New(a, b) => {
                let x = self.num(a);
                let y = self.num(b);
                V::S(vec![V::N(x), V::N(y)])
            }
            SE::Scaled(base, k) => {
                let me = self.st(base);
                let k = self.num(k);
                let (field, e) = &self.prog.methods.scaled;
                self.frames.push(HashMap::from([
                    ("self".to_string(), me.clone()),
                    ("k".to_string(), V::N(k)),
                ]));
                let x = self.num(e);
                self.frames.pop();
                let mut out = me;
                if let V::S(fs) = &mut out {
                    fs[*field] = V::N(x);
                }
                out
            }
            SE::Sub(k, args) => {
                let f = &self.rule.subs[*k];
                self.call(f, args).unwrap_or(V::N(0))
            }
        }
    }

    fn call(&mut self, f: &Func, args: &[Arg]) -> Option<V> {
        let vals: Vec<V> = args.iter().map(|a| self.arg(a)).collect();
        if self.invalid {
            return None;
        }
        let frame: HashMap<String, V> = f.params.iter().map(|p| p.0.clone()).zip(vals).collect();
        self.frames.push(frame);
        let out = if f.tail {
            let n = self.lookup("n").map_or(0, V::num);
            if n > 0 {
                self.block(&f.body);
                self.frames.pop();
                // The call is the last thing: what it leaves is the result.
                return self.call(f, &[Arg::N(E::Const(n - 1))]);
            }
            None
        } else {
            match self.block(&f.body) {
                Flow::Return(v) => v,
                _ => f.result.as_ref().map(|(_, a)| self.arg(a)),
            }
        };
        self.frames.pop();
        out
    }

    pub fn test(&mut self, b: &B) -> bool {
        if self.invalid {
            return false;
        }
        match b {
            B::Lit(v) => *v,
            B::Lt(x, y) => {
                let a = self.num(x);
                a < self.num(y)
            }
            B::Eq(x, y) => {
                let a = self.num(x);
                a == self.num(y)
            }
            B::SEq(ne, x, y) => {
                let a = self.st(x);
                (a == self.st(y)) != *ne
            }
            B::Not(x) => !self.test(x),
            B::And(x, y) => self.test(x) && self.test(y),
            B::Or(x, y) => self.test(x) || self.test(y),
        }
    }

    fn block(&mut self, b: &[S]) -> Flow {
        for s in b {
            match self.stmt(s) {
                Flow::Normal => {}
                f => return f,
            }
            if self.invalid {
                return Flow::Normal;
            }
        }
        Flow::Normal
    }

    fn stmt(&mut self, s: &S) -> Flow {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            self.fail();
        }
        if self.invalid {
            return Flow::Normal;
        }
        match s {
            S::Let(n, a) => {
                let v = self.arg(a);
                self.frames.last_mut().unwrap().insert(n.clone(), v);
            }
            S::Set(p, a) => {
                let v = self.arg(a);
                if let Some(at) = self.resolve(p) {
                    self.write(&at, v);
                }
            }
            S::Add(p, e) => {
                let v = self.num(e);
                if let Some(at) = self.resolve(p) {
                    let old = self.read(&at).num();
                    let n = self.checked(old + v);
                    self.write(&at, V::N(n));
                }
            }
            S::MutCall(p, k) => {
                if let Some(at) = self.resolve(p) {
                    let k = self.num(k);
                    let me = self.read(&at);
                    if self.invalid {
                        return Flow::Normal;
                    }
                    let Ty::S(t) = p.ty() else {
                        panic!("method on a number")
                    };
                    let me = self.mutate(t, me, k);
                    self.write(&at, me);
                }
            }
            S::Push(a, s) => {
                let v = self.st(s);
                match self.slot(a) {
                    Some(V::A(xs)) if xs.len() < MAX_LEN => xs.push(v),
                    _ => self.fail(),
                }
            }
            S::RemoveAt(a, k) => {
                if let Some(V::A(xs)) = self.slot(a)
                    && xs.len() > k + 1
                {
                    xs.remove(*k);
                }
            }
            S::If(c, t, e) => {
                return if self.test(c) {
                    self.block(t)
                } else {
                    self.block(e)
                };
            }
            S::While(c, n, body) => {
                self.frames.last_mut().unwrap().insert(c.clone(), V::N(0));
                loop {
                    let i = self.lookup(c).map_or(0, V::num);
                    if i >= *n || self.invalid {
                        break;
                    }
                    match self.block(body) {
                        Flow::Break => break,
                        Flow::Return(v) => return Flow::Return(v),
                        // `continue` counted up itself.
                        Flow::Continue => {}
                        Flow::Normal => {
                            if let Some(V::N(x)) = self.slot(c) {
                                *x += 1;
                            }
                        }
                    }
                }
            }
            S::ForIn(v, a, body) => {
                let xs = match self.lookup(a) {
                    Some(V::A(xs)) => xs.clone(),
                    _ => {
                        self.fail();
                        return Flow::Normal;
                    }
                };
                for x in xs {
                    self.frames.last_mut().unwrap().insert(v.clone(), x);
                    match self.block(body) {
                        Flow::Break => break,
                        Flow::Return(r) => return Flow::Return(r),
                        _ => {}
                    }
                    if self.invalid {
                        break;
                    }
                }
            }
            S::Break(c) => {
                if self.test(c) {
                    return Flow::Break;
                }
            }
            S::Continue(c, counter) => {
                if self.test(c) {
                    if !counter.is_empty()
                        && let Some(V::N(x)) = self.slot(counter)
                    {
                        *x += 1;
                    }
                    return Flow::Continue;
                }
            }
            S::Call(k, args) => {
                let f = &self.rule.subs[*k];
                self.call(f, args);
            }
            S::Return(c, a) => {
                if self.test(c) {
                    let v = a.as_ref().map(|a| self.arg(a));
                    return Flow::Return(v);
                }
            }
            S::Wait => {}
        }
        Flow::Normal
    }

    /// Runs `t`'s `&mut self` method on `me`; returns the new value.
    fn mutate(&mut self, t: T, me: V, k: i64) -> V {
        let body = &self.prog.methods.mutate[t as usize];
        self.frames.push(HashMap::from([
            ("self".to_string(), me),
            ("k".to_string(), V::N(k)),
        ]));
        self.block(body);
        let f = self.frames.pop().unwrap();
        f.get("self").cloned().unwrap_or(V::N(0))
    }
}

/// [`E::Query`] on the elements `xs`. A missing element reads 0 in every
/// field, as the Workshop reads past the end of an array.
fn query(xs: &[V], q: &Q) -> i64 {
    let below = |x: &V, p: &[usize], k: i64| x.at(p).num() < k;
    match q {
        Q::CountBelow(p, k) => xs.iter().filter(|x| below(x, p, *k)).count() as i64,
        Q::MapAt(p, i) => xs.get(*i).map_or(0, |x| x.at(p).num()),
        Q::PickBelow(p, k, last, g) => {
            let mut hits = xs.iter().filter(|x| below(x, p, *k));
            let x = if *last { hits.next_back() } else { hits.next() };
            x.map_or(0, |x| x.at(g).num())
        }
        Q::AnyBelow(p, k) => i64::from(xs.iter().any(|x| below(x, p, *k))),
        Q::SumBelow(p, k, g) => xs
            .iter()
            .filter(|x| below(x, p, *k))
            .map(|x| x.at(g).num())
            .sum(),
        Q::SumWithIndex(p) => xs
            .iter()
            .enumerate()
            .map(|(i, x)| x.at(p).num() + i as i64)
            .sum(),
        Q::IndexOfAt(i) => {
            let want: Vec<i64> = match xs.get(*i) {
                Some(x) => leaves(x),
                None => xs
                    .first()
                    .map_or_else(Vec::new, |x| vec![0; leaves(x).len()]),
            };
            xs.iter()
                .position(|x| leaves(x) == want)
                .map_or(-1, |j| j as i64)
        }
    }
}

/// Every number in `v`, in field order.
fn leaves(v: &V) -> Vec<i64> {
    match v {
        V::N(n) => vec![*n],
        V::S(fs) | V::A(fs) => fs.iter().flat_map(leaves).collect(),
    }
}
