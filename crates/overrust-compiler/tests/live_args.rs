//! Arguments the game keeps evaluating stay live (C1): every argument of
//! every action OverRust keeps live, one at a time, given a call to a pure
//! helper (a `match` on a parameter bound to a global, written as
//! `return match ..;`) must read the global in place, with no action before
//! the action; given a helper that needs statements, it must warn W0114
//! exactly where the game re-evaluates the argument: under the action's
//! default re-evaluation option, not under `None` (or `false`), and not in
//! `evaluate_once(..)`.
//!
//! The arguments re-evaluated under each default option are written out
//! here by hand from the game's option names, apart from the compiler's
//! own table (`lower/live.rs`), so the two check each other. An action
//! without an option (other than `wait_until`) is not known to go on
//! evaluating anything, so it never warns: `NO_OPTION` lists them.

use overrust_catalog::{BaseTy, Func, catalog};
use overrust_compiler::{Options, compile_str};

/// Actions with a re-evaluation option: the arguments its default
/// re-evaluates.
const DEFAULTS: &[(&str, &[&str])] = &[
    (
        "create_hud_text",
        &["visible_to", "header", "subheader", "text"],
    ),
    (
        "create_in_world_text",
        &["visible_to", "header", "position", "scale"],
    ),
    (
        "create_progress_bar_hud_text",
        &[
            "visible_to",
            "value",
            "text",
            "sort_order",
            "progress_bar_color",
            "text_color",
        ],
    ),
    (
        "create_progress_bar_in_world_text",
        &[
            "visible_to",
            "value",
            "text",
            "progress_bar_color",
            "text_color",
        ],
    ),
    ("set_objective_description", &["visible_to", "header"]),
    ("create_icon", &["visible_to", "position"]),
    ("create_effect", &["visible_to", "position", "radius"]),
    (
        "create_beam_effect",
        &["visible_to", "start_position", "end_position"],
    ),
    (
        "create_projectile_effect",
        &["visible_to", "position", "direction", "oversize"],
    ),
    ("chase_global_var_at_rate", &["destination", "rate"]),
    ("chase_player_var_at_rate", &["destination", "rate"]),
    ("chase_global_var_over_time", &["destination", "duration"]),
    ("chase_player_var_over_time", &["destination", "duration"]),
    ("start_facing", &["direction", "turn_rate"]),
    ("start_accelerating", &["direction", "rate", "max_speed"]),
    ("start_throttle_in_direction", &["direction", "magnitude"]),
    (
        "start_damage_modification",
        &["receivers", "damagers", "damage_percent"],
    ),
    (
        "start_healing_modification",
        &["receivers", "healers", "healing_percent"],
    ),
    ("start_assist", &["assisters", "targets"]),
    ("add_health_pool_to_player", &["max_health"]),
    // Its option defaults to `False`.
    ("start_forcing_player_position", &[]),
    ("start_scaling_player", &["scale"]),
    ("start_scaling_barriers", &["scale"]),
    ("start_modifying_hero_voice_lines", &["pitch_scalar"]),
    ("wait_until", &["continue_condition"]),
];

/// Every action whose arguments OverRust keeps live.
fn live_actions() -> Vec<&'static Func> {
    let c = catalog();
    (0..c.actions.len())
        .map(|i| &c.actions[i])
        .filter(|f| f.reevaluates() || f.ident == "wait_until")
        .collect()
}

/// Two different values of a parameter type, and the OverRust type.
fn values(t: BaseTy) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match t {
        BaseTy::Number | BaseTy::Any => ("1", "2", "Number"),
        BaseTy::Bool => ("true", "false", "Bool"),
        BaseTy::Vector => ("vector(1, 0, 0)", "vector(0, 1, 0)", "Vector"),
        BaseTy::Player => ("host_player()", "null", "Player"),
        BaseTy::Players => (
            "all_players()",
            "all_living_players(Team::Team1)",
            "Array<Player>",
        ),
        BaseTy::String => ("\"a\"", "\"b\"", "String"),
        BaseTy::Color => ("Color::Red", "Color::Blue", "Color"),
        BaseTy::Team => ("Team::Team1", "Team::Team2", "Team"),
        BaseTy::Hero => ("Hero::Ana", "Hero::Mercy", "Hero"),
        BaseTy::Button => ("Button::Interact", "Button::Jump", "Button"),
        _ => return None,
    })
}

/// The argument for a `Var` parameter, by the action's scope.
fn var_arg(f: &Func) -> &'static str {
    if f.ident.contains("player_var") {
        "pv"
    } else {
        "y"
    }
}

/// A program calling action `f` with `arg` for parameter `slot` (and
/// `extra` arguments, written `name: value`).
fn program(f: &Func, slot: usize, arg: &str, extra: &str) -> String {
    let (a, b, ty) = values(f.params[slot].ty.base).expect("a value type");
    let mut args: Vec<String> = f
        .params
        .iter()
        .filter(|p| p.ty.base == BaseTy::Var)
        .map(|p| format!("{}: {}", p.name, var_arg(f)))
        .collect();
    args.push(format!("{}: {arg}", f.params[slot].name));
    if !extra.is_empty() {
        args.push(extra.to_string());
    }
    format!(
        "enum Owner {{ A, B }}\n\
         global owner: Owner;\n\
         global y: Number;\n\
         player pv: Number;\n\
         fn pure(o: Owner) -> {ty} {{\n    return match o {{ Owner::A => {a}, Owner::B => {b} }};\n}}\n\
         fn slow(o: Owner) -> {ty} {{\n    let mut c = 0;\n    c += 1;\n    if o == Owner::A && c == 1 {{ return {a}; }}\n    {b}\n}}\n\
         rule \"r\" on each_player() {{\n    {}({});\n}}\n",
        f.ident,
        args.join(", ")
    )
}

struct Out {
    text: Option<String>,
    errors: Vec<String>,
    frozen: Vec<String>,
}

fn compile(src: &str) -> Out {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let mut errors = Vec::new();
    let mut frozen = Vec::new();
    for d in &c.diags.list {
        if d.code == "W0114" {
            frozen.push(d.message.clone());
        } else if d.code.starts_with('E') {
            errors.push(format!("{}: {}", d.code, d.message));
        }
    }
    Out {
        text: c.output,
        errors,
        frozen,
    }
}

/// The value parameters of `f`: not a variable name, a bare enum or the
/// re-evaluation option.
fn value_slots(f: &Func) -> Vec<usize> {
    (0..f.params.len())
        .filter(|&i| {
            let p = &f.params[i];
            p.name != "reevaluation" && values(p.ty.base).is_some()
        })
        .collect()
}

fn reevaluated_by_default(f: &Func, name: &str) -> bool {
    match DEFAULTS.iter().find(|d| d.0 == f.ident) {
        Some((_, ps)) => ps.contains(&name),
        None => false,
    }
}

/// The actions OverRust keeps live that have no re-evaluation option:
/// neither the catalog nor the simulator says they go on evaluating an
/// argument (a projectile is fired once), so W0114 is not given for them.
const NO_OPTION: &[&str] = &[
    "create_projectile",
    "create_homing_projectile",
    "start_damage_over_time",
    "start_heal_over_time",
    "start_forcing_throttle",
    "start_transforming_throttle",
    "start_camera",
    "start_holding_button",
    "start_forcing_dummy_bot_name",
    "start_forcing_player_to_be_hero",
    "start_forcing_spawn_room",
    "start_forcing_player_outlines",
    "start_game_mode",
];

#[test]
fn every_action_without_an_option_is_listed() {
    let mut found: Vec<&str> = live_actions()
        .into_iter()
        .filter(|f| !DEFAULTS.iter().any(|d| d.0 == f.ident))
        .map(|f| f.ident)
        .collect();
    found.sort_unstable();
    let mut want = NO_OPTION.to_vec();
    want.sort_unstable();
    assert_eq!(found, want);
}

#[test]
fn every_action_with_an_option_has_its_defaults_written_here() {
    for f in live_actions() {
        if f.params.iter().any(|p| p.name == "reevaluation") || f.ident == "wait_until" {
            assert!(
                DEFAULTS.iter().any(|d| d.0 == f.ident),
                "`{}` has a re-evaluation option: list what its default re-evaluates",
                f.ident
            );
        }
    }
    for (a, ps) in DEFAULTS {
        let f = &catalog().actions[usize::from(catalog().must_action(a).0)];
        for p in *ps {
            assert!(
                f.params.iter().any(|q| q.name == *p),
                "`{a}` has no parameter `{p}`"
            );
        }
    }
}

#[test]
fn a_pure_helper_stays_live_in_every_argument() {
    let mut checked = 0;
    let mut bad = Vec::new();
    for f in live_actions() {
        for slot in value_slots(f) {
            let src = program(f, slot, "pure(owner)", "");
            let o = compile(&src);
            let p = f.params[slot].name;
            let Some(text) = o.text else {
                bad.push(format!("{} {p}: {:?}", f.ident, o.errors));
                continue;
            };
            checked += 1;
            let actions: Vec<&str> = text
                .lines()
                .skip_while(|l| l.trim() != "actions")
                .skip(2)
                .take_while(|l| l.trim() != "}")
                .collect();
            if actions.len() != 1 || !actions[0].contains("Global.owner") || !o.frozen.is_empty() {
                bad.push(format!("{} {p}: {actions:?} {:?}", f.ident, o.frozen));
            }
        }
    }
    assert!(bad.is_empty(), "not live:\n{}", bad.join("\n"));
    assert!(checked >= 147, "only {checked} arguments checked");
}

#[test]
fn a_helper_with_statements_warns_where_the_game_reevaluates() {
    let mut checked = 0;
    let mut bad = Vec::new();
    for f in live_actions() {
        for slot in value_slots(f) {
            let p = f.params[slot].name;
            let o = compile(&program(f, slot, "slow(owner)", ""));
            if o.text.is_none() {
                bad.push(format!("{} {p}: {:?}", f.ident, o.errors));
                continue;
            }
            checked += 1;
            let want = reevaluated_by_default(f, p);
            let named = format!("the `{p}` argument of `{}`", f.ident);
            let got = o.frozen.iter().any(|m| m.contains(&named));
            if want != got || o.frozen.len() > usize::from(want) {
                bad.push(format!(
                    "{} {p}: want a warning {want}, got {:?}",
                    f.ident, o.frozen
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(checked >= 147, "only {checked} arguments checked");
}

#[test]
fn no_warning_where_the_author_opted_out() {
    let mut checked = 0;
    let mut bad = Vec::new();
    for f in live_actions() {
        // The option that re-evaluates nothing, where there is one.
        let off = f
            .params
            .iter()
            .find(|p| p.name == "reevaluation")
            .and_then(|p| match p.ty.base {
                BaseTy::Literal(e) => {
                    let en = catalog().enum_(e);
                    en.variants
                        .iter()
                        .find(|v| v.wname == "None")
                        .map(|v| format!("reevaluation: {}::{}", en.name, v.ident))
                }
                BaseTy::Bool => Some("reevaluation: false".to_string()),
                _ => None,
            });
        for slot in value_slots(f) {
            let p = f.params[slot].name;
            let once = compile(&program(f, slot, "evaluate_once(slow(owner))", ""));
            let mut cases = vec![("evaluate_once", once)];
            if let Some(off) = &off {
                cases.push(("option off", compile(&program(f, slot, "slow(owner)", off))));
            }
            for (what, o) in cases {
                checked += 1;
                if o.text.is_none() || !o.frozen.is_empty() {
                    bad.push(format!(
                        "{} {p} ({what}): {:?} {:?}",
                        f.ident, o.errors, o.frozen
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(checked > 200, "only {checked} cases checked");
}

#[test]
fn allow_silences_it_on_the_rule_and_the_function() {
    let body = "global s: Number;\n\
        fn slow(n: Number) -> Number {\n    let mut c = n;\n    c += 1;\n    c\n}\n";
    let warned = compile(&format!(
        "{body}rule \"r\" {{\n    create_hud_text(all_players(), format!(\"{{}}\", slow(s)));\n}}\n"
    ));
    assert_eq!(warned.frozen.len(), 1, "{:?}", warned.frozen);
    let on_rule = compile(&format!(
        "{body}#[allow(W0114)]\nrule \"r\" {{\n    create_hud_text(all_players(), format!(\"{{}}\", slow(s)));\n}}\n"
    ));
    assert!(on_rule.frozen.is_empty() && on_rule.errors.is_empty());
    let on_fn = compile(&format!(
        "{body}#[allow(W0114)]\nfn show() {{\n    create_hud_text(all_players(), format!(\"{{}}\", slow(s)));\n}}\n\
         rule \"r\" {{\n    show();\n}}\n"
    ));
    assert!(
        on_fn.frozen.is_empty() && on_fn.errors.is_empty(),
        "{:?}",
        on_fn.frozen
    );
}

/// The three cases found in qualification: C1's two repros and the
/// subroutine of Session 2's C9 set.
#[test]
fn the_qualification_repros() {
    let decls = "enum Owner { None, Team1, Team2 }\nglobal owner: Owner;\nglobal n: Number;\n";
    let match_param = compile(&format!(
        "{decls}fn owner_name(o: Owner) -> String {{\n    return match o {{ Owner::Team1 => \"Team 1\", Owner::Team2 => \"Team 2\", Owner::None => \"Nobody\" }};\n}}\n\
         rule \"make\" {{\n    create_in_world_text(all_players(), owner_name(owner), vector(0, 0, 0), 1.0, Clipping::DoNotClip, InWorldTextReevaluation::VisibleToPositionAndString);\n}}\n"
    ));
    let text = match_param.text.unwrap();
    assert!(
        text.contains("Create In-World Text(All Players(All Teams), (Global.owner == 1) ?"),
        "{text}"
    );
    assert!(!text.contains("Global.o ="), "{text}");
    assert!(match_param.frozen.is_empty());

    let early = compile(&format!(
        "{decls}fn name(o: Number) -> String {{\n    if o == 1 {{ return \"Team 1\"; }}\n    return \"Other\";\n}}\n\
         rule \"make\" {{\n    create_in_world_text(all_players(), name(n), vector(0, 0, 0), 1.0, Clipping::DoNotClip, InWorldTextReevaluation::VisibleToPositionAndString);\n}}\n"
    ));
    let text = early.text.unwrap();
    assert!(
        text.contains("(Global.n == 1) ? Custom String(\"Team 1\") : Custom String(\"Other\")"),
        "{text}"
    );
    assert!(!text.contains("_ret") && !text.contains("While"), "{text}");
    assert!(early.frozen.is_empty());

    let sub = compile(
        "player kills: Number;\n#[subroutine]\nfn rank(k: Number) -> String {\n    if k > 10 { return \"Veteran\"; }\n    return \"Rookie\";\n}\n\
         rule \"hud\" on each_player() {\n    create_hud_text(event_player(), rank(kills), null, null, HudLocation::Left, 0, Color::White, Color::White, Color::White, HudReevaluation::VisibleToAndString, SpectatorVisibility::DefaultVisibility);\n}\n",
    );
    assert_eq!(sub.frozen.len(), 1, "{:?}", sub.frozen);
    assert!(sub.frozen[0].contains("the `header` argument of `create_hud_text`"));
}

/// Struct values in a live argument: a struct `if` / `else` whose
/// branches are values stays an `If-Then-Else` per field, and an option or
/// enum scrutinee is read where it is.
#[test]
fn struct_and_option_matches_stay_live() {
    let o = compile(
        "struct P { a: Number, b: Number }\nenum K { A, B(Number) }\n\
         global k: Number;\nglobal e: K;\nglobal who: Option<Player>;\n\
         fn pm(k: Number) -> P {\n    if k == 0 { P { a: 1, b: 2 } } else { P { a: k, b: 3 } }\n}\n\
         fn kv(e: K) -> Number {\n    match e { K::A => 0, K::B(n) => n }\n}\n\
         fn named(o: Option<Player>) -> Number {\n    if let Some(p) = o { health(p) } else { 0 }\n}\n\
         fn total(k: Number) -> Number {\n    let q = pm(k);\n    q.a * q.b\n}\n\
         rule \"r\" {\n    create_effect(all_players(), Effect::Ring, Color::White, vector(total(k), kv(e), named(who)), 6, EffectReevaluation::VisibleToPositionAndRadius);\n}\n",
    );
    assert!(
        o.frozen.is_empty() && o.errors.is_empty(),
        "{:?} {:?}",
        o.errors,
        o.frozen
    );
    let text = o.text.unwrap();
    let actions: Vec<&str> = text
        .lines()
        .skip_while(|l| l.trim() != "actions")
        .skip(2)
        .take_while(|l| l.trim() != "}")
        .collect();
    assert_eq!(actions.len(), 1, "{text}");
    assert!(
        actions[0].contains("((Global.k == 0) ? 1 : Global.k) * ((Global.k == 0) ? 2 : 3)"),
        "{text}"
    );
    assert!(actions[0].contains("Global.e_s0"), "{text}");
    assert!(
        actions[0].contains("(Global.who != Null) ? Health(Global.who) : 0"),
        "{text}"
    );
}

/// A `match` or an `if let` does not produce a struct value in this
/// release: a helper ending with one is refused in a live argument too
/// (E0335), not lowered to a value.
#[test]
fn a_struct_match_tail_is_refused_in_a_live_argument() {
    for tail in [
        "return match k { 0 => P { a: 1, b: 2 }, _ => P { a: k, b: 3 } };",
        "if let Some(_x) = who { P { a: 1, b: 2 } } else { P { a: k, b: 3 } }",
    ] {
        let o = compile(&format!(
            "struct P {{ a: Number, b: Number }}\nglobal k: Number;\nglobal who: Option<Player>;\n\
             fn pm(k: Number) -> P {{\n    {tail}\n}}\n\
             rule \"r\" {{\n    create_effect(all_players(), Effect::Ring, Color::White, vector(pm(k).a, 0, 0), 6, EffectReevaluation::VisibleToPositionAndRadius);\n}}\n"
        ));
        assert!(
            o.errors.len() == 1 && o.errors[0].contains("E0335"),
            "{tail}: {:?}",
            o.errors
        );
    }
}

/// A helper ending with an `if let` is accepted in an argument the game
/// keeps evaluating (inlined as one expression), but elsewhere it is still
/// refused as in 1.0.0-rc.5: its body does not end with a value (E0462).
#[test]
fn an_if_let_tail_is_still_refused_outside_a_live_argument() {
    let src = |use_it: &str| {
        format!(
            "global who: Option<Player> = None;\nglobal a1: Number = 0;\n\
             fn present(o: Option<Player>) -> Number {{\n    if let Some(_p) = o {{ 7 }} else {{ 3 }}\n}}\n\
             rule \"r\" {{\n    {use_it}\n}}\n"
        )
    };
    let plain = compile(&src("a1 = present(who);"));
    assert!(
        plain.errors.iter().any(|e| e.starts_with("E0462")),
        "{:?}",
        plain.errors
    );
    let live = compile(&src(
        "chase_global_var_at_rate(a1, present(who), 100000, ChaseRateReevaluation::DestinationAndRate);",
    ));
    assert!(live.errors.is_empty(), "{:?}", live.errors);
    assert!(live.text.unwrap().contains("(Global.who != Null) ? 7 : 3"));
}

/// A `match` tail after an early return stays live: the return becomes
/// the outer `If-Then-Else` and the `match` its else value, with no W0114
/// (Session 2's rc.6 mutant M12 removed that arm and went unnoticed).
#[test]
fn a_match_tail_after_an_early_return_stays_live() {
    let o = compile(
        "global v: Number;\n\
         fn shown(v: Number) -> Number {\n    if v > 5 { return 0; }\n    match v { 1 => 5, _ => 7 }\n}\n\
         rule \"r\" {\n    create_hud_text(all_players(), shown(v));\n}\n",
    );
    assert!(
        o.frozen.is_empty() && o.errors.is_empty(),
        "{:?} {:?}",
        o.errors,
        o.frozen
    );
    let text = o.text.unwrap();
    let actions = actions_of(&text);
    assert_eq!(actions.len(), 1, "{text}");
    assert!(
        actions[0].contains("(Global.v > 5) ? 0 : ((Global.v == 1) ? 5 : 7)"),
        "{text}"
    );
}

/// A scrutinee that is not a plain variable is read again in each arm's
/// test in a live argument; a random one is drawn once, and W0114 says so.
#[test]
fn a_computed_scrutinee_is_read_in_place_and_a_random_one_warns() {
    let o = compile(
        "global k: Number;\nglobal s: Number;\n\
         rule \"r\" {\n    create_hud_text(all_players(), match k + s { 1 => \"one\", _ => \"other\" });\n}\n",
    );
    let text = o.text.unwrap();
    assert!(text.contains("((Global.k + Global.s) == 1) ?"), "{text}");
    assert!(!text.contains("_match"), "{text}");
    assert!(o.frozen.is_empty());
    let r = compile(
        "rule \"r\" {\n    create_hud_text(all_players(), match random_integer(0, 3) { 1 => \"one\", _ => \"other\" });\n}\n",
    );
    assert!(r.text.unwrap().contains("_match"));
    assert_eq!(r.frozen.len(), 1, "{:?}", r.frozen);
}

/// The actions of a compiled program's rules (the lines between
/// `actions {` and `}`).
fn actions_of(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut lines = text.lines();
    while let Some(l) = lines.next() {
        if l.trim() == "actions" {
            lines.next();
            out.extend(lines.by_ref().take_while(|l| l.trim() != "}"));
        }
    }
    out
}

/// A helper with `?` keeps the lowering it has elsewhere (W0114), instead
/// of refusing the program (ADV-2 of the C1 review).
#[test]
fn a_helper_with_try_compiles_and_warns() {
    let o = compile(
        "global who: Option<Player>;\n\
         fn tgt(o: Option<Player>) -> Option<Player> {\n    let p = o?;\n    Some(closest_player_to(position_of(p), Team::AllTeams))\n}\n\
         fn hpof(o: Option<Player>) -> Option<Player> {\n    let p = o?;\n    if health(p) > 100 { return Some(p); }\n    None\n}\n\
         rule \"r\" {\n    create_hud_text(all_players(), format!(\"{}\", tgt(who).is_some()));\n    \
         create_in_world_text(all_players(), \"x\", position_of(hpof(who).unwrap_or(host_player())), 1.0, Clipping::DoNotClip, InWorldTextReevaluation::VisibleToPositionAndString);\n}\n",
    );
    assert!(o.errors.is_empty(), "{:?}", o.errors);
    assert_eq!(o.frozen.len(), 2, "{:?}", o.frozen);
}

/// A `let` read after a later `let` whose call writes what it read is not
/// substituted (it would read the written value): the helper runs as
/// statements, and W0114 says so (ADV-1). tests/behaviour/live_order.ovr
/// checks the values.
#[test]
fn a_let_before_a_side_effect_is_not_substituted() {
    let o = compile(
        "global g: Number;\nfn bump() -> Number {\n    g += 1;\n    g\n}\n\
         fn lets() -> Number {\n    let a = g;\n    let b = bump();\n    a * 100 + b\n}\n\
         rule \"r\" {\n    create_hud_text(all_players(), format!(\"{}\", lets()));\n}\n",
    );
    let text = o.text.unwrap();
    let actions = actions_of(&text);
    assert!(actions.len() > 1, "{text}");
    assert!(
        !actions.last().unwrap().contains("Global.g * 100"),
        "{text}"
    );
    assert_eq!(o.frozen.len(), 1, "{:?}", o.frozen);
}

/// Substitution is bounded: a value that is not a plain read and is read
/// more than once is computed once (W0114), so the inlined expression
/// stays about as large as the helper (ADV-4).
#[test]
fn substitution_does_not_multiply_the_expression() {
    let chain = |n: usize| {
        let names: Vec<String> = (0..n).map(|i| format!("v{i}")).collect();
        let mut body = String::from("    let v0 = x * x + 1;\n");
        for i in 1..n {
            body.push_str(&format!(
                "    let {} = {} * {} + 1;\n",
                names[i],
                names[i - 1],
                names[i - 1]
            ));
        }
        body.push_str(&format!("    {} * {}\n", names[n - 1], names[n - 1]));
        format!(
            "global g: Number;\nfn chain(x: Number) -> Number {{\n{body}}}\n\
             rule \"r\" {{\n    create_hud_text(all_players(), format!(\"{{}}\", chain(g)));\n}}\n"
        )
    };
    for n in [8, 13] {
        let o = compile(&chain(n));
        assert!(o.errors.is_empty(), "{n}: {:?}", o.errors);
        let text = o.text.unwrap();
        let hud = actions_of(&text)
            .into_iter()
            .find(|l| l.contains("Create HUD Text"))
            .unwrap();
        assert!(hud.len() < 250, "{n}: {hud}");
        assert_eq!(o.frozen.len(), 1);
    }
    let o = compile(
        "global g: Number;\nfn clampish(x: Number) -> Number {\n    if x > 100 { return 100; }\n    if x < 0 { return 0; }\n    x\n}\n\
         rule \"r\" {\n    create_hud_text(all_players(), format!(\"{}\", clampish(clampish(clampish(clampish(clampish(clampish(g + 1))))))));\n}\n",
    );
    let text = o.text.unwrap();
    assert!(text.len() < 1500, "{text}");
    assert_eq!(o.frozen.len(), 1);
    // A plain argument read many times is still substituted.
    let o = compile(
        "global g: Number;\nfn clampish(x: Number) -> Number {\n    if x > 100 { return 100; }\n    if x < 0 { return 0; }\n    x\n}\n\
         rule \"r\" {\n    create_hud_text(all_players(), format!(\"{}\", clampish(g)));\n}\n",
    );
    assert!(o.frozen.is_empty());
    assert_eq!(actions_of(&o.text.unwrap()).len(), 1);
}

/// A variable the program declares is read live whatever wrote it before
/// the action: no W0114 (ADV-6).
#[test]
fn a_declared_variable_written_first_is_not_frozen() {
    let o = compile(
        "global counter: Number;\nfn bump() -> Number {\n    counter += 1;\n    counter\n}\n\
         fn twice(x: Number) -> Number {\n    x + x\n}\n\
         rule \"r\" {\n    create_hud_text(all_players(), format!(\"{}\", twice(bump())));\n    \
         create_hud_text(all_players(), format!(\"{}\", match bump() { 1 => 10, _ => 30 }));\n}\n",
    );
    assert!(o.frozen.is_empty(), "{:?}", o.frozen);
    assert!(o.text.unwrap().contains("Global.counter + Global.counter"));
}

/// A computed argument of a helper in a loop (an element indexed by the
/// loop's variable) that the helper reads twice is taken for each pass,
/// as before C1, not read after the loop has moved on (W0114 says it does
/// not update).
#[test]
fn a_loop_element_read_twice_is_taken_per_pass() {
    let o = compile(
        "global arr: Array<Number>;\n\
         fn lab(x: Number) -> String {\n    if x > 3 { return \"big\"; }\n    return format!(\"{}\", x);\n}\n\
         rule \"r\" {\n    for i in 0..3 {\n        create_hud_text(all_players(), lab(arr[i]));\n    }\n}\n",
    );
    let text = o.text.unwrap();
    let hud = actions_of(&text)
        .into_iter()
        .find(|l| l.contains("Create HUD Text"))
        .unwrap();
    assert!(!hud.contains("Global.arr["), "{text}");
    assert_eq!(o.frozen.len(), 1, "{:?}", o.frozen);
}

/// An action with no re-evaluation option (a projectile is fired once) is
/// not said to freeze its arguments (ADV-5).
#[test]
fn no_warning_for_an_action_without_an_option() {
    let o = compile(
        "global s: Number;\nfn slow(n: Number) -> Number {\n    let mut c = n;\n    c += 1;\n    c\n}\n\
         rule \"r\" {\n    start_heal_over_time(host_player(), host_player(), slow(s), 10);\n    \
         start_forcing_spawn_room(Team::Team1, slow(s));\n}\n",
    );
    assert!(o.errors.is_empty(), "{:?}", o.errors);
    assert!(o.frozen.is_empty(), "{:?}", o.frozen);
}

/// A random field of a struct parameter read twice is drawn once in every
/// argument, not only in those the game keeps evaluating: `p.a - p.a` is
/// one draw read twice, not two `Random Real`s.
#[test]
fn a_random_struct_field_read_twice_is_drawn_once_everywhere() {
    let o = compile(
        "struct P { a: Number, b: Number }\nglobal r: Number = 0;\n\
         fn diff(p: P) -> Number { p.a - p.a }\n\
         rule \"r\" {\n    r = diff(P { a: random_real(0, 1), b: 0 });\n}\n",
    );
    assert!(o.errors.is_empty(), "{:?}", o.errors);
    let text = o.text.unwrap();
    assert_eq!(text.matches("Random Real").count(), 1, "{text}");
}
