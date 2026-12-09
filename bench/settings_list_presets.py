#!/usr/bin/env python3
"""Write the presets that show every hero and map name in a settings copy,
in any language (Phase II C, settings: list names).

The settings tables hold only the list names some copy showed (two). Each
preset here disables a quarter of the catalog's heroes (`heroes/General`)
and, in each mode of MODES, a quarter of the catalog's maps: entry k (from
0) is in `lists-<q>.txt` when k % 4 == q - 1. A disabled quarter is the
shorter list, so a copy should write it as `disabled heroes` /
`disabled maps`; if the game writes the enabled list instead, the four
copies still name every entry between them.

Which maps a mode allows is not in the catalog. Whether the game drops a
map a mode does not allow, or refuses the paste, is what the first English
paste shows: if it is refused, `--drop NAME` (repeatable) writes the
presets again without it, and `--mode MODE` writes one mode only, to find
which mode refused. If the game drops such maps, the English copy also
records the maps each mode takes.

MODES leaves out the 6v6 variants (the maps of their base modes) and the
modes with one map (Practice Range, Stadium Practice Range), where
disabling a quarter could disable every map.

  python bench/settings_list_presets.py OUT_DIR [--mode MODE] [--drop NAME]...

For the sitting row of `verify/GUIDE.md` that copies them in every language.
"""
import re
import sys
from pathlib import Path

MODES = ["Assault", "Capture the Flag", "Clash", "Control", "Deathmatch", "Elimination", "Escort",
         "Flashpoint", "Hybrid", "Push", "Skirmish", "Team Deathmatch"]
ENUMS = Path(__file__).resolve().parent.parent / "catalog" / "enums.def"


def names(enum: str) -> list[str]:
    """The English names of `enum` in the catalog, in its order."""
    text = ENUMS.read_text(encoding="utf-8")
    body = re.search(r"^enum " + enum + r" \{\n(.*?)^\}", text, re.S | re.M)
    if not body:
        raise SystemExit(f"no enum {enum} in {ENUMS}")
    return re.findall(r'^\s*\|\s*\w+\s+"([^"]+)"', body.group(1), re.M)


def block(name: str, lines: list[str], depth: int) -> str:
    tab = "\t" * depth
    inner = "".join(f"{tab}\t{x}\n" for x in lines)
    return f"{tab}{name}\n{tab}{{\n{inner}{tab}}}\n"


def preset(q: int, heroes: list[str], maps: list[str], modes: list[str]) -> str:
    pick = lambda xs: [x for k, x in enumerate(xs) if k % 4 == q - 1]
    hero = block("disabled heroes", pick(heroes), 3)
    mode = "\n".join(
        f"\t\t{m}\n\t\t{{\n{block('disabled maps', pick(maps), 3)}\t\t}}\n" for m in modes)
    return (f'settings\n{{\n\tmain\n\t{{\n\t\tDescription: "OR LISTS {q}"\n\t}}\n\n'
            f"\theroes\n\t{{\n\t\tGeneral\n\t\t{{\n{hero}\t\t}}\n\t}}\n\n"
            f"\tmodes\n\t{{\n{mode}\t}}\n}}\n")


def main(argv: list[str]) -> int:
    args, drop, modes, out = argv[1:], set(), MODES, None
    while args:
        a = args.pop(0)
        if a == "--drop" and args:
            drop.add(args.pop(0))
        elif a == "--mode" and args:
            m = args.pop(0)
            if m not in MODES:
                raise SystemExit(f"unknown mode {m}; one of {MODES}")
            modes = [m]
        elif out is None and not a.startswith("--"):
            out = Path(a)
        else:
            print(__doc__)
            return 2
    if out is None:
        print(__doc__)
        return 2
    heroes = [h for h in names("Hero") if h not in drop]
    maps = [m for m in names("Map") if m not in drop]
    out.mkdir(parents=True, exist_ok=True)
    for q in range(1, 5):
        (out / f"lists-{q}.txt").write_text(preset(q, heroes, maps, modes), encoding="utf-8",
                                            newline="\n")
    print(f"{len(heroes)} heroes, {len(maps)} maps, {len(modes)} modes -> {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
