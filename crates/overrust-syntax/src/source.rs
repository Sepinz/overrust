//! Source files, spans and line/column lookup.
//!
//! Every file is assigned a contiguous range in one global offset space, so a
//! [`Span`] is just two `u32`s and needs no file id. This keeps AST nodes small
//! and makes span comparison trivial.

use std::fmt;

/// A half-open byte range `[lo, hi)` in the global offset space of a [`SourceMap`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub lo: u32,
    pub hi: u32,
}

impl Span {
    /// A span that belongs to no file (whole-program diagnostics).
    pub const DUMMY: Span = Span {
        lo: u32::MAX,
        hi: u32::MAX,
    };

    #[inline]
    pub const fn new(lo: u32, hi: u32) -> Span {
        Span { lo, hi }
    }

    /// Smallest span covering both `self` and `other`.
    #[inline]
    pub fn to(self, other: Span) -> Span {
        Span {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }

    #[inline]
    pub fn len(self) -> u32 {
        self.hi - self.lo
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.hi == self.lo
    }
}

impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..{}", self.lo, self.hi)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FileId(pub u32);

pub struct SourceFile {
    pub name: String,
    pub text: String,
    /// Global offset of the first byte of this file.
    pub base: u32,
    /// Byte offsets (relative to the file) of the start of each line.
    line_starts: Vec<u32>,
}

impl SourceFile {
    fn new(name: String, text: String, base: u32) -> SourceFile {
        let mut line_starts = Vec::with_capacity(text.len() / 32 + 1);
        line_starts.push(0);
        let bytes = text.as_bytes();
        for (i, &b) in bytes.iter().enumerate() {
            // `\n`, `\r\n`, or a lone `\r` (classic Mac) ends a line.
            if b == b'\n' || (b == b'\r' && bytes.get(i + 1) != Some(&b'\n')) {
                line_starts.push(i as u32 + 1);
            }
        }
        SourceFile {
            name,
            text,
            base,
            line_starts,
        }
    }

    /// 0-based (line, byte column) of a file-relative offset.
    pub fn line_col(&self, rel: u32) -> (usize, usize) {
        let line = match self.line_starts.binary_search(&rel) {
            Ok(l) => l,
            Err(l) => l - 1,
        };
        (line, (rel - self.line_starts[line]) as usize)
    }

    pub fn line_text(&self, line: usize) -> &str {
        let start = self.line_starts[line] as usize;
        let end = self
            .line_starts
            .get(line + 1)
            .map(|&e| e as usize)
            .unwrap_or(self.text.len());
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    #[inline]
    pub fn end(&self) -> u32 {
        self.base + self.text.len() as u32
    }
}

/// Owns every loaded source file.
#[derive(Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn new() -> SourceMap {
        SourceMap::default()
    }

    /// Adds a file. Files are separated by one unused offset so that an
    /// end-of-file span of one file never aliases the start of the next.
    pub fn add(&mut self, name: impl Into<String>, text: impl Into<String>) -> FileId {
        let base = self.files.last().map(|f| f.end() + 1).unwrap_or(0);
        let text = text.into();
        assert!(
            (base as u64 + text.len() as u64) < u32::MAX as u64,
            "total source size exceeds 4 GiB"
        );
        self.files.push(SourceFile::new(name.into(), text, base));
        FileId(self.files.len() as u32 - 1)
    }

    #[inline]
    pub fn file(&self, id: FileId) -> &SourceFile {
        &self.files[id.0 as usize]
    }

    pub fn files(&self) -> impl Iterator<Item = (FileId, &SourceFile)> {
        self.files
            .iter()
            .enumerate()
            .map(|(i, f)| (FileId(i as u32), f))
    }

    /// The file containing global offset `pos`.
    pub fn lookup(&self, pos: u32) -> Option<FileId> {
        let idx = match self.files.binary_search_by(|f| f.base.cmp(&pos)) {
            Ok(i) => i,
            Err(0) => return None,
            Err(i) => i - 1,
        };
        let f = &self.files[idx];
        (pos <= f.end()).then_some(FileId(idx as u32))
    }

    /// Source text covered by `span` (empty if the span crosses files).
    pub fn snippet(&self, span: Span) -> &str {
        let Some(id) = self.lookup(span.lo) else {
            return "";
        };
        let f = self.file(id);
        let lo = (span.lo - f.base) as usize;
        let hi = ((span.hi - f.base) as usize).min(f.text.len());
        f.text.get(lo..hi).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_col_and_lookup() {
        let mut sm = SourceMap::new();
        let a = sm.add("a", "ab\ncd\n");
        let b = sm.add("b", "xyz");
        let fa = sm.file(a);
        assert_eq!(fa.line_col(0), (0, 0));
        assert_eq!(fa.line_col(3), (1, 0));
        assert_eq!(fa.line_col(4), (1, 1));
        assert_eq!(fa.line_text(1), "cd");
        let fb = sm.file(b);
        assert_eq!(sm.lookup(fb.base), Some(b));
        assert_eq!(sm.lookup(fa.base + 2), Some(a));
        assert_eq!(sm.snippet(Span::new(fb.base, fb.base + 2)), "xy");
    }
}
