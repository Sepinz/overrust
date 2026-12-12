//! `overrust simulate --json`: the result of a run as one JSON object. The
//! schema is described in `docs/getting-started.md` (section on
//! `simulate`). Numbers are written as the simulator computed them, with
//! the shortest text that reads back as the same `f64`; nothing is
//! rounded to the two decimals of the text report.

use crate::simulate::{At, stop_text};
use overrust_lsp::json::{Json, obj, obj_of, parse};
use overrust_workshop::sim::scenario::Scenario;
use overrust_workshop::sim::value::Value;
use overrust_workshop::sim::{Config, Outcome, Stop, TICK};

/// A value: numbers, booleans, null and text as themselves; a vector as
/// `[x, y, z]`; an array as a nested array; a player as `{"player": n}`;
/// an enum constant as `{"enum": "Ana"}`; a value the simulator does not
/// model as `{"opaque": "#00ab12"}`.
pub(crate) fn value(v: &Value) -> Json {
    match v {
        Value::Null => Json::Null,
        Value::Num(n) => Json::Num(*n),
        Value::Bool(b) => Json::Bool(*b),
        Value::Vector(c) => Json::Arr(c.iter().map(|x| Json::Num(*x)).collect()),
        Value::Str(s) => Json::Str(s.to_string()),
        Value::Player(p) => obj([("player", u32::from(*p).into())]),
        Value::Enum(..) => obj([("enum", v.to_string().into())]),
        Value::Array(a) => Json::Arr(a.iter().map(value).collect()),
        Value::Opaque(_) => obj([("opaque", v.to_string().into())]),
    }
}

/// The variables of `names` (by index) with their final values, the
/// compiler's temporaries (names starting with `_`) left out, as the text
/// report leaves them out. Each value is paired with its index by the name
/// it carries, never by position.
fn variables(names: &[Option<String>], vals: &[(String, Value)]) -> Json {
    Json::Arr(
        vals.iter()
            .filter(|(n, _)| !n.starts_with('_'))
            .map(|(n, v)| {
                let index = names.iter().position(|m| m.as_deref() == Some(n.as_str()));
                obj([
                    ("index", index.into()),
                    ("name", n.as_str().into()),
                    ("value", value(v)),
                    ("text", v.to_string().into()),
                ])
            })
            .collect(),
    )
}

fn stop(s: Option<Stop>, o: &Outcome, cfg: &Config, at: &At<'_>) -> Json {
    let Some(s) = s else { return Json::Null };
    let kind = match s {
        Stop::ActionLimit { .. } => "action_limit",
        Stop::WorkLimit { .. } => "work_limit",
        Stop::CallDepth { .. } => "call_depth",
        Stop::ResourceLimit { .. } => "resource_limit",
        Stop::Halted { .. } => "halted",
    };
    let (why, tick) = stop_text(s, cfg);
    obj([
        ("reason", kind.into()),
        ("tick", tick.into()),
        ("seconds", Json::Num(f64::from(tick) * TICK)),
        ("message", why.into()),
        ("source", source(&at.of(o.stopped_at))),
    ])
}

/// How the run was clipped by a cap (`clipping.rs`): always present, with
/// `ticks` 0 when no cap cut the run short.
fn clipped(o: &Outcome, cfg: &Config) -> Json {
    parse(&crate::clipping::json(o.clip, cfg.ticks, cfg)).unwrap_or(Json::Null)
}

fn source(s: &str) -> Json {
    if s.is_empty() { Json::Null } else { s.into() }
}

fn config(cfg: &Config, scenario: Option<&Scenario>) -> Json {
    obj([
        (
            "scenario",
            scenario.map(|s| s.name).unwrap_or("default").into(),
        ),
        ("seconds", Json::Num(f64::from(cfg.ticks) * TICK)),
        ("ticks", cfg.ticks.into()),
        ("players", cfg.players.len().into()),
        ("event_period", cfg.event_period.into()),
        ("rare_event_period", cfg.rare_event_period.into()),
        ("death_period", cfg.death_period.into()),
        ("bots", cfg.bots.into()),
        // A string: a seed may exceed 2^53, which a JSON number loses.
        ("seed", cfg.seed.to_string().into()),
    ])
}

/// The whole report, one line of JSON ending in a newline.
pub(crate) fn render(
    o: &Outcome,
    cfg: &Config,
    scenario: Option<&Scenario>,
    limit: Option<usize>,
    at: &At<'_>,
) -> String {
    let effects = o
        .effects
        .iter()
        .take(limit.unwrap_or(usize::MAX))
        .map(|e| {
            obj([
                ("tick", e.tick.into()),
                ("seconds", Json::Num(f64::from(e.tick) * TICK)),
                (
                    "action",
                    overrust_catalog::catalog().action(e.action).wname.into(),
                ),
                ("args", Json::Arr(e.args.iter().map(value).collect())),
                ("text", e.describe().into()),
                ("source", source(&at.of(e.at))),
            ])
        })
        .collect();
    let c = o.cost;
    // A clipped run has no per-tick rate (null): its ticks are the cap's.
    let ticks = f64::from(cfg.ticks.max(1));
    let per_tick = |n: u64| {
        if o.clip.is_some() {
            Json::Null
        } else {
            Json::Num(n as f64 / ticks)
        }
    };
    let work = obj([
        ("actions", Json::Num(c.actions as f64)),
        ("values", Json::Num(c.values as f64)),
        ("actions_per_tick", per_tick(c.actions)),
        ("values_per_tick", per_tick(c.values)),
        (
            "ticks_run",
            o.clip.map_or(cfg.ticks, |k| k.ticks_run()).into(),
        ),
        ("peak_actions", Json::Num(c.peak_actions as f64)),
        ("peak_values", Json::Num(c.peak_values as f64)),
    ]);
    let players = o
        .players
        .iter()
        .enumerate()
        .map(|(p, vars)| {
            obj([
                ("player", p.into()),
                ("variables", variables(&at.p.player_names, vars)),
            ])
        })
        .collect();
    let reliance = o
        .reliance
        .items
        .iter()
        .map(|r| {
            obj([
                ("id", r.id().into()),
                ("evidence", r.evidence().name().into()),
                ("count", Json::Num(r.count as f64)),
                ("first_tick", r.first_tick.into()),
                ("source", source(&at.of(r.first_at))),
                ("summary", r.summary().into()),
            ])
        })
        .collect();
    let report = obj_of(vec![
        ("schema", 2.into()),
        ("config", config(cfg, scenario)),
        ("stop", stop(o.stop, o, cfg, at)),
        ("clipped", clipped(o, cfg)),
        ("effects_total", o.effects.len().into()),
        ("effects", Json::Arr(effects)),
        ("globals", variables(&at.p.global_names, &o.globals)),
        ("player_variables", Json::Arr(players)),
        ("work", work),
        ("reliance", Json::Arr(reliance)),
    ]);
    format!("{report}\n")
}

#[cfg(test)]
mod tests {
    use crate::simulate::{Opts, report_with};
    use overrust_compiler::srcmap::SourceLines;
    use overrust_lsp::json::{Json, parse};
    use overrust_workshop::sim::scenario::by_name;
    use overrust_workshop::sim::value::write_num;

    const MIXED: &str = r#"variables
{
	global:
		0: n
		1: v
		2: arr
		3: flag
		4: nothing
		5: _tmp
	player:
		0: mine
}

rule("mixed")
{
	event
	{
		Ongoing - Global;
	}

	actions
	{
		Global.n = 0.1 * 3;
		Global.v = Vector(1, 2.5, 0.126);
		Global.arr = Array(1, Array(2, 3), Vector(0, 1, 2));
		Global.flag = True;
		Global._tmp = 7;
		Small Message(All Players(All Teams), Global.n);
	}
}
"#;

    fn run(text: &str, opts: Opts) -> String {
        report_with(text, &SourceLines::default(), &opts).unwrap()
    }

    fn opts(json: bool) -> Opts {
        Opts {
            seconds: 1.0,
            scenario: None,
            json,
            limit: None,
        }
    }

    fn global<'a>(j: &'a Json, name: &str) -> &'a Json {
        j.get("globals")
            .as_arr()
            .iter()
            .find(|g| g.get("name").as_str() == Some(name))
            .unwrap_or_else(|| panic!("no global {name}"))
    }

    #[test]
    fn the_json_parses_and_tags_values() {
        let text = run(MIXED, opts(true));
        assert!(text.ends_with('\n') && text.matches('\n').count() == 1);
        let j = parse(&text).expect("valid JSON");
        assert_eq!(j.at(&["config", "scenario"]).as_str(), Some("default"));
        assert_eq!(j.at(&["config", "players"]).as_u32(), Some(4));
        assert!(j.get("stop").is_null());
        // Index and name; the compiler's `_` temporaries are left out.
        let n = global(&j, "n");
        assert_eq!(n.get("index").as_u32(), Some(0));
        assert!(
            j.get("globals")
                .as_arr()
                .iter()
                .all(|g| g.get("name").as_str() != Some("_tmp"))
        );
        let v: Vec<f64> = global(&j, "v")
            .get("value")
            .as_arr()
            .iter()
            .filter_map(Json::as_f64)
            .collect();
        assert_eq!(v.len(), 3);
        let arr = global(&j, "arr").get("value").as_arr();
        assert_eq!(arr[0].as_f64(), Some(1.0));
        assert_eq!(arr[1].as_arr().len(), 2);
        assert_eq!(arr[2].as_arr().len(), 3);
        assert_eq!(global(&j, "flag").get("value").as_bool(), Some(true));
        // Effects, work and the player variables.
        let e = &j.get("effects").as_arr()[0];
        assert_eq!(e.get("action").as_str(), Some("Small Message"));
        assert!(
            e.get("text")
                .as_str()
                .unwrap()
                .starts_with("Small Message(")
        );
        assert!(j.at(&["work", "actions"]).as_f64().unwrap() >= 6.0);
        assert_eq!(j.get("player_variables").as_arr().len(), 4);
        let mine = &j.get("player_variables").as_arr()[0]
            .get("variables")
            .as_arr()[0];
        assert_eq!(mine.get("name").as_str(), Some("mine"));
    }

    #[test]
    fn a_player_value_and_null_are_tagged() {
        use super::value;
        use overrust_workshop::sim::value::Value;
        assert_eq!(value(&Value::Player(2)).to_string(), r#"{"player":2}"#);
        assert_eq!(value(&Value::Null).to_string(), "null");
        assert_eq!(value(&Value::Bool(false)).to_string(), "false");
        assert!(
            value(&Value::Opaque(0xabc))
                .get("opaque")
                .as_str()
                .is_some()
        );
    }

    /// The text report's `name = value` lines, the work line and the
    /// actions agree with the JSON: the text is the JSON's number rounded
    /// to two decimals.
    #[test]
    fn the_json_agrees_with_the_text_report() {
        let text = run(MIXED, opts(false));
        let j = parse(&run(MIXED, opts(true))).unwrap();
        for g in j.get("globals").as_arr() {
            let name = g.get("name").as_str().unwrap();
            let line = text
                .lines()
                .find_map(|l| l.strip_prefix(&format!("    {name} = ")))
                .unwrap_or_else(|| panic!("{name} not in the text:\n{text}"));
            assert_eq!(line, g.get("text").as_str().unwrap(), "{name}");
            if let Some(n) = g.get("value").as_f64() {
                let mut r = String::new();
                write_num(&mut r, n);
                assert_eq!(line, r, "{name}");
            }
        }
        for e in j.get("effects").as_arr() {
            assert!(text.contains(e.get("text").as_str().unwrap()), "{text}");
        }
        let w = j.get("work");
        let (a, v) = (
            w.get("actions").as_f64().unwrap(),
            w.get("values").as_f64().unwrap(),
        );
        assert!(
            text.contains(&format!("work: {a} actions and {v} values")),
            "{text}"
        );
        let peak = format!(
            "busiest tick: {} actions, {} values",
            w.get("peak_actions").as_f64().unwrap(),
            w.get("peak_values").as_f64().unwrap()
        );
        assert!(text.contains(&peak), "{text}");
    }

    /// `0.135 + literal` against `0.135 + a run-time product` differ by
    /// one 32-bit step, below the halfway point of two decimals in both:
    /// the text shows `-4.41` for both, the JSON tells them apart.
    #[test]
    fn two_decimals_hide_a_32_bit_step_the_json_keeps() {
        let program = |sum: &str| {
            format!(
                "variables\n{{\n\tglobal:\n\t\t0: base\n\t\t1: step\n\t\t2: r\n}}\n\n\
                 rule(\"r\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\
                 \tactions\n\t{{\n\t\tGlobal.base = 0.135;\n\t\tGlobal.step = -0.35;\n\t\t{sum}\n\t}}\n}}\n"
            )
        };
        let literal = program("Global.r = Global.base + (-4.55);");
        let run_time = program("Global.r = Global.base + (Global.step * 13);");
        let result = |p: &str, json: bool| {
            let out = run(p, opts(json));
            if json {
                let j = parse(&out).unwrap();
                global(&j, "r").get("value").as_f64().unwrap().to_string()
            } else {
                out.lines()
                    .find_map(|l| l.strip_prefix("    r = "))
                    .unwrap()
                    .to_string()
            }
        };
        assert_eq!(result(&literal, false), "-4.41");
        assert_eq!(result(&run_time, false), "-4.41");
        let (a, b) = (result(&literal, true), result(&run_time, true));
        assert_ne!(a, b);
        let (a, b): (f64, f64) = (a.parse().unwrap(), b.parse().unwrap());
        // One step of 32-bit precision apart.
        assert_eq!(
            f64::from((a as f32).to_bits().abs_diff((b as f32).to_bits())),
            1.0
        );
        // Full precision: the JSON number reads back as the f32 value.
        assert_eq!(a, f64::from(a as f32));
    }

    #[test]
    fn a_named_world_and_the_run_length_are_in_the_config() {
        let o = Opts {
            seconds: 2.0,
            scenario: by_name("duel"),
            json: true,
            limit: None,
        };
        let j = parse(&run(MIXED, o)).unwrap();
        assert_eq!(j.at(&["config", "scenario"]).as_str(), Some("duel"));
        assert_eq!(j.at(&["config", "players"]).as_u32(), Some(2));
        assert_eq!(j.at(&["config", "ticks"]).as_u32(), Some(125));
    }

    #[test]
    fn a_stopped_run_names_its_reason() {
        let src =
            "global n: Number = 0;\nrule \"spin\" {\n    while true {\n        n += 1;\n    }\n}\n";
        let (c, sm) =
            overrust_compiler::compile_str("a.ovr", src, overrust_compiler::Options::default());
        let lines = SourceLines::new(&c, &sm);
        let out = report_with(&c.output.clone().unwrap(), &lines, &opts(true)).unwrap();
        let j = parse(&out).unwrap();
        assert_eq!(j.at(&["stop", "reason"]).as_str(), Some("action_limit"));
        assert!(
            j.at(&["stop", "source"])
                .as_str()
                .unwrap()
                .starts_with("a.ovr:")
        );
    }

    /// Variable slots may have gaps; each value carries the index of the
    /// slot that holds its name, whatever its position in the list.
    #[test]
    fn a_value_is_paired_with_its_variable_by_name() {
        let gap = MIXED
            .replace(
                "		1: v
", "",
            )
            .replace("		2: arr", "		7: arr");
        let j = parse(&run(&gap, opts(true))).unwrap();
        assert_eq!(global(&j, "arr").get("index").as_u32(), Some(7));
        assert_eq!(global(&j, "n").get("index").as_u32(), Some(0));
        assert_eq!(global(&j, "flag").get("index").as_u32(), Some(3));
    }

    #[test]
    fn the_schema_the_total_and_the_limit() {
        let many = "variables
{
	global:
		0: n
}

rule(\"m\")
{
	event
	{
		Ongoing - Global;
	}

	actions
	{
		Small Message(All Players(All Teams), 1);
		Small Message(All Players(All Teams), 2);
		Small Message(All Players(All Teams), 3);
	}
}
";
        let all = parse(&run(many, opts(true))).unwrap();
        assert_eq!(all.get("schema").as_u32(), Some(2));
        // No cap cut the run: `clipped` is there, and says so.
        let k = all.get("clipped");
        assert_eq!(k.get("clipped").as_bool(), Some(false));
        assert_eq!(k.get("ticks").as_u32(), Some(0));
        assert!(k.get("cap").is_null() && k.get("first_tick").is_null());
        assert_eq!(k.get("ticks_run").as_u32(), Some(63));
        assert_eq!(k.get("ticks_requested").as_u32(), Some(63));
        assert!(all.at(&["work", "actions_per_tick"]).as_f64().is_some());
        assert_eq!(all.at(&["work", "ticks_run"]).as_u32(), Some(63));
        for cap in [
            "sched.action-cap",
            "sched.tick-budget",
            "sim.call-depth",
            "sim.array-len",
            "sim.effects",
        ] {
            assert_eq!(k.at(&["by_cap", cap]).as_u32(), Some(0), "{cap}");
        }
        assert_eq!(all.get("effects_total").as_u32(), Some(3));
        assert_eq!(all.get("effects").as_arr().len(), 3);
        let cut = parse(&run(
            many,
            Opts {
                limit: Some(2),
                ..opts(true)
            },
        ))
        .unwrap();
        assert_eq!(cut.get("effects_total").as_u32(), Some(3));
        assert_eq!(cut.get("effects").as_arr().len(), 2);
        assert_eq!(cut.at(&["config", "bots"]).as_bool(), Some(false));
        assert!(cut.at(&["config", "seed"]).as_str().is_some());
    }

    const SPIN: &str = "variables { global: 0: n }
rule(\"spin\") { event { Ongoing - Global; } actions { While(True); Global.n += 1; End; } }
";

    #[test]
    fn a_run_a_cap_cut_short_says_which_cap_and_where() {
        let j = parse(&run(SPIN, opts(true))).unwrap();
        assert_eq!(j.get("stop").get("reason").as_str(), Some("action_limit"));
        let k = j.get("clipped");
        assert_eq!(k.get("clipped").as_bool(), Some(true));
        assert_eq!(k.get("ticks").as_u32(), Some(1));
        assert_eq!(k.get("cap").as_str(), Some("sched.action-cap"));
        assert_eq!(k.get("limit").as_u32(), Some(50_000));
        assert_eq!(k.get("first_tick").as_u32(), Some(0));
        assert_eq!(k.get("ticks_run").as_u32(), Some(1));
        assert_eq!(k.get("ticks_requested").as_u32(), Some(63));
        assert_eq!(k.at(&["by_cap", "sched.action-cap"]).as_u32(), Some(1));
        assert_eq!(k.at(&["by_cap", "sched.tick-budget"]).as_u32(), Some(0));
        // A clipped run has no per-tick rate; the totals stay.
        assert!(j.at(&["work", "actions_per_tick"]).is_null());
        assert!(j.at(&["work", "values_per_tick"]).is_null());
        assert_eq!(j.at(&["work", "ticks_run"]).as_u32(), Some(1));
        assert_eq!(j.at(&["work", "actions"]).as_u32(), Some(50_001));
        let text = run(SPIN, opts(false));
        assert!(
            text.contains("no per-tick rate: clipped, 1 of 63 ticks ran"),
            "{text}"
        );
        assert!(
            text.contains(
                "WARNING: clipped: stopped at tick 0 (0.000 s) of 63 by sched.action-cap"
            ),
            "{text}"
        );
    }

    #[test]
    fn the_text_header_names_a_given_world() {
        let o = Opts {
            scenario: by_name("duel"),
            ..opts(false)
        };
        assert!(run(MIXED, o).contains("with 2 players in the duel world;"));
        assert!(run(MIXED, opts(false)).contains("with 4 players;"));
    }
}
