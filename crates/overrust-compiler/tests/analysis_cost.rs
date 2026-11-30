//! What the static analysis costs a compile, in process: each program
//! compiled with the analysis off, at the default level and with every
//! finding. Ignored by default (it times); run it with
//!
//!     cargo test --release -p overrust-compiler --test analysis_cost -- --ignored --nocapture
//!
//! Programs: the generated 1000-rule workload and the 87,000-element stress
//! program (`python bench/gen_workloads.py` writes the first; the second is
//! copied into `bench/gen/` by hand), and King of the Hill.

use overrust_compiler::analysis::Level;
use overrust_compiler::{FsLoader, Options, compile};
use overrust_syntax::source::SourceMap;
use std::path::Path;
use std::time::Instant;

const RUNS: usize = 21;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

#[test]
#[ignore]
fn analysis_cost() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for prog in [
        "bench/gen/rules1000/main.ovr",
        "bench/gen/big.ovr",
        "bench/modes/koth/koth.ovr",
    ] {
        let path = root.join(prog);
        if !path.exists() {
            println!("{prog}: missing, skipped");
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let mut row = Vec::new();
        for level in [Level::Off, Level::Default, Level::All] {
            let mut times = Vec::new();
            for _ in 0..RUNS {
                let opts = Options {
                    analysis: level,
                    ..Options::default()
                };
                let mut sm = SourceMap::new();
                let root = sm.add(path.to_string_lossy().into_owned(), text.clone());
                let t = Instant::now();
                let c = compile(&mut sm, root, &FsLoader, opts);
                times.push(t.elapsed().as_secs_f64() * 1000.0);
                // big.ovr is over the element limit on purpose (E0501,
                // reported after the analysis has run).
                assert!(
                    c.output.is_some() || prog.ends_with("big.ovr"),
                    "{prog} compiles"
                );
            }
            row.push(median(times));
        }
        println!(
            "{prog:34} off {:7.2} ms   default {:7.2} ms (+{:4.1}%)   all {:7.2} ms (+{:4.1}%)",
            row[0],
            row[1],
            (row[1] / row[0] - 1.0) * 100.0,
            row[2],
            (row[2] / row[0] - 1.0) * 100.0
        );
    }
}
