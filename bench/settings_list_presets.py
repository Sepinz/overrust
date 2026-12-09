#!/usr/bin/env python3
"""Write the presets that show every hero and map name in a settings copy,
in any language (Phase II C, settings: list names). Python 3.10 or later.

The settings tables hold only the list names some copy showed (two). Each
preset `lists-<q>.txt` (q = 1..4) disables a quarter of the heroes
(`heroes/General`) and, in each mode of MODES, a quarter of that mode's
maps: entry k (from 0) is in preset q when k % 4 == q - 1. A disabled
quarter is the shorter list, so a copy should write it as `disabled
heroes` / `disabled maps`; if the game writes the enabled list instead, the
four copies still name every entry between them.

Which maps a mode takes is not in the catalog, so the files in OUT_DIR say
what is known:

* `keep.txt`: lines `MODE: MAP`. A mode with any line takes only the maps
  listed for it (from the first English copy, or the lobby's map list);
  any other mode takes every catalog map not dropped.
* `drops.txt`: lines `MAP` (dropped everywhere) or `MODE: MAP` (dropped in
  that mode). Every run reads it, so a drop is never lost; `--drop` adds a
  line to it first.

`lists-0.txt` is step 0 of the sitting row: Skirmish alone, with only the
DOUBTFUL maps (the catalog's UNVERIFIED ones, Practice Range, the event
and Workshop maps) disabled. Pasted first in English, it shows whether the
game drops a map a mode does not take (the paste imports, and its copy
lists what Skirmish kept) or refuses the paste (its message names the
map), before the large presets are pasted.

MODES leaves out the 6v6 variants (the maps of their base modes) and the
modes with one map (Practice Range, Stadium Practice Range), where
disabling a quarter could disable every map.

Every run rewrites `lists-0.txt` to `lists-4.txt` in OUT_DIR, the
committed ones included.

  python bench/settings_list_presets.py OUT_DIR [--drop MAP | --drop MODE:MAP]... [--mode MODE]

`--mode MODE` writes the four presets with that mode alone, to find which
mode a refused preset's map belongs to.
"""
import re
import sys
from pathlib import Path

MODES = ["Assault", "Capture the Flag", "Clash", "Control", "Deathmatch", "Elimination", "Escort",
         "Flashpoint", "Hybrid", "Push", "Skirmish", "Team Deathmatch"]
ENUMS = Path(__file__).resolve().parent.parent / "catalog" / "enums.def"
EVENT = ("Junkenstein's Revenge", "Practice Range")


def entries(enum: str) -> list[tuple[str, str]]:
    """The English names of `enum` in the catalog, in its order, each with
    its comment."""
    text = ENUMS.read_text(encoding="utf-8")
    body = re.search(r"^enum " + enum + r" \{\n(.*?)^\}", text, re.S | re.M)
    if not body:
        raise SystemExit(f"no enum {enum} in {ENUMS}")
    return re.findall(r'^\s*\|\s*\w+\s+"([^"]+)"[ \t]*(?:#(.*))?$', body.group(1), re.M)


def doubtful(name: str, comment: str) -> bool:
    return "UNVERIFIED" in comment or name in EVENT or name.startswith("Workshop ")


def pairs(path: Path) -> list[tuple[str | None, str]]:
    """`MODE: MAP` or `MAP` lines of `path`, as (mode or None, map)."""
    if not path.exists():
        return []
    out = []
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        mode, sep, name = line.partition(": ")
        if sep and mode in MODES:
            out.append((mode, name.strip()))
        else:
            out.append((None, line))
    return out


def block(name: str, lines: list[str], depth: int) -> str:
    tab = "\t" * depth
    inner = "".join(f"{tab}\t{x}\n" for x in lines)
    return f"{tab}{name}\n{tab}{{\n{inner}{tab}}}\n"


def preset(title: str, heroes: list[str], modes: dict[str, list[str]]) -> str:
    hero = (f"\theroes\n\t{{\n\t\tGeneral\n\t\t{{\n{block('disabled heroes', heroes, 3)}\t\t}}\n\t}}\n\n"
            if heroes else "")
    mode = "\n".join(
        f"\t\t{m}\n\t\t{{\n{block('disabled maps', ms, 3)}\t\t}}\n" for m, ms in modes.items())
    return (f'settings\n{{\n\tmain\n\t{{\n\t\tDescription: "{title}"\n\t}}\n\n'
            f"{hero}\tmodes\n\t{{\n{mode}\t}}\n}}\n")


def main(argv: list[str]) -> int:
    args, add, only, out = argv[1:], [], None, None
    while args:
        a = args.pop(0)
        if a == "--drop" and args:
            add.append(args.pop(0))
        elif a == "--mode" and args:
            only = args.pop(0)
            if only not in MODES:
                raise SystemExit(f"unknown mode {only}; one of {MODES}")
        elif out is None and not a.startswith("--"):
            out = Path(a)
        else:
            print(__doc__)
            return 2
    if out is None:
        print(__doc__)
        return 2
    out.mkdir(parents=True, exist_ok=True)
    drops_file = out / "drops.txt"
    if add:
        with drops_file.open("a", encoding="utf-8", newline="\n") as f:
            for d in add:
                mode, sep, name = d.partition(":")
                f.write(f"{mode}: {name.strip()}\n" if sep and mode in MODES else f"{d}\n")
    drops, keep = pairs(drops_file), pairs(out / "keep.txt")
    gone = lambda mode, name: (None, name) in drops or (mode, name) in drops
    heroes = [h for h, _ in entries("Hero") if not gone(None, h)]
    maps = entries("Map")
    kept: dict[str, list[str]] = {}
    for m in ([only] if only else MODES):
        listed = [n for k, n in keep if k == m]
        names = listed if listed else [n for n, _ in maps]
        kept[m] = [n for n in names if not gone(m, n)]
    pick = lambda xs, q: [x for k, x in enumerate(xs) if k % 4 == q - 1]
    for q in range(1, 5):
        text = preset(f"OR LISTS {q}", pick(heroes, q), {m: pick(ms, q) for m, ms in kept.items()})
        (out / f"lists-{q}.txt").write_text(text, encoding="utf-8", newline="\n")
    probe = [n for n, c in maps if doubtful(n, c) and not gone("Skirmish", n)]
    (out / "lists-0.txt").write_text(preset("OR LISTS 0", [], {"Skirmish": probe}),
                                     encoding="utf-8", newline="\n")
    print(f"{len(heroes)} heroes, {len(kept)} modes, {len(probe)} doubtful maps in lists-0 -> {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
