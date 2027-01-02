//! What docs/language.md says, one small program for each statement
//! (`data/language_claims.txt`).

use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

#[test]
fn the_language_page_holds() {
    let all = include_str!("data/language_claims.txt").replace('\r', "");
    let dir = std::env::temp_dir().join(format!("overrust-claims-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut wrong = Vec::new();
    let mut count = 0;
    for claim in all.split("\n//= ").skip(1) {
        let (head, program) = claim.split_once('\n').unwrap();
        let (expect, what) = head.split_once(" | ").unwrap();
        let file = dir.join("claim.ovr");
        std::fs::write(&file, program).unwrap();
        let command = if expect == "test" { "test" } else { "check" };
        let out = Command::new(EXE).arg(command).arg(&file).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        let gives = |code: &str| said.contains(&format!("[{code}]"));
        let holds = match expect.strip_prefix("no ") {
            _ if expect == "ok" || expect == "test" => out.status.success(),
            Some(code) => out.status.success() && !gives(code),
            None => gives(expect),
        };
        if !holds {
            wrong.push(format!("{what}: expected {expect}\n{program}\n{said}"));
        }
        count += 1;
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    assert!(count > 100, "only {count} statements read");
}
