//! Dev aid: elements against simulated work, with and without outlining.
//!
//! `cargo run --release -p overrust-compiler --example outline_cost -- FILE...`
//! prints, per file, the element count and the work the simulator measures
//! (actions and values per simulated second, and in the busiest tick) for
//! the default build and for `--experimental outline`.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::sim::{Config, TICK, simulate};

fn measure(src: &str, opts: Options) -> Option<(u32, f64, f64, u64)> {
    let c = compile_str("a.ovr", src, opts).0;
    let text = c.output?;
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
    let cfg = Config::default();
    let o = simulate(&p, &cfg);
    let secs = f64::from(cfg.ticks) * TICK;
    Some((
        c.counts.elements,
        o.cost.actions as f64 / secs,
        o.cost.values as f64 / secs,
        o.cost.peak_actions,
    ))
}

fn main() {
    println!(
        "{:<28} {:>8} {:>8} {:>10} {:>10} {:>8} {:>8}",
        "file", "elems", "outlined", "act/s", "outl act/s", "peak", "outl pk"
    );
    for f in std::env::args().skip(1) {
        let Ok(src) = std::fs::read_to_string(&f) else {
            eprintln!("cannot read {f}");
            continue;
        };
        let out = Options {
            experimental: Experimental {
                outline: true,
                ..Experimental::default()
            },
            ..Options::default()
        };
        let (Some(a), Some(b)) = (measure(&src, Options::default()), measure(&src, out)) else {
            eprintln!("{f}: does not compile");
            continue;
        };
        let name: String = f
            .chars()
            .rev()
            .take(28)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        println!(
            "{name:<28} {:>8} {:>8} {:>10.1} {:>10.1} {:>8} {:>8}",
            a.0, b.0, a.1, b.1, a.3, b.3
        );
    }
}
