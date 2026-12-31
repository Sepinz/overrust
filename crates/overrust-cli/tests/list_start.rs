//! A test's build keeps the mode as compiled, where a list that no rule
//! tells from 0 has no start: the test starts it.

use std::process::Command;

/// OverPy input says of no variable that it is a list, so it gets no start,
/// and nor does the source `migrate` writes of it.
#[test]
fn overpy_input_and_its_migration_get_no_start() {
    let dir = std::env::temp_dir().join(format!("overrust-list-opy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (opy, ovr) = (dir.join("t.opy"), dir.join("t.ovr"));
    let src = "globalvar xs\nplayervar ys\nrule \"a\":\n    xs.append(5)\n\
               rule \"b\":\n    @Event eachPlayer\n    eventPlayer.ys.append(5)\n";
    std::fs::write(&opy, src).unwrap();
    let run = |args: &[&std::ffi::OsStr]| {
        let out = Command::new(env!("CARGO_BIN_EXE_overrust"))
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?} {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let migrate = [
        "migrate".as_ref(),
        opy.as_os_str(),
        "-o".as_ref(),
        ovr.as_os_str(),
    ];
    run(&migrate);
    for file in [&opy, &ovr] {
        let text = run(&["compile".as_ref(), file.as_os_str()]);
        assert_eq!(text.matches("Append To Array, 5").count(), 2, "{text}");
        assert!(!text.contains("Empty Array"), "{text}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_list_only_a_test_appends_to_starts_empty() {
    let dir = std::env::temp_dir().join(format!("overrust-list-start-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("t.ovr");
    let src = r#"
global unused: [Number];
global given: [Number];
global shown: [Number];
global out: Any;
player own: [Number];
player each: [Number];
rule "g" { given = [1, 2]; out = given[0]; wait(8); shown.push(1); }
rule "p" on each_player { out = own.len(); each.push(7); }
#[test] fn one_no_rule_uses() { unused.push(5); assert_eq(unused.len(), 1); }
#[test] fn one_a_rule_gives_a_value() { given.push(5); assert_eq(given.len(), 3); }
#[test] fn one_the_mode_starts() { shown.push(5); assert_eq(shown.len(), 1); }
#[test(players: 2)] fn a_late_players() {
    wait(1);
    create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(0, 0, 0), vector(0, 0, 1));
    wait(1);
    let late = players_in_slot(3, Team::Team2) as Player;
    assert_eq(late.each.len(), 1);
    assert_eq(late.each[0], 7);
}
#[test(players: 2)] fn a_players() {
    let p = players_in_slot(0, Team::Team1) as Player;
    p.own.push(5);
    assert_eq(p.own.len(), 1);
}
"#;
    std::fs::write(&file, src).unwrap();
    for goal in [&[][..], &["--goal", "size"], &["--no-opt"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_overrust"))
            .arg("test")
            .arg(&file)
            .args(goal)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{goal:?}\n{text}");
        assert!(text.contains("5 passed"), "{goal:?}\n{text}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
