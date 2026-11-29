#!/usr/bin/env python3
"""Fetch the real-world OverPy corpus into bench/competitors/opy-corpus/.

  python bench/opy_corpus.py            # clone or update every repository
  python bench/opy_corpus.py --list     # print the main files found

Every repository is pinned to a commit and carries an OSI-approved licence,
checked through the GitHub licence API on 2026-11-29. Repositories without a
licence are left out on purpose: their code may not be copied, even for tests.
The clones live under the gitignored bench/competitors/; nothing from them
is committed to OverRust. Requires git.
"""
from __future__ import annotations

import subprocess
import sys
from pathlib import Path

BENCH = Path(__file__).resolve().parent
DEST = BENCH / "competitors" / "opy-corpus"

# (owner/name, commit, SPDX licence)
REPOS = [
    ("OWBastion/plants-vs-zombies", "fda2b9a1134bff0744e54fff242c0988033f0f09", "Apache-2.0"),
    ("OWBastion/Bastion", "d2ffba5847fef76147a5481b59a8d72c8050f039", "Apache-2.0"),
    ("KeiiKaruizawa/ow2-april-fools", "170546146d55ea81019a084bab0e1bd8e0f7e2fc", "BSD-2-Clause"),
    ("Overwatch-1-Classic/ow1_classic", "66d80ac354d7a08ea7501e243024133ad8103f5f", "BSD-2-Clause"),
    ("LeSqueed/FSJQS-6v6", "e9075c5586ef2b8f2f85190c54c75eac20e827a7", "BSD-2-Clause"),
    ("Overwatch-1-Emulator/ow1-emulator", "bf84dae72f4621cb35cad19fa643ad2cac4b73d2", "BSD-2-Clause"),
    ("6v6-Adjustments/6v6-adjustments", "624480db6b7494f8bd5f3ab68fbb7e96a7726702", "BSD-2-Clause"),
    ("bkan0n/workshop-skills", "2888ff7b462d7063454c0b06fedf8c95367ad3b5", "GPL-3.0"),
    ("WallerTrevor/zombies", "450aff2eeef26d7676c206583794b0f8dabfb379", "GPL-3.0"),
    ("anyingiit/ow-ahehn", "65e9dffa8b76437be4084074654668f67a93a65b", "MIT"),
    ("sanykey/Overwatch-Zombie-Survival-Missions-Reforged", "222c3127fbde484a688cb0176d74fc1f12cb00ee", "MIT"),
    ("ballhallaa/ballkour", "41e0cc3d4ac9c5a3d7b0bfe5c5e50995278f4899", "MIT"),
    ("Zezombye/overpy", "9a683a0d3909ec2d94ed0146eb387451c2a16a53", "GPL-3.0"),
    ("CaptCaptain/SurviveTheDisastersOW", "22705aaf3f947dc460414bf13e1d8151653ea4c5", "BSD-2-Clause"),
    ("VivareVeritas/overformat", "7f7d31a5d286909a37101c5808c62bc60389f66d", "GPL-3.0"),
    ("nebulaOW/parkour-framework", "dd6079b9ebc5185b4b4a48aa72fabc5679694ac7", "MIT"),
    ("Equivocatorrr/Pick-Your-Boss-Battle", "93b520443ef3721f0a91b77b67174bd6cb52ba2d", "MIT"),
    ("haysidney/OverwatchWorkshop", "8aec0c56c2df2a9d1b50074f3811b008e5ebf0fa", "MIT"),
    ("Bluscream/ow-rules", "489a3f99029ad4117967a6bb64240a202f1a584b", "Unlicense"),
    ("Zomg15/utils", "179472d026f9ffcd42dffbaa06c0afd7b4a1a8ce", "CC0-1.0"),
]


def git(*args: str, cwd: Path | None = None) -> None:
    subprocess.run(["git", *args], cwd=cwd, check=True, stdout=subprocess.DEVNULL)


def fetch(repo: str, sha: str) -> Path:
    d = DEST / repo.replace("/", "__")
    if not (d / ".git").exists():
        d.mkdir(parents=True, exist_ok=True)
        git("init", "-q", cwd=d)
        git("remote", "add", "origin", f"https://github.com/{repo}.git", cwd=d)
    git("fetch", "-q", "--depth", "1", "origin", sha, cwd=d)
    git("checkout", "-q", "--force", sha, cwd=d)
    return d


def main_files(d: Path) -> list[Path]:
    """The files that compile on their own: each declares `#!mainFile` for
    none (it is the main file) or is included by no other file."""
    opy = [p for p in d.rglob("*.opy") if ".git" not in p.parts]
    mains = []
    for p in opy:
        head = p.read_text(encoding="utf-8", errors="replace")[:4000]
        # A file that names another as its main file is a part, not a program.
        if any(l.strip().startswith("#!mainFile") for l in head.splitlines()):
            continue
        mains.append(p)
    # Of the rest, keep those that include others or carry settings: a
    # lone helper with neither is usually included from a main file.
    roots = [
        p for p in mains
        if "#!include" in p.read_text(encoding="utf-8", errors="replace")
        or "settings" in p.read_text(encoding="utf-8", errors="replace")[:20000]
    ]
    return roots or mains


def main() -> int:
    listing = "--list" in sys.argv
    for repo, sha, lic in REPOS:
        d = DEST / repo.replace("/", "__")
        if not listing:
            print(f"fetch {repo} @ {sha[:10]} ({lic})")
            d = fetch(repo, sha)
        if d.exists():
            for m in main_files(d):
                print(f"  {m.relative_to(DEST)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
