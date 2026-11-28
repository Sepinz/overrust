//! A small pretty-printing engine in the style of Wadler's "prettier
//! printer" (as used by Prettier and rustfmt-like tools).
//!
//! A [`Doc`] describes text with optional line breaks. A [`Doc::Group`] is
//! printed on one line if it fits in the remaining width, and otherwise every
//! [`Doc::Line`] and [`Doc::Soft`] directly inside it becomes a newline.
//! Nested groups decide for themselves.

/// A document to lay out.
#[derive(Clone, Debug)]
pub enum Doc {
    /// Literal text without newlines.
    Text(String),
    /// A space, or a newline when the enclosing group breaks.
    Line,
    /// Nothing, or a newline when the enclosing group breaks.
    Soft,
    /// Always a newline; a group containing one always breaks.
    Hard,
    /// Text written only when the enclosing group breaks (trailing commas).
    IfBreak(&'static str),
    Concat(Vec<Doc>),
    /// Indents the lines that start inside it by one level.
    Nest(Box<Doc>),
    Group(Box<Doc>),
}

pub fn text(s: impl Into<String>) -> Doc {
    Doc::Text(s.into())
}

pub fn concat(parts: Vec<Doc>) -> Doc {
    Doc::Concat(parts)
}

pub fn nest(d: Doc) -> Doc {
    Doc::Nest(Box::new(d))
}

pub fn group(d: Doc) -> Doc {
    Doc::Group(Box::new(d))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Flat,
    Break,
}

/// Lays `doc` out in `width` columns, indenting by `indent` spaces a level.
/// Lines never end in spaces; the result ends without a newline.
pub fn render(doc: &Doc, width: usize, indent: usize) -> String {
    let mut out = String::new();
    let mut col = 0usize;
    // Indentation still to write before the next text: deferring it keeps
    // blank lines free of trailing spaces.
    let mut pending: Option<usize> = None;
    let mut stack: Vec<(usize, Mode, &Doc)> = vec![(0, Mode::Break, doc)];
    while let Some((ind, mode, d)) = stack.pop() {
        match d {
            Doc::Text(s) => write(&mut out, &mut col, &mut pending, s),
            Doc::IfBreak(s) => {
                if mode == Mode::Break {
                    write(&mut out, &mut col, &mut pending, s);
                }
            }
            Doc::Line if mode == Mode::Flat => write(&mut out, &mut col, &mut pending, " "),
            Doc::Soft if mode == Mode::Flat => {}
            Doc::Line | Doc::Soft | Doc::Hard => {
                while out.ends_with(' ') {
                    out.pop();
                }
                out.push('\n');
                pending = Some(ind);
                col = ind;
            }
            Doc::Concat(v) => {
                for x in v.iter().rev() {
                    stack.push((ind, mode, x));
                }
            }
            Doc::Nest(x) => stack.push((ind + indent, mode, x)),
            Doc::Group(x) => {
                let m = if mode == Mode::Flat {
                    Mode::Flat
                } else {
                    let rem = width as isize - col as isize;
                    if fits(rem, x, &stack) {
                        Mode::Flat
                    } else {
                        Mode::Break
                    }
                };
                stack.push((ind, m, x));
            }
        }
    }
    out
}

fn write(out: &mut String, col: &mut usize, pending: &mut Option<usize>, s: &str) {
    if s.is_empty() {
        return;
    }
    if let Some(i) = pending.take() {
        out.extend(std::iter::repeat_n(' ', i));
    }
    out.push_str(s);
    *col += s.chars().count();
}

/// Whether `first`, laid out flat, and what follows it up to the next
/// possible line break fit in `rem` columns.
fn fits(mut rem: isize, first: &Doc, rest: &[(usize, Mode, &Doc)]) -> bool {
    let mut work: Vec<(Mode, &Doc)> = vec![(Mode::Flat, first)];
    let mut ri = rest.len();
    loop {
        if rem < 0 {
            return false;
        }
        let (mode, d) = match work.pop() {
            Some(x) => x,
            None => {
                if ri == 0 {
                    return true;
                }
                ri -= 1;
                (rest[ri].1, rest[ri].2)
            }
        };
        match d {
            Doc::Text(s) => rem -= s.chars().count() as isize,
            Doc::IfBreak(s) => {
                if mode == Mode::Break {
                    rem -= s.len() as isize;
                }
            }
            Doc::Line => {
                if mode == Mode::Break {
                    return true;
                }
                rem -= 1;
            }
            Doc::Soft => {
                if mode == Mode::Break {
                    return true;
                }
            }
            // Inside the group being measured a hard line forces a break;
            // after it, a hard line ends the measured line.
            Doc::Hard => return mode == Mode::Break,
            Doc::Concat(v) => {
                for x in v.iter().rev() {
                    work.push((mode, x));
                }
            }
            Doc::Nest(x) | Doc::Group(x) => work.push((mode, x)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(args: &[&str]) -> Doc {
        let mut inner = vec![Doc::Soft];
        for (i, a) in args.iter().enumerate() {
            if i > 0 {
                inner.push(text(","));
                inner.push(Doc::Line);
            }
            inner.push(text(*a));
        }
        inner.push(Doc::IfBreak(","));
        group(concat(vec![
            text("f("),
            nest(concat(inner)),
            Doc::Soft,
            text(")"),
        ]))
    }

    #[test]
    fn groups_stay_flat_when_they_fit() {
        assert_eq!(render(&call(&["a", "b"]), 80, 4), "f(a, b)");
    }

    #[test]
    fn groups_break_with_trailing_comma() {
        assert_eq!(
            render(&call(&["aaaa", "bbbb"]), 8, 4),
            "f(\n    aaaa,\n    bbbb,\n)"
        );
    }

    #[test]
    fn text_after_a_group_counts_towards_its_width() {
        // `f(a, b);` is 8 columns: in 7 the group must break.
        let d = concat(vec![call(&["a", "b"]), text(";")]);
        assert_eq!(render(&d, 8, 4), "f(a, b);");
        assert_eq!(render(&d, 7, 4), "f(\n    a,\n    b,\n);");
    }

    #[test]
    fn blank_lines_have_no_trailing_spaces() {
        let d = nest(concat(vec![text("a"), Doc::Hard, Doc::Hard, text("b")]));
        assert_eq!(render(&d, 80, 4), "a\n\n    b");
    }

    #[test]
    fn hard_lines_break_their_group() {
        let d = group(concat(vec![text("a"), Doc::Line, text("b"), Doc::Hard]));
        assert_eq!(render(&d, 80, 4), "a\nb\n");
    }
}
