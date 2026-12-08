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
import hashlib
import os
import shutil
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))
import mirror_guard  # noqa: E402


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


# What goes off the machine to the private GitHub repository: decided by
# bench/mirror_guard.py, which also guards every push of the clone.


def main_checkout() -> Path:
    return Path(git("rev-parse", "--path-format=absolute", "--git-common-dir").strip()).parent


def offsite(rel: Path, p: Path, guard: "mirror_guard.Guard") -> bool:
    """Whether a store file may be pushed to the GitHub mirror. The guard's
    own lists stay local; everything else is the guard's call."""
    if rel.as_posix() in (mirror_guard.LOCAL_ONLY, mirror_guard.OFFSITE_ALLOW):
        return False
    return guard.refuse(rel.as_posix(), p.read_bytes()) is None


def github_mirror(st: Path, repo: Path) -> None:
    """Copy the off-site part of the store into a clone of the private
    repository, commit and push. Files are added or updated, never removed:
    the store only grows. Only the files copied here are committed, and the
    push goes ahead only when the guard is the clone's active pre-push hook,
    so it is checked again however it is made."""
    if not (repo / ".git").exists():
        raise SystemExit(f"{repo} is not a clone of the backup repository")
    if git("status", "--porcelain", cwd=repo).strip():
        raise SystemExit(f"{repo} has changes that no backup made: nothing mirrored")
    ours = main_checkout()
    competitors = ours / "bench" / "competitors"
    try:
        guard = mirror_guard.Guard(st, competitors, ours)
        mirror_guard.install(repo, st, competitors, ours)
    except mirror_guard.PolicyError as e:
        raise SystemExit(f"nothing mirrored: {e}")
    if not mirror_guard.hook_active(repo):
        raise SystemExit(f"nothing mirrored: the guard is not the active pre-push hook of {repo}")
    # Byte for byte: no line-ending conversion, so hashes match the store.
    attrs = repo / ".gitattributes"
    if not attrs.is_file() or attrs.read_text(encoding="utf-8") != "* -text\n":
        attrs.write_text("* -text\n", encoding="utf-8", newline="\n")
    added = [".gitattributes"]
    copied = same = skipped = 0
    for p in sorted(st.rglob("*")):
        if not p.is_file():
            continue
        rel = p.relative_to(st)
        if not offsite(rel, p, guard):
            skipped += 1
            continue
        q = repo / rel
        if q.is_file() and q.stat().st_size == p.stat().st_size and sha256(q) == sha256(p):
            same += 1
            continue
        q.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(p, q)
        added.append(rel.as_posix())
        copied += 1
    # Literal: a file named `*` or `:(glob)x` adds only itself.
    r = subprocess.run(["git", "add", "--pathspec-from-file=-", "--pathspec-file-nul"], cwd=repo,
                       input="\0".join(added).encode("utf-8"), capture_output=True,
                       env={**os.environ, "GIT_LITERAL_PATHSPECS": "1"})
    if r.returncode:
        raise SystemExit(f"git add failed in {repo}: {r.stderr.decode(errors='replace')}")
    if git("status", "--porcelain", cwd=repo).strip():
        stamp = datetime.datetime.now().strftime("%Y-%m-%d %H:%M")
        git("-c", "user.name=Sepinz", "-c", "user.email=46268570+Sepinz@users.noreply.github.com",
            "commit", "-q", "-m", f"backup {stamp}", cwd=repo)
    git("push", "-q", "origin", f"HEAD:{mirror_guard.MAIN}", cwd=repo)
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
