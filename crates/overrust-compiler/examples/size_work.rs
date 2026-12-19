//! Research aid: the work of two builds of a program at every mark of one
//! long run, the size goal's against the default goal's say. Not part of
//! the CLI, and no compile path runs it (`overrust_compiler::research`).
//!
//! `cargo run --release -p overrust-compiler --features research --example size_work -- A.ow B.ow [SECONDS] [MARK] [brief]`
//!
//! Both are run for `SECONDS` (300) in each default scenario, and in the
//! `bots` world where either makes dummy bots, with a mark every `MARK`
//! seconds (10). Prints one JSON object: per scenario whether each run
//! clipped and the work a second of each at each mark, and per mark the
//! sums over the scenarios that clipped in neither, with B's change
//! against A in percent. With `brief`, only numbers: both sums and B's
//! change at 60 s, 130 s and `SECONDS`, its largest change at any mark from
//! 60 s on, both sums over the whole run as `overrust cost` counts them
//! (`Run::strict`, conditions' values included) and B's change, and how
//! many scenarios clipped in either.

use overrust_compiler::research::{Run, runs, scenarios, summed};
use overrust_syntax::Diagnostics;
use std::fmt::Write as _;

fn load(path: &str) -> overrust_workshop::Program {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{path} does not parse");
    p
}

fn marks(r: &Run) -> String {
    let v: Vec<String> = r
        .marks
        .iter()
        .map(|(t, w)| format!("[{t:.2},{w:.6}]"))
        .collect();
    format!("[{}]", v.join(","))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [a, b, rest @ ..] = &args[..] else {
        eprintln!("usage: size_work A.ow B.ow [SECONDS] [MARK]");
        std::process::exit(2);
    };
    let num = |i: usize, d: f64| rest.get(i).map_or(d, |s| s.parse().expect("a number"));
    let (seconds, mark) = (num(0, 300.0), num(1, 10.0));
    let brief = rest.get(2).is_some_and(|s| s == "brief");
    let (pa, pb) = (load(a), load(b));
    let mut list = scenarios(&pa);
    for s in scenarios(&pb) {
        if !list.iter().any(|x| x.name == s.name) {
            list.push(s);
        }
    }
    let ra = runs(&pa, &list, seconds, mark);
    let rb = runs(&pb, &list, seconds, mark);
    if brief {
        println!("{}", brief_json(&ra, &rb));
        return;
    }
    let mut out = String::from("{\"scenarios\":[");
    for (i, (x, y)) in ra.iter().zip(&rb).enumerate() {
        let sep = if i > 0 { "," } else { "" };
        let _ = write!(
            out,
            "{sep}{{\"name\":\"{}\",\"a_clipped\":{},\"b_clipped\":{},\"a\":{},\"b\":{}}}",
            x.scenario,
            x.clipped,
            y.clipped,
            marks(x),
            marks(y)
        );
    }
    out.push_str("],\"summed\":[");
    for (i, (t, sa, sb)) in summed(&ra, &rb).into_iter().enumerate() {
        let sep = if i > 0 { "," } else { "" };
        let pct = if sa > 0.0 {
            (sb / sa - 1.0) * 100.0
        } else {
            0.0
        };
        let _ = write!(out, "{sep}[{t:.2},{sa:.6},{sb:.6},{pct:.4}]");
    }
    out.push_str("]}");
    println!("{out}");
}

/// The `brief` output (see the module docs).
fn brief_json(ra: &[Run], rb: &[Run]) -> String {
    let sums = summed(ra, rb);
    let pct = |&(_, a, b): &(f64, f64, f64)| if a > 0.0 { (b / a - 1.0) * 100.0 } else { 0.0 };
    let at = |t: f64| sums.iter().find(|x| x.0 >= t - 1e-6).copied();
    let worst = (sums.iter().filter(|x| x.0 >= 60.0 - 1e-6))
        .map(pct)
        .fold(f64::NEG_INFINITY, f64::max);
    let clipped = (ra.iter().zip(rb))
        .filter(|(x, y)| x.clipped || y.clipped)
        .count();
    let mut out = String::from("{");
    for (key, t) in [("60", Some(60.0)), ("130", Some(130.0)), ("end", None)] {
        let x = t
            .map_or_else(|| sums.last().copied(), at)
            .unwrap_or_default();
        let _ = write!(
            out,
            "\"a_{key}\":{:.6},\"b_{key}\":{:.6},\"pct_{key}\":{:.4},",
            x.1,
            x.2,
            pct(&x)
        );
    }
    let worst = if worst.is_finite() { worst } else { 0.0 };
    // The end of the run as `overrust cost` counts it, conditions' values
    // included, over the scenarios that clipped in neither.
    let both = (ra.iter().zip(rb)).filter(|(x, y)| !x.clipped && !y.clipped);
    let (sa, sb) = both.fold((0.0, 0.0), |(sa, sb), (x, y)| {
        (sa + x.strict.unwrap_or(0.0), sb + y.strict.unwrap_or(0.0))
    });
    let _ = write!(
        out,
        "\"a_strict\":{sa:.6},\"b_strict\":{sb:.6},\"pct_strict\":{:.4},",
        pct(&(0.0, sa, sb))
    );
    let _ = write!(
        out,
        "\"pct_worst\":{worst:.4},\"clipped\":{clipped},\"scenarios\":{}}}",
        ra.len()
    );
    out
}
