"""Compile the std qualification pastes S1, S2 to Workshop text, check them,
and write MANIFEST.tsv. PREPARED, NOT RUN: this never starts the game.

    python -I verify/lib/stdq/pastes/build.py --overrust <exe>

For each paste: compile; refuse a paste holding a string the game's filter
refuses at import (common.FORBIDDEN_IN_PASTES) or a literal Null in a text
destroy; simulate it under `--scenario bots` (the scenario where dummy bots
join) and refuse to write it if it does not reach stage 99 or a PASS/FAIL row
fails there. The simulator column is a smoke test, not evidence.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from stdq import common  # noqa: E402

HERE = Path(__file__).resolve().parent
PASTES = ["s1-std-clock", "s2-std-zone"]


def check_text(name: str, text: str) -> list[str]:
    problems = [f"{name}: holds a string the game's filter refuses" for bad in common.FORBIDDEN_IN_PASTES
                if bad in text]
    for kind in ("Destroy HUD Text(Null)", "Destroy In-World Text(Null)",
                 "Destroy Progress Bar HUD Text(Null)", "Destroy Progress Bar In-World Text(Null)"):
        if kind in text:
            problems.append(f"{name}: literal Null in a text destroy (refused at import)")
    return problems


def simulate_rows(exe: str, path: Path) -> tuple[dict, list[tuple[str, str]]]:
    proc = common.run_overrust(exe, ["simulate", str(path), "--seconds", "45", "--scenario", "bots", "--json"])
    if proc.returncode != 0:
        raise common.OverrustError(f"simulate {path}: {proc.stderr[-1500:]}")
    data = json.loads(proc.stdout)
    globals_ = {g["name"]: g["text"] for g in data["globals"]}
    rows = []
    for e in data["effects"]:
        if e.get("action") == "Create HUD Text" and isinstance(e["args"][1], str):
            head = e["args"][1]
            if head.startswith(("PASS", "FAIL", "INFO")) or " passed " in head:
                rows.append((head, str(e["args"][2])))
    return globals_, rows


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--overrust")
    args = ap.parse_args(argv)
    exe = common.binary(args.overrust)
    manifest = [f"# binary\t{exe}\t{common.sha256_file(exe)}"]
    problems: list[str] = []
    for name in PASTES:
        src = HERE / f"{name}.ovr"
        text = common.compile_text(exe, src)
        problems += check_text(name, text) + check_text(name + ".ovr", src.read_text(encoding="utf-8"))
        globals_, rows = simulate_rows(exe, src)
        if globals_.get("stage") != "99":
            problems.append(f"{name}: stage {globals_.get('stage')} in the simulator, not 99")
        problems += [f"{name}: simulator {h} | {d}" for h, d in rows if h.startswith("FAIL")]
        if problems:
            continue
        out = HERE / f"{name}.ow"
        out.write_text(text, encoding="utf-8", newline="\n")
        manifest.append(f"{name}.ow\t{common.sha256_file(out)}\t{common.sha256_file(src)}")
        (HERE / f"{name}.sim.txt").write_text(
            "".join(f"{h}\t{d}\n" for h, d in rows), encoding="utf-8", newline="\n")
    if problems:
        for p in problems:
            print("REFUSED", p)
        return 1
    (HERE / "MANIFEST.tsv").write_text("\n".join(manifest) + "\n", encoding="utf-8", newline="\n")
    print("wrote", ", ".join(PASTES), "and MANIFEST.tsv")
    return 0


if __name__ == "__main__":
    sys.exit(main())
