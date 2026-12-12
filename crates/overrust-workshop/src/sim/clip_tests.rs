//! A run cut short by a cap says which cap and where (`clip.rs`), and a
//! run that no cap cut says nothing.

use super::clip::{Cap, Clip, Clipped};
use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

fn run_cfg(src: &str, cfg: &Config) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, cfg)
}

const VARS: &str = "variables { global: 0: a 1: b 2: c player: 0: p }\nsubroutines { 0: sub }\n";

fn cfg() -> Config {
    Config {
        ticks: 50,
        ..Config::from_start()
    }
}

/// The clip, and that it names the tick the run stopped in.
fn clip_of(o: &Outcome) -> Clip {
    let c = o.clip.expect("the run was clipped");
    let tick = match o.stop.expect("the run stopped") {
        Stop::ActionLimit { tick }
        | Stop::WorkLimit { tick }
        | Stop::CallDepth { tick }
        | Stop::ResourceLimit { tick }
        | Stop::Halted { tick } => tick,
    };
    assert_eq!(c.tick, tick);
    assert_eq!(c.ticks_run(), tick + 1);
    c
}

#[test]
fn the_action_cap_is_reported() {
    let o = run_cfg(
        &format!(
            "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ While(True); Global.a += 1; End; }} }}"
        ),
        &cfg(),
    );
    let c = clip_of(&o);
    assert_eq!(c.cap, Cap::ActionCap);
    assert_eq!(c.tick, 0);
    let k = Clipped::of(o.clip);
    assert_eq!(k.ticks(), 1);
    assert_eq!(k.first_tick, Some(0));
    assert_eq!(k.caps().collect::<Vec<_>>(), [(Cap::ActionCap, 1)]);
}

#[test]
fn the_work_budget_is_reported_when_it_comes_before_the_action_cap() {
    let src = format!(
        "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
            Global.a = Array(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);
            While(True);
                Global.b = Count Of(Filtered Array(Global.a, Current Array Element > 3));
            End;
        }} }}"
    );
    let o = run_cfg(&src, &cfg());
    assert_eq!(clip_of(&o).cap, Cap::TickBudget);
    // Without the budget, the same program meets the action cap.
    let capped = run_cfg(
        &src,
        &Config {
            tick_budget: None,
            ..cfg()
        },
    );
    assert_eq!(clip_of(&capped).cap, Cap::ActionCap);
}

#[test]
fn a_clipped_tick_after_the_first_is_reported_where_it_happened() {
    let o = run_cfg(
        &format!(
            "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
                Wait(0.1, Ignore Condition);
                While(True); Global.a += 1; End;
            }} }}"
        ),
        &cfg(),
    );
    let c = clip_of(&o);
    assert_eq!(c.cap, Cap::ActionCap);
    assert!(c.tick > 0, "{c:?}");
    assert_eq!(Clipped::of(o.clip).first_tick, Some(c.tick));
}

#[test]
fn the_call_depth_is_reported() {
    let o = run_cfg(
        &format!(
            "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Call Subroutine(sub); }} }}
            rule(\"sub\") {{ event {{ Subroutine; sub; }} actions {{ Call Subroutine(sub); }} }}"
        ),
        &cfg(),
    );
    assert_eq!(clip_of(&o).cap, Cap::CallDepth);
}

#[test]
fn the_array_bound_is_reported() {
    let o = run_cfg(
        &format!(
            "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
                Modify Global Variable At Index(a, 70000, Add, 1);
            }} }}"
        ),
        &cfg(),
    );
    assert_eq!(clip_of(&o).cap, Cap::ArrayLen);
    assert!(matches!(o.stop, Some(Stop::ResourceLimit { .. })));
}

#[test]
fn the_effect_bound_is_reported() {
    // With neither the action cap nor the budget in the way, a loop that
    // acts on the game reaches the bound on effects.
    let o = run_cfg(
        &format!(
            "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
                While(True); Small Message(All Players(All Teams), 1); End;
            }} }}"
        ),
        &Config {
            max_actions_per_tick: u64::MAX,
            tick_budget: None,
            ..cfg()
        },
    );
    assert_eq!(clip_of(&o).cap, Cap::Effects);
}

#[test]
fn a_run_no_cap_cut_reports_nothing() {
    let o = run_cfg(
        &format!(
            "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
                Global.a += 1; Wait(0.016, Ignore Condition); Loop;
            }} }}"
        ),
        &cfg(),
    );
    assert!(o.stop.is_none());
    assert!(o.clip.is_none());
    let k = Clipped::of(o.clip);
    assert_eq!((k.ticks(), k.first_tick, k.is_clipped()), (0, None, false));
    assert_eq!(k.caps().count(), 0);
}

#[test]
fn clipping_is_reporting_only() {
    // The stop, the cost and the effects are what they were: a run
    // reports the same with and without a reader of `clip`.
    let src = format!(
        "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ While(True); Global.a += 1; End; }} }}"
    );
    let o = run_cfg(&src, &cfg());
    assert_eq!(o.stop, Some(Stop::ActionLimit { tick: 0 }));
    assert_eq!(o.cost.actions, 50_001);
}

#[test]
fn a_comparison_names_the_worlds_where_a_side_was_clipped() {
    let spin = format!(
        "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ While(True); Global.a += 1; End; }} }}"
    );
    let calm = format!(
        "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Global.a += 1; Wait(0.016, Ignore Condition); Loop; }} }}"
    );
    let mut d = Diagnostics::new();
    let (s, c) = (
        parse_workshop(&spin, 0, &mut d),
        parse_workshop(&calm, 0, &mut d),
    );
    let world = scenario::by_name("duel").expect("the duel world");
    let both = compare::compare_relying(&s, &s, &[world], 10);
    assert_eq!(both.difference, None);
    assert_eq!(both.clips.len(), 1);
    assert_eq!(both.clips[0].world, "duel");
    assert!(both.clips[0].clips.iter().all(Option::is_some));
    // The action cap in the same tick on both sides cuts the comparison.
    assert_eq!(both.clips[0].cut, Some(0));
    let none = compare::compare_relying(&c, &c, &[world], 10);
    assert!(none.clips.is_empty());
}
