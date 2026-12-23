//! What the tests that compare a build of the size goal with another goal's
//! share.

/// A build of the size goal with the step of each `For Global Variable`
/// written `1` again, as the other goals write it (one element more each:
/// `read_slots`), so that what is left to compare is the moves.
pub fn with_long_steps((out, elements): (String, u32)) -> (String, u32) {
    let mut steps = 0;
    let lines: Vec<String> = out
        .split('\n')
        .map(|l| match l.strip_suffix(", True);") {
            Some(head) if l.trim_start().starts_with("For Global Variable(") => {
                steps += 1;
                format!("{head}, 1);")
            }
            _ => l.to_string(),
        })
        .collect();
    (lines.join("\n"), elements + steps)
}
