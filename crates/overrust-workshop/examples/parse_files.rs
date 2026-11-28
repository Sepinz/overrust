//! Parses Workshop text files and reports errors (a development aid).
use overrust_syntax::Diagnostics;
use overrust_workshop::count::count;
use overrust_workshop::{EmitOptions, emit, parse_workshop};

fn main() {
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).expect("read");
        let mut d = Diagnostics::new();
        let t = std::time::Instant::now();
        let p = parse_workshop(&text, 0, &mut d);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let again = emit(&p, EmitOptions::default());
        let same = again == text;
        println!(
            "{path}: {} rules, {} elements, {} errors, {} warnings, {ms:.1} ms, identical: {same}",
            p.rules.len(),
            count(&p).elements,
            d.error_count(),
            d.warning_count()
        );
        for x in d.list.iter().take(3) {
            let at = x.span.lo as usize;
            let lo = text[..at].rfind('\n').map_or(0, |i| i + 1);
            let hi = text[at..].find('\n').map_or(text.len(), |i| at + i);
            println!("    {}: {:?}", x.message, &text[lo..hi]);
        }
    }
}
