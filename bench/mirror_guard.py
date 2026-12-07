#!/usr/bin/env python3
"""What may go to the private GitHub mirror of the evidence store, checked
so that a missing setting refuses instead of letting files through.

  python bench/mirror_guard.py scan --repo C:/OverRust-mirror      # every blob in history
  python bench/mirror_guard.py pre-push --repo R ... < refs        # as a Git pre-push hook
  python bench/mirror_guard.py install --repo R                    # copy into the store, add the hook

The rules (docs/backups.md): nothing from the licensed corpus or the
competitor tools in `bench/competitors`, nor anything compiled, translated
or extracted from them. A file is refused when

* a folder on its path is a clone, build or corpus folder (`SKIP_DIRS`);
* it matches a pattern in the store's `LOCAL-ONLY.txt`;
* it is a program (`.ow`, `.opy`, `.ostw`, `.del`, `.ovr`) that the
  store's `OFFSITE-ALLOW.txt` does not list: programs are refused unless
  someone checked they are ours;
* its SHA-256 equals a file of `bench/competitors`;
* it is text sharing several long lines with `bench/competitors` that
  OverRust's own history never contains (`corpus_lines`).

It fails closed: without `LOCAL-ONLY.txt`, or with `bench/competitors`
missing or nearly empty, nothing passes. The installed copy in the store's
`tools/` runs as the mirror clone's pre-push hook, so a push by an older
`backup.py`, or by hand, is checked the same way.
"""
from __future__ import annotations

import argparse
import fnmatch
import hashlib
import os
import pickle
import shutil
import subprocess
import sys
from pathlib import Path

SKIP_DIRS = {".git", "target", "clean", "fresh", "fresh-main", "fresh-v02",
             "clone", "corpus", "competitors", "node_modules", "opy-corpus"}
DERIVED = {".ow", ".opy", ".ostw", ".del", ".ovr"}  # compiled or translated programs
LOCAL_ONLY = "LOCAL-ONLY.txt"
OFFSITE_ALLOW = "OFFSITE-ALLOW.txt"
# Text sharing at least MIN_SHARED long lines with the competitors, and at
# least one in SHARE_DIVISOR of its own long lines, is refused.
LINE_MIN, MIN_SHARED, SHARE_DIVISOR = 30, 5, 40
MIN_COMPETITOR_FILES = 1000
# Folders of bench/competitors that hold binaries, not text.
BINARY_DIRS = {"dl", "ostw-harness-bin", "ostw-harness-obj"}
CACHE_VERSION = 1


class PolicyError(SystemExit):
    """The guard cannot decide: refuse everything."""


def _clean_env() -> dict[str, str]:
    """The environment without the variables that tie git to one repository.
    Git sets them for hooks (GIT_DIR=. in a bare repository), and the guard
    runs git in several repositories, each named by its folder."""
    names = subprocess.run(["git", "rev-parse", "--local-env-vars"], capture_output=True,
                           text=True).stdout.split()
    return {k: v for k, v in os.environ.items() if k not in names}


ENV = _clean_env()


def git(*args: str, cwd: Path, data: bytes | None = None) -> bytes:
    r = subprocess.run(["git", *args], cwd=cwd, input=data, capture_output=True, env=ENV)
    if r.returncode != 0:
        raise PolicyError(f"git {' '.join(args)} failed in {cwd}: {r.stderr.decode(errors='replace')}")
    return r.stdout


def patterns(f: Path, required: bool) -> list[str]:
    if not f.is_file():
        if required:
            raise PolicyError(f"{f} is missing: cannot tell what stays local, nothing goes off-site")
        return []
    lines = (l.split("#", 1)[0].strip() for l in f.read_text(encoding="utf-8").splitlines())
    return [l for l in lines if l]


def long_lines(data: bytes) -> set[bytes]:
    return {s for s in (l.strip() for l in data.split(b"\n")) if len(s) >= LINE_MIN}


def blobs(repo: Path, *revs: str):
    """(sha, paths, bytes) of every blob in the trees of the commits reachable
    from `revs`, with every path it has in any of them (`rev-list --objects`
    names only one)."""
    paths: dict[str, set[str]] = {}
    for c in git("rev-list", *revs, cwd=repo).decode().split():
        for e in git("ls-tree", "-r", "-z", c, cwd=repo).split(b"\0"):
            if not e:
                continue
            meta, _, path = e.partition(b"\t")
            mode, kind, sha = meta.split()
            if kind == b"blob":
                paths.setdefault(sha.decode(), set()).add(path.decode("utf-8", "surrogateescape"))
    yield from read_blobs(repo, paths)


def read_blobs(repo: Path, paths: dict[str, set[str]]):
    p = subprocess.Popen(["git", "cat-file", "--batch"], cwd=repo, env=ENV,
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    try:
        for sha, ps in paths.items():
            p.stdin.write(sha.encode() + b"\n")
            p.stdin.flush()
            head = p.stdout.readline().split()
            if len(head) < 3:
                raise PolicyError(f"cannot read object {sha}")
            data = p.stdout.read(int(head[2]))
            p.stdout.read(1)
            if head[1] == b"blob":
                yield sha, ps, data
    finally:
        p.stdin.close()
        p.stdout.close()
        p.wait()


class Guard:
    def __init__(self, store: Path, competitors: Path, ours: Path,
                 min_files: int = MIN_COMPETITOR_FILES):
        self.local_only = patterns(store / LOCAL_ONLY, required=True)
        self.allow = patterns(store / OFFSITE_ALLOW, required=False)
        files = [p for p in competitors.rglob("*") if p.is_file()] if competitors.is_dir() else []
        if len(files) < min_files:
            raise PolicyError(f"{competitors} has {len(files)} files: cannot rule out licensed "
                              f"files, nothing goes off-site")
        self.competitors = competitors
        self.licensed, self.corpus_lines = self._reference(files, ours)

    def _reference(self, files: list[Path], ours: Path):
        """Hashes of the competitor files, and their long lines that OverRust's
        own published history (origin/main, origin/phase2/main) never has.
        Cached per user, keyed by the competitor files and those commits."""
        heads = git("rev-parse", "origin/main", "origin/phase2/main", cwd=ours).decode().split()
        sig = hashlib.sha256(repr((CACHE_VERSION, heads, sorted(
            (str(p.relative_to(self.competitors)), p.stat().st_size, p.stat().st_mtime_ns)
            for p in files))).encode()).hexdigest()
        cache = Path(os.environ.get("LOCALAPPDATA") or Path.home()) / "overrust-mirror-guard"
        f = cache / f"{sig}.pickle"
        if f.is_file():
            with open(f, "rb") as h:
                return pickle.load(h)
        licensed: dict[str, str] = {}
        lines: set[bytes] = set()
        for p in files:
            data = p.read_bytes()
            licensed.setdefault(hashlib.sha256(data).hexdigest(), p.relative_to(self.competitors).as_posix())
            rel = p.relative_to(self.competitors)
            if not BINARY_DIRS & set(rel.parts) and len(data) < 20 << 20 and b"\0" not in data[:8000]:
                lines |= long_lines(data)
        out = git("rev-list", "--objects", *heads, cwd=ours).decode("utf-8", "surrogateescape")
        own = {l.split(" ", 1)[0]: set() for l in out.splitlines() if " " in l}
        for _, _, data in read_blobs(ours, own):
            lines -= long_lines(data)
        cache.mkdir(parents=True, exist_ok=True)
        for old in cache.glob("*.pickle"):
            old.unlink()
        with open(f, "wb") as h:
            pickle.dump((licensed, lines), h)
        return licensed, lines

    def refuse(self, rel: str, data: bytes) -> str | None:
        """Why the file at `rel` (relative to the store) may not go off-site."""
        parts = rel.split("/")
        if SKIP_DIRS & set(parts[:-1]):
            return "in a clone, build or corpus folder"
        if any(fnmatch.fnmatchcase(rel, k) for k in self.local_only):
            return f"listed in {LOCAL_ONLY}"
        allowed = any(fnmatch.fnmatchcase(rel, k) for k in self.allow)
        if Path(rel).suffix.lower() in DERIVED and not allowed:
            return f"a program not listed in {OFFSITE_ALLOW}"
        h = hashlib.sha256(data).hexdigest()
        if h in self.licensed:
            return f"identical to bench/competitors/{self.licensed[h]}"
        if not allowed and b"\0" not in data[:8000]:
            own = long_lines(data)
            shared = len(own & self.corpus_lines)
            if shared >= MIN_SHARED and shared * SHARE_DIVISOR >= len(own):
                return f"shares {shared} of its {len(own)} long lines with bench/competitors only"
        return None


def check(guard: Guard, items) -> list[str]:
    bad = []
    for _, ps, data in items:
        for rel in sorted(ps):
            why = guard.refuse(rel, data)
            if why:
                bad.append(f"{rel}: {why}")
    return bad


def pushed(repo: Path, remote: str, stdin: str) -> dict[str, set[str]]:
    """Blobs added or changed by the commits a push sends."""
    zero = "0" * 40
    paths: dict[str, set[str]] = {}
    for line in stdin.splitlines():
        f = line.split()
        if len(f) != 4 or f[1] == zero:
            continue
        # After --not every revision is excluded.
        excl = [f"--remotes={remote}"] + ([f[3]] if f[3] != zero and has(repo, f[3]) else [])
        commits = git("rev-list", f[1], "--not", *excl, cwd=repo).decode().split()
        for c in commits:
            out = git("diff-tree", "-r", "--root", "--no-commit-id", "-z", "--diff-filter=AMCRT", c, cwd=repo)
            fields = out.split(b"\0")
            for i in range(0, len(fields) - 1, 2):
                meta, path = fields[i].split(), fields[i + 1]
                if not meta:
                    continue
                if meta[0].endswith(b"160000"):
                    continue
                paths.setdefault(meta[3].decode(), set()).add(path.decode("utf-8", "surrogateescape"))
        # Tags and other refs that point at blobs or trees are not expected.
        kind = git("cat-file", "-t", f[1], cwd=repo).strip()
        if kind not in (b"commit", b"tag"):
            raise PolicyError(f"refusing to push a {kind.decode()} ({line})")
    return paths


def has(repo: Path, sha: str) -> bool:
    return subprocess.run(["git", "cat-file", "-e", sha], cwd=repo, capture_output=True,
                          env=ENV).returncode == 0


HOOK = """#!/bin/sh
# Installed by bench/mirror_guard.py: every push of this clone is checked.
exec python "{guard}" pre-push --repo . --store "{store}" --competitors "{comp}" --ours "{ours}" "$@"
"""


def install(repo: Path, store: Path, competitors: Path, ours: Path) -> Path:
    """Copy this file into the store's tools/ and make it the clone's pre-push hook."""
    tools = store / "tools"
    tools.mkdir(parents=True, exist_ok=True)
    dest = tools / "mirror_guard.py"
    if not dest.is_file() or dest.read_bytes() != Path(__file__).read_bytes():
        shutil.copyfile(__file__, dest)
    hooks = Path(git("rev-parse", "--path-format=absolute", "--git-path", "hooks", cwd=repo).decode().strip())
    hooks.mkdir(parents=True, exist_ok=True)
    text = HOOK.format(guard=dest.as_posix(), store=store.as_posix(),
                       comp=competitors.as_posix(), ours=ours.as_posix())
    hook = hooks / "pre-push"
    if not hook.is_file() or hook.read_text(encoding="utf-8") != text:
        hook.write_text(text, encoding="utf-8", newline="\n")
    return hook


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("mode", choices=["scan", "pre-push", "install"])
    ap.add_argument("--repo", type=Path, required=True)
    ap.add_argument("--store", type=Path, default=Path(os.environ.get("OVERRUST_SAFE", "C:/OverRust-durable")))
    ap.add_argument("--competitors", type=Path,
                    default=Path(__file__).resolve().parent / "competitors")
    ap.add_argument("--ours", type=Path, default=Path(__file__).resolve().parent.parent,
                    help="an OverRust checkout whose origin history counts as our own text")
    ap.add_argument("rest", nargs="*", help="pre-push: remote name and URL")
    a = ap.parse_args()
    try:
        if a.mode == "install":
            print(install(a.repo.resolve(), a.store.resolve(), a.competitors.resolve(), a.ours.resolve()))
            return
        guard = Guard(a.store, a.competitors, a.ours)
        if a.mode == "scan":
            items = blobs(a.repo, "--all")
        else:
            remote = a.rest[0] if a.rest else "origin"
            items = read_blobs(a.repo, pushed(a.repo, remote, sys.stdin.read()))
        bad = check(guard, items)
    except PolicyError as e:
        print(f"mirror guard: {e}", file=sys.stderr)
        sys.exit(2)
    for b in bad:
        print(f"mirror guard: refused {b}", file=sys.stderr)
    if bad:
        print(f"mirror guard: {len(bad)} files may not go off-site (docs/backups.md)", file=sys.stderr)
        sys.exit(1)
    print("mirror guard: ok", file=sys.stderr)


if __name__ == "__main__":
    main()
