#!/usr/bin/env python3
"""Fetch the real-world OverPy corpus into bench/competitors/opy-corpus/.

  python bench/opy_corpus.py            # clone or update every repository
  python bench/opy_corpus.py --list     # print the main files found
  python bench/opy_corpus.py --verify   # check every clone against the manifest
  python bench/opy_corpus.py --manifest # rewrite the licence hashes and dates

The projects, their pinned commits and their licences are listed in
bench/opy_corpus.tsv, the provenance manifest. A project is in the corpus
only if it carries an appropriate licence (an OSI-approved or public-domain
licence, checked at the pinned commit) or its authors have explicitly
permitted compatibility testing (`permission` column, with a link to where
they said so). Repositories without either are left out, even for local
tests. The clones live under the gitignored bench/competitors/; nothing
from them is committed to OverRust. Requires git.
"""
from __future__ import annotations

import csv
import datetime
import hashlib
import os
import subprocess
import sys
from pathlib import Path

BENCH = Path(__file__).resolve().parent
DEST = Path(os.environ.get("OVERRUST_BENCH_HOME", BENCH)) / "competitors" / "opy-corpus"
MANIFEST = BENCH / "opy_corpus.tsv"
COLUMNS = ["repo", "commit", "spdx", "licence_file", "licence_sha256", "permission", "checked"]

# Words that identify each licence in its text, for --verify.
LICENCE_WORDS = {
    "Apache-2.0": "Apache License",
    "BSD-2-Clause": "Redistribution and use in source and binary forms",
    "GPL-3.0": "GNU GENERAL PUBLIC LICENSE",
    "MIT": "Permission is hereby granted, free of charge",
    "Unlicense": "free and unencumbered software released into the public domain",
    "CC0-1.0": "CC0 1.0 Universal",
}


def manifest() -> list[dict[str, str]]:
    with MANIFEST.open(encoding="utf-8", newline="") as f:
        rows = [r for r in csv.DictReader((l for l in f if not l.startswith("#")), delimiter="\t")]
    for r in rows:
        if r["spdx"] not in LICENCE_WORDS and not r["permission"]:
            raise SystemExit(f"{r['repo']}: neither a known licence nor a recorded permission")
    return rows


# (owner/name, commit, SPDX licence), from the manifest.
REPOS = [(r["repo"], r["commit"], r["spdx"]) for r in manifest()]


def clone_dir(repo: str) -> Path:
    return DEST / repo.replace("/", "__")


def licence_problems(r: dict[str, str]) -> list[str]:
    """What does not match the manifest in the clone of `r`."""
    d = clone_dir(r["repo"])
    if not (d / ".git").exists():
        return ["not fetched"]
    head = subprocess.run(
        ["git", "rev-parse", "HEAD"], cwd=d, capture_output=True, text=True, check=True
    ).stdout.strip()
    out = []
    if head != r["commit"]:
        out.append(f"at {head[:10]}, manifest says {r['commit'][:10]}")
    lf = d / r["licence_file"]
    if not lf.exists():
        return out + [f"no {r['licence_file']}"]
    data = lf.read_bytes()
    if hashlib.sha256(data).hexdigest() != r["licence_sha256"]:
        out.append(f"{r['licence_file']} differs from the recorded one")
    words = LICENCE_WORDS.get(r["spdx"])
    text = " ".join(data.decode("utf-8", errors="replace").split())
    if words and words.lower() not in text.lower():
        out.append(f"{r['licence_file']} does not read as {r['spdx']}")
    return out


def write_manifest(rows: list[dict[str, str]]) -> None:
    today = datetime.date.today().isoformat()
    for r in rows:
        lf = clone_dir(r["repo"]) / r["licence_file"]
        if lf.exists():
            r["licence_sha256"] = hashlib.sha256(lf.read_bytes()).hexdigest()
            r["checked"] = today
    with MANIFEST.open("w", encoding="utf-8", newline="\n") as f:
        f.write(
            "# The OverPy compatibility corpus: one project per line, pinned by commit.\n"
            "# spdx: the licence at that commit; licence_sha256: its file, hashed.\n"
            "# permission: where the authors allowed compatibility testing, if the\n"
            "# licence alone does not. Fetched by bench/opy_corpus.py, never committed.\n"
        )
        w = csv.DictWriter(f, COLUMNS, delimiter="\t", lineterminator="\n")
        w.writeheader()
        w.writerows(rows)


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
    if "--manifest" in sys.argv:
        write_manifest(manifest())
        return 0
    if "--verify" in sys.argv:
        bad = 0
        for r in manifest():
            problems = licence_problems(r)
            bad += bool(problems)
            print(f"{'ok  ' if not problems else 'FAIL'} {r['repo']} ({r['spdx']})"
                  + "".join(f"\n     {p}" for p in problems))
        print(f"{len(REPOS) - bad} of {len(REPOS)} projects match the manifest")
        return 1 if bad else 0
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
