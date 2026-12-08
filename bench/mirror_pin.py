#!/usr/bin/env python3
"""Pin the store files that need OFFSITE-ALLOW.txt, after checking each by
content, so the guard lifts its program and binary rules for exactly those
bytes at exactly that path, never for a name alone.

  python bench/mirror_pin.py --repo C:/OverRust-mirror --ours C:/Projects/OverRust \\
      --competitors C:/Projects/OverRust/bench/competitors [--accept FILE] [--write]

Every version of every file in the mirror's history is checked, and the
store files named by `--add` (by default, the patterns the list still has,
so a list of patterns is turned into pins once). One the guard refuses only for a rule a pin lifts (a
program, binary data, UTF-16 text) is pinned when every other rule passes
(competitor bytes, exact or with whitespace changed, corpus lines, e-mail
addresses) and it is attributable to us:

* history: its bytes are a blob of OverRust's own git history;
* lines: at least half of its long lines are lines of that history;
* output: our tools' output, every line of it (`tool_output_problems`): the
  simulator's report, a cargo test run, an OverRust diagnostic with its source
  excerpt; a value, an excerpt or a continued line counts only under the line
  it belongs to, and every program the output names is a file of that history
  (so a run of someone else's program is not ours).

Rule names do not make a program ours: they survive a translation whose lines
are all rewritten. Such a file goes to `--accept`, after a look.
* build: an OverRust build (a PE file whose strings name our crates many
  times), its strings passing the same content rules as text;
* bundle: a worktree bundle whose commits are all by the mirror's identity
  and whose every new file passes the same content rules;
* accepted: listed in `--accept` (the store's OFFSITE-ACCEPT.txt: path,
  sha256 and reason, tab-separated) after
  someone looked at it; the reason is kept in the file.

Nothing else is pinned: it is listed, and stays refused. Without `--write`
it only reports. docs/backups.md has the rules.
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import re
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import mirror_guard as mg  # noqa: E402

LIFTED = ("a program ", "binary data ", "UTF-16 text ", "looks like a program ",
          "a user-profile path ")
ORDER = ("history", "lines", "output", "build", "bundle", "accepted")
TITLES = {
    "history": "its bytes are a blob of OverRust's own git history",
    "lines": "at least half of its long lines are lines of OverRust's history",
    "output": "output of our tools, every line, naming only our own programs",
    "build": "an OverRust build: its strings name our crates and pass the content rules",
    "bundle": "a worktree bundle: unpacked, commits by the mirror's identity, every file scanned",
    "accepted": "looked at by hand; the reason follows the path",
}


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def blob_id(data: bytes) -> str:
    return hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()


SOURCE = r"([\w.-]+\.(?:ovr|ow|opy)):\d+"
# Each line our tools print, by kind: the simulator, a cargo test run, an
# OverRust diagnostic. A kind in FOLLOWS counts only right after a line of
# one of the kinds it names, so a value, a source excerpt or a continued
# sentence cannot stand on its own.
KINDS = [
    ("blank", r""),
    ("head", r"Simulated \d+(?:\.\d+)? s \(\d+ ticks\)(?: with \d+ players?)?;? ?.*"),
    ("head", r"work: \d+ actions and \d+ values evaluated \((?:\d+(?:\.\d+)?) and (?:\d+(?:\.\d+)?) per tick\)"),
    ("head", r"busiest tick: \d+ actions, \d+ values"),
    ("vars", r"(?:global|player) variables at the end:"),
    ("head", r"\(no actions on the game\)"),
    ("unknowns", r"not measured in game \(the run rests on these; see docs/fidelity\.md\):"),
    ("value", r" {4}[A-Za-z_]\w* = (?:.*[^;{\s])?"),
    ("vars", r" {4}Player \d+:"),
    ("value", r" {6}[A-Za-z_]\w* = (?:.*[^;{\s])?"),
    ("trace", r" *\d+(?:\.\d+)?s  [A-Z][\w ]*\(.*\)   \[" + SOURCE + r"(?: via " + SOURCE + r")*\]"),
    ("unknown", r" {4}(?:unknown|assumed|approximate) +[\w.:-]+: \d+ times?, first at \d+(?:\.\d+)?s(?: \["
     + SOURCE + r"(?: via " + SOURCE + r")*\])?"),
    ("head", r" {4}" + SOURCE + r": passes only by relying on behaviour the simulator does not know .*"),
    ("head", r" {4}rests on \d+ unknowns? \([\w.\-, ]+\)"),
    ("head", r"\d+ tests? rel(?:y|ies) on behaviour the simulator does not know .*"),
    ("head", r"running \d+ tests?"),
    ("head", r"test [\w:]+ \.\.\. (?:ok|FAILED|ignored)(?: \(\d+(?:\.\d+)? s\))?"),
    ("head", r"test result: (?:ok|FAILED)\. \d+ passed; \d+ failed.*"),
    ("head", r" *(?:Compiling|Finished|Running|Doc-tests) .*"),
    ("diag", r"(?:warning|error|note|help)(?:\[[EW]\d{4}\])?: .*"),
    ("diag", r" *--> [\w./\\:-]+:\d+:\d+"),
    ("excerpt", r" *\d* \|.*"),
    ("excerpt", r" *= (?:note|help): .*"),
    ("continued", r" {17}\S.*"),
]
KINDS = [(k, re.compile(p)) for k, p in KINDS]
FOLLOWS = {
    "value": {"vars", "value"},
    "excerpt": {"diag", "excerpt"},
    "unknown": {"unknowns", "unknown", "continued"},
    "continued": {"unknown", "continued", "head", "trace"},
}


MAX_LINE = 200        # no line of output is longer,
MAX_NOTE = 1000       # but the simulator's note on an assumption, one line
MAX_RUN = {"excerpt": 8, "continued": 4, "diag": 3}  # free-text lines in a row, at most
ARROW = re.compile(r" *--> (?:.*[\\/])?([^\\/]+\.(?:ovr|ow|opy)):\d+:\d+")


def tool_output_problems(text: str, sources: set[str] | None = None) -> list[str]:
    """The lines of `text` that are not our tools' output, or whose source
    file is not one `sources` names; empty if every line is output. Lines
    whose text is free (a source excerpt, a continued sentence) come only a
    few in a row, and no line is longer than MAX_LINE, so a program cannot
    be carried inside output."""
    bad = []
    prev, run = "blank", 0
    for line in text.lstrip("\ufeff").splitlines():
        line = line.rstrip("\r")
        kind = next((k for k, p in KINDS if p.fullmatch(line)
                     and (k not in FOLLOWS or prev in FOLLOWS[k])), None)
        if len(line) > (MAX_NOTE if kind == "continued" else MAX_LINE):
            kind = None
        run = run + 1 if kind == prev else 1
        if kind is None:
            bad.append(line[:MAX_LINE])
        elif kind in MAX_RUN and run > MAX_RUN[kind]:
            bad.append(f"{line} (more than {MAX_RUN[kind]} {kind} lines in a row)")
        elif sources is not None:
            arrow = ARROW.fullmatch(line) if kind == "diag" else None
            named = [arrow.group(1)] if arrow else (
                re.findall(SOURCE, line) if kind in ("trace", "unknown", "head") else [])
            bad += [f"{line} (not our file: {s})" for s in named if s not in sources]
        prev = kind or "bad"
    return bad


# A path into a user's profile, which a build may embed (cargo's registry,
# a PDB): it carries the Windows user name.
PROFILE = re.compile(rb"[A-Za-z]:[\\/]+(?:Users|Documents and Settings)[\\/]+[^\\/\0\n]+[\\/]", re.I)
CRATE = b"overrust-compiler"
MIN_CRATE = 10


class Ours:
    """What OverRust's own git history (every ref of `ours`) holds."""

    def __init__(self, ours: Path):
        out = mg.git("rev-list", "--objects", "--all", cwd=ours).decode("utf-8", "surrogateescape")
        objs = {l.split(" ", 1)[0]: set() for l in out.splitlines() if " " in l}
        self.objects = {l.split(" ", 1)[0] for l in out.splitlines()}
        common = mg.git("rev-parse", "--path-format=absolute", "--git-common-dir", cwd=ours)
        self.store = Path(common.decode().strip()) / "objects"
        # the programs our tools may name in their output
        self.sources = {l.split(" ", 1)[1].rsplit("/", 1)[-1] for l in out.splitlines()
                        if re.search(r" .*\.(?:ovr|ow|opy)$", l)}
        self.lines: set[str] = set()
        for _, _, data in mg.read_blobs(ours, objs):
            text = mg.lenient_text(data) if len(data) <= 5 << 20 else None
            if text is not None:
                self.lines |= mg.long_lines(text)

    def why(self, guard: mg.Guard, rel: str, data: bytes) -> str | None:
        """The category that makes the file ours, or None."""
        if blob_id(data) in self.objects:
            return "history"
        text = mg.lenient_text(data)
        if text is None:
            return "build" if self.build(guard, rel, data) else None
        own = mg.long_lines(text)
        if own and len(own & self.lines) * 2 >= len(own):
            return "lines"
        if not tool_output_problems(text, self.sources):
            return "output"
        return None

    @staticmethod
    def build(guard: mg.Guard, rel: str, data: bytes) -> bool:
        if not data.startswith(b"MZ") or data.count(CRATE) < MIN_CRATE:
            return False
        if PROFILE.search(data) or PROFILE.search(utf16_strings(data)) or PROFILE.search(utf16_strings(data, be=True)):
            return False  # names a user's profile folder: kept local
        strings = b"\n".join([*re.findall(rb"[\x20-\x7e]{8,}", data), utf16_strings(data),
                              utf16_strings(data, be=True)])
        return guard.refuse(rel + ".strings", strings, assume_pinned=True) is None


def utf16_strings(data: bytes, be: bool = False) -> bytes:
    """The UTF-16 strings (little-endian, or big-endian with `be`) of 8 or more
    printable characters, as ASCII lines."""
    unit = rb"(?:\x00[\x20-\x7e]){8,}" if be else rb"(?:[\x20-\x7e]\x00){8,}"
    return b"\n".join(m.replace(b"\0", b"") for m in re.findall(unit, data))


def names_profile(guard: mg.Guard, data: bytes) -> bool:
    """Whether the text names the current user's profile folder."""
    text, _ = mg.decode(data)
    return text is not None and guard.profile.search(text) is not None


def bundle_problem(guard: mg.Guard, objects: Path, data: bytes) -> str | None:
    """Why a git bundle is not plainly ours, or None."""
    if not data.startswith(b"# v2 git bundle\n") and not data.startswith(b"# v3 git bundle\n"):
        return "not a git bundle"
    with tempfile.TemporaryDirectory() as t:
        b = Path(t) / "b.bundle"
        b.write_bytes(data)
        r = Path(t) / "r"
        mg.git("init", "-q", str(r), cwd=Path(t))
        (r / ".git" / "objects" / "info" / "alternates").write_bytes(objects.as_posix().encode() + b"\n")
        heads = mg.git("bundle", "list-heads", str(b), cwd=r).decode().split()
        shas, names = heads[0::2], heads[1::2]
        head = data.split(b"\n\n", 1)[0].decode("utf-8", "replace").splitlines()
        prereq = [l[1:41] for l in head if l.startswith("-")]
        mg.git("fetch", "-q", str(b), *[f"+{n}:refs/b/{i}" for i, n in enumerate(names)], cwd=r)
        commits = mg.git("rev-list", *shas, "--not", *prereq, cwd=r).decode().split()
        bad = mg.identities(r, commits, [])
        if bad:
            return bad[0]
        out = mg.git("rev-list", "--objects", *shas, "--not", *prereq, cwd=r).decode("utf-8", "surrogateescape")
        paths = {l.split(" ", 1)[0]: {l.split(" ", 1)[1]} for l in out.splitlines() if " " in l}
        for _, ps, blob in mg.read_blobs(r, paths):
            for p in ps:
                why = guard.refuse(p, blob, assume_pinned=True)
                if why:
                    return f"{p}: {why}"
                if names_profile(guard, blob):
                    return f"{p}: a user-profile path"
    return None


def candidates(repo: Path, store: Path, wanted: list[str]):
    """(path, bytes) of every file version the mirror's history holds, and
    of the store files `wanted` names (patterns, without case)."""
    seen = set()
    for _, ps, data in mg.blobs(repo, "--all"):
        for p in ps:
            seen.add((p, sha256(data)))
            yield p, data
    for f in sorted(store.rglob("*")):
        rel = f.relative_to(store).as_posix()
        if (f.is_file() and rel not in (mg.LOCAL_ONLY, mg.OFFSITE_ALLOW)
                and any(mg.fnmatch.fnmatchcase(rel.casefold(), w) for w in wanted)):
            data = f.read_bytes()
            if (rel, sha256(data)) not in seen:
                yield rel, data


HASH = re.compile(r"[0-9a-f]{64}")


def accepted(f: Path | None) -> dict[tuple[str, str], str]:
    """OFFSITE-ACCEPT.txt: `path<TAB>sha256<TAB>reason` per line. A line
    that is not that whole is an error, never skipped."""
    out = {}
    if f:
        text = f.read_text(encoding="utf-8").lstrip("\ufeff")
        for n, line in enumerate(text.splitlines(), 1):
            if not line.strip() or line.startswith("#"):
                continue
            parts = line.split("\t", 2)
            if (len(parts) != 3 or not parts[0].strip() or parts[0] != parts[0].strip()
                    or not HASH.fullmatch(parts[1]) or not parts[2].strip()):
                raise mg.PolicyError(f"{f.name} line {n}: not `path<TAB>sha256<TAB>reason`")
            out[(parts[0], parts[1])] = parts[2].strip()
    return out


def classify(guard, store, repo, ours, accept, wanted):
    us = Ours(ours)
    pins: dict[str, set[tuple[str, str]]] = {k: set() for k in ORDER}
    left: list[str] = []
    for rel, data in candidates(repo, store, wanted):
        why = guard.refuse(rel, data)
        if why is None or not why.startswith(LIFTED):
            continue  # passes without a pin, or stays refused whatever is pinned
        h = sha256(data)
        rest = guard.refuse(rel, data, assume_pinned=True)
        if rest:
            left.append(f"{rel} {h[:12]}: {rest}")
        elif names_profile(guard, data):
            # Only a file looked at by hand, from the history before the rule.
            if (rel, h) in accept:
                pins["accepted"].add((rel, h))
            else:
                left.append(f"{rel} {h[:12]}: a user-profile path; not accepted")
        elif kind := us.why(guard, rel, data):
            pins[kind].add((rel, h))
        elif rel.startswith("wip/") and rel.endswith("/unpushed.bundle"):
            problem = bundle_problem(guard, us.store, data)
            if problem:
                left.append(f"{rel} {h[:12]}: bundle: {problem}")
            else:
                pins["bundle"].add((rel, h))
        elif (rel, h) in accept:
            pins["accepted"].add((rel, h))
        else:
            left.append(f"{rel} {h[:12]}: {why}; not attributable")
    return pins, left


def render(pins, accept) -> str:
    out = [f"# OFFSITE-ALLOW.txt, written by bench/mirror_pin.py on {datetime.date.today()}.",
           "# A pin lifts the program and binary rules of bench/mirror_guard.py for",
           "# exactly these bytes at exactly this path; every other rule still applies.",
           "# Lines that are not pins lift nothing. Regenerate with mirror_pin.py --write."]
    for k in ORDER:
        if pins[k]:
            out += ["", f"# {k} ({len(pins[k])}): {TITLES[k]}"]
            for rel, h in sorted(pins[k]):
                if k == "accepted":
                    out.append(f"# {accept[(rel, h)]}")
                out.append(f"sha256:{h}  {rel}")
    return "\n".join(out) + "\n"


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--repo", type=Path, required=True)
    ap.add_argument("--store", type=Path, default=Path("C:/OverRust-durable"))
    ap.add_argument("--competitors", type=Path, required=True)
    ap.add_argument("--ours", type=Path, required=True)
    ap.add_argument("--accept", type=Path)
    ap.add_argument("--add", nargs="*", default=None, metavar="PATTERN",
                    help="store files to consider besides the mirror's history "
                         "(default: the patterns OFFSITE-ALLOW.txt still has)")
    ap.add_argument("--write", action="store_true")
    a = ap.parse_args()
    try:
        guard = mg.Guard(a.store, a.competitors, a.ours)
        wanted = guard.allow if a.add is None else [w.casefold() for w in a.add]
        guard.pins, guard.allow = {}, []  # judge every file afresh
        accept = accepted(a.accept)
        pins, left = classify(guard, a.store, a.repo, a.ours, accept, wanted)
    except mg.PolicyError as e:
        sys.exit(f"mirror pin: {e}")
    for k in ORDER:
        print(f"{k}: {len(pins[k])} pins, {len({r for r, _ in pins[k]})} paths")
    for line in left:
        print(f"not pinned: {line}")
    if a.write:
        (a.store / mg.OFFSITE_ALLOW).write_text(render(pins, accept), encoding="utf-8", newline="\n")
        print(f"wrote {a.store / mg.OFFSITE_ALLOW}")


if __name__ == "__main__":
    main()
