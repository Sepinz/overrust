"""Classify the subroutine calls a size build adds, by whether their rule can fire again.
python -I callsites.py DIR...   (each DIR/<case>/default.ow and size.ow from budget.py/oracle.py)
once: Ongoing - Global or Each Player, no conditions, no Loop action: it runs once per instance.
refire: anything else (conditions, a Loop, an event): bounded by 60 runs a second per instance.
in a subroutine: inherits its callers' class (reported apart)."""
import re, sys
from pathlib import Path

RULE = re.compile(r'(disabled\s+)?rule\("([^"]*)"\)\s*\{(.*?)\n\}', re.S)


def subs(text):
    m = re.search(r"subroutines\s*\{(.*?)\}", text, re.S)
    return set(re.findall(r"\d+:\s*(\w+)", m.group(1))) if m else set()


tot = {"once": 0, "refire": 0, "insub": 0}
progs = 0
for d in sys.argv[1:]:
    for case in sorted(Path(d).iterdir()):
        s, r = case / "size.ow", case / "default.ow"
        if not (s.exists() and r.exists()):
            continue
        st, rt = s.read_text(encoding="utf-8"), r.read_text(encoding="utf-8")
        added = subs(st) - subs(rt)
        if not added:
            continue
        progs += 1
        for m in RULE.finditer(st):
            if m.group(1):
                continue
            body = m.group(3)
            n = sum(len(re.findall(rf"Call Subroutine\({a}\)", body)) for a in added)
            if not n:
                continue
            ev = re.search(r"event\s*\{\s*([^;]*);", body).group(1).strip()
            if ev == "Subroutine":
                tot["insub"] += n
            elif ev in ("Ongoing - Global", "Ongoing - Each Player") and "conditions" not in body \
                    and not re.search(r"\n\s*Loop( If[^;]*)?;", body):
                tot["once"] += n
            else:
                tot["refire"] += n
print(f"programs with added subroutines: {progs}; added call sites: {tot}")
