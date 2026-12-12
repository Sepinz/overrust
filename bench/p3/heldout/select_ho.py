#!/usr/bin/env python3
"""Select the held-out corpus HO-1 by the rule in PREREG.md.

  python bench/p3/heldout/select_ho.py

Reads the frozen survey snapshots, applies the eligibility rule, fetches each eligible
repository at the head of its default branch into C:/OverRust-durable/heldout/clones,
picks the programs, removes duplicates and near duplicates of the development corpus,
caps each repository, and writes the manifest (outside Git). The manifest's SHA-256 is
printed for FROZEN.md.

The program texts are read only by this script (hashes, line sets, marker regexes); no
content is printed.
"""
from __future__ import annotations

import hashlib
import json
import re
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
sys.path.insert(0, str(REPO / "bench"))
import opy_corpus  # noqa: E402  (the development corpus's main-file rule and manifest)

EVID = Path("C:/OverRust-durable/evidence/phase3-heldout")
SURVEY = EVID / "survey"
CLONES = Path("C:/OverRust-durable/heldout/clones")
DEV_CLONES = REPO / "bench" / "competitors" / "opy-corpus"
NOTES = Path("C:/Users/jackn/AppData/Local/Claude-Data/claude_pzs8sxrjxfjjc/side-session-notes")

LICENCES = {"MIT", "MIT-0", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "0BSD", "ISC", "Zlib",
            "BSL-1.0", "GPL-2.0", "GPL-3.0", "LGPL-2.1", "LGPL-3.0", "AGPL-3.0", "MPL-2.0",
            "EPL-2.0", "Artistic-2.0", "Unlicense", "CC0-1.0"}
EXCLUDED_OWNERS = {"wrightkit", "itsdeltin", "sepinz"}
WS_EXT = {".ow", ".txt", ".workshop", ".owc"}
CAP = 6
MAX_BYTES = 2 * 1024 * 1024

RE_RULE = re.compile(r'\brule\s*\(\s*"')
RE_EVENT = re.compile(r'\bevent\s*\{')
RE_BODY = re.compile(r'\b(actions|conditions)\s*\{')
RE_EN_EVENT = re.compile(r'Ongoing - |\bPlayer [A-Z]|\bSubroutine\b')
RE_URL = re.compile(r'github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)')


CACHE = EVID / "gh-cache"
NAME = "HO-1"  # select_ho2.py sets "HO-2" (and the paths above)


def gh_json(path: str, tries: int = 6):
    CACHE.mkdir(parents=True, exist_ok=True)
    cf = CACHE / (hashlib.sha256(path.encode()).hexdigest() + ".json")
    if cf.exists():
        return json.loads(cf.read_text(encoding="utf-8"))
    v = _gh_json(path, tries)
    cf.write_text(json.dumps(v), encoding="utf-8")
    return v


def _gh_json(path: str, tries: int = 6):
    for a in range(tries):
        p = subprocess.run(["gh", "api", path], capture_output=True, text=True, encoding="utf-8")
        if p.returncode == 0:
            return json.loads(p.stdout)
        if "Not Found" in p.stderr or "409" in p.stderr or "404" in p.stderr:
            return None
        time.sleep(20 * (a + 1))
    raise RuntimeError(f"gh api {path}: {p.stderr[:200]}")


def candidates() -> set[str]:
    out = {r["repo"] for r in json.loads((SURVEY / "code-extension-opy.json").read_text())}
    rs = json.loads((SURVEY / "repo-search.json").read_text())["queries"]
    out |= {r["fullName"] for v in rs.values() for r in v}
    return out


def referenced() -> set[str]:
    """Every github.com/owner/name named in development material."""
    names: set[str] = set()
    files = subprocess.run(["git", "ls-files"], cwd=REPO, capture_output=True, text=True,
                           encoding="utf-8").stdout.splitlines()
    paths = [REPO / f for f in files]
    paths += [p for p in Path("C:/OverRust-durable/evidence").rglob("*")
              if p.suffix in {".md", ".txt", ".json", ".jsonl", ".tsv"} and not any(part.startswith("phase3-heldout") for part in p.parts)]
    paths += list(NOTES.rglob("*.md"))
    for p in paths:
        try:
            if p.stat().st_size > 20_000_000:
                continue
            t = p.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        names |= {m.rstrip(".").removesuffix(".git").lower() for m in RE_URL.findall(t)}
    return names


def norm_lines(t: str) -> list[str]:
    return [" ".join(l.split()) for l in t.splitlines() if l.strip()]


def text_key(t: str) -> tuple[str, frozenset[str]]:
    ls = norm_lines(t)
    return hashlib.sha256("\n".join(ls).encode()).hexdigest(), frozenset(l for l in ls if len(l) >= 20)


def near_dup(lines: frozenset[str], others: list[frozenset[str]]) -> bool:
    if not lines:
        return False
    return any(len(lines & o) / len(lines) >= 0.5 for o in others if o)


def dev_texts() -> tuple[set[str], list[frozenset[str]]]:
    hashes, sets = set(), []
    for p in DEV_CLONES.rglob("*"):
        if ".git" in p.parts or not p.is_file() or p.suffix.lower() not in {".opy", ".ow", ".txt", ".workshop", ".owc"}:
            continue
        if p.stat().st_size > MAX_BYTES:
            continue
        h, s = text_key(p.read_text(encoding="utf-8", errors="replace"))
        hashes.add(h)
        sets.append(s)
    return hashes, sets


def fetch(full: str, branch: str) -> tuple[Path, str]:
    d = CLONES / full.replace("/", "__")
    if not (d / ".git").exists():
        d.mkdir(parents=True, exist_ok=True)
        subprocess.run(["git", "init", "-q"], cwd=d, check=True)
        subprocess.run(["git", "remote", "add", "origin", f"https://github.com/{full}.git"], cwd=d, check=True)
    subprocess.run(["git", "fetch", "-q", "--depth", "1", "origin", branch], cwd=d, check=True)
    if subprocess.run(["git", "checkout", "-q", "--force", "FETCH_HEAD"], cwd=d).returncode != 0:
        # A path Windows cannot create (e.g. a folder ending in a space): check out only the
        # candidate file types and licence files, which is all the selection reads.
        names = subprocess.run(["git", "ls-tree", "-r", "--name-only", "FETCH_HEAD"], cwd=d, capture_output=True,
                               text=True, encoding="utf-8", check=True).stdout.splitlines()
        bad = re.compile(r'[<>:"|?*]|[ .]$')
        keep = [n for n in names
                if not any(bad.search(part) for part in n.split("/"))
                and (Path(n).suffix.lower() in WS_EXT | {".opy"} or "/" not in n and n.lower().startswith(
                    ("license", "licence", "copying", "unlicense")))]
        # Write those files straight from the object store; no checkout (git refuses any
        # checkout of a tree holding a path Windows cannot create).
        for n in keep:
            data = subprocess.run(["git", "cat-file", "blob", f"FETCH_HEAD:{n}"], cwd=d, capture_output=True,
                                  check=True).stdout
            dest = d / n
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)
        sha = subprocess.run(["git", "rev-parse", "FETCH_HEAD"], cwd=d, capture_output=True, text=True).stdout.strip()
        return d, sha
    sha = subprocess.run(["git", "rev-parse", "HEAD"], cwd=d, capture_output=True, text=True).stdout.strip()
    return d, sha


def ws_program(t: str) -> bool:
    return (bool(RE_RULE.search(t)) and bool(RE_EVENT.search(t)) and bool(RE_BODY.search(t))
            and bool(RE_EN_EVENT.search(t)) and len(RE_RULE.findall(t)) >= 3)


def main() -> int:
    EVID.mkdir(parents=True, exist_ok=True)
    log: dict[str, str] = {}
    dev_repos = {r["repo"].lower() for r in opy_corpus.manifest()}
    refs = referenced()
    (EVID / "referenced-repos.json").write_text(json.dumps(sorted(refs), indent=0))
    cands = sorted(candidates())
    eligible = []
    for full in cands:
        low = full.lower()
        if low.split("/")[0] in EXCLUDED_OWNERS:
            log[full] = "excluded owner"; continue
        if low in dev_repos:
            log[full] = "development corpus"; continue
        if low in refs:
            log[full] = "named in development material"; continue
        meta = gh_json(f"repos/{full}")
        if meta is None:
            log[full] = "not found"; continue
        if meta.get("fork"):
            log[full] = "fork"; continue
        spdx = (meta.get("license") or {}).get("spdx_id") or "none"
        if spdx not in LICENCES:
            log[full] = f"licence {spdx}"; continue
        tree = gh_json(f"repos/{full}/git/trees/{meta['default_branch']}?recursive=1")
        blobs = [b for b in (tree or {}).get("tree", []) if b.get("type") == "blob"]
        if not any(Path(b["path"]).suffix.lower() in WS_EXT | {".opy"} and b.get("size", 0) <= MAX_BYTES
                   for b in blobs):
            log[full] = "no candidate files"; continue
        eligible.append((full, meta["default_branch"], spdx))
    dev_hashes, dev_sets = dev_texts()
    seen_hashes: set[str] = set()
    seen_sets: list[frozenset[str]] = []
    pool = []
    for full, branch, spdx in eligible:
        d, commit = fetch(full, branch)
        lic = gh_json(f"repos/{full}/license") or {}
        lic_path = lic.get("path", "")
        lic_sha = hashlib.sha256((d / lic_path).read_bytes()).hexdigest() if lic_path and (d / lic_path).exists() else ""
        files = [p for p in d.rglob("*") if p.is_file() and ".git" not in p.parts and p.stat().st_size <= MAX_BYTES]
        units = []
        opy_files = [p for p in files if p.suffix.lower() == ".opy"]
        if opy_files:
            mains = [p for p in opy_corpus.main_files(d) if p.stat().st_size >= 500]
            units += [("O", p) for p in mains]
        for p in files:
            if p.suffix.lower() in WS_EXT:
                try:
                    t = p.read_bytes().decode("utf-8")
                except UnicodeDecodeError:
                    continue
                if ws_program(t):
                    units.append(("W", p))
        if not units:
            log[full] = "eligible, no programs"; continue
        for stratum, p in units:
            rel = p.relative_to(d).as_posix()
            rank = hashlib.sha256(f"{full}:{rel}".encode()).hexdigest()
            pool.append({"stratum": stratum, "repo": full, "commit": commit, "path": rel, "rank": rank,
                         "licence": spdx, "licence_file": lic_path, "licence_sha256": lic_sha, "file": p})
        log[full] = f"eligible, {len(units)} candidate programs"
    pool.sort(key=lambda u: u["rank"])
    kept, drops = [], {}
    per_repo: dict[tuple[str, str], int] = {}
    for u in pool:
        t = u["file"].read_text(encoding="utf-8", errors="replace")
        h, s = text_key(t)
        why = None
        if h in dev_hashes:
            why = "exact duplicate of development corpus"
        elif h in seen_hashes:
            why = "exact duplicate of an earlier program"
        elif near_dup(s, dev_sets):
            why = "near duplicate of development corpus"
        elif near_dup(s, seen_sets):
            why = "near duplicate of an earlier program"
        seen_hashes.add(h)
        seen_sets.append(s)
        if why is None:
            k = (u["repo"], u["stratum"])
            if per_repo.get(k, 0) >= CAP:
                why = "repository cap"
            else:
                per_repo[k] = per_repo.get(k, 0) + 1
        if why:
            drops[why] = drops.get(why, 0) + 1
            continue
        kept.append({"id": "h" + u["rank"][:8], "stratum": u["stratum"], "repo": u["repo"], "commit": u["commit"],
                     "path": u["path"], "sha256": hashlib.sha256(u["file"].read_bytes()).hexdigest(),
                     "bytes": u["file"].stat().st_size, "licence": u["licence"],
                     "licence_file": u["licence_file"], "licence_sha256": u["licence_sha256"]})
    manifest = {"name": NAME, "selected": time.strftime("%Y-%m-%dT%H:%M:%S"), "programs": kept}
    mp = EVID / "manifest.json"
    mp.write_text(json.dumps(manifest, indent=1), encoding="utf-8")
    (EVID / "selection-log.json").write_text(json.dumps({"repos": log, "dropped_programs": drops}, indent=1))
    counts = {s: sum(1 for k in kept if k["stratum"] == s) for s in ("O", "W")}
    repos = {s: len({k["repo"] for k in kept if k["stratum"] == s}) for s in ("O", "W")}
    reasons: dict[str, int] = {}
    for v in log.values():
        key = v if not v.startswith("eligible") else "eligible"
        key = "licence (none or other)" if key.startswith("licence") else key
        reasons[key] = reasons.get(key, 0) + 1
    print(json.dumps({"manifest_sha256": hashlib.sha256(mp.read_bytes()).hexdigest(), "programs": counts,
                      "repos": repos, "candidate_repos": len(cands), "repo_outcomes": reasons,
                      "dropped_programs": drops}, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
