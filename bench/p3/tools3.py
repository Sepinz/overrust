"""The configurations under test (METHODOLOGY.md section 2) and the runtime floors."""
from __future__ import annotations

import json
import os
from dataclasses import dataclass, field
from pathlib import Path

from common import BENCH, sh, sha256_file, sha256_tree

COMP = Path(os.environ.get("P3_COMPETITORS", BENCH / "competitors"))
OVERRUST = Path(os.environ.get("P3_OVERRUST", "C:/OverRust-durable/bench-tools/overrust-rc4.exe"))
OVERRUST_SHA = "27112256c8a936544d6853d512d57e57089dd66b13c47708a87bfaa95cf34c5f"
# A development build, used only by the dx-lsp-p8 supplement next to rc.4 (never for the baseline).
OVERRUST_DEV = Path(os.environ.get("P3_OVERRUST_DEV", "C:/OverRust-durable/bench-tools/overrust-p8-30f8531.exe"))
OVERPY_DIR = COMP / "overpy" / "node_modules" / "overpy"
WRIGHT = COMP / "wright-0.50.3" / "wright-0.50.3-x86_64-pc-windows-msvc" / "wright.exe"
WRIGHT_LSP = WRIGHT.parent / "wright-lsp.exe"
PROVIDER = COMP / "opy-provider-0.4.19" / "opy-provider.exe"
WRIGHT050 = COMP / "wright" / "wright-0.50.0-x86_64-pc-windows-msvc" / "wright.exe"
PROVIDER0415 = COMP / "opy-provider" / "opy-provider.exe"
OSTW_HARNESS = COMP / "ostw-harness-bin" / "OstwHarness.exe"
OSTW_DIR = COMP / "ostw" / "bin" / "Release" / "v3.5.0-win-x64"

SIZE_DIRECTIVES = "#!optimizeForSize\n#!optimizeForSizeAggressive\n"
OSTW_BEST = "OptimizeOutput=true,CompileMiscellaneousComments=false"


@dataclass
class Config:
    id: str
    family: str          # overrust | overpy | wrightkit | ostw
    ext: str             # source language read: ovr | opy | del
    argv: callable       # (src: Path) -> list[str]  (program to stdout)
    variant: str = ""    # "size": source gets OverPy's size directives
    env: dict = field(default_factory=dict)
    ranked: bool = True  # may appear in cross-tool win/loss statements
    headline: bool = False
    note: str = ""

    def environ(self) -> dict | None:
        if not self.env:
            return None
        e = dict(os.environ)
        e.update(self.env)
        return e


def _or(*extra: str):
    return lambda src: [str(OVERRUST), "compile", str(src), "-q", *extra]


def _opy(src: Path) -> list[str]:
    return ["node", str(OVERPY_DIR / "cli.js"), "compile", "-i", str(src)]


def _wk(wright: Path, provider: Path, cache: bool):
    def f(src: Path) -> list[str]:
        a = [str(wright), "compile", "--kind", "opy", "--opy-provider", str(provider), str(src),
             "-o", "-", "--force", "--color", "never"]
        return a if cache else a + ["--no-cache"]
    return f


def _ostw(src: Path) -> list[str]:
    return [str(OSTW_HARNESS), "compile", str(src), "-"]


CONFIGS: dict[str, Config] = {c.id: c for c in [
    Config("or", "overrust", "ovr", _or(), headline=True, note="default"),
    Config("or-size", "overrust", "ovr", _or("--goal", "size"), note="--goal size"),
    Config("or-port", "overrust", "ovr", _or("--portable"), note="--portable"),
    Config("or-exp", "overrust", "ovr", _or("--experimental", "all"), ranked=False,
           note="--experimental all (not verified in game; never ranked)"),
    Config("or-opy", "overrust", "opy", _or(), headline=True, note="default, reading the OverPy source"),
    Config("or-opy-size", "overrust", "opy", _or("--goal", "size"), note="--goal size, OverPy source"),
    Config("opy", "overpy", "opy", _opy, headline=True, note="default (speed optimisations)"),
    Config("opy-size", "overpy", "opy", _opy, variant="size", note="#!optimizeForSize + #!optimizeForSizeAggressive"),
    Config("opy-size-strict", "overpy", "opy", _opy, variant="sizestrict",
           note="size directives + #!optimizeStrict (no type-coercion rewrites); code size only"),
    Config("wk", "wrightkit", "opy", _wk(WRIGHT, PROVIDER, cache=True), headline=True,
           note="default (run cache on)"),
    Config("wk-nc", "wrightkit", "opy", _wk(WRIGHT, PROVIDER, cache=False), note="--no-cache (benchmark setting)"),
    Config("wk-size", "wrightkit", "opy", _wk(WRIGHT, PROVIDER, cache=False), variant="size",
           note="--no-cache, OverPy size directives"),
    Config("wk-size-strict", "wrightkit", "opy", _wk(WRIGHT, PROVIDER, cache=False), variant="sizestrict",
           note="--no-cache, size directives + #!optimizeStrict; code size only"),
    Config("wk050", "wrightkit", "opy", _wk(WRIGHT050, PROVIDER0415, cache=False), ranked=False,
           note="wright 0.50.0 + provider 0.4.15, --no-cache (continuity)"),
    Config("ostw", "ostw", "del", _ostw, headline=True, note="default settings (= optimize_output true)"),
    Config("ostw-best", "ostw", "del", _ostw, env={"OSTW_SETTINGS": OSTW_BEST},
           note="optimize_output=true, compile_miscellaneous_comments=false"),
    Config("ostw-sharedi", "ostw", "del", _ostw, variant="sharedi",
           note="default settings; the port with one shared loop counter (added 2026-12-12)"),
]}

# Each tool's own optimiser switched off: per-tool section only (METHODOLOGY 2).
NOOPT: dict[str, Config] = {c.id: c for c in [
    Config("or-noopt", "overrust", "ovr", _or("--no-opt"), ranked=False),
    Config("or-opy-noopt", "overrust", "opy", _or("--no-opt"), ranked=False),
    Config("opy-noopt", "overpy", "opy", _opy, variant="noopt", ranked=False),
    Config("ostw-noopt", "ostw", "del", _ostw, env={"OSTW_SETTINGS": "OptimizeOutput=false"}, ranked=False),
]}


def floors(empty_ovr: Path) -> dict[str, list[str]]:
    """Runtime start-up floors (METHODOLOGY 4.1)."""
    return {
        "node": ["node", "-e", "0"],
        "node+overpy": ["node", "-e", f"require({json.dumps(str(OVERPY_DIR))})"],
        "dotnet-harness": [str(OSTW_HARNESS), "noop"],
        "dotnet-harness+ostw-data": [str(OSTW_HARNESS), "load"],
        "wright-version": [str(WRIGHT), "--version"],
        "overrust-version": [str(OVERRUST), "--version"],
        "overrust-empty": [str(OVERRUST), "compile", str(empty_ovr), "-q"],
    }


def versions() -> dict:
    """Versions and hashes of everything measured (env.json)."""
    out: dict = {}
    out["overrust"] = {"version": sh([str(OVERRUST), "--version"]).stdout.strip(),
                       "sha256": sha256_file(OVERRUST), "expected_sha256": OVERRUST_SHA}
    pkg = json.loads((OVERPY_DIR / "package.json").read_text(encoding="utf-8"))
    out["overpy"] = {"version": pkg["version"], "node": sh(["node", "--version"]).stdout.strip(),
                     "package_tree_sha256": sha256_tree(OVERPY_DIR),
                     "lockfile_sha256": sha256_file(COMP / "overpy" / "package-lock.json")}
    out["wrightkit"] = {"version": sh([str(WRIGHT), "--version"]).stdout.strip(),
                        "wright_sha256": sha256_file(WRIGHT), "provider_sha256": sha256_file(PROVIDER),
                        "wright_lsp_sha256": sha256_file(WRIGHT_LSP)}
    out["wrightkit050"] = {"version": sh([str(WRIGHT050), "--version"]).stdout.strip(),
                           "wright_sha256": sha256_file(WRIGHT050), "provider_sha256": sha256_file(PROVIDER0415)}
    dn = sh(["dotnet", "--list-runtimes"]).stdout
    out["ostw"] = {"version": (OSTW_DIR / "Version").read_text().strip() if (OSTW_DIR / "Version").exists() else "?",
                   "deltinteger_sha256": sha256_file(OSTW_DIR / "Deltinteger.dll"),
                   "harness_sha256": sha256_file(OSTW_HARNESS),
                   "harness_source_sha256": sha256_file(BENCH / "ostw-harness" / "Program.cs"),
                   "dotnet_runtimes": [l for l in dn.splitlines() if "NETCore" in l],
                   "default_settings": sh([str(OSTW_HARNESS), "settings", str(BENCH / "modes" / "koth" / "koth.del")]).stdout.strip()}
    return out
