#!/usr/bin/env python3
"""Write `verify/locale/names/tr-TR.ow` from `tr-TR.ovr` compiled in tr-TR:
the stand-ins (Facing Direction Of, the Ring effect) become the two names
tr-TR gives two elements, `Hız` (Speed Of, Velocity Of) and `Küre` (Sphere,
Orb), which OverRust refuses to write (E0520). Python 3.10 or later.

  overrust compile verify/locale/names/tr-TR.ovr --workshop-language tr-TR -o IN
  python bench/locale_name_probe.py IN verify/locale/names/tr-TR.ow
"""
import sys
from pathlib import Path

SWAP = [("Doğrultulduğu Yön(", "Hız("), (", Halka,", ", Küre,")]


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    text = Path(sys.argv[1]).read_text(encoding="utf-8")
    for old, new in SWAP:
        if text.count(old) != 1:
            raise SystemExit(f"expected `{old}` once, found {text.count(old)}")
        text = text.replace(old, new)
    Path(sys.argv[2]).write_text(text, encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
