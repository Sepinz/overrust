//! Random v0.3 programs (structs, methods, subroutines with parameters and
//! results) and an independent model of what they must do.
//!
//! The program is an AST ([`Prog`]); `gen` makes one, `render` writes its
//! OverRust source, `model` runs it the way Rust would, and `reduce` cuts
//! a failing one down. The model shares nothing with the compiler.

pub mod generate;
pub mod model;
pub mod reduce;
pub mod render;

/// xorshift64.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn small(&mut self) -> i64 {
        self.below(13) as i64 - 4
    }
    pub fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

/// The struct types: `P { x, y }`, `Q { p: P, n }`, `R { q: Q, m }`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum T {
    P,
    Q,
    R,
}

/// The type of a field, a parameter or a result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ty {
    Num,
    S(T),
}

impl T {
    pub const ALL: [T; 3] = [T::P, T::Q, T::R];

    pub fn name(self) -> &'static str {
        match self {
            T::P => "P",
            T::Q => "Q",
            T::R => "R",
        }
    }

    pub fn fields(self) -> &'static [(&'static str, Ty)] {
        match self {
            T::P => &[("x", Ty::Num), ("y", Ty::Num)],
            T::Q => &[("p", Ty::S(T::P)), ("n", Ty::Num)],
            T::R => &[("q", Ty::S(T::Q)), ("m", Ty::Num)],
        }
    }

    /// The type reached by following `path` (field indices) from `self`.
    pub fn at(self, path: &[usize]) -> Ty {
        let mut ty = Ty::S(self);
        for &i in path {
            let Ty::S(t) = ty else {
                panic!("field of a number")
            };
            ty = t.fields()[i].1;
        }
        ty
    }
}

/// Where a variable lives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Num,
    S(T),
    /// An array of structs.
    Arr(T),
}

/// The start of a place: a variable, or an element of an array of
/// structs at `abs(index) % len` (arrays are never empty).
#[derive(Clone, Debug)]
pub enum Base {
    Var(String),
    Elem(String, Box<E>),
}

/// A variable or array element, then fields.
#[derive(Clone, Debug)]
pub struct Place {
    pub base: Base,
    /// The struct type of the base (`None` for a number variable).
    pub t: Option<T>,
    pub path: Vec<usize>,
}

impl Place {
    pub fn var(v: &str) -> Place {
        Place {
            base: Base::Var(v.to_string()),
            t: None,
            path: Vec::new(),
        }
    }

    /// The type of the place.
    pub fn ty(&self) -> Ty {
        match self.t {
            Some(t) => t.at(&self.path),
            None => Ty::Num,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Op {
    Add,
    Sub,
}

/// Methods. Their bodies are generated per program ([`Methods`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Meth {
    /// `P::sum(&self) -> Number`, `Q::total`, `R::score`.
    Get,
    /// `P::bump(&mut self, k)`, `Q::shift`, `R::deep`.
    Mut,
}

impl Meth {
    pub fn name(self, t: T) -> &'static str {
        match (self, t) {
            (Meth::Get, T::P) => "sum",
            (Meth::Get, T::Q) => "total",
            (Meth::Get, T::R) => "score",
            (Meth::Mut, T::P) => "bump",
            (Meth::Mut, T::Q) => "shift",
            (Meth::Mut, T::R) => "deep",
        }
    }
}

/// A number.
#[derive(Clone, Debug)]
pub enum E {
    Const(i64),
    /// A number field or variable.
    Read(Place),
    Bin(Op, Box<E>, Box<E>),
    Scale(Box<E>, i64),
    If(Box<B>, Box<E>, Box<E>),
    /// An inline function of the rule.
    Fn(usize, Vec<Arg>),
    /// A subroutine of the rule with a number result.
    Sub(usize, Vec<Arg>),
    /// `s.sum()` and the like.
    Get(Box<SE>),
    /// A number field of a struct value: `P::new(1, 2).x`.
    Field(Box<SE>, Vec<usize>),
    Len(String),
    /// An array method of an array of structs (`T` is its type), with
    /// closures that compare a number field with a constant.
    Query(String, T, Q),
}

/// The array-of-structs methods [`E::Query`] uses. A path names a number
/// field of the element.
#[derive(Clone, Debug)]
pub enum Q {
    /// `a.filter(|zq| zq.path < k).len()`
    CountBelow(Vec<usize>, i64),
    /// `a.map(|zq| zq.path)[i]`
    MapAt(Vec<usize>, usize),
    /// `a.filter(|zq| zq.path < k).first().get` (`last` with the flag)
    PickBelow(Vec<usize>, i64, bool, Vec<usize>),
    /// `(if a.any(|zq| zq.path < k) { 1 } else { 0 })`
    AnyBelow(Vec<usize>, i64),
    /// `a.index_of(a[i])`
    IndexOfAt(usize),
    /// `a.filter(|zq| zq.path < k).sum_by(|zq| zq.path2)`
    SumBelow(Vec<usize>, i64, Vec<usize>),
    /// `a.sum_by(|zq, i| zq.path + i)`
    SumWithIndex(Vec<usize>),
}

/// A struct value of a known type.
#[derive(Clone, Debug)]
pub enum SE {
    Read(Place),
    /// Every field, in the order written (field index, value).
    Lit(T, Vec<(usize, Arg)>),
    /// `T { field: v, ..base }`.
    Update(T, usize, Box<Arg>, Box<SE>),
    /// `P::new(a, b)`.
    New(Box<E>, Box<E>),
    /// `s.scaled(k)` (`P`, `self` by value).
    Scaled(Box<SE>, Box<E>),
    /// A subroutine of the rule with a struct result.
    Sub(usize, Vec<Arg>),
}

#[derive(Clone, Debug)]
pub enum Arg {
    N(E),
    S(SE),
}

#[derive(Clone, Debug)]
pub enum B {
    Lit(bool),
    Lt(E, E),
    Eq(E, E),
    /// `a == b` on structs, or `!=` when the flag is set.
    SEq(bool, SE, SE),
    Not(Box<B>),
    And(Box<B>, Box<B>),
    Or(Box<B>, Box<B>),
}

#[derive(Clone, Debug)]
pub enum S {
    /// `let mut v = e;` of a number or a struct.
    Let(String, Arg),
    /// `place = v` (number or struct place).
    Set(Place, Arg),
    /// `place += e` on a number place.
    Add(Place, E),
    /// `place.bump(k)` and the like.
    MutCall(Place, E),
    Push(String, SE),
    /// `if a.len() > k + 1 { a.remove_at(k); }`
    RemoveAt(String, usize),
    If(B, Vec<S>, Vec<S>),
    /// `let mut c = 0; while c < n { body; c += 1; }`
    While(String, i64, Vec<S>),
    /// `for v in a { body }`; `v` is a read-only copy.
    ForIn(String, String, Vec<S>),
    /// `if c { break; }`
    Break(B),
    /// `if c { counter += 1; continue; }`
    Continue(B, String),
    /// A call of a subroutine as a statement.
    Call(usize, Vec<Arg>),
    /// `if c { return v; }` in a subroutine or inline function, at its top
    /// level.
    Return(B, Option<Arg>),
    Wait,
}

/// An inline function or subroutine of a rule.
#[derive(Clone, Debug)]
pub struct Func {
    pub params: Vec<(String, Ty)>,
    pub body: Vec<S>,
    /// `None`: no result.
    pub result: Option<(Ty, Arg)>,
    /// A subroutine that calls itself last: `if n > 0 { body; f(n - 1); }`.
    pub tail: bool,
}

/// The bodies of the six methods; each is written with `self` (and `k`
/// for the `&mut self` and `self` ones).
#[derive(Clone, Debug)]
pub struct Methods {
    /// `Get` result per type.
    pub get: [E; 3],
    /// `Mut` body per type.
    pub mutate: [Vec<S>; 3],
    /// `P::scaled`: the field set, and its value.
    pub scaled: (usize, E),
}

/// One rule: its globals with initial values, functions, subroutines and
/// body.
#[derive(Clone, Debug)]
pub struct Rule {
    pub idx: usize,
    /// A player rule: its state is player variables, its subroutines are
    /// `#[subroutine(player)]`, and it runs once for each player.
    pub player: bool,
    pub globals: Vec<(String, Kind)>,
    pub init: Vec<model::V>,
    pub fns: Vec<Func>,
    pub subs: Vec<Func>,
    pub body: Vec<S>,
}

#[derive(Clone, Debug)]
pub struct Prog {
    pub methods: Methods,
    pub rules: Vec<Rule>,
}
