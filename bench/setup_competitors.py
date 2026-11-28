#!/usr/bin/env python3
"""Install the competitor compilers into bench/competitors/ from official sources.

  python bench/setup_competitors.py

* OverPy 9.7.21       -- npm registry package `overpy` (npm install into a local folder)
* WrightKit wright 0.50.0 and opy-provider 0.4.15
                      -- GitHub releases of github.com/wrightkit/wright and /opy-rs
* OSTW v3.5.0 win-x64 -- GitHub release of github.com/ItsDeltin/Overwatch-Script-To-Workshop
* bench/ostw-harness  -- built with `dotnet build` against the downloaded Deltinteger.dll

Downloads are checked against the SHA-256 sums recorded below (WrightKit also
publishes .sha256 files; OSTW publishes none, so its sum was recorded at the
first download on 2026-11-28). Requires: node + npm, the .NET SDK (8 or newer)
with the .NET 8 runtime, and Python 3.10+. Windows x64 only.
"""
from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path

BENCH = Path(__file__).resolve().parent
COMP = BENCH / "competitors"
DL = COMP / "dl"

DOWNLOADS = [
    {
        "name": "wright",
        "url": "https://github.com/wrightkit/wright/releases/download/v0.50.0/wright-0.50.0-x86_64-pc-windows-msvc.zip",
        "sha256": "182fe01b425bbd56817a8dfe9c066a1f396a1b1b4c613e9ec8987e11d9c5a599",
        "dest": COMP / "wright",
    },
    {
        "name": "opy-provider",
        "url": "https://github.com/wrightkit/opy-rs/releases/download/v0.4.15/opy-provider-0.4.15-x86_64-pc-windows-msvc.tar.gz",
        "sha256": "22341102bc706546ecb9be225b7f0441154a280ad1c83a601212bf5cccf94621",
        "dest": COMP / "opy-provider",
    },
    {
        "name": "ostw",
        "url": "https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/releases/download/v3.5.0/v3.5.0-win-x64.zip",
        "sha256": None,  # filled from OSTW_SHA256 below
        "dest": COMP / "ostw",
    },
]
OSTW_SHA256_FILE = BENCH / "ostw-harness" / "ostw-v3.5.0-win-x64.sha256"


def sha256(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def fetch(d: dict) -> Path:
    DL.mkdir(parents=True, exist_ok=True)
    target = DL / d["url"].rsplit("/", 1)[1]
    if not target.exists():
        print(f"downloading {d['url']}")
        with urllib.request.urlopen(d["url"]) as r, open(target, "wb") as f:
            shutil.copyfileobj(r, f)
    got = sha256(target)
    want = d["sha256"]
    if want and got != want:
        target.unlink()
        raise SystemExit(f"{d['name']}: sha256 mismatch ({got} != {want})")
    print(f"{d['name']}: sha256 {got}")
    return target


def extract(archive: Path, dest: Path) -> None:
    if dest.exists():
        shutil.rmtree(dest)
    dest.mkdir(parents=True)
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as z:
            for m in z.namelist():
                if m.startswith("/") or ".." in Path(m).parts:
                    raise SystemExit(f"unsafe path in {archive.name}: {m}")
            z.extractall(dest)
    else:
        with tarfile.open(archive) as t:
            t.extractall(dest, filter="data")


def run(cmd: list[str], cwd: Path | None = None) -> None:
    print("+", " ".join(cmd))
    subprocess.run(cmd, cwd=cwd, check=True, shell=(sys.platform == "win32" and cmd[0] in ("npm", "npx")))


def main() -> int:
    COMP.mkdir(exist_ok=True)
    # OverPy from the npm registry, pinned.
    op = COMP / "overpy"
    op.mkdir(exist_ok=True)
    (op / "package.json").write_text(json.dumps({"name": "bench-overpy", "private": True}), encoding="utf-8")
    run(["npm", "install", "--no-audit", "--no-fund", "--save-exact", "overpy@9.7.21"], cwd=op)

    DOWNLOADS[2]["sha256"] = OSTW_SHA256_FILE.read_text().split()[0] if OSTW_SHA256_FILE.exists() else None
    for d in DOWNLOADS:
        extract(fetch(d), d["dest"])

    run(["dotnet", "build", "-c", "Release", str(BENCH / "ostw-harness")])
    print("done; now run: python bench/gen_workloads.py && python bench/run.py")
    return 0


if __name__ == "__main__":
    sys.exit(main())
