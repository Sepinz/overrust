//! Measurement aid for `docs/research/phase3/opportunities-rc5.md`: not a
//! compiler pass, and nothing in the compiler calls it.
//!
//! It reads Workshop text (the output of a released `overrust compile`)
//! and either reports aggregate counts about it, or rewrites it with one of
//! the study's prototype transformations and writes the result as Workshop
//! text for the released tools (`stats`, `cost`, `simulate`) to measure.
//!
//! ```text
//! cargo run --release -p overrust-compiler --example opt_study -- census IN.ow
//! cargo run --release -p overrust-compiler --example opt_study -- proto VARIANT IN.ow OUT.ow
//! ```
//!
//! `census` prints one JSON object of numbers (and catalog element names as
//! keys of histograms); it never prints a name or text of the program.
//! `proto` prints one JSON object with what it changed (counts only).
//!
//! Variants of `proto` (combine with `+`):
//!
//! * `roundtrip`: parse and emit again, nothing changed (the baseline the
//!   others are measured against, so emission differences cancel);
//! * `dead-vars`: a global or player variable that nothing reads loses
//!   every action that writes it (`Set`, `Modify`, at-index forms)
//!   and its declaration (`dead-vars-chase`: also `Chase` and `Stop
//!   Chasing`, which the simulator lists as effects); not in rules that jump
//!   by counting actions; a write whose value draws a random number is
//!   kept (the simulator's random stream would move), and, as a precaution
//!   (rc.5's stand-ins are hashed, not drawn in order), one reading `Ammo`,
//!   `Max Ammo`, `Objective Position` or `Direction From Angles`.
//!   Diagnosis: `OPT_STUDY_DEAD_MASK="0:3,1:7"` limits it to those
//!   variables (scope 0 global, 1 player; by index),
//!   `OPT_STUDY_KEEP_NAMES` keeps the declarations, `OPT_STUDY_KINDS` adds
//!   the kinds of the removed values and the removed indices to the report;
//! * `const-globals`: a global set exactly once, to a constant, at the top
//!   of the first non-subroutine rule (`Ongoing - Global`, no conditions),
//!   before any wait, call or jump, and read nowhere before that, is
//!   replaced by the constant wherever it is read; the `Set` and the
//!   declaration go. Only where the program's elements do not grow;
//! * `const-globals-all`: the same, whatever the elements;
//! * `const-settings`: `const-globals-all`, and the constant may also be a
//!   Workshop setting value (`Workshop Setting Integer(...)` etc.);
//! * `inline-subs`: a subroutine with one `Call Subroutine` site (and no
//!   `Start Rule`) is written in place of the call, if its body has no
//!   `Abort`, `Loop`, counted jump, or `Break`/`Continue` outside a loop of
//!   its own; not into a rule that jumps by counting actions; a body that
//!   reads event values only into a subroutine, or (`Event Player` alone)
//!   into a player rule: the game refuses event values in a global rule,
//!   and the others are not available in every event;
//! * `zero-vars`: a variable read but never written anywhere is read as
//!   `0` (the game's initial value of a variable) and its declaration
//!   goes.

use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

use overrust_catalog::{Tags, catalog};
use overrust_syntax::Diagnostics;
use overrust_workshop::count::Counter;
use overrust_workshop::ir::*;
use overrust_workshop::{EmitOptions, Special, emit, parse_workshop};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: opt_study census IN.ow | opt_study proto VARIANT IN.ow OUT.ow";
    match args.first().map(String::as_str) {
        Some("census") if args.len() == 2 => {
            let p = read(&args[1]);
            println!("{}", census(&p));
        }
        Some("proto") if args.len() == 4 => {
            let mut p = read(&args[2]);
            let mut rep = BTreeMap::new();
            for v in args[1].split('+') {
                match v {
                    "roundtrip" => {}
                    "dead-vars" => dead_vars(&mut p, &mut rep),
                    "dead-vars-chase" => {
                        CHASE.with(|c| c.set(true));
                        dead_vars(&mut p, &mut rep);
                    }
                    "const-globals" => const_globals(&mut p, Tier::Pure, true, &mut rep),
                    "const-globals-all" => const_globals(&mut p, Tier::Pure, false, &mut rep),
                    "const-settings" => const_globals(&mut p, Tier::Settings, false, &mut rep),
                    "zero-vars" => zero_vars(&mut p, &mut rep),
                    "inline-subs" => inline_subs(&mut p, &mut rep),
                    other => {
                        eprintln!("unknown variant {other}");
                        std::process::exit(2);
                    }
                }
            }
            KINDS.with(|m| rep.extend(m.borrow().iter().map(|(k, v)| (k.clone(), *v))));
            let text = emit(&p, EmitOptions::default());
            if std::fs::write(&args[3], text).is_err() {
                eprintln!("cannot write the output");
                std::process::exit(1);
            }
            println!("{}", json_map(&rep));
        }
        _ => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    }
}

fn read(path: &str) -> Program {
    let Ok(src) = std::fs::read_to_string(path) else {
        eprintln!("cannot read the input");
        std::process::exit(1);
    };
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    if d.has_errors() {
        eprintln!("the input does not parse");
        std::process::exit(1);
    }
    p
}

fn json_map(m: &BTreeMap<String, i64>) -> String {
    let body: Vec<String> = m.iter().map(|(k, v)| format!("{:?}: {v}", k)).collect();
    format!("{{{}}}", body.join(", "))
}

// ------------------------------------------------------------------ walking

/// Every expression a statement list holds, with whether it is a top-level
/// argument, in order.
fn stmt_exprs(stmts: &[Stmt], out: &mut Vec<ExprId>) {
    for s in stmts {
        match s {
            Stmt::Action { args, .. } => out.extend(args.iter().copied()),
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                out.push(*cond);
                stmt_exprs(then, out);
                for (c, b) in elifs {
                    out.push(*c);
                    stmt_exprs(b, out);
                }
                if let Some(b) = els {
                    stmt_exprs(b, out);
                }
            }
            Stmt::While { cond, body, .. } => {
                out.push(*cond);
                stmt_exprs(body, out);
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                out.extend(player.iter().copied());
                out.extend([*start, *stop, *step]);
                stmt_exprs(body, out);
            }
        }
    }
}

fn rule_roots(r: &Rule) -> Vec<ExprId> {
    let mut v = r.conditions.clone();
    stmt_exprs(&r.actions, &mut v);
    v
}

fn visit(p: &Program, id: ExprId, f: &mut impl FnMut(ExprId, &Expr)) {
    let e = p.expr(id);
    f(id, e);
    match e {
        Expr::Value(_, args) => {
            for &a in args.iter() {
                visit(p, a, f);
            }
        }
        Expr::Player(pl, _) => visit(p, *pl, f),
        _ => {}
    }
}

fn shash(p: &Program, id: ExprId, memo: &mut HashMap<ExprId, u64>) -> u64 {
    if let Some(&h) = memo.get(&id) {
        return h;
    }
    let mut s = std::collections::hash_map::DefaultHasher::new();
    match p.expr(id) {
        Expr::Value(v, args) => {
            0u8.hash(&mut s);
            v.0.hash(&mut s);
            for &a in args.iter() {
                shash(p, a, memo).hash(&mut s);
            }
        }
        Expr::Player(pl, v) => {
            1u8.hash(&mut s);
            shash(p, *pl, memo).hash(&mut s);
            v.hash(&mut s);
        }
        e => {
            2u8.hash(&mut s);
            e.hash(&mut s);
        }
    }
    let h = s.finish();
    memo.insert(id, h);
    h
}

fn walk_stmts(stmts: &[Stmt], f: &mut impl FnMut(&Stmt)) {
    for s in stmts {
        f(s);
        match s {
            Stmt::Action { .. } => {}
            Stmt::If {
                then, elifs, els, ..
            } => {
                walk_stmts(then, f);
                for (_, b) in elifs {
                    walk_stmts(b, f);
                }
                if let Some(b) = els {
                    walk_stmts(b, f);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => walk_stmts(body, f),
        }
    }
}

// ------------------------------------------------------------------ census

struct Attr<'a> {
    p: &'a Program,
    sp: &'static Special,
    b: BTreeMap<String, i64>,
}

impl Attr<'_> {
    fn add(&mut self, k: &str, n: i64) {
        *self.b.entry(k.to_string()).or_insert(0) += n;
    }

    fn expr(&mut self, id: ExprId, top: bool) {
        let t = i64::from(top);
        match self.p.expr(id) {
            Expr::Num(n) => {
                let k = if *n == 0.0 {
                    "lit:num0"
                } else if *n == 1.0 {
                    "lit:num1"
                } else {
                    "lit:num"
                };
                self.add(k, 2 - t);
            }
            Expr::Text(_) => self.add("lit:text", 1 - t),
            Expr::Literal(..) => self.add("lit:enum", 1 - t),
            Expr::VarRef(..) => self.add("var:ref", 1 - t),
            Expr::SubRef(_) => self.add("sub:ref", 1 - t),
            Expr::Global(_) => self.add("var:global-read", 2 - t),
            Expr::Player(pl, _) => {
                let pl = *pl;
                self.add("var:player-read", 2 - t);
                self.expr(pl, false);
            }
            Expr::Value(v, args) => {
                let v = *v;
                let sp = self.sp;
                let base: i64 = if v == sp.array || v == sp.evaluate_once || v == sp.string {
                    2
                } else if v == sp.workshop_setting_integer || v == sp.workshop_setting_real {
                    -2
                } else if v == sp.workshop_setting_combo {
                    -1
                } else {
                    1
                };
                let name = format!("v:{}", catalog().value(v).wname);
                self.add(&name, base - t);
                for &a in args.clone().iter() {
                    self.expr(a, false);
                }
            }
        }
    }

    fn action_args(&mut self, args: &[ExprId]) {
        let c = Counter::new(self.p);
        let total = c.action(args) as i64;
        let plain: i64 = 1 + args.iter().map(|&a| c.top(a) as i64).sum::<i64>();
        self.add("hero-bonus", total - plain);
        for &a in args {
            self.expr(a, true);
        }
    }

    fn block(&mut self, b: &[Stmt], tail: bool) {
        for (k, s) in b.iter().enumerate() {
            self.stmt(s, tail && k + 1 == b.len());
        }
    }

    fn stmt(&mut self, s: &Stmt, tail: bool) {
        let end = i64::from(!tail);
        match s {
            Stmt::Action { id, args, .. } => {
                let name = format!("a:{}", catalog().action(*id).wname);
                self.add(&name, 1);
                self.action_args(args);
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                let (n, has_else) = (elifs.len(), els.is_some());
                self.add("a:If", 1);
                self.action_args(&[*cond]);
                self.add("a:End", end);
                self.block(then, tail && n == 0 && !has_else);
                for (k, (e, b)) in elifs.iter().enumerate() {
                    self.add("a:Else If", 1);
                    self.action_args(&[*e]);
                    self.block(b, tail && k + 1 == n && !has_else);
                }
                if let Some(b) = els {
                    self.add("a:Else", 1);
                    self.block(b, tail);
                }
            }
            Stmt::While { cond, body, .. } => {
                self.add("a:While", 1);
                self.action_args(&[*cond]);
                self.add("a:End", 1);
                self.block(body, false);
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                let mut args = vec![*start, *stop, *step];
                if let Some(p) = player {
                    args.push(*p);
                }
                self.add("a:For", 1);
                self.action_args(&args);
                self.add("a:End", 1);
                self.block(body, false);
            }
        }
    }

    fn condition(&mut self, id: ExprId) {
        self.add("cond", 1);
        match self.p.expr(id) {
            Expr::Value(v, args) if *v == self.sp.compare => {
                let (l, r) = (args[0], args[2]);
                self.expr(l, true);
                self.expr(r, true);
            }
            _ => self.expr(id, true),
        }
    }
}

/// Whether `id` is a constant tree of the given tier (and with no text).
fn constant(p: &Program, id: ExprId, tier: Tier) -> bool {
    match p.expr(id) {
        Expr::Num(_) | Expr::Literal(..) => true,
        Expr::Value(v, args) => {
            let f = catalog().value(*v);
            if tier == Tier::Settings && f.tags.has(Tags::LITERAL) {
                // A Workshop setting: its arguments are literals (names as
                // plain custom strings, numbers, enum values).
                return args
                    .iter()
                    .all(|&a| constant(p, a, Tier::Pure) || is_plain_custom_string(p, a));
            }
            f.tags.has(Tags::CONST)
                && *v != Special::get().custom_string
                && args.iter().all(|&a| constant(p, a, tier))
        }
        _ => false,
    }
}

fn is_plain_custom_string(p: &Program, id: ExprId) -> bool {
    match p.expr(id) {
        Expr::Value(v, args) if *v == Special::get().custom_string => args
            .iter()
            .all(|&a| matches!(p.expr(a), Expr::Text(_)) || is_null(p, a)),
        _ => false,
    }
}

fn is_null(p: &Program, id: ExprId) -> bool {
    matches!(p.expr(id), Expr::Value(v, a) if *v == Special::get().null && a.is_empty())
}

fn has_value(p: &Program, id: ExprId) -> bool {
    matches!(p.expr(id), Expr::Value(..))
}

fn draws_random(p: &Program, id: ExprId) -> bool {
    let mut r = false;
    visit(p, id, &mut |_, e| {
        if let Expr::Value(v, _) = e {
            let f = catalog().value(*v);
            // The simulator draws a stand-in for these from a stream too
            // (size study, section 4): dropping an evaluation would move
            // its later draws, which the game cannot see but `compare` can.
            if f.ident.starts_with("random_")
                || matches!(
                    f.wname,
                    "Ammo" | "Max Ammo" | "Objective Position" | "Direction From Angles"
                )
            {
                r = true;
            }
        }
    });
    r
}

#[derive(Default, Clone, Copy)]
struct VarUse {
    reads: u32,
    writes: u32,
    /// Writes by an action `dead-vars` may drop.
    removable: u32,
    /// Writes in a `For`, or a variable reference outside an action's first argument.
    other: u32,
}

fn var_uses(p: &Program) -> [HashMap<u16, VarUse>; 2] {
    let mut u: [HashMap<u16, VarUse>; 2] = [HashMap::new(), HashMap::new()];
    let sc = |s: VarScope| usize::from(s == VarScope::Player);
    for r in &p.rules {
        for root in rule_roots(r) {
            visit(p, root, &mut |_, e| match e {
                Expr::Global(v) => u[0].entry(v.0).or_default().reads += 1,
                Expr::Player(_, v) => u[1].entry(v.0).or_default().reads += 1,
                _ => {}
            });
        }
        walk_stmts(&r.actions, &mut |s| match s {
            Stmt::Action { id, args, .. } => {
                for (k, &a) in args.iter().enumerate() {
                    if let Expr::VarRef(s, v) = p.expr(a) {
                        let e = u[sc(*s)].entry(v.0).or_default();
                        e.writes += 1;
                        if k <= 1 && removable_writer(*id) {
                            e.removable += 1;
                        } else {
                            e.other += 1;
                        }
                    }
                }
            }
            Stmt::For { player, var, .. } => {
                let e = u[usize::from(player.is_some())].entry(var.0).or_default();
                e.writes += 1;
                e.other += 1;
            }
            _ => {}
        });
    }
    u
}

fn removable_writer(id: overrust_catalog::ActionId) -> bool {
    let i = catalog().action(id).ident;
    i.starts_with("set_global_var")
        || i.starts_with("set_player_var")
        || i.starts_with("modify_global_var")
        || i.starts_with("modify_player_var")
        || (CHASE.with(std::cell::Cell::get)
            && (i.starts_with("chase_global_var")
                || i.starts_with("chase_player_var")
                || i.starts_with("stop_chasing_global_var")
                || i.starts_with("stop_chasing_player_var")))
}

thread_local! {
    /// `dead-vars-chase`: `Chase` and `Stop Chasing` of a dead variable go
    /// too (the simulator lists a chase among the effects, so the
    /// differential check sees it; the game cannot).
    static CHASE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// With OPT_STUDY_KINDS set: the catalog names of the values in the
    /// writes `dead-vars` removed, for diagnosis.
    static KINDS: std::cell::RefCell<BTreeMap<String, i64>> = const { std::cell::RefCell::new(BTreeMap::new()) };
}

fn census(p: &Program) -> String {
    let sp = Special::get();
    let c = Counter::new(p);
    let mut out: BTreeMap<String, i64> = BTreeMap::new();
    let mut put = |k: &str, v: i64| {
        *out.entry(k.to_string()).or_insert(0) += v;
    };
    let mut a = Attr {
        p,
        sp,
        b: BTreeMap::new(),
    };
    let mut elements = 0i64;
    for r in &p.rules {
        elements += i64::from(c.rule(r).elements);
        a.add("rule", 1);
        for &cond in &r.conditions {
            a.condition(cond);
        }
        a.block(&r.actions, p.omit_trailing_end);
        let kind = match r.event {
            EventHeader::Global(_) => "rules:global",
            EventHeader::Player { .. } => "rules:player",
            EventHeader::Subroutine(_) => "rules:subroutine",
        };
        put(kind, 1);
        put("conditions", r.conditions.len() as i64);
    }
    put("elements", elements);
    let attributed: i64 = a.b.values().sum();
    put("attr:residual", elements - attributed);

    // Variables.
    let uses = var_uses(p);
    for (k, (names, scope)) in [(&p.global_names, "global"), (&p.player_names, "player")]
        .into_iter()
        .enumerate()
    {
        let declared: Vec<u16> = names
            .iter()
            .enumerate()
            .filter(|(_, n)| n.is_some())
            .map(|(i, _)| i as u16)
            .collect();
        put(&format!("{scope}:declared"), declared.len() as i64);
        let mut used = 0;
        for i in 0..128u16 {
            let u = uses[k].get(&i).copied().unwrap_or_default();
            let decl = declared.contains(&i);
            if u.reads + u.writes > 0 {
                used += 1;
            } else if decl {
                put(&format!("{scope}:unused"), 1);
            }
            if u.reads == 0 && u.writes > 0 {
                put(&format!("{scope}:write-only"), 1);
                if u.other == 0 {
                    put(&format!("{scope}:write-only-removable"), 1);
                }
            }
            if u.reads > 0 && u.writes == 0 {
                put(&format!("{scope}:never-written"), 1);
            }
            if u.writes == 1 && u.reads > 0 {
                put(&format!("{scope}:written-once"), 1);
            }
        }
        put(&format!("{scope}:used"), used);
        put(&format!("{scope}:slots"), names.len() as i64);
    }
    // Candidates of `const-globals` (tier pure and settings), as found.
    for (tier, key) in [(Tier::Pure, "global:const-pure"), (Tier::Settings, "global:const-settings")] {
        let mut q = p.clone();
        let mut rep = BTreeMap::new();
        const_globals(&mut q, tier, false, &mut rep);
        put(key, rep.get("const-globals:vars").copied().unwrap_or(0));
    }

    // Subroutines.
    let mut calls: HashMap<u8, (u32, u32)> = HashMap::new();
    let mut defined = 0;
    for r in &p.rules {
        if let EventHeader::Subroutine(_) = r.event {
            defined += 1;
        }
        walk_stmts(&r.actions, &mut |s| {
            if let Stmt::Action { id, args, .. } = s {
                for &x in args.iter() {
                    if let Expr::SubRef(sub) = p.expr(x) {
                        let e = calls.entry(sub.0).or_default();
                        if *id == sp.call_subroutine {
                            e.0 += 1;
                        } else {
                            e.1 += 1;
                        }
                    }
                }
            }
        });
    }
    put(
        "sub:declared",
        p.subroutine_names.iter().filter(|n| n.is_some()).count() as i64,
    );
    put("sub:defined", defined);
    put("sub:called", calls.len() as i64);
    put(
        "sub:single-call",
        calls.values().filter(|(c, s)| *c == 1 && *s == 0).count() as i64,
    );
    put("sub:call-sites", calls.values().map(|(c, _)| i64::from(*c)).sum());
    put("sub:start-rule-sites", calls.values().map(|(_, s)| i64::from(*s)).sum());

    // Rules that share an event header and conditions.
    let mut memo = HashMap::new();
    let mut groups: HashMap<(String, Vec<u64>, bool), (u32, i64, bool)> = HashMap::new();
    for r in &p.rules {
        if matches!(r.event, EventHeader::Subroutine(_)) {
            continue;
        }
        let key = (
            format!("{:?}", r.event),
            r.conditions.iter().map(|&x| shash(p, x, &mut memo)).collect(),
            r.disabled,
        );
        let cost: i64 = 1 + r.conditions.iter().map(|&x| i64::from(c.condition(x))).sum::<i64>();
        let mut straight = true;
        walk_stmts(&r.actions, &mut |s| {
            if let Stmt::Action { id, .. } = s {
                let i = catalog().action(*id).ident;
                if i.starts_with("wait")
                    || i.starts_with("abort")
                    || i.starts_with("loop")
                    || i.starts_with("skip")
                {
                    straight = false;
                }
            }
        });
        let e = groups.entry(key).or_insert((0, cost, true));
        e.0 += 1;
        e.2 &= straight;
    }
    for (n, cost, straight) in groups.values() {
        if *n > 1 {
            put("merge:rules", i64::from(*n - 1));
            put("merge:elements", i64::from(*n - 1) * cost);
            if *straight {
                put("merge:straight-rules", i64::from(*n - 1));
                put("merge:straight-elements", i64::from(*n - 1) * cost);
            }
        }
    }

    // Constant pooling: maximal constant trees of nested cost >= 5.
    let mut occ: HashMap<u64, (u32, u32, bool)> = HashMap::new();
    for r in &p.rules {
        for root in rule_roots(r) {
            pool_walk(p, root, &c, &mut memo, &mut occ, false);
        }
    }
    for (n, cost, is_array) in occ.values() {
        if *n >= 2 {
            let save = i64::from(*n) * (i64::from(*cost) - 2) - i64::from(*cost);
            if save > 0 {
                let k = if *is_array { "pool:array" } else { "pool:scalar" };
                put(&format!("{k}-elements"), save);
                put(&format!("{k}-vars"), 1);
            }
        }
    }

    let mut s = format!("{{\"counts\": {}, \"attr\": {{", json_map(&out));
    let body: Vec<String> = a.b.iter().map(|(k, v)| format!("{:?}: {v}", k)).collect();
    s.push_str(&body.join(", "));
    s.push_str("}}");
    s
}

fn pool_walk(
    p: &Program,
    id: ExprId,
    c: &Counter,
    memo: &mut HashMap<ExprId, u64>,
    occ: &mut HashMap<u64, (u32, u32, bool)>,
    in_literal: bool,
) {
    if let Expr::Value(v, args) = p.expr(id) {
        let f = catalog().value(*v);
        let lit = in_literal || f.tags.has(Tags::LITERAL);
        if !lit && constant(p, id, Tier::Pure) {
            let cost = c.expr(id);
            if cost >= 5 {
                let h = shash(p, id, memo);
                let e = occ
                    .entry(h)
                    .or_insert((0, cost, *v == Special::get().array));
                e.0 += 1;
                return;
            }
        }
        for &a in args.iter() {
            pool_walk(p, a, c, memo, occ, lit);
        }
    } else if let Expr::Player(pl, _) = p.expr(id) {
        pool_walk(p, *pl, c, memo, occ, in_literal);
    }
}

// ------------------------------------------------------------------ prototypes

fn bump(rep: &mut BTreeMap<String, i64>, k: &str, n: i64) {
    *rep.entry(k.to_string()).or_insert(0) += n;
}

fn dead_vars(p: &mut Program, rep: &mut BTreeMap<String, i64>) {
    let sp = Special::get();
    loop {
        let uses = var_uses(p);
        let dead: [Vec<u16>; 2] = [0, 1].map(|k| {
            let mut v: Vec<u16> = uses[k]
                .iter()
                .filter(|(_, u)| u.reads == 0 && u.writes > 0 && u.other == 0)
                .map(|(i, _)| *i)
                .filter(|i| dead_allowed(k, *i))
                .collect();
            v.sort_unstable();
            v
        });
        if dead.iter().all(Vec::is_empty) {
            break;
        }
        let mut changed = false;
        let mut kept: [Vec<u16>; 2] = [Vec::new(), Vec::new()];
        let exprs = std::mem::take(&mut p.exprs);
        let view = Program {
            exprs,
            ..Program::default()
        };
        let mut removed = 0i64;
        for r in &mut p.rules {
            if sp.counted_jumps(&r.actions) {
                // Keep every write of the rule: count the variables it keeps.
                walk_stmts(&r.actions, &mut |s| {
                    if let Some((k, v)) = dead_write(&view, s, &dead) {
                        kept[k].push(v);
                    }
                });
                continue;
            }
            removed += prune(&view, &mut r.actions, &dead, &mut kept);
        }
        p.exprs = view.exprs;
        if removed > 0 {
            changed = true;
            bump(rep, "dead-vars:actions", removed);
        }
        for k in 0..2 {
            let names = if k == 0 {
                &mut p.global_names
            } else {
                &mut p.player_names
            };
            for &v in &dead[k] {
                if kept[k].contains(&v) {
                    continue;
                }
                if std::env::var_os("OPT_STUDY_KEEP_NAMES").is_some() {
                    continue;
                }
                if let Some(n) = names.get_mut(v as usize) {
                    if n.is_some() {
                        *n = None;
                        changed = true;
                        if std::env::var_os("OPT_STUDY_KINDS").is_some() {
                            bump(rep, &format!("dead-vars:index:{k}:{v}"), 1);
                        }
                        bump(
                            rep,
                            if k == 0 {
                                "dead-vars:globals"
                            } else {
                                "dead-vars:players"
                            },
                            1,
                        );
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// Diagnosis only: `OPT_STUDY_DEAD_MASK="0:3,1:7"` limits `dead-vars` to
/// those variables (scope 0 global, 1 player; by index), to find which
/// removal a behaviour difference comes from without naming anything.
fn dead_allowed(k: usize, i: u16) -> bool {
    match std::env::var("OPT_STUDY_DEAD_MASK") {
        Ok(m) => m.split(',').any(|x| x == format!("{k}:{i}")),
        Err(_) => true,
    }
}

/// The scope and variable `s` writes, if it is a removable write of a dead one.
fn dead_write(p: &Program, s: &Stmt, dead: &[Vec<u16>; 2]) -> Option<(usize, u16)> {
    let Stmt::Action { id, args, .. } = s else {
        return None;
    };
    if !removable_writer(*id) {
        return None;
    }
    args.iter().take(2).find_map(|&a| match p.expr(a) {
        Expr::VarRef(sc, v) => {
            let k = usize::from(*sc == VarScope::Player);
            dead[k].contains(&v.0).then_some((k, v.0))
        }
        _ => None,
    })
}

fn prune(p: &Program, stmts: &mut Vec<Stmt>, dead: &[Vec<u16>; 2], kept: &mut [Vec<u16>; 2]) -> i64 {
    let mut removed = 0;
    let mut out = Vec::with_capacity(stmts.len());
    for mut s in std::mem::take(stmts) {
        if let Some((k, v)) = dead_write(p, &s, dead) {
            let Stmt::Action { args, .. } = &s else { unreachable!() };
            if args.iter().any(|&a| draws_random(p, a)) {
                kept[k].push(v);
                out.push(s);
            } else {
                if std::env::var_os("OPT_STUDY_KINDS").is_some() {
                    for &a in args.iter() {
                        visit(p, a, &mut |_, e| {
                            if let Expr::Value(v, _) = e {
                                let k = format!("dead-vars:kind:{}", catalog().value(*v).wname);
                                KINDS.with(|m| *m.borrow_mut().entry(k).or_insert(0) += 1);
                            }
                        });
                    }
                }
                removed += 1;
            }
            continue;
        }
        match &mut s {
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                removed += prune(p, then, dead, kept);
                for (_, b) in elifs.iter_mut() {
                    removed += prune(p, b, dead, kept);
                }
                if let Some(b) = els.as_mut() {
                    removed += prune(p, b, dead, kept);
                }
                // An `If` left with nothing to do goes (values have no side
                // effects), unless its condition draws a random number.
                let empty = then.is_empty()
                    && elifs.iter().all(|(_, b)| b.is_empty())
                    && els.as_ref().is_none_or(Vec::is_empty);
                let random = draws_random(p, *cond) || elifs.iter().any(|(c, _)| draws_random(p, *c));
                if empty && !random {
                    removed += 1;
                    continue;
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => {
                removed += prune(p, body, dead, kept);
            }
            Stmt::Action { .. } => {}
        }
        out.push(s);
    }
    *stmts = out;
    removed
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tier {
    Pure,
    Settings,
}

fn const_globals(p: &mut Program, tier: Tier, neutral_only: bool, rep: &mut BTreeMap<String, i64>) {
    let sp = Special::get();
    let cat = catalog();
    // The first rule that is not a subroutine.
    let Some(ri) = p
        .rules
        .iter()
        .position(|r| !matches!(r.event, EventHeader::Subroutine(_)))
    else {
        return;
    };
    {
        let r = &p.rules[ri];
        let ongoing = matches!(r.event, EventHeader::Global(e) if cat.event(e).ident == "ongoing_global");
        if !ongoing || !r.conditions.is_empty() || r.disabled || sp.counted_jumps(&r.actions) {
            return;
        }
    }
    let uses = var_uses(p);
    // Top-level `Set Global Variable(v, C)` before any action that waits,
    // calls, jumps or is a block.
    let mut cands: Vec<(usize, u16, ExprId)> = Vec::new();
    let mut read_before: Vec<u16> = Vec::new();
    for (k, s) in p.rules[ri].actions.iter().enumerate() {
        let Stmt::Action { id, args, .. } = s else {
            break;
        };
        let ident = cat.action(*id).ident;
        if ident.starts_with("wait")
            || *id == sp.call_subroutine
            || *id == sp.start_rule
            || ident.starts_with("abort")
            || ident.starts_with("loop")
            || ident.starts_with("skip")
        {
            break;
        }
        if *id == sp.set_global_var {
            if let (Expr::VarRef(VarScope::Global, v), Some(&c)) = (p.expr(args[0]), args.get(1)) {
                let u = uses[0].get(&v.0).copied().unwrap_or_default();
                if u.writes == 1
                    && u.reads > 0
                    && !read_before.contains(&v.0)
                    && has_value_or_num(p, c)
                    && constant(p, c, tier)
                {
                    cands.push((k, v.0, c));
                }
            }
        }
        for &a in args.iter() {
            visit(p, a, &mut |_, e| {
                if let Expr::Global(v) = e {
                    read_before.push(v.0);
                }
            });
        }
    }
    let c = Counter::new(p);
    let mut chosen: Vec<(usize, u16, ExprId)> = Vec::new();
    for (k, v, e) in cands {
        let reads = i64::from(uses[0][&v].reads);
        let cost = i64::from(c.expr(e));
        // Each read: the constant instead of `Global.v` (2); the `Set` goes.
        let delta = reads * (cost - 2) - cost;
        if neutral_only && delta > 0 {
            continue;
        }
        bump(rep, "const-globals:elements-estimate", delta);
        chosen.push((k, v, e));
    }
    if chosen.is_empty() {
        return;
    }
    for &(_, v, e) in &chosen {
        let ce = p.expr(e).clone();
        for x in p.exprs.iter_mut() {
            if *x == Expr::Global(VarIdx(v)) {
                *x = ce.clone();
            }
        }
        if let Some(n) = p.global_names.get_mut(v as usize) {
            *n = None;
        }
    }
    let drop: Vec<usize> = chosen.iter().map(|c| c.0).collect();
    let acts = std::mem::take(&mut p.rules[ri].actions);
    p.rules[ri].actions = acts
        .into_iter()
        .enumerate()
        .filter(|(k, _)| !drop.contains(k))
        .map(|(_, s)| s)
        .collect();
    bump(rep, "const-globals:vars", chosen.len() as i64);
}

fn has_value_or_num(p: &Program, id: ExprId) -> bool {
    has_value(p, id) || matches!(p.expr(id), Expr::Num(_))
}

/// Whether `stmts` hold an action that means something else once moved out
/// of a subroutine: `Abort`/`Loop` forms (they return from or loop the
/// subroutine), `Break`/`Continue` outside a loop of the body, or counted
/// jumps.
fn body_unsafe(stmts: &[Stmt], in_loop: bool) -> bool {
    let sp = Special::get();
    if sp.counted_jumps(stmts) {
        return true;
    }
    stmts.iter().any(|s| match s {
        Stmt::Action { id, .. } => {
            let i = catalog().action(*id).ident;
            i.starts_with("abort")
                || i.starts_with("loop")
                || (!in_loop && (*id == sp.r#break || *id == sp.r#continue))
        }
        Stmt::If {
            then, elifs, els, ..
        } => {
            body_unsafe(then, in_loop)
                || elifs.iter().any(|(_, b)| body_unsafe(b, in_loop))
                || els.as_ref().is_some_and(|b| body_unsafe(b, in_loop))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => body_unsafe(body, true),
    })
}

/// `inline-subs`: a subroutine called from exactly one `Call Subroutine`
/// (and never by `Start Rule`), not from itself, whose body has no action
/// that means something else outside a subroutine, is written in place of
/// its call; its rule and its name go. Not into a rule that jumps by
/// counting actions.
fn inline_subs(p: &mut Program, rep: &mut BTreeMap<String, i64>) {
    let sp = Special::get();
    loop {
        // Call sites per subroutine: (call subroutine, start rule).
        let mut sites: HashMap<u8, (u32, u32)> = HashMap::new();
        for r in &p.rules {
            walk_stmts(&r.actions, &mut |s| {
                if let Stmt::Action { id, args, .. } = s {
                    for &x in args.iter() {
                        if let Expr::SubRef(sub) = p.expr(x) {
                            let e = sites.entry(sub.0).or_default();
                            if *id == sp.call_subroutine {
                                e.0 += 1;
                            } else {
                                e.1 += 1;
                            }
                        }
                    }
                }
            });
        }
        let mut done = false;
        for (ri, r) in p.rules.iter().enumerate() {
            let EventHeader::Subroutine(s) = r.event else {
                continue;
            };
            if sites.get(&s.0) != Some(&(1, 0)) || r.disabled || body_unsafe(&r.actions, false) {
                continue;
            }
            // Only one rule may define it.
            if p
                .rules
                .iter()
                .filter(|q| matches!(q.event, EventHeader::Subroutine(t) if t == s))
                .count()
                != 1
            {
                continue;
            }
            // The caller.
            let Some(ci) = p.rules.iter().position(|q| calls_sub(p, &q.actions, s)) else {
                continue;
            };
            if ci == ri || sp.counted_jumps(&p.rules[ci].actions) {
                continue;
            }
            // The game refuses event values (`Event Player`, ...) written in
            // a global rule; in a subroutine called from one they read Null
            // (G8). Such a body stays a subroutine.
            // Other event values (`Victim`, `Event Damage`, ...) are not
            // available in every event: only a player rule may take a body
            // that reads `Event Player` alone, and a subroutine any body.
            let ctx = event_values(p, &p.rules[ri].actions);
            let ok = match p.rules[ci].event {
                EventHeader::Subroutine(_) => true,
                EventHeader::Player { .. } => ctx.iter().all(|n| *n == "Event Player"),
                EventHeader::Global(_) => ctx.is_empty(),
            };
            if !ok {
                continue;
            }
            let body = p.rules[ri].actions.clone();
            let exprs = std::mem::take(&mut p.exprs);
            let view = Program {
                exprs,
                ..Program::default()
            };
            let mut caller = std::mem::take(&mut p.rules[ci].actions);
            splice_call(&view, &mut caller, s, &body);
            p.exprs = view.exprs;
            p.rules[ci].actions = caller;
            p.rules.remove(ri);
            if let Some(n) = p.subroutine_names.get_mut(s.0 as usize) {
                *n = None;
            }
            bump(rep, "inline-subs:subroutines", 1);
            done = true;
            break;
        }
        if !done {
            break;
        }
    }
}

/// The event values (catalog `ctx`) `stmts` read, by Workshop name.
fn event_values(p: &Program, stmts: &[Stmt]) -> Vec<&'static str> {
    let mut roots = Vec::new();
    stmt_exprs(stmts, &mut roots);
    let mut out = Vec::new();
    for r in roots {
        visit(p, r, &mut |_, e| {
            if let Expr::Value(v, _) = e {
                let f = catalog().value(*v);
                if f.tags.has(Tags::CTX) && !out.contains(&f.wname) {
                    out.push(f.wname);
                }
            }
        });
    }
    out
}

fn calls_sub(p: &Program, stmts: &[Stmt], s: SubIdx) -> bool {
    let sp = Special::get();
    let mut hit = false;
    walk_stmts(stmts, &mut |x| {
        if let Stmt::Action { id, args, .. } = x {
            if *id == sp.call_subroutine
                && args.iter().any(|&a| matches!(p.expr(a), Expr::SubRef(t) if *t == s))
            {
                hit = true;
            }
        }
    });
    hit
}

fn splice_call(p: &Program, stmts: &mut Vec<Stmt>, s: SubIdx, body: &[Stmt]) {
    let sp = Special::get();
    let mut out = Vec::with_capacity(stmts.len() + body.len());
    for mut x in std::mem::take(stmts) {
        if let Stmt::Action { id, args, .. } = &x {
            if *id == sp.call_subroutine
                && args.iter().any(|&a| matches!(p.expr(a), Expr::SubRef(t) if *t == s))
            {
                out.extend(body.iter().cloned());
                continue;
            }
        }
        match &mut x {
            Stmt::If {
                then, elifs, els, ..
            } => {
                splice_call(p, then, s, body);
                for (_, b) in elifs.iter_mut() {
                    splice_call(p, b, s, body);
                }
                if let Some(b) = els.as_mut() {
                    splice_call(p, b, s, body);
                }
            }
            Stmt::While { body: b, .. } | Stmt::For { body: b, .. } => splice_call(p, b, s, body),
            Stmt::Action { .. } => {}
        }
        out.push(x);
    }
    *stmts = out;
}

fn zero_vars(p: &mut Program, rep: &mut BTreeMap<String, i64>) {
    let uses = var_uses(p);
    let zero: [Vec<u16>; 2] = [0, 1].map(|k| {
        uses[k]
            .iter()
            .filter(|(_, u)| u.reads > 0 && u.writes == 0)
            .map(|(i, _)| *i)
            .collect()
    });
    for x in p.exprs.iter_mut() {
        let hit = match x {
            Expr::Global(v) => zero[0].contains(&v.0),
            Expr::Player(_, v) => zero[1].contains(&v.0),
            _ => false,
        };
        if hit {
            *x = Expr::Num(0.0);
        }
    }
    for (k, names) in [&mut p.global_names, &mut p.player_names].into_iter().enumerate() {
        for &v in &zero[k] {
            if let Some(n) = names.get_mut(v as usize) {
                if n.take().is_some() {
                    bump(rep, if k == 0 { "zero-vars:globals" } else { "zero-vars:players" }, 1);
                }
            }
        }
    }
}
