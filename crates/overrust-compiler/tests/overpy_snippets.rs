//! The OverPy conformance snippets (`bench/opy_snippets.txt`) without
//! OverPy: each compiles, or is refused when marked `!reject`, and every
//! snippet the compatibility matrix (`docs/overpy-matrix.md`) names
//! exists. `bench/opy_snippets.py` compares them with OverPy's output.

use std::path::Path;

/// The declarations `bench/opy_snippets.py` puts before a snippet that is
/// not a whole program (`HEADER` there; keep the two the same).
const HEADER: &str = "#!disableOptimizations\nglobalvar x\nglobalvar y\nglobalvar z\nglobalvar w\n\
                      playervar px\nplayervar py\nsubroutine sub\n";

struct Snippet {
    name: String,
    flags: Vec<String>,
    text: String,
}

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

/// The snippets, as `bench/opy_snippets.py` reads them.
fn snippets() -> Vec<Snippet> {
    let src = std::fs::read_to_string(root().join("bench/opy_snippets.txt")).unwrap();
    let mut out: Vec<(String, Vec<String>, Vec<&str>)> = Vec::new();
    for line in src.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            let (flags, words): (Vec<&str>, Vec<&str>) = head
                .split_whitespace()
                .partition(|w| w.starts_with('@') || w.starts_with('!'));
            out.push((
                words.join(" "),
                flags.into_iter().map(String::from).collect(),
                Vec::new(),
            ));
        } else if let Some(last) = out.last_mut() {
            last.2.push(line);
        }
    }
    out.into_iter()
        .map(|(name, flags, mut lines)| {
            while lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.pop();
            }
            let text = if flags.iter().any(|f| f == "@raw") {
                lines.join("\n") + "\n"
            } else {
                let event = if flags.iter().any(|f| f == "@player") {
                    "    @Event eachPlayer\n"
                } else {
                    ""
                };
                let body: Vec<String> = lines
                    .iter()
                    .map(|l| {
                        if l.trim().is_empty() {
                            l.to_string()
                        } else {
                            format!("    {l}")
                        }
                    })
                    .collect();
                format!("{HEADER}rule \"probe\":\n{event}{}\n", body.join("\n"))
            };
            Snippet { name, flags, text }
        })
        .collect()
}

fn compiles(text: &str) -> Result<(), String> {
    let mut sm = overrust_syntax::SourceMap::new();
    let file = sm.add("snippet.opy", text);
    let mut d = overrust_syntax::Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("snippets include nothing".into());
    let p = overrust_compiler::overpy::compile(
        &mut sm,
        file,
        Path::new("snippet.opy"),
        &mut load,
        &mut d,
    );
    if d.has_errors() {
        let first = d
            .list
            .iter()
            .find(|x| x.severity == overrust_syntax::Severity::Error)
            .unwrap();
        return Err(format!("{}: {}", first.code, first.message));
    }
    overrust_workshop::emit(&p, Default::default());
    Ok(())
}

#[test]
fn every_snippet_is_accepted_or_refused_as_marked() {
    let all = snippets();
    assert!(all.len() >= 140, "only {} snippets", all.len());
    let mut wrong = Vec::new();
    for s in &all {
        let reject = s.flags.iter().any(|f| f == "!reject");
        match (compiles(&s.text), reject) {
            (Ok(()), true) => wrong.push(format!("{}: accepted, but marked !reject", s.name)),
            (Err(e), false) => wrong.push(format!("{}: refused: {e}", s.name)),
            _ => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn snippet_names_are_unique() {
    let mut names: Vec<String> = snippets().into_iter().map(|s| s.name).collect();
    names.sort();
    let dups: Vec<_> = names.windows(2).filter(|w| w[0] == w[1]).collect();
    assert!(dups.is_empty(), "{dups:?}");
}

/// The snippet names in the last column of the matrix's tables: each
/// `;`-separated entry that starts with a backticked name (entries that
/// start otherwise, `tests ...` or `also ...`, cite other evidence).
fn matrix_references() -> Vec<String> {
    let doc = std::fs::read_to_string(root().join("docs/overpy-matrix.md")).unwrap();
    let mut out = Vec::new();
    for line in doc.lines() {
        if !line.starts_with("| ") || line.starts_with("| Feature") {
            continue;
        }
        let cells: Vec<&str> = line.trim_end_matches('|').split(" | ").collect();
        let last = cells.last().unwrap().trim();
        for part in last.split(';') {
            let part = part.trim();
            if let Some(rest) = part.strip_prefix('`')
                && let Some(end) = rest.find('`')
            {
                out.push(rest[..end].to_string());
            }
        }
    }
    out
}

/// The table rows of a Markdown file.
fn table_rows(path: &str) -> Vec<String> {
    std::fs::read_to_string(root().join(path))
        .unwrap()
        .lines()
        .filter(|l| l.starts_with("| ") && !l.starts_with("| Feature"))
        .map(String::from)
        .collect()
}

/// The feature and project columns of a row.
fn feature_of(row: &str) -> String {
    row.split('|').skip(1).take(2).collect::<Vec<_>>().join("|")
}

/// The qualification report carries the whole matrix (its Appendix A) as
/// it was when v0.6.0 was qualified: the same features, in the same order.
/// Their status and notes have moved on since (translations, Phase II
/// C4); the report keeps the v0.6.0 ones.
#[test]
fn the_qualification_report_carries_the_whole_matrix() {
    let matrix: Vec<String> = table_rows("docs/overpy-matrix.md")
        .iter()
        .map(|r| feature_of(r))
        .collect();
    let report = std::fs::read_to_string(root().join("docs/qualification/v0.6.0.md")).unwrap();
    let appendix = &report[report.find("## Appendix A").expect("no Appendix A")..];
    let in_appendix: Vec<String> = appendix
        .lines()
        .filter(|l| l.starts_with("| ") && !l.starts_with("| Feature"))
        .map(feature_of)
        .collect();
    assert_eq!(
        in_appendix, matrix,
        "the report's Appendix A lists other features than docs/overpy-matrix.md"
    );
}

#[test]
fn the_matrix_names_only_snippets_that_exist() {
    let names: Vec<String> = snippets().into_iter().map(|s| s.name).collect();
    let refs = matrix_references();
    assert!(refs.len() >= 100, "only {} references", refs.len());
    let missing: Vec<_> = refs.iter().filter(|r| !names.contains(r)).collect();
    assert!(
        missing.is_empty(),
        "not in bench/opy_snippets.txt: {missing:?}"
    );
}
