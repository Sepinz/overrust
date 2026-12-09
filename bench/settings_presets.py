#!/usr/bin/env python3
"""Write the settings presets that tell every setting apart in a copy.

The game writes a copied settings block in the client's text language,
each block's entries sorted by their translated names, and many entries
share a value (every ability switch is `Disabled`). One copy per language
cannot say which translated line is which English one. These presets can:
in each block, entry k (counted from 1, in the English copy's order) is
written in preset i only when bit i of k is set. A setting left out takes
its default and is not copied, so each entry's presence across the presets
is a number no other entry of its block has.

  python bench/settings_presets.py ENGLISH_COPY OUT_DIR

ENGLISH_COPY is an English Copy Settings text (the 2026-12-08 sitting's
`observed/en-US-preset.txt`); OUT_DIR gets `preset-1.txt` .. `preset-N.txt`,
N the bits the largest block needs. Kept in every preset: the
description, block headers, hero and map lists. Left out of every preset:
lines the game writes but does not import (OMIT).
"""

import sys
from pathlib import Path

# (block header, setting) pairs the game exports but refuses on import.
# None so far: the refusals of the 2026-12-08 sitting (NOTES.md) were the
# switch values below, not the settings.
OMIT: set[tuple[str, str]] = set()

# Mode and hero switches: the game exports `Enabled`/`Disabled` (and `Yes`)
# but imports only `On`/`Off` there ("Expected a game mode setting",
# 2026-12-09 sitting). The copy of the imported preset writes them as the
# export does again.
MODE_SWITCH = {"Enabled": "On", "Disabled": "Off", "Yes": "On", "No": "Off"}
# Settings that take `Enabled`/`Disabled` as choices of a list, not a
# switch: written as exported.
NOT_SWITCH = {"Spawn Health Packs"}


def entry(line: str):
    """The (key, value) of a `Key: Value` line, else None. A key may hold
    `: ` (hero ability names), so the value is after the last one."""
    s = line.strip()
    if s.startswith('"'):
        return None
    if s.endswith(":"):
        return s[:-1], ""
    k = s.rfind(": ")
    return (s[:k], s[k + 2 :]) if k > 0 else None


def presets(text: str) -> list[str]:
    lines = text.lstrip("﻿").replace("\r\n", "\n").split("\n")
    # Only the settings block: from `settings` to its closing brace.
    body, depth = [], 0
    for i, line in enumerate(lines):
        s = line.strip()
        body.append(line)
        if s == "{":
            depth += 1
        elif s == "}":
            depth -= 1
            if depth == 0:
                break
    # Number each entry within its block.
    codes: list[int | None] = []
    stack: list[list] = []  # [header, count]
    last = None
    for idx, line in enumerate(body):
        s = line.strip()
        nxt = body[idx + 1].strip() if idx + 1 < len(body) else ""
        if s == "{":
            stack.append([last, 0])
            codes.append(None)
            continue
        if s == "}":
            stack.pop()
            codes.append(None)
            continue
        last = s
        kv = None if nxt == "{" else entry(line)
        if kv is None or not stack or kv[0] == "Description":
            codes.append(None)
            continue
        if kv[1] == "" or (stack[-1][0], kv[0]) in OMIT:
            codes.append(0)
            continue
        if len(stack) >= 3 and stack[1][0] in ("modes", "heroes") and kv[1] in MODE_SWITCH and kv[0] not in NOT_SWITCH:
            body[idx] = line[: len(line) - len(kv[1])] + MODE_SWITCH[kv[1]]
        stack[-1][1] += 1
        codes.append(stack[-1][1])
    bits = max(c for c in codes if c is not None).bit_length()
    out = []
    for i in range(bits):
        keep = [
            line
            for line, c in zip(body, codes)
            if c is None or (c >> i) & 1
        ]
        out.append("\n".join(keep) + "\n")
    return out


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    src, dst = Path(sys.argv[1]), Path(sys.argv[2])
    dst.mkdir(parents=True, exist_ok=True)
    texts = presets(src.read_text(encoding="utf-8-sig"))
    for i, t in enumerate(texts, 1):
        (dst / f"preset-{i}.txt").write_text(t, encoding="utf-8", newline="\n")
    print(f"{len(texts)} presets in {dst}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
