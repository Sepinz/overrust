//! O9: `Filtered Array(All Players(t), Is Alive(Current Array Element))`
//! and its variants become the built-in player lists
//! (`--experimental living-players`).
//!
//! | filter on `All Players(t)` | becomes |
//! |---|---|
//! | `Is Alive(Current Array Element)` | `All Living Players(t)` |
//! | `Is Dead(Current Array Element)` | `All Dead Players(t)` |
//! | `Is On Objective(Current Array Element)` | `All Players On Objective(t)` |
//! | `Not(Is On Objective(Current Array Element))` | `All Players Not On Objective(t)` |
//! | `Hero Of(Current Array Element) == Hero(h)` | `Players On Hero(Hero(h), t)` |
//!
//! `Not(Is Dead(..))` and `Not(Is Alive(..))` need no rule of their own:
//! the fold writes them `Is Alive` and `Is Dead` (check A9). A `Count Of`
//! around a list this pass made becomes the matching `Number Of` value
//! (`Number of Living Players`, ...), as the fold does for lists written
//! directly (check A12).
//!
//! Only the exact predicate on `Current Array Element` is rewritten: any
//! other condition, or one that also tests something else, keeps its
//! `Filtered Array`. The assumption (A26) is that the built-in list holds
//! the same players in the same order (slot order, as `All Players`).
//! The simulator models every value on both sides, from the same player
//! state, so the differential tests check the rewrite itself.

use overrust_catalog::{ValueId, catalog};
use overrust_syntax::FxHashMap;
use overrust_workshop::build::Builder;
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt};

/// Rewrites `prog`; returns how many places changed.
pub fn run(prog: &mut Program) -> usize {
    let ids = Ids::get();
    let mut changed = 0;
    map_exprs(prog, |b, e| {
        let r = rewrite(b, &ids, e);
        if r.is_some() {
            changed += 1;
        }
        r
    });
    changed
}

/// The catalog values the pass reads and writes.
struct Ids {
    filtered: ValueId,
    all_players: ValueId,
    cae: ValueId,
    not: ValueId,
    compare: ValueId,
    count_of: ValueId,
    hero_of: ValueId,
    hero: ValueId,
    /// `(predicate, list it selects, its Number Of value)`.
    lists: [(ValueId, ValueId, Option<ValueId>); 3],
    not_on_objective: ValueId,
    on_objective: ValueId,
    players_on_hero: ValueId,
    number_of_heroes: ValueId,
}

impl Ids {
    fn get() -> Ids {
        let c = catalog();
        let v = |n: &str| c.must_value(n);
        Ids {
            filtered: v("filtered_array"),
            all_players: v("all_players"),
            cae: v("current_array_element"),
            not: v("not"),
            compare: v("compare"),
            count_of: v("count_of"),
            hero_of: v("hero_of"),
            hero: v("hero"),
            lists: [
                (
                    v("is_alive"),
                    v("all_living_players"),
                    Some(v("number_of_living_players")),
                ),
                (
                    v("is_dead"),
                    v("all_dead_players"),
                    Some(v("number_of_dead_players")),
                ),
                (
                    v("is_on_objective"),
                    v("all_players_on_objective"),
                    Some(v("number_of_players_on_objective")),
                ),
            ],
            not_on_objective: v("all_players_not_on_objective"),
            on_objective: v("is_on_objective"),
            players_on_hero: v("players_on_hero"),
            number_of_heroes: v("number_of_heroes"),
        }
    }
}

/// Is `e` exactly `Current Array Element`?
fn is_cae(b: &Builder, ids: &Ids, e: ExprId) -> bool {
    matches!(b.get(e), Expr::Value(v, a) if *v == ids.cae && a.is_empty())
}

/// `f(Current Array Element)` for the one-argument value `f`?
fn on_cae(b: &Builder, ids: &Ids, e: ExprId) -> Option<ValueId> {
    match b.get(e) {
        Expr::Value(v, a) if a.len() == 1 && is_cae(b, ids, a[0]) => Some(*v),
        _ => None,
    }
}

/// `h` in `Hero Of(Current Array Element) == Hero(h)` (either side).
fn hero_filter(b: &Builder, ids: &Ids, e: ExprId) -> Option<ExprId> {
    let Expr::Value(v, a) = b.get(e) else {
        return None;
    };
    if *v != ids.compare || a.len() != 3 {
        return None;
    }
    let is_eq = matches!(b.get(a[1]), Expr::Literal(en, k)
        if *en == b.sp.operator && catalog().enum_(*en).variants[usize::from(*k)].ident == "Eq");
    if !is_eq {
        return None;
    }
    let constant_hero = |x: ExprId| {
        matches!(b.get(x), Expr::Value(h, ha) if *h == ids.hero
            && ha.len() == 1 && matches!(b.get(ha[0]), Expr::Literal(..)))
    };
    for (l, r) in [(a[0], a[2]), (a[2], a[0])] {
        if on_cae(b, ids, l) == Some(ids.hero_of) && constant_hero(r) {
            return Some(r);
        }
    }
    None
}

/// The rewrite of one node, whose arguments are already rewritten.
fn rewrite(b: &mut Builder, ids: &Ids, e: ExprId) -> Option<ExprId> {
    let Expr::Value(v, args) = b.get(e).clone() else {
        return None;
    };
    if v == ids.count_of && args.len() == 1 {
        // The argument is already rewritten (bottom-up): a list this pass
        // made, or one written directly, which the fold has already
        // counted the same way where it knows how (A12). Every pair,
        // on-objective included, was compared in game in Control, Escort
        // and Deathmatch by the promotion audit (verify/promo-o9.ovr).
        let Expr::Value(w, wargs) = b.get(args[0]).clone() else {
            return None;
        };
        let number = if w == ids.players_on_hero {
            Some(ids.number_of_heroes)
        } else {
            ids.lists.iter().find(|l| l.1 == w).and_then(|l| l.2)
        }?;
        return Some(b.value(number, &wargs));
    }
    list_of(b, ids, e)
}

/// The built-in list `Filtered Array(All Players(t), p)` is, if any.
fn list_of(b: &mut Builder, ids: &Ids, e: ExprId) -> Option<ExprId> {
    let Expr::Value(v, args) = b.get(e).clone() else {
        return None;
    };
    if v != ids.filtered || args.len() != 2 {
        return None;
    }
    let Expr::Value(src, team) = b.get(args[0]).clone() else {
        return None;
    };
    if src != ids.all_players || team.len() > 1 {
        return None;
    }
    let pred = args[1];
    if let Some(f) = on_cae(b, ids, pred)
        && let Some(l) = ids.lists.iter().find(|l| l.0 == f)
    {
        return Some(b.value(l.1, &team));
    }
    if let Expr::Value(n, na) = b.get(pred).clone()
        && n == ids.not
        && na.len() == 1
        && on_cae(b, ids, na[0]) == Some(ids.on_objective)
    {
        return Some(b.value(ids.not_on_objective, &team));
    }
    if let Some(h) = hero_filter(b, ids, pred) {
        let mut a = vec![h];
        a.extend(team.iter().copied());
        return Some(b.value(ids.players_on_hero, &a));
    }
    None
}

/// Applies `f` to every expression of the program, bottom-up and once per
/// node: `f` sees a node whose arguments are already rewritten and gives
/// its replacement, if any. Statements and conditions are updated to the
/// new nodes; expressions the type checker proved Bool stay proved.
pub(crate) fn map_exprs(
    prog: &mut Program,
    mut f: impl FnMut(&mut Builder, ExprId) -> Option<ExprId>,
) {
    map_slots(prog, |b, memo, e| walk(b, memo, &mut f, e));
}

/// Applies `g` to every expression slot of the program (each condition,
/// action argument, `If`/`While` condition and loop bound), top-down: `g`
/// does its own descent and records each node it replaces in the memo, so
/// that expressions the type checker proved Bool stay proved.
pub(crate) fn map_slots(
    prog: &mut Program,
    mut g: impl FnMut(&mut Builder, &mut Memo, ExprId) -> ExprId,
) {
    let mut b = Builder::from_program(std::mem::take(prog));
    let mut memo: FxHashMap<ExprId, ExprId> = FxHashMap::default();
    let mut rules = std::mem::take(&mut b.prog.rules);
    for r in &mut rules {
        for c in &mut r.conditions {
            *c = g(&mut b, &mut memo, *c);
        }
        block(&mut b, &mut memo, &mut g, &mut r.actions);
    }
    b.prog.rules = rules;
    let mut extra: Vec<ExprId> = b
        .prog
        .bools
        .iter()
        .filter_map(|e| memo.get(e).copied().filter(|n| n != e))
        .collect();
    if !extra.is_empty() {
        b.prog.bools.append(&mut extra);
        b.prog.bools.sort_unstable();
        b.prog.bools.dedup();
    }
    *prog = b.prog;
}

pub(crate) type Memo = FxHashMap<ExprId, ExprId>;

fn block(
    b: &mut Builder,
    memo: &mut Memo,
    f: &mut impl FnMut(&mut Builder, &mut Memo, ExprId) -> ExprId,
    stmts: &mut [Stmt],
) {
    for s in stmts {
        match s {
            Stmt::Action { args, .. } => {
                for a in args.iter_mut() {
                    *a = f(b, memo, *a);
                }
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                *cond = f(b, memo, *cond);
                block(b, memo, f, then);
                for (c, body) in elifs {
                    *c = f(b, memo, *c);
                    block(b, memo, f, body);
                }
                if let Some(e) = els {
                    block(b, memo, f, e);
                }
            }
            Stmt::While { cond, body, .. } => {
                *cond = f(b, memo, *cond);
                block(b, memo, f, body);
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                if let Some(p) = player {
                    *p = f(b, memo, *p);
                }
                *start = f(b, memo, *start);
                *stop = f(b, memo, *stop);
                *step = f(b, memo, *step);
                block(b, memo, f, body);
            }
        }
    }
}

fn walk(
    b: &mut Builder,
    memo: &mut Memo,
    f: &mut impl FnMut(&mut Builder, ExprId) -> Option<ExprId>,
    e: ExprId,
) -> ExprId {
    if let Some(&n) = memo.get(&e) {
        return n;
    }
    let node = match b.get(e).clone() {
        Expr::Value(v, args) => {
            let new: Vec<ExprId> = args.iter().map(|&a| walk(b, memo, f, a)).collect();
            if new[..] == args[..] {
                e
            } else {
                b.value(v, &new)
            }
        }
        Expr::Player(p, v) => {
            let np = walk(b, memo, f, p);
            if np == p {
                e
            } else {
                b.add(Expr::Player(np, v))
            }
        }
        _ => e,
    };
    let out = f(b, node).unwrap_or(node);
    memo.insert(e, out);
    out
}

#[cfg(test)]
mod tests {
    use crate::experimental::Experimental;
    use crate::{Options, compile_str};

    /// `on`: the pass runs (default); off: `--no-opt=living-players`.
    fn build(src: &str, on: bool) -> String {
        let opts = Options {
            experimental: Experimental {
                living_players: on,
                ..Default::default()
            },
            passes: crate::passes::Passes::default().without("living-players"),
            ..Default::default()
        };
        compile_str("t.ovr", src, opts).0.output.expect("compiles")
    }

    fn rule(body: &str) -> String {
        format!("global out: [Player] = [];\nglobal n: Number = 0;\nrule \"r\" {{\n{body}\n}}\n")
    }

    #[test]
    fn each_predicate_becomes_its_list() {
        for (pred, list) in [
            ("is_alive(p)", "All Living Players(Team 1)"),
            ("is_dead(p)", "All Dead Players(Team 1)"),
            ("!is_dead(p)", "All Living Players(Team 1)"),
            ("!is_alive(p)", "All Dead Players(Team 1)"),
            ("is_on_objective(p)", "All Players On Objective(Team 1)"),
            (
                "!is_on_objective(p)",
                "All Players Not On Objective(Team 1)",
            ),
            (
                "hero_of(p) == Hero::Ana",
                "Players On Hero(Hero(Ana), Team 1)",
            ),
        ] {
            let src = rule(&format!(
                "out = all_players(Team::Team1).filter(|p| {pred});"
            ));
            let out = build(&src, true);
            assert!(out.contains(list), "{pred}:\n{out}");
            assert!(!out.contains("Filtered Array"), "{pred}:\n{out}");
            assert!(build(&src, false).contains("Filtered Array"), "{pred}");
        }
    }

    #[test]
    fn counts_become_number_of() {
        let src = rule("n = all_players(Team::AllTeams).filter(|p| is_alive(p)).len();");
        let out = build(&src, true);
        assert!(out.contains("Number Of Living Players(All Teams)"), "{out}");
    }

    #[test]
    fn near_misses_keep_their_filter() {
        for pred in [
            "is_alive(p) && is_on_ground(p)",
            "health(p) > 100",
            "is_alive(host_player())",
            "hero_of(p) == hero_of(host_player())",
            "is_in_spawn_room(p)",
        ] {
            let src = rule(&format!(
                "out = all_players(Team::AllTeams).filter(|p| {pred});"
            ));
            let out = build(&src, true);
            assert_eq!(out, build(&src, false), "{pred}");
        }
        // Another source list is not `All Players`.
        let src = rule("out = all_living_players(Team::AllTeams).filter(|p| is_dead(p));");
        assert_eq!(build(&src, true), build(&src, false));
    }
}
