#!/usr/bin/env python3
"""Writes docs/std.md from the standard library's sources: each module's
`//!` comment, and each `pub` item's signature with its `///` comment.

Usage: python bench/std_doc.py [--check]
With --check, fails if docs/std.md is out of date (CI).
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STD = ROOT / "crates" / "overrust-compiler" / "std"
OUT = ROOT / "docs" / "std.md"

HEAD = """# The standard library

`std` is built into the compiler: it works offline and in the browser, and
always matches the compiler reading it. A module is loaded only when a
program names it, and like any package it costs only what the program
reaches: functions are inlined, and std declares **no variables and no
rules**. The program declares its state with std's types; std gives the
logic.

```rust
use std::timer::Cooldown;
use std::math::clamp;

player dash: Cooldown = Cooldown::ready();

rule "Dash" on each_player when is_button_held(event_player(), Button::Ability1) && dash.is_ready() {
    dash.start(6);
}
```

Each module has tests that run in the simulator
(`crates/overrust-compiler/std/tests`). This page is generated from the
sources by `bench/std_doc.py`.

What one call of each function costs (elements, variables, strings, and
slots of the game's text and entity pools) is in [std-costs.md](std-costs.md).

"""


def prose(doc: list[str]) -> str:
    """A doc comment as one line, without its code examples."""
    text, code = [], False
    for line in doc:
        if line.strip().startswith("```"):
            code = not code
        elif line.strip() and not code:
            text.append(line)
    return " ".join(text)


def joined_lines(src: str):
    """The source's lines, with a signature written over several lines
    (`pub fn effect(` ... `) -> Self {`) joined into one, its whitespace
    collapsed as `src/stdcosts.rs` does for the cost table."""
    pending: list[str] = []
    for line in src.splitlines():
        if pending:
            pending.append(line)
            if line.strip().startswith(")"):
                sig = " ".join(" ".join(pending).split())
                yield sig.replace("( ", "(").replace(", )", ")")
                pending = []
            continue
        s = line.strip()
        if (s.startswith("pub fn") or s.startswith("fn ")) and s.endswith("("):
            pending.append(line)
            continue
        yield line
    yield from pending


def items(src: str):
    """(signature, doc) for each pub item, in order, with impl context."""
    out = []
    doc: list[str] = []
    impl = None
    for line in joined_lines(src):
        s = line.strip()
        if s.startswith("///"):
            doc.append(s[3:].strip())
            continue
        m = re.match(r"impl(?:<[^>]*>)?\s+(\w+)", s)
        if m:
            impl = m.group(1)
            doc = []
            continue
        if line.startswith("}"):
            impl = None
        m = re.match(r"pub trait\s+(\w+)", s)
        if m:
            out.append(("type", s.rstrip("{").strip()[4:], prose(doc)))
            impl = m.group(1)
            doc = []
            continue
        if impl and s.startswith("fn ") and s.endswith(";"):
            out.append(("method", f"{impl}::" + s.rstrip(";"), prose(doc)))
        if s.startswith("pub "):
            sig = s.rstrip("{").strip()
            if sig.startswith("pub struct") or sig.startswith("pub enum") or sig.startswith("pub const"):
                out.append(("type", sig[4:].rstrip(";"), prose(doc)))
            elif sig.startswith("pub fn"):
                name = sig[4:]
                out.append(("method" if impl else "fn", (f"{impl}::" if impl else "") + name, prose(doc)))
        if s and not s.startswith("///"):
            doc = []
    return out


def module_doc(src: str) -> str:
    lines = []
    for line in src.splitlines():
        if line.startswith("//!"):
            lines.append(line[3:][1:] if line[3:].startswith(" ") else line[3:])
        elif line.strip():
            break
    return "\n".join(lines).strip()


def render() -> str:
    parts = [HEAD]
    mods = sorted(p for p in STD.glob("*.ovr"))
    parts.append("| Module | What it is for |\n|---|---|\n")
    for p in mods:
        first = module_doc(p.read_text(encoding="utf-8")).split("\n\n")[0].replace("\n", " ")
        parts.append(f"| [`std::{p.stem}`](#stdmod-{p.stem}) | {first} |\n")
    for p in mods:
        src = p.read_text(encoding="utf-8")
        parts.append(f"\n<a id=\"stdmod-{p.stem}\"></a>\n## `std::{p.stem}`\n\n{module_doc(src)}\n\n")
        for kind, sig, doc in items(src):
            parts.append(f"* `{sig}`" + (f": {doc}" if doc else "") + "\n")
    return "".join(parts)


def main():
    text = render()
    if "--check" in sys.argv:
        if OUT.read_text(encoding="utf-8") != text:
            sys.exit("docs/std.md is out of date: run python bench/std_doc.py")
        return
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
