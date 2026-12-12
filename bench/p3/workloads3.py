"""Workload registry (METHODOLOGY.md section 3).

Hand-written and generated workloads are copied into bench/p3/gen/src/<name>/ (frozen;
their hashes go in the manifest). Corpus programs are used in place, in the pinned clone
under bench/competitors/opy-corpus (never committed). Variant sources (OverPy's size or
no-optimisation directives) are written next to the original as `<stem>.__p3<variant>.opy`
so that relative includes still resolve.
"""
from __future__ import annotations

import hashlib
import shutil
from dataclasses import dataclass, field
from pathlib import Path

from common import BENCH, P3
from tools3 import SIZE_DIRECTIVES

GEN = P3 / "gen"
SRC = GEN / "src"
PROBES = P3 / "probes"
CORPUS = BENCH / "competitors" / "opy-corpus"
SCALE = (1, 3, 10, 30, 100, 300, 1000)
EXCLUDED_PROJECTS = {"Zezombye__overpy"}

VARIANT_HEADER = {"size": SIZE_DIRECTIVES, "sizestrict": SIZE_DIRECTIVES + "#!optimizeStrict\n",
                  "noopt": "#!disableOptimizations\n"}


def shared_counter(text: str) -> str:
    """The OSTW port with one shared global loop counter, as the OverPy and OverRust versions
    have it (baseline section 4): `globalvar define i;` and `for (i = ...)` instead of a
    `for (define i = ...)` per loop."""
    if "for (define i = " not in text:
        return text
    head = "globalvar define g_totals;"
    if head not in text:
        raise ValueError("unexpected .del header")
    return text.replace(head, head + "\nglobalvar define i;", 1).replace("for (define i = ", "for (i = ")


@dataclass
class Workload:
    name: str
    tier: str                 # T0 | T1 | T2 | T3 | T4
    files: dict = field(default_factory=dict)  # ext -> Path
    project: str = ""         # corpus project (T4)
    rel: str = ""             # corpus path relative to the clone root (T4)

    def source(self, ext: str, variant: str = "") -> Path | None:
        p = self.files.get(ext)
        if p is None or not variant:
            return p
        v = p.with_name(f"{p.stem}.__p3{variant}{p.suffix}")
        text = p.read_text(encoding="utf-8-sig")
        want = shared_counter(text) if variant == "sharedi" else VARIANT_HEADER[variant] + text
        if not v.exists() or v.read_text(encoding="utf-8") != want:
            v.write_text(want, encoding="utf-8", newline="")
        return v


def _copy(name: str, src_dir: Path, stem: str) -> dict:
    d = SRC / name
    d.mkdir(parents=True, exist_ok=True)
    out = {}
    for ext in ("ovr", "opy", "del"):
        f = src_dir / f"{stem}.{ext}"
        if f.exists():
            shutil.copyfile(f, d / f"main.{ext}")
            out[ext] = d / f"main.{ext}"
    return out


def freeze() -> list[Workload]:
    """Copy T0-T3 sources into gen/src and return every T0-T3 workload."""
    rules = GEN / "rules"
    if not (rules / "rules1000").exists():
        raise SystemExit("run: python bench/gen_workloads.py --out bench/p3/gen/rules --sizes 1,3,10,30,100,300,1000")
    wl = [Workload("trivial", "T0", _copy("trivial", rules / "trivial", "main"))]
    (SRC / "empty").mkdir(parents=True, exist_ok=True)
    (SRC / "empty" / "main.ovr").write_text("", encoding="utf-8")
    for n in SCALE:
        wl.append(Workload(f"rules{n}", "T1", _copy(f"rules{n}", rules / f"rules{n}", "main")))
    for d in sorted(PROBES.iterdir()):
        if d.is_dir():
            wl.append(Workload(d.name, "T2", _copy(d.name, d, "main")))
    wl.append(Workload("koth", "T3", _copy("koth", BENCH / "modes" / "koth", "koth")))
    return wl


def hand_written() -> list[Workload]:
    """T0-T3 from the frozen copies (no re-copy)."""
    out = []
    for d in sorted(SRC.iterdir()):
        if d.name == "empty" or not d.is_dir():
            continue
        tier = ("T0" if d.name == "trivial" else "T1" if d.name.startswith("rules")
                else "T3" if d.name == "koth" else "T2")
        out.append(Workload(d.name, tier, {e: d / f"main.{e}" for e in ("ovr", "opy", "del") if (d / f"main.{e}").exists()}))
    order = {"T0": 0, "T1": 1, "T2": 2, "T3": 3}
    out.sort(key=lambda w: (order[w.tier], int(w.name[5:]) if w.tier == "T1" else 0, w.name))
    return out


def corpus() -> list[Workload]:
    """T4: every main file of the pinned corpus (bench/opy_corpus.py main_files).

    Pre-registered exclusions: the OverPy repository itself (Zezombye/overpy: the
    competitor's own tests and examples, its internal data), and byte-identical copies of a
    file already included (kept once, under its first path in sorted order).
    """
    import sys
    sys.path.insert(0, str(BENCH))
    import opy_corpus  # noqa: PLC0415
    out, seen = [], set()
    for proj in sorted(p for p in CORPUS.iterdir() if p.is_dir() and p.name not in EXCLUDED_PROJECTS):
        for f in opy_corpus.main_files(proj):
            if ".__p3" in f.name:
                continue
            digest = hashlib.sha256(f.read_bytes()).hexdigest()
            if digest in seen:
                continue
            seen.add(digest)
            rel = f.relative_to(CORPUS).as_posix()
            key = "c" + hashlib.sha1(rel.encode()).hexdigest()[:8]
            out.append(Workload(key, "T4", {"opy": f}, project=proj.name, rel=rel))
    return out


def source_hashes(wls: list[Workload]) -> dict:
    return {w.name: {ext: hashlib.sha256(p.read_bytes()).hexdigest() for ext, p in sorted(w.files.items())}
            for w in wls}
