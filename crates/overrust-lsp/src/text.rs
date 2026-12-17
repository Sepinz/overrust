//! Positions and file names in the protocol's terms.
//!
//! The protocol counts columns in UTF-16 code units unless the client
//! agrees to UTF-8; the compiler counts bytes. File names arrive as
//! `file:` URIs, percent-encoded, with the drive letter in any case on
//! Windows.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16,
}

impl Encoding {
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "utf-8",
            Encoding::Utf16 => "utf-16",
        }
    }
}

/// Where the line break at or after `from` is: its first byte and the
/// start of the next line. `\n`, `\r\n` and a lone `\r` all end a line,
/// as the protocol says.
fn line_break(text: &str, from: usize) -> Option<(usize, usize)> {
    let b = text.as_bytes();
    let i = from + b[from..].iter().position(|&c| c == b'\n' || c == b'\r')?;
    let next = if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') {
        i + 2
    } else {
        i + 1
    };
    Some((i, next))
}

/// Byte offset of a (line, column) position, clamped to the text.
pub fn offset(text: &str, line: u32, col: u32, enc: Encoding) -> usize {
    let mut start = 0;
    for _ in 0..line {
        match line_break(text, start) {
            Some((_, next)) => start = next,
            None => return text.len(),
        }
    }
    let end = line_break(text, start).map_or(text.len(), |(e, _)| e);
    let line_text = &text[start..end];
    let mut units = 0u32;
    for (i, c) in line_text.char_indices() {
        if units >= col {
            return start + i;
        }
        units += match enc {
            Encoding::Utf8 => c.len_utf8() as u32,
            Encoding::Utf16 => c.len_utf16() as u32,
        };
    }
    end
}

/// (line, column) of a byte offset (clamped, and moved back to a character
/// boundary).
pub fn position(text: &str, off: usize, enc: Encoding) -> (u32, u32) {
    let mut off = off.min(text.len());
    while !text.is_char_boundary(off) {
        off -= 1;
    }
    let (mut line, mut start) = (0u32, 0usize);
    while let Some((_, next)) = line_break(text, start).filter(|&(_, n)| n <= off) {
        line += 1;
        start = next;
    }
    let col = match enc {
        Encoding::Utf8 => (off - start) as u32,
        Encoding::Utf16 => text[start..off].encode_utf16().count() as u32,
    };
    (line, col)
}

/// The path a `file:` URI names, in a normal form (see [`normal`]).
pub fn path_of_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // No query or fragment (a `#` or `?` in a name arrives encoded).
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    // `file://localhost/x` is `file:///x`.
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let decoded = percent_decode(rest)?;
    // `file:///C:/x` on Windows, `file:///home/x` elsewhere.
    let p = if cfg!(windows) {
        let s = decoded.strip_prefix('/').unwrap_or(&decoded);
        s.replace('/', "\\")
    } else {
        decoded
    };
    Some(normal(Path::new(&p)))
}

/// A path in one spelling: on Windows, an upper-case drive letter and
/// backslashes, so that two spellings of a file compare equal.
pub fn normal(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if cfg!(windows) {
        let mut s = s.replace('/', "\\");
        if s.as_bytes().get(1) == Some(&b':') {
            let d = s[..1].to_ascii_uppercase();
            s.replace_range(..1, &d);
        }
        PathBuf::from(s)
    } else {
        PathBuf::from(s.into_owned())
    }
}

/// A `file:` URI for a path.
pub fn uri_of_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !s.starts_with('/') {
        out.push('/');
    }
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The line starts of a text, to turn many byte offsets into positions
/// without scanning from the top each time.
pub struct LineIndex<'a> {
    text: &'a str,
    starts: Vec<usize>,
    enc: Encoding,
}

impl<'a> LineIndex<'a> {
    pub fn new(text: &'a str, enc: Encoding) -> LineIndex<'a> {
        let b = text.as_bytes();
        let mut starts = vec![0];
        for (i, &c) in b.iter().enumerate() {
            if c == b'\n' || (c == b'\r' && b.get(i + 1) != Some(&b'\n')) {
                starts.push(i + 1);
            }
        }
        LineIndex { text, starts, enc }
    }

    /// (line, column) of a byte offset, as [`position`] gives it.
    pub fn position(&self, off: usize) -> (u32, u32) {
        let mut off = off.min(self.text.len());
        while !self.text.is_char_boundary(off) {
            off -= 1;
        }
        let line = self.starts.partition_point(|&s| s <= off) - 1;
        let start = self.starts[line];
        let col = match self.enc {
            Encoding::Utf8 => (off - start) as u32,
            Encoding::Utf16 => self.text[start..off].encode_utf16().count() as u32,
        };
        (line as u32, col)
    }

    /// The protocol range of the bytes `lo..hi`.
    pub fn range(&self, lo: usize, hi: usize) -> overrust_json::Json {
        use overrust_json::obj;
        let pos = |o: usize| {
            let (l, c) = self.position(o);
            obj([("line", l.into()), ("character", c.into())])
        };
        obj([("start", pos(lo)), ("end", pos(hi))])
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_line_index_agrees_with_position() {
        let t = "ab\r\nc\u{e9}d\rx\n\n\u{1f600}y";
        for enc in [Encoding::Utf8, Encoding::Utf16] {
            let li = LineIndex::new(t, enc);
            for off in 0..=t.len() {
                assert_eq!(li.position(off), position(t, off, enc), "{off}");
            }
        }
    }

    use super::*;

    #[test]
    fn every_line_break_the_protocol_names_ends_a_line() {
        let t = "a\rb\r\nc\nd";
        for (want, at) in [((0, 0), 0), ((1, 0), 2), ((2, 0), 5), ((3, 0), 7)] {
            assert_eq!(position(t, at, Encoding::Utf16), want);
            assert_eq!(offset(t, want.0, want.1, Encoding::Utf16), at);
        }
        // Past the end of a line is its end, before the break.
        assert_eq!(offset(t, 1, 9, Encoding::Utf8), 3);
        for (i, _) in t.char_indices() {
            let (l, c) = position(t, i, Encoding::Utf8);
            assert!(offset(t, l, c, Encoding::Utf8) <= i);
        }
    }

    #[test]
    fn positions_round_trip_in_both_encodings() {
        let t = "ab\nx😀y\n\nend";
        for enc in [Encoding::Utf8, Encoding::Utf16] {
            for (i, _) in t.char_indices() {
                let (l, c) = position(t, i, enc);
                assert_eq!(offset(t, l, c, enc), i, "{enc:?} {i}");
            }
        }
        // `y` is after a surrogate pair: column 3 in UTF-16, 5 in UTF-8.
        let y = t.find('y').unwrap();
        assert_eq!(position(t, y, Encoding::Utf16), (1, 3));
        assert_eq!(position(t, y, Encoding::Utf8), (1, 5));
        // Past the end of a line or the text: clamped.
        assert_eq!(offset(t, 0, 99, Encoding::Utf16), 2);
        assert_eq!(offset(t, 99, 0, Encoding::Utf16), t.len());
    }

    #[test]
    fn uris_and_paths() {
        if cfg!(windows) {
            let p = path_of_uri("file:///a%3A/My%20Dir/x.ovr").unwrap();
            assert_eq!(p, PathBuf::from("A:\\My Dir\\x.ovr"));
            assert_eq!(uri_of_path(&p), "file:///A:/My%20Dir/x.ovr");
            assert_eq!(path_of_uri(&uri_of_path(&p)), Some(p));
        } else {
            let p = path_of_uri("file:///home/a%20b/x.ovr").unwrap();
            assert_eq!(p, PathBuf::from("/home/a b/x.ovr"));
            assert_eq!(uri_of_path(&p), "file:///home/a%20b/x.ovr");
        }
        assert!(path_of_uri("untitled:1").is_none());
    }
}
