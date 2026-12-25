//! Source locations of compiled code, for every tool that reports on it.
//!
//! A [`Compilation`] says which origin each line of its output came from
//! (see `docs/source-maps.md`). [`SourceLines`] resolves those origins
//! against the source files once, so the simulator, `cost`, `test`,
//! `explain` and the language server all describe a line of output the
//! same way: the source statement, and the calls it was inlined into.
//!
//! Tools that read the output back (the simulator runs Workshop text) find
//! an action's output line from the offset its parsed statement has in
//! that text, with a [`LineIndex`].

use crate::Compilation;
use overrust_syntax::{Diagnostics, SourceMap};
use std::collections::BTreeMap;

/// A resolved source position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The file, as the compiler opened it.
    pub file: String,
    /// 1-based line.
    pub line: u32,
    /// 1-based column, in characters.
    pub column: u32,
}

impl Frame {
    /// `name:line`, with the file's base name (for reports).
    pub fn short(&self) -> String {
        let base = self.file.rsplit(['/', '\\']).next().unwrap_or(&self.file);
        format!("{base}:{}", self.line)
    }
}

/// The source of each line of a compiled program's output.
#[derive(Clone, Debug, Default)]
pub struct SourceLines {
    /// (0-based output line, frame index), sorted by line.
    lines: Vec<(u32, u32)>,
    /// Frames and their parents (the call each was inlined into).
    frames: Vec<(Frame, Option<u32>)>,
    /// The origin (index into `Compilation::origins`) of each frame.
    origin: Vec<u32>,
}

impl SourceLines {
    pub fn new(c: &Compilation, sm: &SourceMap) -> SourceLines {
        let mut renum = vec![None; c.origins.len()];
        let mut frames = Vec::new();
        let mut origin = Vec::new();
        for (i, o) in c.origins.iter().enumerate() {
            let Some(id) = sm.lookup(o.span.lo) else {
                continue;
            };
            let f = sm.file(id);
            let (line, byte) = f.line_col(o.span.lo - f.base);
            let column = f
                .line_text(line)
                .get(..byte)
                .map_or(byte, |s| s.chars().count());
            let parent = o
                .parent
                .index()
                .and_then(|p| renum.get(p).copied().flatten());
            renum[i] = Some(frames.len() as u32);
            origin.push(i as u32);
            frames.push((
                Frame {
                    file: f.name.clone(),
                    line: line as u32 + 1,
                    column: column as u32 + 1,
                },
                parent,
            ));
        }
        let mut lines: Vec<(u32, u32)> = c
            .lines
            .iter()
            .filter_map(|&(l, s)| Some((l, renum.get(s.index()?).copied().flatten()?)))
            .collect();
        lines.sort_by_key(|&(l, _)| l);
        SourceLines {
            lines,
            frames,
            origin,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The chain of frames of a 0-based output line, innermost first:
    /// the statement, then each call it was inlined into.
    pub fn chain(&self, line: u32) -> Vec<&Frame> {
        let Ok(k) = self.lines.binary_search_by_key(&line, |&(l, _)| l) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut at = Some(self.lines[k].1);
        while let Some(i) = at {
            let (f, parent) = &self.frames[i as usize];
            out.push(f);
            at = *parent;
        }
        out
    }

    /// [`Self::chain`], with each frame's origin (an index into
    /// `Compilation::origins`).
    pub fn chain_origins(&self, line: u32) -> Vec<(&Frame, usize)> {
        match self.lines.binary_search_by_key(&line, |&(l, _)| l) {
            Ok(k) => self.frames_from(self.lines[k].1),
            Err(_) => Vec::new(),
        }
    }

    /// The frames of an origin, innermost first, as [`Self::chain_origins`]
    /// gives them.
    pub fn origin_chain(&self, origin: u32) -> Vec<(&Frame, usize)> {
        match self.origin.binary_search(&origin) {
            Ok(i) => self.frames_from(i as u32),
            Err(_) => Vec::new(),
        }
    }

    fn frames_from(&self, frame: u32) -> Vec<(&Frame, usize)> {
        let mut out = Vec::new();
        let mut at = Some(frame);
        while let Some(i) = at {
            let (f, parent) = &self.frames[i as usize];
            out.push((f, self.origin[i as usize] as usize));
            at = *parent;
        }
        out
    }

    /// `main.ovr:4` for a line from the top level of a rule, or
    /// `main.ovr:4 via main.ovr:13` for one inlined from a call (each call
    /// of a chain, outermost last). Empty when the line has no source.
    pub fn describe(&self, line: u32) -> String {
        self.chain(line)
            .iter()
            .map(|f| f.short())
            .collect::<Vec<_>>()
            .join(" via ")
    }
}

/// The elements each source line's actions cost in a compiled program, by
/// `(file, 1-based line)`: a function's line adds up every copy inlined
/// into a call. `None` if the program did not compile.
pub fn line_costs(c: &Compilation, sm: &SourceMap) -> Option<BTreeMap<(String, u32), u32>> {
    let text = c.output.as_deref()?;
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        return None;
    }
    let lines = SourceLines::new(c, sm);
    let index = LineIndex::new(text);
    let counter = overrust_workshop::count::Counter::new(&p);
    let mut out = BTreeMap::new();
    for r in &p.rules {
        counter.by_statement(r, &mut |src, n| {
            let Some(o) = p.origin_of(src) else {
                return;
            };
            if let Some(f) = lines.chain(index.line(o.span.lo)).first() {
                *out.entry((f.file.clone(), f.line)).or_default() += n;
            }
        });
    }
    Some(out)
}

/// Line numbers of offsets into one text.
#[derive(Clone, Debug)]
pub struct LineIndex {
    starts: Vec<u32>,
}

impl LineIndex {
    pub fn new(text: &str) -> LineIndex {
        let mut starts = vec![0];
        starts.extend(
            text.bytes()
                .enumerate()
                .filter(|&(_, b)| b == b'\n')
                .map(|(i, _)| i as u32 + 1),
        );
        LineIndex { starts }
    }

    /// The 0-based line of a byte offset.
    pub fn line(&self, offset: u32) -> u32 {
        match self.starts.binary_search(&offset) {
            Ok(l) => l as u32,
            Err(l) => l as u32 - 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Options, compile_str};

    #[test]
    fn inlined_lines_name_their_calls() {
        let src = "player score: Number = 0;\n\
                   fn add(n: Number) {\n    score += n;\n}\n\
                   rule \"r\" on final_blow {\n    add(10);\n    wait(1);\n    add(5);\n}\n";
        let (c, sm) = compile_str("main.ovr", src, Options::default());
        let out = c.output.as_deref().expect("compiles");
        let lines = SourceLines::new(&c, &sm);
        let found: Vec<String> = out
            .lines()
            .enumerate()
            .map(|(i, _)| lines.describe(i as u32))
            .filter(|d| !d.is_empty())
            .collect();
        assert_eq!(
            found,
            [
                "main.ovr:3 via main.ovr:6",
                "main.ovr:7",
                "main.ovr:3 via main.ovr:8"
            ]
        );
    }

    #[test]
    fn line_costs_add_up_inlined_copies() {
        let src = "player score: Number = 0;\n\
                   fn add(n: Number) {\n    score += n;\n}\n\
                   rule \"r\" on final_blow {\n    add(10);\n    wait(2);\n    add(5);\n}\n";
        let (c, sm) = compile_str("main.ovr", src, Options::default());
        let costs = line_costs(&c, &sm).expect("compiles");
        let at = |l: u32| costs.get(&("main.ovr".to_string(), l)).copied();
        // Line 3 is inlined twice; the calls themselves cost nothing.
        assert_eq!(at(3), Some(2 * at(7).unwrap()), "{costs:?}");
        assert_eq!(at(6), None);
        assert_eq!(costs.values().sum::<u32>(), 3 * at(7).unwrap());
    }

    #[test]
    fn line_index() {
        let ix = LineIndex::new("a\nbc\n\nd");
        assert_eq!(
            [0, 1, 2, 3, 4, 5, 6].map(|o| ix.line(o)),
            [0, 0, 1, 1, 1, 2, 3]
        );
    }
}
