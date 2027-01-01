//! What a living text, effect or icon shows, for tests: the `shown_*`
//! values of `catalog/testing.def`, which no game has.
//!
//! A program that reads none of them keeps nothing here. One that does
//! keeps, for each text, effect, beam and icon it makes, the creating
//! action, its arguments as expressions and as evaluated, the parts its
//! re-evaluation option names, its creator's context and the values of
//! the `Evaluate Once` inside it. A query then answers each part the way
//! the game shows it (`fidelity::ENTITY_SHOWN`): a part the option
//! re-evaluates is evaluated now, in the creator's context, with
//! `Evaluate Once` kept from the creation and `Local Player` the viewer
//! asked about; any other part is what the creation evaluated. Evaluating
//! now rather than at the end of the tick, a query sees a variable the
//! test has just set: what the entity shows from this tick's
//! re-evaluation on.
//!
//! A query changes nothing the program does: the random state is kept,
//! no reliance but `entity.shown` (and what it rests on) is recorded, and
//! the values it evaluates are not counted as the program's work.

use super::Sim;
use super::value::Value;
use crate::ir::{Expr, ExprId, Program};
use overrust_catalog::{ActionId, Tags, ValueId, catalog};
use overrust_syntax::FxHashMap;
use std::sync::OnceLock;

/// A query of `catalog/testing.def`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Query {
    /// `shown_string(entity, viewer)`: its strings, joined by new lines.
    String,
    /// `shown_to(entity, player)`.
    To,
    /// `shown_color(entity, viewer)`.
    Color,
    SortOrder,
    Value,
    Position,
    Radius,
}

/// The queries, by catalog name.
pub(crate) const QUERIES: &[(&str, Query)] = &[
    ("shown_string", Query::String),
    ("shown_to", Query::To),
    ("shown_color", Query::Color),
    ("shown_sort_order", Query::SortOrder),
    ("shown_value", Query::Value),
    ("shown_position", Query::Position),
    ("shown_radius", Query::Radius),
];

/// Where a creation action keeps what each query reads: parameter indices.
struct Layout {
    action: &'static str,
    /// The strings, in the order shown, and the colour of each.
    strings: &'static [(usize, usize)],
    /// The colour when there is no string (effects, icons), or the one
    /// that wins over the strings' (a progress bar's bar).
    color: Option<usize>,
    sort: Option<usize>,
    value: Option<usize>,
    position: Option<usize>,
    radius: Option<usize>,
}

const LAYOUTS: &[Layout] = &[
    Layout {
        action: "create_hud_text",
        strings: &[(1, 6), (2, 7), (3, 8)],
        color: None,
        sort: Some(5),
        value: None,
        position: None,
        radius: None,
    },
    Layout {
        action: "create_in_world_text",
        strings: &[(1, 6)],
        color: None,
        sort: None,
        value: None,
        position: Some(2),
        radius: None,
    },
    Layout {
        action: "create_progress_bar_hud_text",
        strings: &[(2, 6)],
        color: Some(5),
        sort: Some(4),
        value: Some(1),
        position: None,
        radius: None,
    },
    Layout {
        action: "create_progress_bar_in_world_text",
        strings: &[(2, 7)],
        color: Some(6),
        sort: None,
        value: Some(1),
        position: Some(3),
        radius: None,
    },
    Layout {
        action: "create_effect",
        strings: &[],
        color: Some(2),
        sort: None,
        value: None,
        position: Some(3),
        radius: Some(4),
    },
    Layout {
        // Its start: where it is drawn from.
        action: "create_beam_effect",
        strings: &[],
        color: Some(4),
        sort: None,
        value: None,
        position: Some(2),
        radius: None,
    },
    Layout {
        action: "create_icon",
        strings: &[],
        color: Some(4),
        sort: None,
        value: None,
        position: Some(1),
        radius: None,
    },
];

/// By action id: its layout, if it makes something a query can read.
fn layouts() -> &'static FxHashMap<ActionId, &'static Layout> {
    static T: OnceLock<FxHashMap<ActionId, &'static Layout>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        LAYOUTS
            .iter()
            .map(|l| (c.must_action(l.action), l))
            .collect()
    })
}

/// Whether action `id` makes an entity the queries can read.
pub(crate) fn shows(id: ActionId) -> bool {
    layouts().contains_key(&id)
}

/// `Evaluate Once`.
pub(crate) fn evaluate_once() -> ValueId {
    static V: OnceLock<ValueId> = OnceLock::new();
    *V.get_or_init(|| catalog().must_value("evaluate_once"))
}

/// Whether `prog` reads any value only tests have: only then does a run
/// keep what its entities show.
pub(crate) fn wanted(prog: &Program) -> bool {
    let c = catalog();
    prog.exprs
        .iter()
        .any(|e| matches!(e, Expr::Value(v, _) if c.value(*v).tags.has(Tags::TEST)))
}

/// An entity a query can read.
#[derive(Clone, Debug)]
pub(crate) struct Made {
    /// Its kind (`entities::KINDS`), to know whether it is alive.
    kind: usize,
    action: ActionId,
    args: Box<[ExprId]>,
    vals: Box<[Value]>,
    /// The parts (`reeval` bits) its option re-evaluates.
    parts: u32,
    ev: Option<u8>,
    data: Option<super::script::EventData>,
    /// The `Evaluate Once` inside its arguments, with their values at the
    /// creation.
    once: Box<[(ExprId, Value)]>,
}

/// The entities queries can read, by handle.
#[derive(Clone, Debug, Default)]
pub(crate) struct Store {
    made: FxHashMap<u64, Made>,
}

/// Every `Evaluate Once` argument inside `e`, outermost first.
fn once_args(prog: &Program, e: ExprId, out: &mut Vec<ExprId>) {
    match prog.expr(e) {
        Expr::Value(v, args) => {
            if *v == evaluate_once() {
                if let Some(&a) = args.first() {
                    out.push(a);
                }
                return;
            }
            for &a in args.iter() {
                once_args(prog, a, out);
            }
        }
        Expr::Player(p, _) => once_args(prog, *p, out),
        _ => {}
    }
}

/// The parts option `v` of creation `id` names; a missing option takes the
/// catalog's default.
fn parts_of(id: ActionId, v: Option<&Value>) -> u32 {
    let Some(c) = super::reeval::creation(id) else {
        return 0;
    };
    let wname = match v {
        Some(Value::Enum(e, k)) => catalog()
            .enum_(*e)
            .variants
            .get(usize::from(*k))
            .map(|v| v.wname),
        _ => catalog().action(id).params[c.param].default,
    };
    wname.and_then(super::reeval::parts).unwrap_or(0)
}

impl<const OBS: bool> Sim<'_, OBS>
where
    Self: super::debug::Hooks,
{
    /// After creation action `id` made an entity of kind `kind` from
    /// `args` (evaluated: `vals`): keeps it for the queries, when the
    /// program has any.
    pub(crate) fn keep_shown(
        &mut self,
        id: ActionId,
        kind: usize,
        args: &[ExprId],
        vals: &[Value],
        seen: Vec<(ExprId, Value)>,
        ev: Option<u8>,
    ) {
        if self.shown.is_none() || !layouts().contains_key(&id) {
            return;
        }
        let Some(handle) = self.live.last_made(id) else {
            return;
        };
        let parts = super::reeval::creation(id).map_or(0, |c| parts_of(id, vals.get(c.param)));
        // The `Evaluate Once` values the creation itself evaluated (`seen`),
        // never evaluated again: by now Last Text ID, the entity counts and
        // the random draws have moved on. One in a branch the creation did
        // not take kept no value: null.
        let mut at = Vec::new();
        for &a in args {
            once_args(self.prog, a, &mut at);
        }
        let once: Box<[(ExprId, Value)]> = at
            .into_iter()
            .map(|e| {
                let v = seen.iter().find(|(s, _)| *s == e).map(|(_, v)| v.clone());
                (e, v.unwrap_or(Value::Null))
            })
            .collect();
        let made = Made {
            kind,
            action: id,
            args: args.into(),
            vals: vals.into(),
            parts,
            ev,
            data: self.cur_data,
            once,
        };
        let live = &self.live;
        let Some(store) = self.shown.as_deref_mut() else {
            return;
        };
        // What has gone is forgotten now and then, so a long test does not
        // keep every entity it ever made.
        if store.made.len() >= 512 && store.made.len().is_power_of_two() {
            store.made.retain(|&h, m| live.alive(m.kind, h));
        }
        store.made.insert(handle, made);
    }

    /// Evaluates `e` for event player `ev` without changing anything the
    /// program does: no reliance or variable use recorded, the random
    /// state and the work counts as they were. `viewer` is `Local
    /// Player`, if given.
    fn quiet_eval(&mut self, e: ExprId, ev: Option<u8>, viewer: Option<u8>) -> Value {
        let saved = (
            self.rng,
            self.evaluated,
            self.reevaluating,
            self.quiet,
            self.shown_viewer,
            self.value_only,
        );
        let echo = self.echo.take();
        self.reevaluating = true;
        self.quiet = true;
        self.shown_viewer = viewer;
        self.value_only = true;
        let v = self.eval(e, ev);
        (
            self.rng,
            self.evaluated,
            self.reevaluating,
            self.quiet,
            self.shown_viewer,
            self.value_only,
        ) = saved;
        self.echo = echo;
        v
    }

    /// The value `Evaluate Once` of `arg` kept for the entity being read,
    /// if one is being read.
    pub(crate) fn kept_once(&self, arg: ExprId) -> Option<Value> {
        self.shown_once
            .iter()
            .find(|(e, _)| *e == arg)
            .map(|(_, v)| v.clone())
    }

    /// Parameter `i` of entity `m` as it shows to `viewer` now: evaluated
    /// again if a part its option names covers it, else as created.
    fn shown_param(&mut self, m: &Made, i: usize, viewer: Option<u8>) -> Value {
        let again = super::reeval::params(m.action, m.parts).contains(&i);
        let Some(&e) = m.args.get(i).filter(|_| again) else {
            return m.vals.get(i).cloned().unwrap_or(Value::Null);
        };
        let once = std::mem::replace(&mut self.shown_once, m.once.clone());
        let data = std::mem::replace(&mut self.cur_data, m.data);
        let v = self.quiet_eval(e, m.ev, viewer);
        self.cur_data = data;
        self.shown_once = once;
        v
    }

    /// Whether entity `m` is shown to player `p` now.
    fn shown_to_player(&mut self, m: &Made, p: u8) -> bool {
        if self.is_gone(usize::from(p)) {
            return false;
        }
        let to = self.shown_param(m, 0, Some(p));
        let mut ps = Vec::new();
        super::oracle::players_in(&to, &mut ps);
        ps.contains(&p)
    }

    /// The answer to query `q` with arguments `args`.
    pub(crate) fn shown(&mut self, q: Query, args: &[ExprId], ev: Option<u8>) -> Value {
        let id = self.arg_value(args, 0, ev);
        let who = match self.arg_value(args, 1, ev) {
            Value::Player(p) => Some(p),
            _ => None,
        };
        let none = if q == Query::To {
            Value::Bool(false)
        } else {
            Value::Null
        };
        let Value::Opaque(h) = id else {
            return none;
        };
        let Some(m) = self.shown.as_deref().and_then(|s| s.made.get(&h)).cloned() else {
            return none;
        };
        if !self.live.alive(m.kind, h) {
            return none;
        }
        self.rely(super::fidelity::ENTITY_SHOWN.dep());
        let layout = layouts()[&m.action];
        // A query with a viewer sees nothing the viewer is not shown.
        if matches!(q, Query::String | Query::Color | Query::To) {
            let Some(p) = who else {
                return none;
            };
            if !self.shown_to_player(&m, p) {
                return none;
            }
            if q == Query::To {
                return Value::Bool(true);
            }
        }
        let one = |s: &mut Self, i: Option<usize>| match i {
            Some(i) => s.shown_param(&m, i, who),
            None => Value::Null,
        };
        match q {
            Query::To => Value::Bool(true),
            Query::String => {
                let mut lines: Vec<String> = Vec::new();
                for &(i, _) in layout.strings {
                    let s = self.shown_param(&m, i, who);
                    let t = s.to_string();
                    if !matches!(s, Value::Null) && !t.is_empty() {
                        lines.push(t);
                    }
                }
                if lines.is_empty() {
                    Value::Null
                } else {
                    Value::Str(lines.join("\n").into())
                }
            }
            Query::Color => {
                if layout.color.is_some() {
                    return one(self, layout.color);
                }
                for &(i, c) in layout.strings {
                    let s = self.shown_param(&m, i, who);
                    if !matches!(s, Value::Null) && !s.to_string().is_empty() {
                        return self.shown_param(&m, c, who);
                    }
                }
                Value::Null
            }
            Query::SortOrder => one(self, layout.sort),
            Query::Value => one(self, layout.value),
            Query::Position => {
                let v = one(self, layout.position);
                if matches!(v, Value::Null) {
                    v
                } else {
                    Value::vector(self.as_vec(&v))
                }
            }
            Query::Radius => one(self, layout.radius),
        }
    }

    fn arg_value(&mut self, args: &[ExprId], i: usize, ev: Option<u8>) -> Value {
        match args.get(i) {
            Some(&e) => self.eval(e, ev),
            None => Value::Null,
        }
    }
}

/// The catalog's queries are typed as this module answers them.
#[cfg(test)]
mod tests {
    use super::*;
    use overrust_catalog::BaseTy;

    #[test]
    fn every_query_is_a_test_value_and_every_test_value_a_query() {
        let c = catalog();
        for (name, _) in QUERIES {
            let v = c.must_value(name);
            assert!(c.value(v).tags.has(Tags::TEST), "{name}");
        }
        for f in c.values.iter().filter(|f| f.tags.has(Tags::TEST)) {
            assert!(QUERIES.iter().any(|(n, _)| *n == f.ident), "{}", f.ident);
        }
        let ret = |n: &str| c.value(c.must_value(n)).ret.base;
        assert_eq!(ret("shown_position"), BaseTy::Vector);
        assert_eq!(ret("shown_to"), BaseTy::Bool);
    }

    /// Runs Workshop text from the start with four players; the globals.
    fn run(src: &str) -> (Vec<(String, Value)>, Vec<super::super::Effect>) {
        let mut d = overrust_syntax::Diagnostics::new();
        let p = crate::parse_workshop(src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let cfg = super::super::Config {
            ticks: 30,
            ..super::super::Config::from_start()
        };
        let o = super::super::simulate(&p, &cfg);
        (o.globals, o.effects)
    }

    fn global(g: &[(String, Value)], name: &str) -> String {
        let v = g.iter().find(|(n, _)| n == name).map(|(_, v)| v).unwrap();
        format!("{v:?}")
    }

    /// The string a creation showed when it ran.
    fn created(e: &[super::super::Effect], k: usize) -> String {
        let hud = catalog().must_action("create_hud_text");
        format!(
            "{:?}",
            e.iter().filter(|x| x.action == hud).nth(k).unwrap().args[1]
        )
    }

    const HUD: &str = "Null, Null, Left, 0, Color(White), Color(White), Color(White)";

    #[test]
    fn evaluate_once_keeps_what_the_creation_evaluated() {
        // Neither `Last Text ID` (moved on after the creation) nor a random
        // draw (the next one) may be evaluated again.
        let src = format!(
            "variables {{ global: 0: prev 1: line 2: luck 3: a 4: b 5: score }}
rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
  Create HUD Text(All Players(All Teams), Custom String(\"first\"), {HUD}, Visible To, Default Visibility);
  Global.prev = Last Text ID;
  Create HUD Text(All Players(All Teams), Custom String(\"{{0}} {{1}}\", Evaluate Once(Last Text ID == Global.prev), Global.score), {HUD}, Visible To and String, Default Visibility);
  Global.line = Last Text ID;
  Create HUD Text(All Players(All Teams), Custom String(\"{{0}} {{1}}\", Evaluate Once(Random Integer(1, 1000000)), Global.score), {HUD}, Visible To and String, Default Visibility);
  Global.luck = Last Text ID;
  Wait(0.1, Ignore Condition);
  Global.a = Test Shown String(Global.line, Host Player);
  Global.b = Test Shown String(Global.luck, Host Player);
}} }}"
        );
        let (g, e) = run(&src);
        assert!(created(&e, 1).contains("True 0"), "{}", created(&e, 1));
        assert_eq!(global(&g, "a"), created(&e, 1));
        assert_eq!(global(&g, "b"), created(&e, 2));
    }

    #[test]
    fn only_evaluate_once_keeps_its_value() {
        // `Update Every Frame` of the same argument follows it.
        let src = format!(
            "variables {{ global: 0: line 1: a 2: score }}
rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
  Create HUD Text(All Players(All Teams), Custom String(\"{{0}} {{1}}\", Evaluate Once(Global.score), Update Every Frame(Global.score)), {HUD}, Visible To and String, Default Visibility);
  Global.line = Last Text ID;
  Global.score = 7;
  Wait(0.1, Ignore Condition);
  Global.a = Test Shown String(Global.line, Host Player);
}} }}"
        );
        let (g, _) = run(&src);
        assert!(global(&g, "a").contains("\"0 7\""), "{}", global(&g, "a"));
    }

    #[test]
    fn every_layout_reads_the_parameters_it_names() {
        let c = catalog();
        for l in LAYOUTS {
            let f = c.action(c.must_action(l.action));
            let name = |i: usize| f.params[i].name;
            for &(s, col) in l.strings {
                assert!(
                    ["header", "subheader", "text"].contains(&name(s)),
                    "{}",
                    l.action
                );
                assert!(name(col).contains("color"), "{}", l.action);
            }
            if let Some(i) = l.color {
                assert!(name(i).contains("color"), "{}", l.action);
            }
            assert!(l.sort.is_none_or(|i| name(i) == "sort_order"));
            assert!(l.value.is_none_or(|i| name(i) == "value"));
            assert!(l.radius.is_none_or(|i| name(i) == "radius"));
            assert!(
                l.position
                    .is_none_or(|i| name(i) == "position" || name(i) == "start_position"),
                "{}",
                l.action
            );
        }
    }
}
