"""A line reducer: the smallest set of lines it finds that still shows a finding.

It removes runs of lines, then matched pairs of `{` and `}` lines, over and over. A line marked `//!`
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
    free = [i for i in range(n) if not lines[i][1].endswith(KEEP)]
    for i in free:                                  # a whole block
        j = partner(lines, i)
        if j is not None and not any(x[1].endswith(KEEP) for x in lines[i:j + 1]):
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
        if j is not None and not lines[j][1].endswith(KEEP):
            yield [x for k, x in enumerate(lines) if k not in (i, j)]


def reduce(files, shows, seconds):
    """`shows(files)` says whether the finding is still there. Returns None when nothing could go."""
    end = time.monotonic() + seconds
    lines = [(name, x) for name, text in files.items() for x in text.splitlines() if x.strip()]
    if not shows(join(files, lines)):
        return None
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
