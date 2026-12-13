#!/usr/bin/env python3
"""Aggregate gdb `bt` blocks (one per allocation) by the first frames in our
crates: alloc_sites.py gdb.out [DEPTH]."""
import re, sys, collections
txt = open(sys.argv[1], errors="replace").read()
depth = int(sys.argv[2]) if len(sys.argv) > 2 else 2
blocks = re.split(r"(?m)^(?=#0 )", txt)
c = collections.Counter(); n = 0
for b in blocks:
    if not b.startswith("#0"): continue
    n += 1
    ours = []
    for line in b.splitlines():
        m = re.match(r"#\d+\s+(?:0x[0-9a-f]+ in )?(\S.*?) \(\) at (.*)", line)
        if not m: continue
        fn, loc = m.groups()
        if "crates" in loc and "overrust" in loc.lower():
            f = re.sub(r"<.*", "", fn)
            ours.append(f"{f}@{loc.split('crates')[-1].replace(chr(92),'/')}")
        if len(ours) == depth: break
    c[" <- ".join(ours) or "(none)"] += 1
print(n, "allocations")
for k, v in c.most_common(40): print(f"{100*v/n:5.1f}% {v:7d} {k[:260]}")
