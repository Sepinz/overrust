//! Times the simulator on a Workshop file in every scenario:
//! `cargo run --release -p overrust-workshop --example sim_bench -- FILE.ow [ticks]`.

use overrust_syntax::Diagnostics;
use overrust_workshop::sim::{profile, scenario::SCENARIOS, simulate};
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a Workshop file");
    let ticks = args.next().and_then(|t| t.parse().ok()).unwrap_or(313);
    let text = std::fs::read_to_string(&path).expect("readable");
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
    for s in SCENARIOS {
        let cfg = s.config(ticks);
        let t = Instant::now();
        let o = simulate(&p, &cfg);
        let sim = t.elapsed();
        let t = Instant::now();
        let _ = profile(&p, &cfg);
        let prof = t.elapsed();
        println!(
            "{:<9} simulate {:>8.2?}  profile {:>8.2?}  ({} checks, {} values)",
            s.name, sim, prof, o.cost.condition_checks, o.cost.values
        );
    }
}
