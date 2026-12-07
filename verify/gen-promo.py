"""Writes the promotion-audit pastes of v0.9 (verify/promo-*.ow).

    python verify/gen-promo.py [--exe PATH] [--check]

promo-o7.ow and promo-o9.ow are the compiled sources. promo-o9.ow is
also written twice more with another `modes` block: promo-o9-escort.ow
(Escort on Dorado, which also runs O7's spawn-room row) and
promo-o9-deathmatch.ow (free for all, no objective). promo-o6.ow is the
compiled promo-o6.ovr. --check fails if a written paste is out of date.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
CONTROL = """        Control {
            enabled maps {
                Lijiang Tower
            }
        }
"""
VARIANTS = {
    "escort": """        Escort {
            enabled maps {
                Dorado
            }
        }
""",
    "deathmatch": """        Deathmatch {
        }
""",
}


RAW_O6 = """
rule("O6 raw: truthiness of non-Boolean conditions, For variable at the end")
{
	event
	{
		Ongoing - Global;
	}

	conditions
	{
		Global.o6_go == 1;
	}

	actions
	{
		Global.o6_src = Array(0, 0.5, -1, 2, Null, True, False, Vector(0, 0, 0), Vector(1, 0, 0), 0.0001);
		Global.o6_t = Empty Array;
		For Global Variable(o6_i, 0, Count Of(Global.o6_src), 1);
			If(Global.o6_src[Global.o6_i]);
				Modify Global Variable(o6_t, Append To Array, Global.o6_i);
			End;
		End;
		Global.o6_end = Global.o6_i;
		Global.o6_fi = Filtered Array(Array(0, 1, 2, 3, 4, 5, 6, 7, 8, 9), Global.o6_src[Current Array Element]);
		Global.o6_e = Empty Array;
		For Global Variable(o6_i, 0, Count Of(Global.o6_e), 1);
		End;
		Global.o6_end0 = Global.o6_i;
		Global.o6_ok = Count Of(Global.o6_t) == Count Of(Global.o6_fi);
		For Global Variable(o6_i, 0, Count Of(Global.o6_t), 1);
			If(Global.o6_t[Global.o6_i] != Global.o6_fi[Global.o6_i]);
				Global.o6_ok = False;
			End;
		End;
		Create HUD Text(All Players(All Teams), Custom String("RAW   If and Filtered Array agree on truth: {0}   (kept {1} and {2} of 10)", Global.o6_ok, Count Of(Global.o6_t), Count Of(Global.o6_fi)), Custom String("kept by If: {0} {1} {2}", Global.o6_t[0], Global.o6_t[1], Custom String("{0} {1} {2}", Global.o6_t[2], Global.o6_t[3], Global.o6_t[4])), Null, Left, 6, Color(Yellow), Color(Gray), Color(White), String, Default Visibility);
		Create HUD Text(All Players(All Teams), Custom String("RAW   For variable after the loop: {0} (expect 10)   empty array: {1} (expect 0)", Global.o6_end, Global.o6_end0), Null, Null, Left, 7, Color(Yellow), Color(White), Color(White), String, Default Visibility);
	}
}
"""


def compile_ovr(exe: Path, name: str) -> str:
    # Without O6 and O9 (defaults since the audit) and O7 (since Phase II):
    # the pastes compare loops and filters with the built-ins, and repeated
    # actions with one, which those passes would put there.
    out = subprocess.run([str(exe), "compile", str(HERE / f"{name}.ovr"),
                          "--no-opt=living-players,loop-builtins,no-churn"],
                         capture_output=True, text=True, encoding="utf-8", check=False)
    if out.returncode != 0:
        sys.exit(f"{name}.ovr does not compile:\n{out.stderr}")
    return out.stdout


def pastes(exe: Path) -> dict[str, str]:
    out = {name: compile_ovr(exe, name) for name in ("promo-o6", "promo-o7", "promo-o9")}
    out["promo-o6"] = out["promo-o6"].rstrip() + "\n" + RAW_O6
    base = out["promo-o9"]
    if base.count(CONTROL) != 1:
        sys.exit("promo-o9.ow: the Control modes block is not where it was")
    for variant, block in VARIANTS.items():
        out[f"promo-o9-{variant}"] = base.replace(CONTROL, block)
    return out


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--exe", default=str(ROOT / "target" / "release" / "overrust.exe"))
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    stale = []
    for name, text in pastes(Path(args.exe)).items():
        path = HERE / f"{name}.ow"
        text = re.sub(r"\r\n", "\n", text)
        if args.check:
            have = path.read_text(encoding="utf-8").replace("\r\n", "\n") if path.exists() else ""
            if have != text:
                stale.append(path.name)
            continue
        path.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {path.name}")
    if stale:
        print(f"out of date: {', '.join(stale)}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
