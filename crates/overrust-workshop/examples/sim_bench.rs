//! Times the simulator on a Workshop file in every scenario:
//! `cargo run --release -p overrust-workshop --example sim_bench -- FILE.ow [ticks]`.
//! `profile_on_change` is `profile` also counting the on-change condition
//! models, as `overrust cost` does.

use overrust_syntax::Diagnostics;
use overrust_workshop::sim::{profile, profile_on_change, scenario::SCENARIOS, simulate};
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
        let t = Instant::now();
        let (oc, _) = profile_on_change(&p, &cfg);
        let on_change = t.elapsed();
        let counted = oc.cost.on_change.map_or(0, |c| c.checks);
        println!(
            "{:<9} simulate {:>8.2?}  profile {:>8.2?}  ({} checks, {} values)  profile_on_change {:>8.2?} ({counted} checks on change)",
            s.name, sim, prof, o.cost.condition_checks, o.cost.values, on_change
        );
    }
}
