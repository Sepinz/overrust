#!/usr/bin/env python3
"""What may go to the private GitHub mirror of the evidence store, checked
so that a missing setting refuses instead of letting files through.

  python bench/mirror_guard.py scan --repo C:/OverRust-mirror      # all of history
  python bench/mirror_guard.py pre-push --repo R ... < refs        # as a Git pre-push hook
  python bench/mirror_guard.py install --repo R                    # copy into the store, add the hook

The rules (docs/backups.md): nothing from the licensed corpus or the
competitor tools in `bench/competitors`, nor anything compiled, translated
or extracted from them, and no personal data. A file is refused when

* a folder on its path is a clone, build or corpus folder (`SKIP_DIRS`,
  `SKIP_PREFIXES`; case is ignored, as on NTFS);
* it matches a pattern in the store's `LOCAL-ONLY.txt`;
* it is over 50 MB, or under `scratch-archive/` anything but text up to 5 MB;
* it is a program (by any of its extensions `.ow`, `.opy`, `.ostw`, `.del`,
  `.ovr`, or by its content: `PROGRAM`, `PROGRAM_SHAPE`) that the store's
  `OFFSITE-ALLOW.txt` does not pin (`allow_list`: its SHA-256 at that exact
  path; bench/mirror_pin.py writes the pins after checking each file);
* its SHA-256 equals a file of `bench/competitors`, or its text with all
  whitespace removed hashes like a competitor text's (`normalised`);
* it is an archive (zip, gzip, 7z, xz, bzip2, zstd, rar, tar);
* it is binary (a NUL byte) or UTF-16, unless it is an image that ends where
  its format ends (`image_ok`) or `OFFSITE-ALLOW.txt` pins it;
* it holds an e-mail address other than the noreply identity and example
  addresses;
* its text names the current user's profile folder (`profile_path`), unless
  `OFFSITE-ALLOW.txt` pins it (only files of the mirror's history from before
  this rule, accepted by hand);
* it is text sharing long lines with `bench/competitors` that OverRust's
  own history never contains (`corpus_lines`; whitespace is ignored).

A commit or tag whose author, committer or tagger is not the mirror's
noreply identity, whose message holds an e-mail address, or whose record
git does not give whole is refused too. A push may only move
`refs/heads/main` forward (no other ref, no delete, no force); a first push
to an empty mirror needs `OVERRUST_MIRROR_FIRST_PUSH=1`. The hook carries
the SHA-256 of the guard it was installed with (`--pin`) and refuses when
the guard changed; it is installed only into the clone's own git folder.
Git runs with replace objects ignored.

It fails closed: without `LOCAL-ONLY.txt`, with no pattern in it, or with
`bench/competitors` missing or nearly empty, nothing passes. The installed
copy in the store's `tools/` runs as the mirror clone's pre-push hook, so a
push by an older `backup.py`, or by hand, is checked the same way. The hook
is client-side: `--no-verify`, another clone or GitHub's web editor bypass it.
"""
from __future__ import annotations

import argparse
import codecs
import fnmatch
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

SKIP_DIRS = {".git", "target", "clean", "fresh", "fresh-main", "fresh-v02",
             "clone", "corpus", "competitors", "node_modules", "opy-corpus"}
SKIP_PREFIXES = ("clone", "corpus", "competitor", "opy-corpus")  # clone.bak, corpus2
DERIVED = {".ow", ".opy", ".ostw", ".del", ".ovr"}  # compiled or translated programs
SCRATCH_TEXT = {".md", ".txt", ".log", ".json", ".tsv", ".csv", ".patch",
                ".py", ".sh", ".rs", ".toml"}
MAX_BYTES = 50 << 20  # GitHub warns above 50 MB
MAX_SCRATCH_BYTES = 5 << 20
LOCAL_ONLY = "LOCAL-ONLY.txt"
OFFSITE_ALLOW = "OFFSITE-ALLOW.txt"
# A line counts when it has LINE_MIN characters without its whitespace.
# Text is refused when it shares MAX_SHARED such lines with the competitors
# only, or MIN_SHARED and at least one in SHARE_DIVISOR of its own, or, with
# fewer than SMALL long lines, at least half of them.
LINE_MIN, MIN_SHARED, SHARE_DIVISOR, MAX_SHARED, SMALL = 30, 5, 40, 20, 10
MIN_COMPETITOR_FILES = 1000
# Folders of bench/competitors that hold binaries, not text.
BINARY_DIRS = {"dl", "ostw-harness-bin", "ostw-harness-obj"}
CACHE_VERSION = 3
IDENTITIES = {("Sepinz", "46268570+Sepinz@users.noreply.github.com")}
EMAIL = re.compile(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}")
EMAIL_OK = re.compile(r"(?i)(\d+\+)?[a-z0-9-]+@users\.noreply\.github\.com|git@github\.com"
                      r"|[^@]+@(?:[a-z0-9-]+\.)*(?:example|test|invalid|localhost)"
                      r"|[^@]+@example\.(?:com|org|net)|noreply@anthropic\.com")
IMAGES = (b"\xff\xd8\xff", b"\x89PNG\r\n\x1a\n", b"GIF87a", b"GIF89a")
ARCHIVES = (b"PK\x03\x04", b"PK\x05\x06", b"PK\x07\x08", b"\x1f\x8b", b"7z\xbc\xaf\x27\x1c",
            b"\xfd7zXZ\x00", b"BZh", b"\x28\xb5\x2f\xfd", b"Rar!\x1a\x07", b"MSCF")
HOOK_MARK = "# Installed by bench/mirror_guard.py"
MAIN = "refs/heads/main"
# The only way to push to a mirror that has no `main` yet.
FIRST_PUSH = "OVERRUST_MIRROR_FIRST_PUSH"
# A competitor text, its whitespace removed, at least this long, is
# compared whole with each pushed text in the same form.
NORM_MIN = 64
WS = re.compile(r"[\s\ufeff]+")


def profile_path() -> re.Pattern:
    """The current user's profile folder as text may name it (`C:\\Users\\<name>`,
    `C:/Users/<name>`, `/c/Users/<name>`, `c%3A/Users/<name>` in a file URL;
    case ignored). The name comes from
    USERPROFILE at run time, so it is not written here; without it nothing
    passes."""
    home = (os.environ.get("USERPROFILE") or "").rstrip("\\/")
    name = re.split(r"[\\/]", home)[-1] if home else ""
    if not name:
        raise PolicyError("USERPROFILE is not set: cannot rule out the user's profile path")
    sep = r"(?:[\\/]|%2f|%5c)+"
    return re.compile(r"(?:[a-z](?::|%3a)" + sep + r"|/[a-z]/)users" + sep + re.escape(name)
                      + r"(?![\w.-])", re.I)
# Workshop text (`rule("..")` with an `event` or `actions` block), OverPy
# (`rule "..":` with `@Event`) or OverRust (`rule ".." on` or `{`).
PROGRAM = (
    (re.compile(r'(?m)^\s*(?:disabled\s+)?rule\s*\(\s*"'),
     re.compile(r"(?m)^\s*(?:event|actions|conditions)\s*\{?\s*$")),
    (re.compile(r'(?m)^\s*rule\s+"[^"\n]*"\s*:'), re.compile(r"(?m)^\s*@Event\b")),
    (re.compile(r'(?m)^\s*rule\s+"[^"\n]*"\s+(?:on\b|\{)'), re.compile(r"\}")),
)
# Workshop text in any language: `<rule>("name")`, `{`, an indented block
# keyword and its `{`, whatever the words are.
PROGRAM_SHAPE = re.compile(r'(?m)^[^\s(]+\s*\(\s*"[^"\r\n]*"\s*\)[ \t]*\r?\n\{[ \t]*\r?\n'
                           r'[ \t]+[^\r\n{}]+\r?\n[ \t]+\{')


class PolicyError(SystemExit):
    """The guard cannot decide: refuse everything."""


def _clean_env() -> dict[str, str]:
    """The environment without the variables that tie git to one repository.
    Git sets them for hooks (GIT_DIR=. in a bare repository), and the guard
    runs git in several repositories, each named by its folder."""
    try:
        r = subprocess.run(["git", "rev-parse", "--local-env-vars"], capture_output=True, text=True)
        names = set(r.stdout.split()) if r.returncode == 0 else set()
    except OSError:
        names = set()
    # Without git's own list, drop every GIT_ variable. Replace objects
    # (`git replace`) would let a checked object stand for another.
    env = {k: v for k, v in os.environ.items()
           if k not in names and (names or not k.startswith("GIT_"))}
    env["GIT_NO_REPLACE_OBJECTS"] = "1"
    return env


ENV = _clean_env()


def git(*args: str, cwd: Path, data: bytes | None = None) -> bytes:
    try:
        r = subprocess.run(["git", *args], cwd=cwd, input=data, capture_output=True, env=ENV)
    except OSError as e:
        raise PolicyError(f"cannot run git: {e}")
    if r.returncode != 0:
        raise PolicyError(f"git {' '.join(args)} failed in {cwd}: {r.stderr.decode(errors='replace')}")
    return r.stdout


PIN = re.compile(r"sha256:([0-9a-f]{64})  (.+)")


def allow_list(f: Path) -> tuple[list[str], dict[str, set[str]]]:
    """The store's OFFSITE-ALLOW.txt: pins, `sha256:<hex>  <exact path>`,
    which lift the program and binary rules for exactly those bytes at
    exactly that path; and any other line, a pattern that lifts nothing
    and only names the files as listed but not pinned. A path may be pinned
    with several hashes (each version history holds)."""
    if not f.is_file():
        return [], {}
    text, _ = decode(f.read_bytes())
    if text is None:
        raise PolicyError(f"{f} is not text: nothing goes off-site")
    pins: dict[str, set[str]] = {}
    rest = []
    for line in text.splitlines():
        if line.startswith("sha256:"):
            m = PIN.fullmatch(line)
            if not m:
                raise PolicyError(f"{f.name}: cannot read the pin {line!r}: nothing goes off-site")
            pins.setdefault(m.group(2), set()).add(m.group(1))
        else:
            rest.append(line)
    return patterns_in(f, "\n".join(rest), required=False), pins


def patterns(f: Path, required: bool) -> list[str]:
    """`fnmatch` patterns, one a line, `#` comments; compared without case."""
    if not f.is_file():
        if required:
            raise PolicyError(f"{f} is missing: cannot tell what stays local, nothing goes off-site")
        return []
    text, _ = decode(f.read_bytes())  # any BOM, UTF-16 from PowerShell included
    if text is None:
        raise PolicyError(f"{f} is not text: nothing goes off-site")
    return patterns_in(f, text, required)


def patterns_in(f: Path, text: str, required: bool) -> list[str]:
    out = []
    for line in text.splitlines():
        p = line.split("#", 1)[0].strip()
        if not p:
            continue
        if "\\" in p or p.endswith("/"):
            print(f"mirror guard: warning: {f.name}: '{p}' matches nothing "
                  f"(use / between folders and end with * for a folder)", file=sys.stderr)
        out.append(p.casefold())
    if required and not out:
        raise PolicyError(f"{f} has no pattern: cannot tell what stays local, nothing goes off-site")
    return out


def decode(data: bytes) -> tuple[str | None, bool]:
    """(text, is UTF-16). UTF-16 is recognised by its BOM or by NUL bytes in
    every other position. Other data with a NUL anywhere is binary (None).
    The rest is text: UTF-8, with any byte that is not read as U+FFFD (old
    reports hold a few console bytes)."""
    for bom, enc in ((codecs.BOM_UTF16_LE, "utf-16-le"), (codecs.BOM_UTF16_BE, "utf-16-be")):
        if data.startswith(bom):
            return _utf16(data[len(bom):], enc), True
    if b"\0" in data:
        head = data[:4096]
        for enc, zeros in (("utf-16-le", head[1::2]), ("utf-16-be", head[0::2])):
            if len(head) >= 4 and zeros.count(0) * 4 >= len(zeros) * 3:
                return _utf16(data, enc), True
        return None, False
    if data.startswith(codecs.BOM_UTF8):
        data = data[3:]
    return data.decode("utf-8", "replace"), False


def _utf16(data: bytes, enc: str) -> str | None:
    text = data.decode(enc, "replace")
    return None if "\0" in text else text


LINE_BREAK = re.compile(r"\r\n|\r|\n")
NOT_IN_KEY = re.compile(r"[\s�]+")


def long_lines(text: str) -> set[str]:
    """Lines without their whitespace (and unreadable bytes) that are still
    LINE_MIN characters long."""
    keys = (NOT_IN_KEY.sub("", l) for l in LINE_BREAK.split(text))
    return {k for k in keys if len(k) >= LINE_MIN}


def normalised(text: str) -> str | None:
    """The hash of a text without any whitespace or BOM, when what is left is
    long enough to tell a copy (NORM_MIN characters)."""
    t = WS.sub("", text)
    return hashlib.sha256(t.encode("utf-8", "surrogatepass")).hexdigest() if len(t) >= NORM_MIN else None


def looks_like_program(text: str) -> bool:
    return bool(PROGRAM_SHAPE.search(text)) or any(a.search(text) and b.search(text) for a, b in PROGRAM)


def suffixes(name: str) -> set[str]:
    """Every extension of a file name, Windows' trailing dots and spaces
    removed: `x.ow.txt` and `x.ow. ` are programs too."""
    parts = name.rstrip(" .").split(".")[1:]
    return {"." + p.strip(" .") for p in parts}


def image_ok(data: bytes) -> bool:
    """An image with nothing after its end: no data hidden behind one."""
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return data.endswith(b"IEND\xaeB`\x82")
    if data.startswith(b"\xff\xd8\xff"):
        return data.endswith(b"\xff\xd9")
    if data.startswith((b"GIF87a", b"GIF89a")):
        return data.endswith(b"\x3b")
    if data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        return int.from_bytes(data[4:8], "little") + 8 == len(data)
    return False


def lenient_text(data: bytes) -> str | None:
    """Text of a reference file (competitor or our own), UTF-16 included."""
    return decode(data)[0]


def zero(sha: str) -> bool:
    return set(sha) == {"0"}


def blobs(repo: Path, *revs: str):
    """(sha, paths, bytes) of every blob in the trees of the commits reachable
    from `revs`, with every path it has in any of them."""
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
    done = False
    try:
        for sha, ps in paths.items():
            p.stdin.write(sha.encode() + b"\n")
            p.stdin.flush()
            head = p.stdout.readline().split()
            if len(head) < 3:
                raise PolicyError(f"cannot read object {sha}")
            size = int(head[2])
            data = p.stdout.read(size)
            if len(data) != size or p.stdout.read(1) != b"\n":
                raise PolicyError(f"object {sha} was read short")
            if head[1] == b"blob":
                yield sha, ps, data
        done = True
    finally:
        p.stdin.close()
        p.stdout.close()
        if p.wait() != 0 and done:
            raise PolicyError("git cat-file failed")


class Guard:
    def __init__(self, store: Path, competitors: Path, ours: Path,
                 min_files: int = MIN_COMPETITOR_FILES):
        self.local_only = patterns(store / LOCAL_ONLY, required=True)
        self.allow, self.pins = allow_list(store / OFFSITE_ALLOW)
        files = sorted(p for p in competitors.rglob("*") if p.is_file()) if competitors.is_dir() else []
        if len(files) < min_files:
            raise PolicyError(f"{competitors} has {len(files)} files: cannot rule out licensed "
                              f"files, nothing goes off-site")
        self.competitors = competitors
        self.profile = profile_path()
        self.licensed, self.corpus_lines = self._reference(files, ours)

    def _reference(self, files: list[Path], ours: Path):
        """Hashes of the competitor files, and their long lines that OverRust's
        own published history (origin/main, origin/phase2/main) never has.
        The lines are cached per user, as JSON keyed by the hash of every
        competitor file and those commits, so a changed file is never served
        from an old cache."""
        heads = git("rev-parse", "origin/main", "origin/phase2/main", cwd=ours).decode().split()
        licensed: dict[str, str] = {}
        texts: list[Path] = []
        self.licensed_norm: dict[str, str] = {}
        for p in files:
            rel = p.relative_to(self.competitors)
            data = p.read_bytes()
            licensed.setdefault(hashlib.sha256(data).hexdigest(), rel.as_posix())
            if not BINARY_DIRS & set(rel.parts) and len(data) < 20 << 20:
                texts.append(p)
                text = lenient_text(data)
                n = normalised(text) if text is not None else None
                if n:
                    self.licensed_norm.setdefault(n, rel.as_posix())
        sig = hashlib.sha256(json.dumps([CACHE_VERSION, heads, sorted(licensed)]).encode()).hexdigest()
        cache = Path(os.environ.get("LOCALAPPDATA") or Path.home()) / "overrust-mirror-guard"
        f = cache / f"{sig}.json"
        try:
            got = json.loads(f.read_text(encoding="utf-8"))
            if got.get("sig") == sig and isinstance(got.get("lines"), list):
                return licensed, set(got["lines"])
        except (OSError, ValueError, AttributeError):
            pass
        lines: set[str] = set()
        for p in texts:
            text = lenient_text(p.read_bytes())
            if text is not None:
                lines |= long_lines(text)
        out = git("rev-list", "--objects", *heads, cwd=ours).decode("utf-8", "surrogateescape")
        own = {l.split(" ", 1)[0]: set() for l in out.splitlines() if " " in l}
        for _, _, data in read_blobs(ours, own):
            text = lenient_text(data)
            if text is not None:
                lines -= long_lines(text)
        cache.mkdir(parents=True, exist_ok=True)
        fd, tmp = tempfile.mkstemp(dir=cache, suffix=".tmp")
        with os.fdopen(fd, "w", encoding="utf-8") as h:
            json.dump({"sig": sig, "lines": sorted(lines)}, h)
        os.replace(tmp, f)
        for old in cache.glob("*.json"):
            if old != f:
                old.unlink(missing_ok=True)
        return licensed, lines

    def refuse(self, rel: str, data: bytes, assume_pinned: bool = False) -> str | None:
        """Why the file at `rel` (relative to the store) may not go off-site.
        `assume_pinned` checks every rule a pin does not lift (for `pin`)."""
        low = rel.casefold()
        parts = low.split("/")
        if any(d in SKIP_DIRS or d.startswith(SKIP_PREFIXES) for d in parts[:-1]):
            return "in a clone, build or corpus folder"
        if any(fnmatch.fnmatchcase(low, k) for k in self.local_only):
            return f"listed in {LOCAL_ONLY}"
        if len(data) > MAX_BYTES:
            return "over 50 MB"
        name = parts[-1].rstrip(" .")
        ext = os.path.splitext(name)[1]
        if parts[0] == "scratch-archive" and (ext not in SCRATCH_TEXT or len(data) > MAX_SCRATCH_BYTES):
            return "scratch-archive holds only text up to 5 MB off-site"
        h = hashlib.sha256(data).hexdigest()
        allowed = assume_pinned or h in self.pins.get(rel, ())
        if allowed or not any(fnmatch.fnmatchcase(low, k) for k in self.allow):
            unlisted = "not listed in " + OFFSITE_ALLOW
        else:
            unlisted = f"listed in {OFFSITE_ALLOW} but its SHA-256 is not pinned there"
        if suffixes(parts[-1]) & DERIVED and not allowed:
            return f"a program {unlisted}"
        if h in self.licensed:
            return f"identical to bench/competitors/{self.licensed[h]}"
        if data.startswith(ARCHIVES) or data[257:262] == b"ustar":
            return "an archive"
        text, utf16 = decode(data)
        if text is None:
            if allowed:
                return None
            if data.startswith(IMAGES) or (data[:4] == b"RIFF" and data[8:12] == b"WEBP"):
                return None if image_ok(data) else "an image with data after its end"
            return f"binary data {unlisted}"
        if utf16 and not allowed:
            return f"UTF-16 text {unlisted}"
        n = normalised(text)
        if n in self.licensed_norm:
            return f"bench/competitors/{self.licensed_norm[n]} with its whitespace changed"
        if not allowed and looks_like_program(text):
            return f"looks like a program and is {unlisted}"
        mails = sorted({m for m in EMAIL.findall(text) if not EMAIL_OK.fullmatch(m)})
        if mails:
            return f"holds {len(mails)} e-mail address(es)"
        if not allowed and self.profile.search(text):
            return f"a user-profile path {unlisted}"
        own = long_lines(text)
        shared = len(own & self.corpus_lines)
        if (shared >= MAX_SHARED or (shared >= MIN_SHARED and shared * SHARE_DIVISOR >= len(own))
                or (shared and len(own) < SMALL and shared * 2 >= len(own))):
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


def identities(repo: Path, commits: list[str], tags: list[str]) -> list[str]:
    """Commits and tags whose people are not the mirror's identity, or whose
    message holds an e-mail address."""
    bad = []
    if commits:
        out = git("log", "--no-walk=unsorted", "--stdin", "--format=%H%x00%an%x00%ae%x00%cn%x00%ce%x00%B%x01",
                  cwd=repo, data="\n".join(commits).encode()).decode("utf-8", "replace")
        for rec in out.split("\x01"):
            f = rec.strip("\n").split("\x00")
            if len(f) < 6:
                if rec.strip():
                    bad.append(f"a commit record git did not give whole: {rec[:40]!r}")
                continue
            if (f[1], f[2]) not in IDENTITIES or (f[3], f[4]) not in IDENTITIES:
                bad.append(f"commit {f[0][:12]}: author or committer is not the mirror's identity")
            if any(not EMAIL_OK.fullmatch(m) for m in EMAIL.findall(f[5])):
                bad.append(f"commit {f[0][:12]}: its message holds an e-mail address")
    for t in tags:
        body = git("cat-file", "tag", t, cwd=repo).decode("utf-8", "replace")
        m = re.search(r"^tagger (.*) <([^>]*)>", body, re.M)
        if not m or (m.group(1), m.group(2)) not in IDENTITIES:
            bad.append(f"tag {t[:12]}: tagger is not the mirror's identity")
        if any(not EMAIL_OK.fullmatch(x) for x in EMAIL.findall(body)):
            bad.append(f"tag {t[:12]}: its message or name holds an e-mail address")
    return bad


REF_LINE = re.compile(r"(\S+) ([0-9a-f]{40}|[0-9a-f]{64}) (\S+) ([0-9a-f]{40}|[0-9a-f]{64})")


def pushed(repo: Path, remote: str, stdin: str) -> tuple[dict[str, set[str]], list[str]]:
    """Blobs a push adds under any path, and the refusals of its commits and
    tags. Everything already reachable from the remote's tracking refs counts
    as checked (it was, when it was pushed)."""
    paths: dict[str, set[str]] = {}
    commits: list[str] = []
    tags: list[str] = []
    refused: list[str] = []
    for line in stdin.splitlines():
        if not line.strip():
            continue
        m = REF_LINE.fullmatch(line.strip())
        if not m:
            raise PolicyError(f"cannot read the pre-push line {line!r}")
        local, remote_ref, remote_sha = m.group(2), m.group(3), m.group(4)
        # The mirror only grows: one branch, never deleted, rewound or
        # replaced, and started only on purpose.
        if remote_ref != MAIN:
            refused.append(f"{remote_ref}: only {MAIN} goes to the mirror")
            continue
        if zero(local):
            refused.append(f"{remote_ref}: deleting it would delete the backup")
            continue
        kind = git("cat-file", "-t", local, cwd=repo).strip()
        if kind != b"commit":
            raise PolicyError(f"refusing to push a {kind.decode()} ({line})")
        if zero(remote_sha):
            if os.environ.get(FIRST_PUSH) != "1":
                refused.append(f"{remote_ref}: the remote has no {MAIN}; a first push needs {FIRST_PUSH}=1")
                continue
        elif not has(repo, remote_sha) or subprocess.run(
                ["git", "merge-base", "--is-ancestor", remote_sha, local], cwd=repo,
                capture_output=True, env=ENV).returncode != 0:
            refused.append(f"{remote_ref}: not a fast-forward of the remote's {remote_sha[:12]}")
            continue
        excl = [f"--remotes={remote}"] + ([remote_sha] if not zero(remote_sha) and has(repo, remote_sha) else [])
        objs = git("rev-list", "--objects", local, "--not", *excl, cwd=repo).decode("utf-8", "surrogateescape")
        named = {}
        for l in objs.splitlines():
            sha, _, name = l.partition(" ")
            named[sha] = name
        if named:
            kinds = git("cat-file", "--batch-check=%(objectname) %(objecttype)", cwd=repo,
                        data="\n".join(named).encode()).decode().split("\n")
            for k in kinds:
                if not k:
                    continue
                sha, typ = k.split()
                if typ == "commit":
                    commits.append(sha)
                elif typ == "tag":
                    tags.append(sha)
                elif typ == "blob":
                    # A safety net: every new blob is checked at least under
                    # the name rev-list gives it.
                    paths.setdefault(sha, set()).add(named[sha] or sha)
    commits, tags = sorted(set(commits)), sorted(set(tags))
    for c in commits:
        # -m: a merge against each parent, so a file added while resolving
        # it is seen too.
        out = git("diff-tree", "-r", "-m", "--root", "--no-commit-id", "-z", "--no-renames",
                  "--diff-filter=AMCRT", c, cwd=repo)
        fields = out.split(b"\0")
        for i in range(0, len(fields) - 1, 2):
            meta, path = fields[i].split(), fields[i + 1]
            if len(meta) < 5 or meta[1] == b"160000":
                continue
            paths.setdefault(meta[3].decode(), set()).add(path.decode("utf-8", "surrogateescape"))
    return paths, refused + identities(repo, commits, tags)


def has(repo: Path, sha: str) -> bool:
    return subprocess.run(["git", "cat-file", "-e", sha], cwd=repo, capture_output=True,
                          env=ENV).returncode == 0


def sh_quote(s: str) -> str:
    return "'" + s.replace("'", "'\\''") + "'"


HOOK = HOOK_MARK + """: every push of this clone is checked.
exec {python} -I {guard} pre-push --pin {pin} --repo . --store {store} --competitors {comp} --ours {ours} "$@"
"""


def hook_path(repo: Path) -> Path:
    """Where git looks for the clone's pre-push hook (core.hooksPath included)."""
    return Path(git("rev-parse", "--path-format=absolute", "--git-path", "hooks/pre-push",
                    cwd=repo).decode().strip())


def own_hook(repo: Path, hook: Path) -> bool:
    """Whether `hook` lies in the clone's own git folder: a shared hooks
    folder (`core.hooksPath`) may be changed by anything else."""
    gd = Path(git("rev-parse", "--absolute-git-dir", cwd=repo).decode().strip()).resolve()
    try:
        hook.resolve().relative_to(gd)
        return True
    except ValueError:
        return False


def hook_active(repo: Path) -> bool:
    """Whether git will run the guard before a push of `repo`, from the
    clone's own git folder."""
    hook = hook_path(repo)
    if not own_hook(repo, hook):
        return False
    if not hook.is_file() or HOOK_MARK not in hook.read_text(encoding="utf-8", errors="replace"):
        return False
    return os.name == "nt" or os.access(hook, os.X_OK)


def install(repo: Path, store: Path, competitors: Path, ours: Path) -> Path:
    """Copy this file into the store's tools/ and make it the clone's pre-push
    hook. A pre-push hook that this file did not write is never replaced."""
    tools = store / "tools"
    tools.mkdir(parents=True, exist_ok=True)
    dest = tools / "mirror_guard.py"
    if not dest.is_file() or dest.read_bytes() != Path(__file__).read_bytes():
        shutil.copyfile(__file__, dest)
    hook = hook_path(repo)
    if not own_hook(repo, hook):
        raise PolicyError(f"{hook} is outside the clone's git folder (core.hooksPath): not installed")
    if hook.exists() and HOOK_MARK not in hook.read_text(encoding="utf-8", errors="replace"):
        raise PolicyError(f"{hook} is another pre-push hook: not replaced; chain it by hand")
    hook.parent.mkdir(parents=True, exist_ok=True)
    text = "#!/bin/sh\n" + HOOK.format(
        python=sh_quote(Path(sys.executable).as_posix()), guard=sh_quote(dest.as_posix()),
        store=sh_quote(store.as_posix()), comp=sh_quote(competitors.as_posix()),
        ours=sh_quote(ours.as_posix()), pin=hashlib.sha256(dest.read_bytes()).hexdigest())
    if not hook.is_file() or hook.read_text(encoding="utf-8") != text:
        hook.write_text(text, encoding="utf-8", newline="\n")
    hook.chmod(hook.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    if not hook_active(repo):
        raise PolicyError(f"{hook} was written but git would not run it")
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
    ap.add_argument("--pin", help="pre-push: the SHA-256 the guard's file must have")
    ap.add_argument("rest", nargs="*", help="pre-push: remote name and URL")
    a = ap.parse_args()
    try:
        if a.mode == "install":
            print(install(a.repo.resolve(), a.store.resolve(), a.competitors.resolve(), a.ours.resolve()))
            return
        guard = Guard(a.store, a.competitors, a.ours)
        if a.mode == "scan":
            commits = git("rev-list", "--all", cwd=a.repo).decode().split()
            tags = [t for t in git("for-each-ref", "--format=%(objectname) %(objecttype)", "refs/tags",
                                   cwd=a.repo).decode().split("\n") if t.endswith(" tag")]
            bad = identities(a.repo, commits, [t.split()[0] for t in tags])
            bad += check(guard, blobs(a.repo, "--all"))
        else:
            if not a.rest:
                raise PolicyError("pre-push needs the remote's name")
            me = hashlib.sha256(Path(__file__).read_bytes()).hexdigest()
            if a.pin != me:
                raise PolicyError(f"{Path(__file__)} is not the guard the hook was installed with "
                                  "(--pin): run install again")
            paths, bad = pushed(a.repo, a.rest[0], sys.stdin.read())
            bad += check(guard, read_blobs(a.repo, paths))
    except PolicyError as e:
        print(f"mirror guard: {e}", file=sys.stderr)
        sys.exit(2)
    for b in bad:
        print(f"mirror guard: refused {b}", file=sys.stderr)
    if bad:
        print(f"mirror guard: {len(bad)} refusals: nothing may go off-site (docs/backups.md)", file=sys.stderr)
        sys.exit(1)
    print("mirror guard: ok", file=sys.stderr)


if __name__ == "__main__":
    main()
