//! Prints the element count of every rule of a Workshop text file, one
//! per line (`<elements>\t<rule name>`), to compare counters rule by rule.
//!
//!   cargo run --release -p overrust-workshop --example rule_counts -- game.ow

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: rule_counts <file.ow>");
    let text = std::fs::read_to_string(&path).expect("readable file");
    let mut d = overrust_syntax::Diagnostics::new();
    let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
    let c = overrust_workshop::count::Counter::new(&p);
    for r in &p.rules {
        println!("{}\t{}", c.rule(r).elements, r.name);
    }
}
