//! `compile --copy`: puts text on the system clipboard with the platform's
//! own tool, so that the toolchain needs no clipboard library. Not part of
//! the wasm build, which has no processes to start.

use std::borrow::Cow;
use std::io::Write;
use std::process::{Command, Stdio};

/// The environment variable that names the program to pipe the text to
/// instead of the platform's tools (for a clipboard this module does not
/// know, and for tests).
pub(crate) const TOOL_VAR: &str = "OVERRUST_CLIPBOARD";

/// A way to fill the clipboard: a program, its arguments, and how it wants
/// the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tool {
    pub(crate) program: Cow<'static, str>,
    pub(crate) args: &'static [&'static str],
    pub(crate) encoding: Encoding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    Utf8,
    /// UTF-16 with a byte order mark: what `clip.exe` reads without
    /// mangling text outside its code page.
    Utf16Bom,
}

const fn tool(program: &'static str, args: &'static [&'static str], e: Encoding) -> Tool {
    Tool {
        program: Cow::Borrowed(program),
        args,
        encoding: e,
    }
}

/// PowerShell's script: reads the text as UTF-8 from standard input.
const POWERSHELL: &[&str] = &[
    "-NoProfile",
    "-NonInteractive",
    "-Command",
    "[Console]::InputEncoding = [System.Text.Encoding]::UTF8; \
     Set-Clipboard -Value ([Console]::In.ReadToEnd())",
];

/// The tools to try, best first, on the system this is built for. On Linux
/// the Wayland tool comes first only when a Wayland session is running.
pub(crate) fn tools(wayland: bool) -> Vec<Tool> {
    use Encoding::{Utf8, Utf16Bom};
    if cfg!(windows) {
        vec![
            tool("powershell", POWERSHELL, Utf8),
            tool("pwsh", POWERSHELL, Utf8),
            tool("clip.exe", &[], Utf16Bom),
        ]
    } else if cfg!(target_os = "macos") {
        vec![tool("pbcopy", &[], Utf8)]
    } else {
        let wl = tool("wl-copy", &[], Utf8);
        let x = [
            tool("xclip", &["-selection", "clipboard"], Utf8),
            tool("xsel", &["--clipboard", "--input"], Utf8),
        ];
        let mut v = Vec::new();
        if wayland {
            v.push(wl);
            v.extend(x);
        } else {
            v.extend(x);
            v.push(wl);
        }
        v
    }
}

/// The bytes a tool is given for `text`.
fn bytes(text: &str, e: Encoding) -> Vec<u8> {
    match e {
        Encoding::Utf8 => text.as_bytes().to_vec(),
        Encoding::Utf16Bom => std::iter::once(0xFEFFu16)
            .chain(text.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect(),
    }
}

/// Runs one tool with the text on its standard input; what it prints goes
/// to `out` (a clipboard tool prints nothing, and some keep their output
/// open while they serve the clipboard, so it is never read).
fn pipe_to(tool: &Tool, text: &str, out: Stdio) -> Result<(), String> {
    let mut child = Command::new(&*tool.program)
        .args(tool.args)
        .stdin(Stdio::piped())
        .stdout(out)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let written = child
        .stdin
        .take()
        .ok_or("no standard input")?
        .write_all(&bytes(text, tool.encoding));
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("it exited with {status}"));
    }
    written.map_err(|e| e.to_string())
}

/// Puts `text` on the clipboard with the first tool that works. Returns the
/// tool's name, or why none did.
pub(crate) fn copy(text: &str) -> Result<String, String> {
    if let Some(p) = std::env::var_os(TOOL_VAR).filter(|v| !v.is_empty()) {
        let p = p.to_string_lossy().into_owned();
        let t = Tool {
            program: Cow::Owned(p.clone()),
            args: &[],
            encoding: Encoding::Utf8,
        };
        return pipe_to(&t, text, Stdio::null())
            .map(|()| p.clone())
            .map_err(|e| format!("`{p}` (from {TOOL_VAR}) failed: {e}"));
    }
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    copy_with(&tools(wayland), text)
}

/// [`copy`] with the tools to try given.
pub(crate) fn copy_with(tools: &[Tool], text: &str) -> Result<String, String> {
    let mut tried = Vec::new();
    for t in tools {
        match pipe_to(t, text, Stdio::null()) {
            Ok(()) => return Ok(t.program.to_string()),
            Err(e) => tried.push(format!("`{}`: {e}", t.program)),
        }
    }
    let hint = if cfg!(windows) || cfg!(target_os = "macos") {
        "the system's own tool is missing"
    } else {
        "install wl-clipboard (`wl-copy`), `xclip` or `xsel`"
    };
    Err(format!(
        "no clipboard tool worked ({}); {hint}, or write the output to a file with `-o`",
        tried.join("; ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_text_starts_with_a_byte_order_mark() {
        assert_eq!(
            bytes("hi", Encoding::Utf16Bom),
            [0xFF, 0xFE, b'h', 0, b'i', 0]
        );
        assert_eq!(bytes("hi", Encoding::Utf8), b"hi");
    }

    #[test]
    fn every_system_has_a_tool_to_try() {
        for wayland in [false, true] {
            assert!(!tools(wayland).is_empty());
        }
        if cfg!(all(unix, not(target_os = "macos"))) {
            assert_eq!(tools(true)[0].program, "wl-copy");
            assert_eq!(tools(false)[0].program, "xclip");
        }
    }

    #[test]
    fn without_a_tool_the_error_names_each_one_tried() {
        let none = [
            tool("overrust-no-such-tool-a", &[], Encoding::Utf8),
            tool("overrust-no-such-tool-b", &[], Encoding::Utf8),
        ];
        let e = copy_with(&none, "x").unwrap_err();
        assert!(e.contains("no clipboard tool worked"), "{e}");
        assert!(e.contains("overrust-no-such-tool-a"), "{e}");
        assert!(e.contains("overrust-no-such-tool-b"), "{e}");
        assert!(copy_with(&[], "x").is_err());
    }

    #[test]
    fn the_text_reaches_the_tool_that_works() {
        // `sort` reads standard input and writes it back sorted: one line
        // comes back as it went in. It stands for a clipboard.
        let file = std::env::temp_dir().join(format!("overrust-clip-{}.txt", std::process::id()));
        let out = std::fs::File::create(&file).unwrap();
        let sort = tool("sort", &[], Encoding::Utf8);
        pipe_to(&sort, "workshop text", Stdio::from(out)).unwrap();
        let got = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_file(&file);
        assert_eq!(got.trim(), "workshop text");
        // A tool that fails is passed over for the next.
        let bad = tool("overrust-no-such-tool", &[], Encoding::Utf8);
        assert!(copy_with(&[bad], "x").is_err());
    }
}
