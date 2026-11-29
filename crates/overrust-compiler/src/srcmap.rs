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
use overrust_syntax::SourceMap;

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
}

impl SourceLines {
    pub fn new(c: &Compilation, sm: &SourceMap) -> SourceLines {
        let mut renum = vec![None; c.origins.len()];
        let mut frames = Vec::new();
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
        SourceLines { lines, frames }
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
    fn line_index() {
        let ix = LineIndex::new("a\nbc\n\nd");
        assert_eq!(
            [0, 1, 2, 3, 4, 5, 6].map(|o| ix.line(o)),
            [0, 0, 1, 1, 1, 2, 3]
        );
    }
}
