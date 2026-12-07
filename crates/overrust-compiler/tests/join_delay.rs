//! When the starting players join, end to end: a program compiled from
//! source, simulated in the default world (`evidence/join-tick-2026-12-07`,
//! J and S).

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, JOIN_DELAY_TICKS, Outcome, TICK, Value, simulate};

fn run(src: &str, cfg: &Config) -> Outcome {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
    let mut d = Diagnostics::new();
    let p = parse_workshop(&out, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, cfg)
}

fn global(o: &Outcome, name: &str) -> Value {
    o.globals
        .iter()
        .find(|(g, _)| g == name)
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| panic!("no global {name}: {:?}", o.globals))
}

fn number(v: &Value) -> f64 {
    match v {
        Value::Num(n) => *n,
        v => panic!("not a number: {v:?}"),
    }
}

#[test]
fn a_program_waiting_for_its_players_sees_the_host_join_at_the_delay() {
    let src = "global early: Number = -1;\nglobal joined_at: Number = -1;\nglobal joined_n: Number = -1;\n\
        rule \"wait for players\" {\n\
            early = count_of(all_players());\n\
            wait_until(count_of(all_players()) > 0, 99);\n\
            joined_at = total_time_elapsed();\n\
            joined_n = count_of(all_players());\n\
        }\n";
    for scripted in [false, true] {
        let o = run(
            src,
            &Config {
                scripted,
                ..Config::default()
            },
        );
        assert_eq!(number(&global(&o, "early")), 0.0, "scripted {scripted}");
        let tick = (number(&global(&o, "joined_at")) / TICK).round();
        assert_eq!(tick, f64::from(JOIN_DELAY_TICKS), "scripted {scripted}");
        // The host first: the others join one tick apart, after it.
        assert_eq!(number(&global(&o, "joined_n")), 1.0, "scripted {scripted}");
    }
}

#[test]
fn a_first_pass_bot_in_the_hosts_slot_gives_way_when_the_host_joins() {
    let src = "global bot_exists: Bool = false;\nglobal other_exists: Bool = false;\n\
        global host_slot: Number = -1;\nglobal team_n: Number = -1;\n\
        rule \"fill\" {\n\
            create_dummy_bot(Hero::Ana, Team::Team1, 0, vector(0, 0, 0), vector(0, 0, 1));\n\
            let bot = last_created_entity();\n\
            create_dummy_bot(Hero::Ana, Team::Team1, 5, vector(0, 0, 0), vector(0, 0, 1));\n\
            let other = last_created_entity();\n\
            wait(2);\n\
            bot_exists = entity_exists(bot);\n\
            other_exists = entity_exists(other);\n\
            host_slot = slot_of(host_player());\n\
            team_n = count_of(all_players(Team::Team1));\n\
        }\n";
    for scripted in [false, true] {
        let o = run(
            src,
            &Config {
                scripted,
                bots: !scripted,
                ..Config::default()
            },
        );
        let got: Vec<String> = ["bot_exists", "other_exists", "host_slot", "team_n"]
            .iter()
            .map(|g| global(&o, g).to_string())
            .collect();
        // The host and slot 1's player, and the bot in slot 5.
        assert_eq!(got, ["False", "True", "0", "3"], "scripted {scripted}");
    }
}
