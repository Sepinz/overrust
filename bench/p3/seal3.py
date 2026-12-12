"""Seal a pass folder: MANIFEST.sha256 over every file (sha256sum format, relative paths)."""
from __future__ import annotations

import hashlib
from pathlib import Path


def main(pd: Path) -> int:
    lines = []
    for f in sorted(p for p in pd.rglob("*") if p.is_file() and p.name != "MANIFEST.sha256"):
        lines.append(f"{hashlib.sha256(f.read_bytes()).hexdigest()} *{f.relative_to(pd).as_posix()}")
    (pd / "MANIFEST.sha256").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"sealed {len(lines)} files in {pd / 'MANIFEST.sha256'}")
    return 0
