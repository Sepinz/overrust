//! Where a diagnostics check spends its time: the compiler's phases on a
//! program, the median of N runs.
//! `cargo run --release -p overrust-lsp --example profile -- FILE [N]`

use overrust_compiler::{Options, analysis::Level, compile_str};
use std::time::{Duration, Instant};

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// The editor's syntax check of one file, in parts: median of `n` runs.
fn syntax(text: &str, n: usize) {
    use overrust_syntax::{Diagnostics, Interner, SourceMap, ast::Ast, expand::expand, parser};
    let mut cols: Vec<Vec<f64>> = vec![Vec::new(); 5];
    for _ in 0..n {
        let t = Instant::now();
        let mut sm = SourceMap::new();
        let id = sm.add("p.ovr".to_string(), text.to_string());
        let base = sm.file(id).base;
        cols[0].push(ms(t.elapsed()));
        let t = Instant::now();
        let mut d = Diagnostics::new();
        let mut ast = Ast::default();
        let mut int = Interner::new();
        parser::parse_file(text, base, &mut ast, &mut int, &mut d);
        cols[1].push(ms(t.elapsed()));
        let t = Instant::now();
        expand(&mut ast, 0, &mut int, &mut d);
        cols[2].push(ms(t.elapsed()));
        let t = Instant::now();
        d.dedup();
        cols[3].push(ms(t.elapsed()));
        let t = Instant::now();
        drop((ast, int));
        cols[4].push(ms(t.elapsed()));
    }
    let m: Vec<f64> = cols.into_iter().map(median).collect();
    println!(
        "syntax check: source map {:.2} parse {:.2} expand {:.2} dedup {:.2} drop {:.2} ms",
        m[0], m[1], m[2], m[3], m[4]
    );
}

fn main() {
    let path = std::env::args().nth(1).expect("FILE");
    let n: usize = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(15);
    let text = std::fs::read_to_string(&path).unwrap();
    let o = Options {
        analysis: Level::All,
        ..Options::default()
    };
    let mut cols: Vec<Vec<f64>> = vec![Vec::new(); 6];
    for _ in 0..n {
        let t = Instant::now();
        let (c, _) = compile_str("p.ovr", &text, o);
        let total = ms(t.elapsed());
        let tm = &c.timings;
        let parts = [
            ms(tm.parse),
            ms(tm.lower),
            ms(tm.optimize),
            ms(tm.alloc),
            ms(tm.emit),
        ];
        for (i, p) in parts.iter().enumerate() {
            cols[i].push(*p);
        }
        cols[5].push(total);
    }
    syntax(&text, n);
    let m: Vec<f64> = cols.into_iter().map(median).collect();
    println!(
        "{path}: parse {:.1} lower {:.1} optimise {:.1} alloc {:.1} emit+opt-ir+analysis {:.1} | total {:.1} ms",
        m[0], m[1], m[2], m[3], m[4], m[5]
    );
}
