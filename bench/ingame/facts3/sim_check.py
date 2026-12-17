"""The simulator's prediction for each row of s12-a21: does the row evaluate its probe?

    python -I bench/ingame/facts3/sim_check.py --overrust PATH/overrust.exe

Server Load Peak is a stand-in in the simulator, so the paste's own verdicts mean nothing there. This
runs the paste once per row with `only_row` set to that row (99: no row), and counts the
`oracle:nearest_walkable_position` reliance entries of `simulate --json`: the probes the row
evaluated, less those of the run with no row (the rules' start-up checks). Writes
`sim/s12-a21-rows.tsv`.
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
SRC = HERE / "s12-a21.ovr"
LINE = "global only_row: Number = 0;"
ROWS = [(1, "C1", 3), (2, "C2", 3), (3, "C3", 3), (4, "A21a", None), (5, "A21b", None), (6, "A21c", None),
        (7, "A21d", None), (8, "S12c", 3), (9, "S12a", None), (10, "S12r", None)]
# The rows asked in a rule's conditions. The simulator checks conditions every tick whatever its
# accounting model, so these are counted with the row's rule alone in the program: a probe at every
# check (one a tick) is "ran", none is "skipped".
RULES = {"A21d": "A21d one condition", "S12c": "S12c list, true first", "S12a": "S12a list, false first",
         "S12r": "S12r list, probe first"}
SECONDS = 150


def without(text: str, keep: str | None) -> str:
    """The program with every condition rule but `keep` removed."""
    for name in RULES.values():
        if name == keep:
            continue
        text, n = re.subn(r'rule "' + re.escape(name) + r'" when [^{]*\{\n    x \+= 1;\n\}\n', "", text)
        if n != 1:
            raise SystemExit(f"s12-a21.ovr: rule {name!r} not found")
    return text


def probes(binary: Path, row: int, keep: str | None = "all") -> tuple[int, int]:
    text = SRC.read_text(encoding="utf-8")
    if text.count(LINE) != 1:
        raise SystemExit("s12-a21.ovr: the only_row line changed")
    if keep != "all":
        text = without(text, keep)
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / "row.ovr"
        p.write_text(text.replace(LINE, f"global only_row: Number = {row};"), encoding="utf-8")
        r = subprocess.run([str(binary), "simulate", str(p), "--json", "--seconds", str(SECONDS)],
                           capture_output=True, text=True, encoding="utf-8", timeout=600)
    if r.returncode != 0:
        raise SystemExit(f"row {row}: simulate failed: {r.stderr[:300]}")
    out = json.loads(r.stdout)
    if {g["name"]: g["value"] for g in out["globals"]}.get("stage") != 99:
        raise SystemExit(f"row {row}: the run did not reach stage 99 in {SECONDS} s")
    ticks = round(out["work"]["ticks_run"])
    return sum(e["count"] for e in out["reliance"] if e["id"] == "oracle:nearest_walkable_position"), ticks


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--overrust", required=True, type=Path)
    args = ap.parse_args(argv)
    base, _ = probes(args.overrust, 99, None)
    lines = ["row\tprobes\tout of\tsimulator\tcontrol expects"]
    for n, name, want in ROWS:
        if name in RULES:
            k, of = probes(args.overrust, 99, RULES[name])
        else:
            k, of = probes(args.overrust, n, None)[0] - base, 3
        say = "ran" if k == of else "skipped" if k == 0 else f"mixed"
        lines.append(f"{name}\t{k}\t{of}\t{say}\t{'ran' if want == 3 else '-'}")
        print(lines[-1], flush=True)
    lines.append(f"# value rows: probes in the row's 3 trials (no condition rule in the program; {base} with no row). "
                 f"Condition rows: probes with the row's rule alone and no trial, out of the ticks run. "
                 f"{SECONDS} s; {args.overrust.name}")
    (HERE / "sim").mkdir(exist_ok=True)
    (HERE / "sim" / "s12-a21-rows.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
