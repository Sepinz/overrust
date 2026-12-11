//! Writes a [`Prog`] as OverRust source, with checks of the values the
//! model computed.

use std::fmt::Write as _;

use super::model::{Model, V};
use super::{Arg, B, Base, E, Func, Kind, Meth, Op, Place, Prog, Q, Rule, S, SE, T, Ty};

fn ty(t: Ty) -> &'static str {
    match t {
        Ty::Num => "Number",
        Ty::S(t) => t.name(),
    }
}

fn int(n: i64, out: &mut String) {
    if n < 0 {
        write!(out, "({n})").unwrap();
    } else {
        write!(out, "{n}").unwrap();
    }
}

/// `p` is the rule's prefix, for its functions' names; `subs` the
/// result types of its subroutines.
struct W {
    p: String,
    subs: Vec<Option<Ty>>,
    out: String,
}

impl W {
    /// The type of a struct expression.
    fn st_type(&self, s: &SE) -> T {
        match s {
            SE::Sub(k, _) => match self.subs[*k] {
                Some(Ty::S(t)) => t,
                _ => panic!("struct result of a subroutine without one"),
            },
            other => st_type(other),
        }
    }

    fn place(&mut self, pl: &Place) {
        match &pl.base {
            Base::Var(v) => self.out.push_str(v),
            Base::Elem(a, i) => {
                write!(self.out, "{a}[abs(").unwrap();
                self.num(i);
                write!(self.out, ") % {a}.len()]").unwrap();
            }
        }
        let mut t = pl.t;
        for &i in &pl.path {
            let tt = t.expect("field of a number");
            let (name, fty) = tt.fields()[i];
            self.out.push('.');
            self.out.push_str(name);
            t = match fty {
                Ty::S(x) => Some(x),
                Ty::Num => None,
            };
        }
    }

    fn args(&mut self, args: &[Arg]) {
        self.out.push('(');
        for (i, a) in args.iter().enumerate() {
            if i > 0 {
                self.out.push_str(", ");
            }
            self.arg(a);
        }
        self.out.push(')');
    }

    fn arg(&mut self, a: &Arg) {
        match a {
            Arg::N(e) => self.num(e),
            Arg::S(s) => self.st(s),
        }
    }

    fn num(&mut self, e: &E) {
        match e {
            E::Const(n) => int(*n, &mut self.out),
            E::Read(pl) => self.place(pl),
            E::Bin(op, a, b) => {
                self.out.push('(');
                self.num(a);
                self.out.push_str(match op {
                    Op::Add => " + ",
                    Op::Sub => " - ",
                });
                self.num(b);
                self.out.push(')');
            }
            E::Scale(a, k) => {
                self.out.push('(');
                self.num(a);
                self.out.push_str(" * ");
                int(*k, &mut self.out);
                self.out.push(')');
            }
            E::If(c, a, b) => {
                self.out.push_str("(if ");
                self.cond(c);
                self.out.push_str(" { ");
                self.num(a);
                self.out.push_str(" } else { ");
                self.num(b);
                self.out.push_str(" })");
            }
            E::Fn(k, args) => {
                write!(self.out, "{}fn{k}", self.p).unwrap();
                self.args(args);
            }
            E::Sub(k, args) => {
                write!(self.out, "{}sub{k}", self.p).unwrap();
                self.args(args);
            }
            E::Get(s) => {
                let t = self.st_type(s);
                self.recv(s);
                write!(self.out, ".{}()", Meth::Get.name(t)).unwrap();
            }
            E::Field(s, path) => {
                self.recv(s);
                let mut t = self.st_type(s);
                for &i in path {
                    let (name, fty) = t.fields()[i];
                    write!(self.out, ".{name}").unwrap();
                    if let Ty::S(x) = fty {
                        t = x;
                    }
                }
            }
            E::Len(a) => write!(self.out, "{a}.len()").unwrap(),
            E::Query(a, t, q) => {
                let f = |p: &[usize]| field_path(*t, p);
                match q {
                    Q::CountBelow(p, k) => {
                        write!(self.out, "{a}.filter(|zq| zq{} < ", f(p)).unwrap();
                        int(*k, &mut self.out);
                        self.out.push_str(").len()");
                    }
                    Q::MapAt(p, i) => write!(self.out, "{a}.map(|zq| zq{})[{i}]", f(p)).unwrap(),
                    Q::PickBelow(p, k, last, g) => {
                        write!(self.out, "{a}.filter(|zq| zq{} < ", f(p)).unwrap();
                        int(*k, &mut self.out);
                        let m = if *last { "last" } else { "first" };
                        write!(self.out, ").{m}(){}", f(g)).unwrap();
                    }
                    Q::AnyBelow(p, k) => {
                        write!(self.out, "(if {a}.any(|zq| zq{} < ", f(p)).unwrap();
                        int(*k, &mut self.out);
                        self.out.push_str(") { 1 } else { 0 })");
                    }
                    Q::IndexOfAt(i) => write!(self.out, "{a}.index_of({a}[{i}])").unwrap(),
                    Q::SumBelow(p, k, g) => {
                        write!(self.out, "{a}.filter(|zq| zq{} < ", f(p)).unwrap();
                        int(*k, &mut self.out);
                        write!(self.out, ").sum_by(|zq| zq{})", f(g)).unwrap();
                    }
                    Q::SumWithIndex(p) => {
                        write!(self.out, "{a}.sum_by(|zq, zi| zq{} + zi)", f(p)).unwrap();
                    }
                }
            }
        }
    }

    /// A struct value used as a receiver: literals in parentheses.
    fn recv(&mut self, s: &SE) {
        if matches!(s, SE::Lit(..) | SE::Update(..)) {
            self.out.push('(');
            self.st(s);
            self.out.push(')');
        } else {
            self.st(s);
        }
    }

    fn st(&mut self, s: &SE) {
        match s {
            SE::Read(pl) => self.place(pl),
            SE::Lit(t, fields) => {
                write!(self.out, "{} {{ ", t.name()).unwrap();
                for (n, (i, a)) in fields.iter().enumerate() {
                    if n > 0 {
                        self.out.push_str(", ");
                    }
                    write!(self.out, "{}: ", t.fields()[*i].0).unwrap();
                    self.arg(a);
                }
                self.out.push_str(" }");
            }
            SE::Update(t, i, a, base) => {
                write!(self.out, "{} {{ {}: ", t.name(), t.fields()[*i].0).unwrap();
                self.arg(a);
                self.out.push_str(", ..");
                self.st(base);
                self.out.push_str(" }");
            }
            SE::New(a, b) => {
                self.out.push_str("P::new(");
                self.num(a);
                self.out.push_str(", ");
                self.num(b);
                self.out.push(')');
            }
            SE::Scaled(base, k) => {
                self.recv(base);
                self.out.push_str(".scaled(");
                self.num(k);
                self.out.push(')');
            }
            SE::Sub(k, args) => {
                write!(self.out, "{}sub{k}", self.p).unwrap();
                self.args(args);
            }
        }
    }

    fn cond(&mut self, b: &B) {
        match b {
            B::Lit(v) => write!(self.out, "{v}").unwrap(),
            B::Lt(x, y) | B::Eq(x, y) => {
                self.out.push('(');
                self.num(x);
                self.out.push_str(if matches!(b, B::Lt(..)) {
                    " < "
                } else {
                    " == "
                });
                self.num(y);
                self.out.push(')');
            }
            B::SEq(ne, x, y) => {
                self.out.push('(');
                self.recv(x);
                self.out.push_str(if *ne { " != " } else { " == " });
                self.recv(y);
                self.out.push(')');
            }
            B::Not(x) => {
                self.out.push('!');
                self.cond(x);
            }
            B::And(x, y) | B::Or(x, y) => {
                self.out.push('(');
                self.cond(x);
                self.out.push_str(if matches!(b, B::And(..)) {
                    " && "
                } else {
                    " || "
                });
                self.cond(y);
                self.out.push(')');
            }
        }
    }

    fn pad(&mut self, ind: usize) {
        for _ in 0..ind {
            self.out.push_str("    ");
        }
    }

    fn block(&mut self, b: &[S], ind: usize) {
        for s in b {
            self.stmt(s, ind);
        }
    }

    fn stmt(&mut self, s: &S, ind: usize) {
        self.pad(ind);
        match s {
            S::Let(n, a) => {
                write!(self.out, "let mut {n} = ").unwrap();
                self.arg(a);
                self.out.push_str(";\n");
            }
            S::Set(pl, a) => {
                self.place(pl);
                self.out.push_str(" = ");
                self.arg(a);
                self.out.push_str(";\n");
            }
            S::Add(pl, e) => {
                self.place(pl);
                self.out.push_str(" += ");
                self.num(e);
                self.out.push_str(";\n");
            }
            S::MutCall(pl, k) => {
                let Ty::S(t) = pl.ty() else {
                    panic!("method on a number")
                };
                self.place(pl);
                write!(self.out, ".{}(", Meth::Mut.name(t)).unwrap();
                self.num(k);
                self.out.push_str(");\n");
            }
            S::Push(a, v) => {
                write!(self.out, "{a}.push(").unwrap();
                self.st(v);
                self.out.push_str(");\n");
            }
            S::RemoveAt(a, k) => {
                writeln!(
                    self.out,
                    "if {a}.len() > {} {{ {a}.remove_at({k}); }}",
                    k + 1
                )
                .unwrap();
            }
            S::If(c, t, e) => {
                self.out.push_str("if ");
                self.cond(c);
                self.out.push_str(" {\n");
                self.block(t, ind + 1);
                self.pad(ind);
                if e.is_empty() {
                    self.out.push_str("}\n");
                } else {
                    self.out.push_str("} else {\n");
                    self.block(e, ind + 1);
                    self.pad(ind);
                    self.out.push_str("}\n");
                }
            }
            S::While(c, n, body) => {
                writeln!(self.out, "let mut {c} = 0;").unwrap();
                self.pad(ind);
                writeln!(self.out, "while {c} < {n} {{").unwrap();
                self.block(body, ind + 1);
                self.pad(ind + 1);
                writeln!(self.out, "{c} += 1;").unwrap();
                self.pad(ind);
                self.out.push_str("}\n");
            }
            S::ForIn(v, a, body) => {
                writeln!(self.out, "for {v} in {a} {{").unwrap();
                self.block(body, ind + 1);
                self.pad(ind);
                self.out.push_str("}\n");
            }
            S::Break(c) => {
                self.out.push_str("if ");
                self.cond(c);
                self.out.push_str(" { break; }\n");
            }
            S::Continue(c, counter) => {
                self.out.push_str("if ");
                self.cond(c);
                if counter.is_empty() {
                    self.out.push_str(" { continue; }\n");
                } else {
                    writeln!(self.out, " {{ {counter} += 1; continue; }}").unwrap();
                }
            }
            S::Call(k, args) => {
                write!(self.out, "{}sub{k}", self.p).unwrap();
                self.args(args);
                self.out.push_str(";\n");
            }
            S::Return(c, v) => {
                self.out.push_str("if ");
                self.cond(c);
                match v {
                    Some(a) => {
                        self.out.push_str(" { return ");
                        self.arg(a);
                        self.out.push_str("; }\n");
                    }
                    None => self.out.push_str(" { return; }\n"),
                }
            }
            S::Wait => self.out.push_str("wait(0.016);\n"),
        }
    }

    fn func(&mut self, name: &str, f: &Func) {
        let ps: Vec<String> = f
            .params
            .iter()
            .map(|(n, t)| format!("{n}: {}", ty(*t)))
            .collect();
        write!(self.out, "fn {name}({})", ps.join(", ")).unwrap();
        if let Some((t, _)) = &f.result {
            write!(self.out, " -> {}", ty(*t)).unwrap();
        }
        self.out.push_str(" {\n");
        if f.tail {
            self.out.push_str("    if n > 0 {\n");
            self.block(&f.body, 2);
            writeln!(self.out, "        {name}(n - 1);\n    }}").unwrap();
        } else {
            self.block(&f.body, 1);
            if let Some((_, a)) = &f.result {
                self.pad(1);
                self.arg(a);
                self.out.push('\n');
            }
        }
        self.out.push_str("}\n");
    }

    fn value(&mut self, v: &V, t: Ty) {
        match (v, t) {
            (V::N(n), _) => int(*n, &mut self.out),
            (V::S(fs), Ty::S(st)) => {
                write!(self.out, "{} {{ ", st.name()).unwrap();
                for (i, (f, (name, fty))) in fs.iter().zip(st.fields()).enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    write!(self.out, "{name}: ").unwrap();
                    self.value(f, *fty);
                }
                self.out.push_str(" }");
            }
            _ => panic!("value {v:?} of type {t:?}"),
        }
    }

    /// `check(...)` of every number in `v`, reached by `expr`.
    fn checks(&mut self, expr: &str, v: &V, t: Ty, n: &mut usize) {
        match (v, t) {
            (V::N(x), _) => {
                write!(self.out, "    check({expr} == ").unwrap();
                int(*x, &mut self.out);
                writeln!(self.out, ", \"{expr}\");").unwrap();
                *n += 1;
            }
            (V::S(fs), Ty::S(st)) => {
                for (f, (name, fty)) in fs.iter().zip(st.fields()) {
                    self.checks(&format!("{expr}.{name}"), f, *fty, n);
                }
            }
            _ => panic!("check of {v:?} as {t:?}"),
        }
    }
}

/// The type of a struct expression, from the expression alone.
fn st_type(s: &SE) -> T {
    match s {
        SE::Lit(t, _) | SE::Update(t, ..) => *t,
        SE::New(..) | SE::Scaled(..) => T::P,
        SE::Read(pl) => match pl.ty() {
            Ty::S(t) => t,
            Ty::Num => panic!("struct read of a number"),
        },
        SE::Sub(..) => panic!("use the rule's signature"),
    }
}

const PRELUDE: &str = "global checks: Number = 0;
global failures: Number = 0;

fn check(ok: Bool, name: String) {
    checks += 1;
    if !ok {
        failures += 1;
        small_message(all_players(), format!(\"FAIL {}\", name));
    }
}

struct P {
    x: Number,
    y: Number,
}

struct Q {
    p: P,
    n: Number,
}

struct R {
    q: Q,
    m: Number,
}
";

/// The program's text, or `None` when the model finds it invalid (Rust
/// would panic, or a value would stop being exact).
pub fn render(prog: &Prog) -> Option<String> {
    let mut w = W {
        p: String::new(),
        subs: Vec::new(),
        out: PRELUDE.to_string(),
    };
    let m = &prog.methods;
    for t in T::ALL {
        writeln!(w.out, "\nimpl {} {{", t.name()).unwrap();
        if t == T::P {
            w.out.push_str(
                "    fn new(a: Number, b: Number) -> Self {\n        P { x: a, y: b }\n    }\n",
            );
        }
        write!(
            w.out,
            "    fn {}(&self) -> Number {{\n        ",
            Meth::Get.name(t)
        )
        .unwrap();
        w.num(&m.get[t as usize]);
        writeln!(
            w.out,
            "\n    }}\n    fn {}(&mut self, k: Number) {{",
            Meth::Mut.name(t)
        )
        .unwrap();
        w.block(&m.mutate[t as usize], 2);
        w.out.push_str("    }\n");
        if t == T::P {
            let (f, e) = &m.scaled;
            write!(
                w.out,
                "    fn scaled(self, k: Number) -> Self {{\n        P {{ {}: ",
                T::P.fields()[*f].0
            )
            .unwrap();
            w.num(e);
            w.out.push_str(", ..self }\n    }\n");
        }
        w.out.push_str("}\n");
    }
    let mut total = 0;
    for rule in &prog.rules {
        let mut model = Model::new(prog, rule);
        let locals = model.run();
        if model.invalid {
            return None;
        }
        total += render_rule(&mut w, rule, &model, &locals);
    }
    writeln!(
        w.out,
        "\nrule \"Report\" {{\n    wait(8);\n    if checks == {total} && failures == 0 {{\n        small_message(all_players(), \"DONE ok\");\n    }} else {{\n        small_message(all_players(), format!(\"DONE bad: {{}} checks\", checks));\n    }}\n}}"
    )
    .unwrap();
    Some(w.out)
}

fn render_rule(
    w: &mut W,
    rule: &Rule,
    model: &Model,
    locals: &std::collections::HashMap<String, V>,
) -> usize {
    let prefix = format!("r{}_", rule.idx);
    w.p = prefix.clone();
    w.subs = rule
        .subs
        .iter()
        .map(|f| f.result.as_ref().map(|r| r.0))
        .collect();
    w.out.push('\n');
    let scope = if rule.player { "player" } else { "global" };
    for ((name, kind), v) in rule.globals.iter().zip(&rule.init) {
        write!(w.out, "{scope} {name}: ").unwrap();
        match (kind, v) {
            (Kind::Num, _) => w.out.push_str("Number = "),
            (Kind::S(t), _) => write!(w.out, "{} = ", t.name()).unwrap(),
            (Kind::Arr(t), _) => write!(w.out, "Array<{}> = ", t.name()).unwrap(),
        }
        match (kind, v) {
            (Kind::Arr(t), V::A(xs)) => {
                w.out.push('[');
                for (i, x) in xs.iter().enumerate() {
                    if i > 0 {
                        w.out.push_str(", ");
                    }
                    w.value(x, Ty::S(*t));
                }
                w.out.push(']');
            }
            (Kind::S(t), _) => w.value(v, Ty::S(*t)),
            _ => w.value(v, Ty::Num),
        }
        w.out.push_str(";\n");
    }
    for (k, f) in rule.subs.iter().enumerate() {
        w.out.push_str(if rule.player {
            "#[subroutine(player)]\n"
        } else {
            "#[subroutine]\n"
        });
        w.func(&format!("{prefix}sub{k}"), f);
    }
    for (k, f) in rule.fns.iter().enumerate() {
        w.func(&format!("{prefix}fn{k}"), f);
    }
    if rule.player {
        writeln!(
            w.out,
            "rule \"R{}\" on each_player(team: All, player: All) {{",
            rule.idx
        )
        .unwrap();
    } else {
        writeln!(w.out, "rule \"R{}\" {{", rule.idx).unwrap();
    }
    w.block(&rule.body, 1);
    let mut n = 0;
    for (name, kind) in &rule.globals {
        let v = &model.globals[name];
        match (kind, v) {
            (Kind::Arr(t), V::A(xs)) => {
                writeln!(
                    w.out,
                    "    check({name}.len() == {}, \"{name}.len()\");",
                    xs.len()
                )
                .unwrap();
                n += 1;
                for (i, x) in xs.iter().enumerate() {
                    w.checks(&format!("{name}[{i}]"), x, Ty::S(*t), &mut n);
                }
            }
            (Kind::S(t), _) => w.checks(name, v, Ty::S(*t), &mut n),
            _ => w.checks(name, v, Ty::Num, &mut n),
        }
    }
    for s in &rule.body {
        if let S::Let(name, a) = s {
            let t = match a {
                Arg::N(_) => Ty::Num,
                Arg::S(se) => Ty::S(w.st_type(se)),
            };
            w.checks(name, &locals[name], t, &mut n);
        }
    }
    w.out.push_str("}\n");
    // A player rule runs, and checks, once for each player.
    if rule.player {
        n * overrust_workshop::sim::Config::default().players.len()
    } else {
        n
    }
}

/// `.f.g` for the field path `p` of a `t`.
fn field_path(mut t: T, p: &[usize]) -> String {
    let mut s = String::new();
    for &i in p {
        let (name, fty) = t.fields()[i];
        s.push('.');
        s.push_str(name);
        if let Ty::S(x) = fty {
            t = x;
        }
    }
    s
}
