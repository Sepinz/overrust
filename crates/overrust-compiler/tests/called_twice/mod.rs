//! Workshop probes made so that no subroutine in them is called once
//! (size_outline.rs, outline_third_level.rs).

/// The probe with each rule that calls a subroutine copied (`_again`) and
/// each call made twice: no subroutine of it is then called once, and so
/// none is inlined (`inline-subs`), which would shorten the chains the
/// probe is about.
pub fn called_twice(src: &str) -> String {
    let mut out = String::from(src);
    for r in src.split("\nrule(\"").skip(1) {
        let (name, rest) = r.split_once('"').expect("a rule name");
        if !rest.contains("Subroutine;") && rest.contains("Call Subroutine(") {
            let body = r.split("\nrule(").next().unwrap_or(r);
            out.push_str(&format!("\nrule(\"{name}_again{}", &body[name.len()..]));
        }
    }
    // A subroutine's calls, each made twice.
    out.split('\n')
        .map(|l| match l.trim_start().starts_with("Call Subroutine(") {
            true => format!("{l}\n{l}"),
            false => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}
