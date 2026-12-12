#!/usr/bin/env python3
"""Set up everything the Phase III benchmark runs, from published sources, checked by hash.

  python bench/p3/setup3.py

1. bench/setup_competitors.py: OverPy 9.7.21 (npm), WrightKit 0.50.0 + opy-provider 0.4.15,
   OSTW v3.5.0, the OSTW harness.
2. WrightKit wright 0.50.3 + opy-provider 0.4.19 (latest on 2026-12-11), checked against
   the sums below (equal to the .sha256 files the releases publish).
3. The OverRust v1.0.0-rc.4 Windows zip from the GitHub release, checked against its
   SHA256SUMS; overrust.exe is copied to bench/p3/gen/overrust-rc4.exe (set P3_OVERRUST to it).
4. bench/p3/or-inproc (rc.4's compiler library in one process), built from the tag's sources.
5. The scaling workloads (bench/gen_workloads.py) and the frozen copies (workloads3.freeze).

The OverPy corpus is not downloaded here: it is licensed for this benchmark only and is
obtained with bench/opy_corpus.py (`--verify` checks it against the manifest).
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

P3 = Path(__file__).resolve().parent
BENCH = P3.parent
ROOT = BENCH.parent
sys.path.insert(0, str(BENCH))
import setup_competitors as S  # noqa: E402

LATEST = [
    {"name": "wright 0.50.3",
     "url": "https://github.com/wrightkit/wright/releases/download/v0.50.3/wright-0.50.3-x86_64-pc-windows-msvc.zip",
     "sha256": "67772b9996926f3862b086d8f27aa23e63f375ed6c0d147170074ee7b1fb7297",
     "dest": S.COMP / "wright-0.50.3"},
    {"name": "opy-provider 0.4.19",
     "url": "https://github.com/wrightkit/opy-rs/releases/download/v0.4.19/opy-provider-0.4.19-x86_64-pc-windows-msvc.tar.gz",
     "sha256": "0926f9df7623012b495483ca16e6d4b0bbe8c2c371f860228d669c0d70827726",
     "dest": S.COMP / "opy-provider-0.4.19"},
]
RC4 = {"name": "overrust v1.0.0-rc.4",
       "url": "https://github.com/Sepinz/overrust/releases/download/v1.0.0-rc.4/overrust-v1.0.0-rc.4-x86_64-pc-windows-msvc.zip",
       "sha256": "0c7fe6a9efedebb92be92f88aed7af99e2a64a24b082bd707a8c230259044746"}
RC4_EXE_SHA = "27112256c8a936544d6853d512d57e57089dd66b13c47708a87bfaa95cf34c5f"
RC4_COMMIT = "b28c11e"


def main() -> int:
    S.main()
    for d in LATEST:
        S.extract(S.fetch(d), d["dest"])
    z = S.fetch(RC4)
    gen = P3 / "gen"
    gen.mkdir(exist_ok=True)
    with zipfile.ZipFile(z) as zf:
        name = next(n for n in zf.namelist() if n.endswith("overrust.exe"))
        (gen / "overrust-rc4.exe").write_bytes(zf.read(name))
    got = S.sha256(gen / "overrust-rc4.exe")
    if got != RC4_EXE_SHA:
        raise SystemExit(f"overrust.exe sha256 {got} != {RC4_EXE_SHA}")
    print(f"overrust rc.4: {gen / 'overrust-rc4.exe'} (set P3_OVERRUST to this path)")
    # or-inproc must be built from the rc.4 sources
    head = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--short", "HEAD:crates"], capture_output=True,
                          text=True).stdout.strip()
    tag = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--short", f"{RC4_COMMIT}:crates"],
                         capture_output=True, text=True).stdout.strip()
    if head != tag:
        raise SystemExit(f"crates/ differs from {RC4_COMMIT}: build or-inproc from a checkout of the tag")
    shutil.copy(ROOT / "Cargo.lock", P3 / "or-inproc" / "Cargo.lock")
    env = dict(os.environ, CARGO_TARGET_DIR=str(gen / "or-inproc-target"))
    subprocess.run(["cargo", "build", "--release", "--offline", "--manifest-path",
                    str(P3 / "or-inproc" / "Cargo.toml")], env=env, check=True)
    S.run([sys.executable, str(BENCH / "gen_workloads.py"), "--out", "p3/gen/rules", "--sizes",
           "1,3,10,30,100,300,1000"], cwd=BENCH)
    sys.path.insert(0, str(P3))
    import workloads3  # noqa: PLC0415
    workloads3.freeze()
    print("done; next: python bench/opy_corpus.py --verify, then python bench/p3/bench3.py env --pass A")
    return 0


if __name__ == "__main__":
    sys.exit(main())
