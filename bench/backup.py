#!/usr/bin/env python3
"""Back up what Git does not hold: unfinished work and raw evidence.

  python bench/backup.py                     # work + mirror
  python bench/backup.py --evidence DIR ...  # also copy result folders
  python bench/backup.py --check             # verify the store's manifests

The store is a folder outside every checkout: $OVERRUST_SAFE, or
`OverRust-durable` beside the folder that holds the main checkout (for
C:/Projects/OverRust, C:/OverRust-durable). It holds:

* wip/<date>/<worktree>/: for each worktree of this repository, a Git
  bundle of the commits no remote has (`unpushed.bundle`) and a patch of
  the uncommitted changes, tracked and untracked (`uncommitted.patch`).
* evidence/<name>/: copies of result folders (benchmark output,
  in-game screenshots, load runs), each with a SHA-256 `MANIFEST`.
* A mirror of the whole store at $OVERRUST_BACKUP_TARGET (another disk
  or a synced folder), copied file by file and checked by hash.

Pushing development branches stays the first line of defence; this
covers what a push does not carry. See docs/backups.md.
"""
from __future__ import annotations

import argparse
import datetime
import fnmatch
import hashlib
import os
import shutil
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent


def git(*args: str, cwd: Path = REPO, check: bool = True) -> str:
    r = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True,
                       encoding="utf-8", errors="replace")
    if check and r.returncode != 0:
        raise SystemExit(f"git {' '.join(args)} failed in {cwd}:\n{r.stderr}")
    return r.stdout


def store() -> Path:
    env = os.environ.get("OVERRUST_SAFE")
    if env:
        return Path(env)
    common = Path(git("rev-parse", "--path-format=absolute", "--git-common-dir").strip())
    # <dir>/OverRust/.git -> <dir>/../OverRust-durable
    return common.parent.parent.parent / "OverRust-durable"


def sha256(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def worktrees() -> list[tuple[Path, str]]:
    out, path = [], None
    for line in git("worktree", "list", "--porcelain").splitlines():
        if line.startswith("worktree "):
            path = Path(line[9:])
        elif line.startswith("branch ") and path is not None:
            out.append((path, line[7:].removeprefix("refs/heads/")))
    return out


def save_work(dest: Path) -> None:
    for path, branch in worktrees():
        d = dest / path.name
        unpushed = git("rev-list", "--count", "HEAD", "--not", "--remotes", cwd=path).strip()
        # Untracked files count as unfinished work: add them to the index
        # with no content (intent to add) so the diff shows them.
        untracked = git("ls-files", "--others", "--exclude-standard", "-z", cwd=path)
        names = [n for n in untracked.split("\0") if n]
        if names:
            git("add", "--intent-to-add", "--", *names, cwd=path)
        patch = git("diff", "HEAD", "--binary", cwd=path)
        if names:
            git("reset", "-q", "--", *names, cwd=path)
        if unpushed == "0" and not patch:
            print(f"  {path.name} ({branch}): clean, all pushed")
            continue
        d.mkdir(parents=True, exist_ok=True)
        if unpushed != "0":
            git("bundle", "create", str(d / "unpushed.bundle"), "HEAD", "--not", "--remotes", cwd=path)
        if patch:
            (d / "uncommitted.patch").write_text(patch, encoding="utf-8", newline="\n")
        (d / "HEAD").write_text(f"{branch} {git('rev-parse', 'HEAD', cwd=path).strip()}\n")
        print(f"  {path.name} ({branch}): {unpushed} unpushed commits, "
              f"{'uncommitted changes' if patch else 'no uncommitted changes'}")


def write_manifest(root: Path) -> None:
    lines = [f"{sha256(p)}  {p.relative_to(root).as_posix()}"
             for p in sorted(root.rglob("*")) if p.is_file() and p.name != "MANIFEST"]
    (root / "MANIFEST").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def check_manifest(root: Path) -> list[str]:
    bad = []
    for line in (root / "MANIFEST").read_text(encoding="utf-8").splitlines():
        want, rel = line.split("  ", 1)
        p = root / rel
        if not p.is_file() or sha256(p) != want:
            bad.append(rel)
    return bad


def save_evidence(st: Path, dirs: list[str]) -> None:
    for d in map(Path, dirs):
        if not d.is_dir():
            raise SystemExit(f"not a folder: {d}")
        dest = st / "evidence" / d.name
        if dest.exists():
            raise SystemExit(f"{dest} exists: evidence is never overwritten; rename the folder")
        shutil.copytree(d, dest)
        write_manifest(dest)
        print(f"  evidence/{d.name}: {sum(1 for p in dest.rglob('*') if p.is_file()) - 1} files")


def mirror(st: Path, target: Path) -> None:
    copied = same = 0
    for p in sorted(st.rglob("*")):
        if not p.is_file():
            continue
        q = target / p.relative_to(st)
        if q.is_file() and q.stat().st_size == p.stat().st_size and sha256(q) == sha256(p):
            same += 1
            continue
        q.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(p, q)
        if sha256(q) != sha256(p):
            raise SystemExit(f"copy of {p} to {q} does not match")
        copied += 1
    print(f"  mirror {target}: {copied} copied, {same} unchanged")


# What goes off the machine to the private GitHub repository: never the
# licensed corpus (bench/competitors is for testing only), nor anything
# compiled or translated from it, nor clones and build output.
SKIP_DIRS = {".git", "target", "clean", "fresh", "fresh-main", "fresh-v02",
             "clone", "corpus", "competitors", "node_modules"}
DERIVED = {".ow", ".opy", ".ostw", ".del", ".ovr"}  # compiled or translated programs
SCRATCH_TEXT = {".md", ".txt", ".log", ".json", ".tsv", ".csv", ".patch",
                ".py", ".sh", ".rs", ".toml"}
MAX_BYTES = 50 << 20  # GitHub warns above 50 MB
MAX_SCRATCH_BYTES = 5 << 20


def licensed_hashes() -> set[str]:
    """SHA-256 of every file of the licensed corpus and competitor tools."""
    common = Path(git("rev-parse", "--path-format=absolute", "--git-common-dir").strip())
    comp = common.parent / "bench" / "competitors"
    if not comp.is_dir():
        raise SystemExit(f"{comp} is missing: cannot rule out licensed files, nothing mirrored")
    return {sha256(p) for p in comp.rglob("*") if p.is_file()}


LOCAL_ONLY = "LOCAL-ONLY.txt"


def local_only(st: Path) -> list[str]:
    """Patterns (relative to the store, `fnmatch` style, `#` comments) of
    files that stay on the machine: evidence holding programs compiled
    from the licensed corpus, which no rule here can tell by name."""
    f = st / LOCAL_ONLY
    if not f.is_file():
        return []
    lines = (l.split("#", 1)[0].strip() for l in f.read_text(encoding="utf-8").splitlines())
    return [l for l in lines if l]


def offsite(rel: Path, p: Path, banned: set[str], keep: list[str] = ()) -> bool:
    """Whether a store file may be pushed to the GitHub mirror."""
    if SKIP_DIRS & set(rel.parts[:-1]) or p.stat().st_size > MAX_BYTES:
        return False
    if rel.as_posix() == LOCAL_ONLY or any(fnmatch.fnmatchcase(rel.as_posix(), k) for k in keep):
        return False
    top, ext = rel.parts[0], p.suffix.lower()
    if top in ("scratch-archive", "qual") and ext in DERIVED:
        return False
    if top == "scratch-archive" and (ext not in SCRATCH_TEXT or p.stat().st_size > MAX_SCRATCH_BYTES):
        return False
    return sha256(p) not in banned


def github_mirror(st: Path, repo: Path) -> None:
    """Copy the off-site part of the store into a clone of the private
    repository, commit and push. Files are added or updated, never removed:
    the store only grows."""
    if not (repo / ".git").exists():
        raise SystemExit(f"{repo} is not a clone of the backup repository")
    # Byte for byte: no line-ending conversion, so hashes match the store.
    attrs = repo / ".gitattributes"
    if not attrs.is_file() or attrs.read_text(encoding="utf-8") != "* -text\n":
        attrs.write_text("* -text\n", encoding="utf-8", newline="\n")
    banned = licensed_hashes()
    keep = local_only(st)
    copied = same = skipped = 0
    for p in sorted(st.rglob("*")):
        if not p.is_file():
            continue
        rel = p.relative_to(st)
        if not offsite(rel, p, banned, keep):
            skipped += 1
            continue
        q = repo / rel
        if q.is_file() and q.stat().st_size == p.stat().st_size and sha256(q) == sha256(p):
            same += 1
            continue
        q.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(p, q)
        copied += 1
    git("add", "-A", cwd=repo)
    if git("status", "--porcelain", cwd=repo).strip():
        stamp = datetime.datetime.now().strftime("%Y-%m-%d %H:%M")
        git("-c", "user.name=Sepinz", "-c", "user.email=46268570+Sepinz@users.noreply.github.com",
            "commit", "-q", "-m", f"backup {stamp}", cwd=repo)
    git("push", "-q", "origin", "HEAD", cwd=repo)
    print(f"  github mirror {repo}: {copied} copied, {same} unchanged, {skipped} kept local only")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--evidence", nargs="*", default=[], metavar="DIR")
    ap.add_argument("--no-work", action="store_true", help="skip the worktree snapshot")
    ap.add_argument("--check", action="store_true", help="verify every evidence manifest")
    a = ap.parse_args()
    st = store()
    st.mkdir(parents=True, exist_ok=True)
    print(f"store: {st}")
    if a.check:
        bad = {d.name: check_manifest(d) for d in (st / "evidence").glob("*") if (d / "MANIFEST").is_file()}
        for name, files in bad.items():
            print(f"  evidence/{name}: {'ok' if not files else f'{len(files)} files differ'}")
        sys.exit(1 if any(bad.values()) else 0)
    if not a.no_work:
        save_work(st / "wip" / datetime.datetime.now().strftime("%Y-%m-%d-%H%M"))
    save_evidence(st, a.evidence)
    target = os.environ.get("OVERRUST_BACKUP_TARGET")
    if target:
        mirror(st, Path(target))
    repo = os.environ.get("OVERRUST_BACKUP_REPO")
    if repo:
        github_mirror(st, Path(repo))
    if not target and not repo:
        print("  no OVERRUST_BACKUP_TARGET or OVERRUST_BACKUP_REPO: the store has no second copy")


if __name__ == "__main__":
    main()
