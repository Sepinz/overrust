"""A reducer: the smallest program it finds that still shows a finding.

First delta debugging over items (top-level declarations: a function, a rule, an impl, a global, with
their attributes), then over lines: runs of lines, then matched pairs of `{` and `}` lines, over and over.
Files that are not OverRust (a package's overrust.toml) are kept as they are. A line marked `//!`
stays: those lines set up the events and the comparison, and without them a wrong program may only look
wrong. What it returns is a hint for a reader; the saved original is the evidence."""

import time

KEEP = "//!"


def join(files, lines):
    out = {}
    for name, line in lines:
        out.setdefault(name, []).append(line)
    return {name: "\n".join(out.get(name, [])) + "\n" for name in files}


def partner(lines, i):
    """The line that closes the block line `i` opens, or None."""
    name, text = lines[i]
    if not text.split("//")[0].rstrip().endswith("{"):
        return None
    pad = len(text) - len(text.lstrip())
    for j in range(i + 1, len(lines)):
        if lines[j][0] != name:
            return None
        t = lines[j][1]
        if len(t) - len(t.lstrip()) == pad and t.strip():
            return j if t.split("//")[0].strip() == "}" else None
    return None


def attempts(lines):
    """Smaller candidates, the largest cuts first."""
    n = len(lines)
    free = [i for i in range(n) if not kept(*lines[i])]
    for i in free:                                  # a whole block
        j = partner(lines, i)
        if j is not None and not any(kept(*x) for x in lines[i:j + 1]):
            start = i - 1 if i and lines[i - 1][1].strip() == "#[subroutine]" else i
            yield lines[:start] + lines[j + 1:]
    size = max(1, len(free) // 2)
    while size:
        for k in range(0, len(free), size):
            cut = set(free[k:k + size])
            yield [x for i, x in enumerate(lines) if i not in cut]
        size //= 2
    for i in free:                                  # a block's two lines, its body kept
        j = partner(lines, i)
        if j is not None and not kept(*lines[j]):
            yield [x for k, x in enumerate(lines) if k not in (i, j)]


def kept(name, line):
    return line.endswith(KEEP) or not name.endswith(".ovr")


def items(lines):
    """The lines in groups, one per top-level item; an attribute or comment line goes with the next."""
    groups, current, depth = [], [], 0
    for i, (name, text) in enumerate(lines):
        if current and depth == 0 and lines[current[-1]][0] != name:
            groups.append(current)
            current = []
        current.append(i)
        code = text.split("//")[0]
        depth += code.count("{") - code.count("}")
        attribute = code.strip().startswith("#[") or not code.strip()
        if depth <= 0 and not attribute:
            depth = 0
            groups.append(current)
            current = []
    if current:
        groups.append(current)
    return groups


def ddmin(lines, shows, end):
    """Delta debugging over items: remove chunks of items, halving the chunks when none can go."""
    groups = [g for g in items(lines) if not any(kept(*lines[i]) for i in g)]
    n = 2
    while len(groups) >= 2 and time.monotonic() < end:
        size = max(1, len(groups) // n)
        chunks = [groups[k:k + size] for k in range(0, len(groups), size)]
        for c in chunks:
            if time.monotonic() >= end:
                break
            cut = {i for g in c for i in g}
            candidate = [x for i, x in enumerate(lines) if i not in cut]
            if shows(candidate):
                lines = candidate
                groups = [g for g in items(lines) if not any(kept(*lines[i]) for i in g)]
                n = max(n - 1, 2)
                break
        else:
            if size == 1:
                break
            n = min(len(groups), n * 2)
    return lines


def reduce(files, shows, seconds):
    """`shows(files)` says whether the finding is still there. Returns None when nothing could go."""
    end = time.monotonic() + seconds
    lines = [(name, x) for name, text in files.items() for x in text.splitlines() if x.strip()]
    if not shows(join(files, lines)):
        return None
    lines = ddmin(lines, lambda c: shows(join(files, c)), end)
    smaller = True
    while smaller and time.monotonic() < end:
        smaller = False
        for candidate in attempts(lines):
            if time.monotonic() >= end:
                break
            if len(candidate) < len(lines) and shows(join(files, candidate)):
                lines, smaller = candidate, True
                break
    return join(files, lines)
