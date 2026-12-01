"""Compares the lobby settings OverRust writes for OverPy programs with the
ones OverPy writes, over the corpus (black-box: only outputs are read).

    python bench/opy_settings_diff.py [--show N]

For every corpus `.opy` file with a `settings` block, both compilers
compile it; the `settings { ... }` blocks of the two outputs are compared
line by line, ignoring the order of lines within a block (the game reads
them in any order). Files OverPy refuses are skipped. Exits 1 when a block
differs.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parent
CORPUS = BENCH / "competitors" / "opy-corpus"
PKG = BENCH / "competitors" / "overpy" / "node_modules" / "overpy"
EXE = ROOT / "target" / "l" / "release" / "overrust.exe"
if not EXE.exists():
    EXE = ROOT / "target" / "release" / ("overrust.exe" if sys.platform == "win32" else "overrust")

NODE = r"""
const path = require("node:path"), fs = require("node:fs"), rl = require("node:readline");
(async () => {
  const opy = require(path.resolve(process.argv[2]));
  await opy.readyPromise;
  for await (const f of rl.createInterface({ input: process.stdin })) {
    if (!f.trim()) continue;
    let out;
    try {
      const src = fs.readFileSync(f, "utf8");
      const r = await opy.compile(src, "en-US", path.dirname(path.resolve(f)) + path.sep, path.basename(f));
      out = { f, text: typeof r === "string" ? r : r.result };
    } catch (e) { out = { f, error: String(e && e.message ? e.message : e).slice(0, 200) }; }
    process.stdout.write(JSON.stringify(out) + "\n");
  }
})();
"""


def settings_block(text: str) -> list[str] | None:
    """The `settings` block of Workshop text, as `path > line` entries."""
    m = re.search(r"^settings\s*\{", text, re.M)
    if not m:
        return None
    out, stack, prev, depth = [], [], None, 0
    for raw in text[m.end():].splitlines():
        l = raw.strip()
        if not l:
            continue
        if l == "{":
            if prev is not None:
                out.pop()
                stack.append(prev)
            prev = None
            depth += 1
            continue
        if l == "}":
            if depth == 0:
                break
            depth -= 1
            # An empty block is still a line of its own.
            if stack:
                out.append(" > ".join(stack) + " > {}")
                stack.pop()
            continue
        prev = l
        out.append(" > ".join([*stack, l]))
    return sorted(out)


def main() -> None:
    show = int(sys.argv[sys.argv.index("--show") + 1]) if "--show" in sys.argv else 5
    files = [
        p for p in sorted(CORPUS.rglob("*.opy"))
        if re.search(r"^settings\b", p.read_text(encoding="utf-8", errors="replace"), re.M)
    ]
    script = BENCH / ".opy_compile_many.js"
    script.write_text(NODE, encoding="utf-8")
    try:
        p = subprocess.run(
            ["node", str(script), str(PKG)],
            input="\n".join(str(f) for f in files),
            capture_output=True, text=True, encoding="utf-8", errors="replace",
        )
    finally:
        script.unlink()
    theirs = {}
    # OverPy prints its warnings to standard output too: a result is a
    # line of its own that starts with the marker.
    for line in p.stdout.splitlines():
        i = line.find('{"f":')
        if i >= 0:
            try:
                r = json.loads(line[i:])
            except json.JSONDecodeError:
                continue
            theirs[r["f"]] = r
    same = differ = skipped = 0
    refused: list[Path] = []
    shown = 0
    for f in files:
        r = theirs.get(str(f), {})
        want = settings_block(r.get("text", "")) if "text" in r else None
        if want is None:
            skipped += 1
            continue
        q = subprocess.run(
            [str(EXE), "compile", str(f), "-o", "-", "-q", "--color", "never"],
            capture_output=True, text=True, encoding="utf-8", errors="replace",
        )
        if q.returncode != 0:
            # Refused for something else: reported by bench/opy_diff.py.
            refused.append(f)
            continue
        got = settings_block(q.stdout) or []
        if got == want:
            same += 1
            continue
        differ += 1
        if shown < show:
            shown += 1
            print(f"--- {f.relative_to(CORPUS)}")
            for l in sorted(set(want) - set(got))[:8]:
                print(f"  overpy:   {l}")
            for l in sorted(set(got) - set(want))[:8]:
                print(f"  overrust: {l}")
    print(
        f"{same} same, {differ} differ; {len(refused)} refused by OverRust for other "
        f"reasons, {skipped} skipped (OverPy wrote no settings)"
    )
    for f in refused:
        print(f"  refused: {f.relative_to(CORPUS)}")
    sys.exit(1 if differ else 0)


if __name__ == "__main__":
    main()
