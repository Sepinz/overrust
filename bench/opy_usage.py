#!/usr/bin/env python3
"""How many corpus projects use each documented OverPy feature.

  python bench/opy_corpus.py   # fetch the corpus once
  python bench/opy_usage.py

For every feature of the compatibility matrix (docs/overpy-matrix.md) that
a text pattern can find, counts the projects of the corpus
(bench/opy_corpus.tsv) whose `.opy` files use it. OverPy's own repository
is left out: its tests use every feature on purpose, so they say nothing
about real-world use. The counts order the matrix's priorities; a pattern
can over-count (a word in a comment), never under-count a use written as
the documentation writes it.

Prints a table; results go to bench/out/opy_usage.json.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

BENCH = Path(__file__).resolve().parent
OWN = "Zezombye/overpy"

# feature: pattern (a regular expression over a whole file)
FEATURES = {
    "block comments": r"/\*",
    "@Event / @Condition annotations": r"@(Event|Condition)\b",
    "@Disabled": r"@Disabled\b",
    "@Delimiter": r"@Delimiter\b",
    "@NewPage": r"@NewPage\b",
    "@SuppressWarnings": r"@SuppressWarnings\b",
    "def subroutines": r"^def \w+\(",
    "globalvar / playervar": r"^(globalvar|playervar)\b",
    "variable initial values": r"^(globalvar|playervar) \w+( \d+)? *=",
    "keyword arguments": r"\w\(\s*[^()]*\b[a-z]\w*=[^=]",
    "switch": r"^\s*switch\b",
    "dictionary lookup": r"\}\s*\[",
    "do / while": r"^\s*do:",
    "goto and labels": r"^\s*goto\b",
    "goto loc+": r"goto\s+loc\b",
    "f-strings": r"\bf\"|\bf'",
    ".format()": r"\.format\(",
    "joined string literals": r"\"[ \t]+\"",
    "\\& string entities": r"\\&\w+;",
    "\\x / \\u escapes": r"\\[xu][0-9a-fA-F]",
    "l\"\" localized strings": r"\bl\"",
    "w\"\" fullwidth strings": r"\bw\"",
    "b\"\" big-letter strings": r"\bb\"",
    "c\"\" case-sensitive strings": r"\bc\"",
    "p\"\" plain strings": r"\bp\"",
    "#!setupTags": r"#!setupTags",
    "<fg> / <tx> tags": r"<(fg|tx|/fg)",
    "Texture enum": r"\bTexture\.",
    "#!include": r"#!include",
    "#!mainFile": r"#!mainFile",
    "#!suppressWarnings": r"#!suppressWarnings",
    "#!allowMacroRedeclaration": r"#!allowMacroRedeclaration",
    "#!debugElementCount": r"#!debugElementCount",
    "#!optimizeForSize / Strict / disable": r"#!(optimizeForSize|optimizeStrict|disableOptimizations)",
    "#!replace... directives": r"#!replace",
    "macro": r"^macro\b",
    "member macros": r"^macro [A-Z]\w*\.",
    "#!define": r"#!define\b",
    "__script__": r"__script__",
    "enum": r"^enum\b",
    "enum extending a built-in": r"^enum (Team|Hero|Color|Map|Gamemode|Button)\b",
    "len(Enum) / Enum.toArray()": r"\.toArray\(\)",
    "#!postCompileHook": r"#!postCompileHook",
    "#!rulePrefix": r"#!rulePrefix\b",
    "#!rulePrefixTemplate": r"#!rulePrefixTemplate",
    "ruleCondition": r"\bruleCondition\b|\bRULE_CONDITION\b",
    "compressed()": r"\bcompressed\(",
    "compress / decompress...()": r"\bcompress\(|\bdecompress(Numbers|Vectors)\(",
    "splitDictArray / tabular": r"\bsplitDictArray\(|\btabular\(",
    "2d / 3d array assignment": r"\]\[[^\]]+\]\s*=[^=]",
    "createCasedProgressBarIwt": r"createCasedProgressBarIwt",
    "spacesForString / strVisualLength": r"spacesFor(String|Length)|strVisualLength",
    "HudPosition.ACTUALLY_LEFT": r"ACTUALLY_LEFT",
    "hudHeader / hudSubheader / hudSubtext": r"\bhud(Header|Subheader|Subtext)\(",
    "chase()": r"\bchase\(",
    "async()": r"\basync\(",
    "debug()": r"\bdebug\(",
    "print()": r"(?<![\w.])print\(",
    "getEffectiveHero / getSign / hsl / log": r"getEffectiveHero|getSign\(|\bhsl\(|\blog\(",
    "timeToString / arrayToString / buttonToString": r"(time|array|button)ToString\(",
    "translations": r"#!translations|\b_\(|\bt\"",
    "settings {...}": r"^settings\b",
    "#!extension": r"#!extension",
}


def main() -> int:
    sys.path.insert(0, str(BENCH))
    import opy_corpus

    projects = [r for r, _, _ in opy_corpus.REPOS if r != OWN]
    texts: dict[str, str] = {}
    for repo in projects:
        d = opy_corpus.clone_dir(repo)
        if not d.exists():
            print(f"{repo}: not fetched (run bench/opy_corpus.py)", file=sys.stderr)
            continue
        texts[repo] = "\n".join(
            p.read_text(encoding="utf-8", errors="replace")
            for p in sorted(d.rglob("*.opy"))
            if ".git" not in p.parts
        )
    counts = {}
    for name, pat in FEATURES.items():
        rx = re.compile(pat, re.MULTILINE)
        counts[name] = sorted(r for r, t in texts.items() if rx.search(t))
    out = BENCH / "out" / "opy_usage.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps({"projects": len(texts), "features": counts}, indent=1), encoding="utf-8")
    print(f"{len(texts)} projects (OverPy's own repository left out)\n")
    print("| Feature | Projects |\n|---|---|")
    for name, users in sorted(counts.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        print(f"| {name} | {len(users)} |")
    return 0


if __name__ == "__main__":
    sys.exit(main())
