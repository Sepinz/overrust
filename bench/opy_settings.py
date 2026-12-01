#!/usr/bin/env python3
"""Observe how OverPy writes lobby settings; write catalog/overpy_settings.tsv.

  python bench/opy_settings.py            # probe and write the table
  python bench/opy_settings.py --report   # also list what OverPy refused

OverPy's settings tables are not read or copied. Every row is observed
from OverPy's behaviour on the installed package (bench/setup_competitors.py):

1. Every settings block of the corpus (bench/opy_corpus.py), inline or in a
   `.json` file, is split into its leaves: one key with one value, in its
   context (`main`, `lobby`, a game mode, `general` for every mode, a hero,
   `general` for every hero).
2. Each leaf is compiled by OverPy alone (`bench/opy_settings_probe.js`),
   in a block with one game mode, and the Workshop text it writes is read
   back: the setting's Workshop name and how its value is written.
3. Lists (enabled maps and heroes) and the names of modes, heroes and
   teams are observed the same way.

So the table covers what real programs use. A key the table lacks is
reported by the OverRust front end rather than guessed. The result is our
own data file, in our own format (see the header written below).
"""
from __future__ import annotations

import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parent
CORPUS = BENCH / "competitors" / "opy-corpus"
PKG = BENCH / "competitors" / "overpy" / "node_modules" / "overpy"
OUT = ROOT / "catalog" / "overpy_settings.tsv"

BASE_MODE = "skirmish"


# ---------------------------------------------------------------- reading

def strip_comments(t: str) -> str:
    """JSON with `//` and `#` line comments and trailing commas, as
    settings blocks are written, made plain JSON."""
    out, i, n, in_str = [], 0, len(t), False
    while i < n:
        c = t[i]
        if in_str:
            out.append(c)
            if c == "\\" and i + 1 < n:
                out.append(t[i + 1])
                i += 2
                continue
            if c == '"':
                in_str = False
        elif c == '"':
            in_str = True
            out.append(c)
        elif t.startswith("//", i) or c == "#":
            while i < n and t[i] != "\n":
                i += 1
            continue
        elif t.startswith("/*", i):
            j = t.find("*/", i + 2)
            i = n if j < 0 else j + 2
            continue
        else:
            out.append(c)
        i += 1
    s = "".join(out)
    return re.sub(r",(\s*[}\]])", r"\1", s)


MACRO = "__MACRO__"


def settings_value(t: str, i: int = 0):
    """(value, end) of a settings value at `t[i:]`, comments removed.
    Objects and lists are read here; any other value is read as JSON, and
    one OverPy works out when it compiles (a define, a macro, arithmetic)
    is `MACRO`, so the literal values around it are still probed."""
    n = len(t)
    while i < n and t[i].isspace():
        i += 1
    if i < n and t[i] in "{[":
        close = "}" if t[i] == "{" else "]"
        obj = t[i] == "{"
        out: dict | list = {} if obj else []
        i += 1
        while True:
            while i < n and (t[i].isspace() or t[i] == ","):
                i += 1
            if i >= n:
                raise ValueError("unclosed settings value")
            if t[i] == close:
                return out, i + 1
            if obj:
                k, i = settings_value(t, i)
                while i < n and t[i].isspace():
                    i += 1
                if i >= n or t[i] != ":":
                    raise ValueError("expected `:` in settings")
                v, i = settings_value(t, i + 1)
                out[k if isinstance(k, str) else MACRO] = v
            else:
                v, i = settings_value(t, i)
                out.append(v)
    j, depth, in_str = i, 0, False
    while j < n:
        c = t[j]
        if in_str:
            if c == "\\":
                j += 2
                continue
            if c == '"':
                in_str = False
        elif c == '"':
            in_str = True
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            if depth == 0:
                break
            depth -= 1
        elif c in ",:" and depth == 0:
            break
        j += 1
    raw = t[i:j].strip()
    try:
        return json.loads(raw), j
    except json.JSONDecodeError:
        return MACRO, j


def balanced(t: str, start: int) -> str | None:
    depth, in_str, i = 0, False, start
    while i < len(t):
        c = t[i]
        if in_str:
            if c == "\\":
                i += 2
                continue
            if c == '"':
                in_str = False
        elif c == '"':
            in_str = True
        elif c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return t[start : i + 1]
        i += 1
    return None


def blocks() -> list[tuple[str, dict]]:
    """(file, settings object) for every settings block of the corpus."""
    found = []
    for p in sorted(CORPUS.rglob("*.opy")):
        if ".git" in p.parts:
            continue
        t = p.read_text(encoding="utf-8", errors="replace")
        for m in re.finditer(r"^settings\s*(\{|\"([^\"]+)\")", t, re.M):
            if m.group(2):
                f = (p.parent / m.group(2)).resolve()
                if not f.is_file():
                    continue
                text = f.read_text(encoding="utf-8", errors="replace")
                src = str(f)
            else:
                text = balanced(t, m.start(1))
                src = str(p)
                if text is None:
                    continue
            try:
                found.append((src, settings_value(strip_comments(text))[0]))
            except ValueError:
                print(f"skipped unparsable settings in {src}", file=sys.stderr)
    return found


# --------------------------------------------------------------- leaves

def wrap(ctx: str, key: str, v) -> dict:
    """A settings object holding only `key: v` in context `ctx`."""
    if ctx in ("main", "lobby"):
        return {ctx: {key: v}}
    if ctx.startswith("mode:"):
        return {"gamemodes": {ctx[5:]: {key: v}}}
    if ctx.startswith("hero:"):
        return {"heroes": {"allTeams": {ctx[5:]: {key: v}}}}
    if ctx == "heroes":
        return {"heroes": {"allTeams": {key: v}}}
    return {key: v}


def leaves(s: dict):
    """(context, key, value) for every leaf of a settings object."""
    for sec in ("main", "lobby"):
        for k, v in (s.get(sec) or {}).items():
            yield sec, k, v
    for mode, body in (s.get("gamemodes") or {}).items():
        if isinstance(body, dict):
            for k, v in body.items():
                yield f"mode:{mode}", k, v
    for team, body in (s.get("heroes") or {}).items():
        if not isinstance(body, dict):
            continue
        for hero, hb in body.items():
            if not isinstance(hb, dict):
                yield "heroes", hero, hb
                continue
            for k, v in hb.items():
                yield f"hero:{hero}", k, v
    for sec in s:
        if sec not in ("main", "lobby", "gamemodes", "heroes"):
            yield "top", sec, s[sec]


def with_mode(obj: dict) -> dict:
    """OverPy refuses a settings block without a game mode."""
    obj = json.loads(json.dumps(obj))
    modes = obj.setdefault("gamemodes", {})
    if not any(m != "general" for m in modes):
        modes[BASE_MODE] = {}
    return obj


# --------------------------------------------------------------- probing

def run(probes: list[dict]) -> dict:
    p = subprocess.run(
        ["node", str(BENCH / "opy_settings_probe.js"), str(PKG)],
        input="\n".join(json.dumps(x) for x in probes),
        capture_output=True,
        text=True,
        encoding="utf-8",
        cwd=str(BENCH),
    )
    if p.returncode != 0:
        sys.exit(p.stderr)
    return {r["id"]: r for r in map(json.loads, p.stdout.splitlines())}


def lines(text: str) -> list[str]:
    """The Workshop settings text as `path > leaf` lines; an empty block
    is `path > {}`."""
    out, stack, children = [], [], []
    prev = None
    for raw in text.splitlines():
        l = raw.strip()
        if not l:
            continue
        if l == "settings":
            prev = None
            continue
        if l == "{":
            if prev is not None:
                # The heading was counted as a child of the outer block.
                out.pop()
                stack.append(prev)
                children.append(0)
            prev = None
            continue
        if l == "}":
            if stack:
                if children.pop() == 0:
                    out.append(" > ".join([*stack, "{}"]))
                stack.pop()
            continue
        prev = l
        out.append(" > ".join([*stack, l]))
        if children:
            children[-1] += 1
    return out


SENTINEL = 37
# For settings capped lower than SENTINEL; not a number any setting writes
# by default, so its place in the text is unambiguous.
SMALL = 7


def probe_values(values: set[str]) -> list:
    """The values to probe a key with, from the values the corpus gives."""
    vs = [json.loads(v) for v in values]
    out: list = []
    if any(isinstance(v, bool) for v in vs):
        out += [True, False]
    if any(isinstance(v, (int, float)) and not isinstance(v, bool) for v in vs):
        out += [SENTINEL]
    out += sorted({v for v in vs if isinstance(v, str)})
    items = sorted({x for v in vs if isinstance(v, list) for x in v if isinstance(x, str)})
    out += [[x] for x in items]
    # A map with its variants: `{"antarcticPeninsula": ["morning"]}`.
    variants = sorted(
        {json.dumps(x) for v in vs if isinstance(v, list) for x in v if isinstance(x, dict)}
    )
    out += [[json.loads(x)] for x in variants]
    return out


def main() -> None:
    found = blocks()
    print(f"{len(found)} settings blocks", file=sys.stderr)
    seen: dict[tuple[str, str], set[str]] = defaultdict(set)
    for _, s in found:
        for ctx, k, v in leaves(s):
            if MACRO not in json.dumps(v):
                seen[(ctx, k)].add(json.dumps(v, sort_keys=True))
            elif not isinstance(v, (dict, list)):
                # Worked out by OverPy: probe a number, and on and off
                # unless the key is a percentage.
                seen[(ctx, k)].add(json.dumps(SENTINEL))
                if not k.endswith("%"):
                    seen[(ctx, k)] |= {"true", "false"}
    heroes = {c[5:] for c, _ in seen if c.startswith("hero:") and c != "hero:general"}
    modes = {c[5:] for c, _ in seen if c.startswith("mode:") and c != "mode:general"}
    for (c, k), vs in seen.items():
        if c == "heroes":
            for v in vs:
                heroes.update(x for x in json.loads(v) if isinstance(x, str))
    # A key seen for one hero (mode) is probed for every hero (mode).
    hero_keys: dict[str, set[str]] = defaultdict(set)
    mode_keys: dict[str, set[str]] = defaultdict(set)
    for (c, k), vs in seen.items():
        if c.startswith("hero:") and c != "hero:general":
            hero_keys[k] |= vs
        if c.startswith("mode:") and c != "mode:general":
            mode_keys[k] |= vs
    todo: dict[tuple[str, str], set[str]] = defaultdict(set)
    for key, vs in seen.items():
        todo[key] |= vs
    for h in heroes:
        for k, vs in hero_keys.items():
            todo[(f"hero:{h}", k)] |= vs
    for m in modes:
        for k, vs in mode_keys.items():
            todo[(f"mode:{m}", k)] |= vs
    probes, meta = [], {}
    for (ctx, k), vs in sorted(todo.items()):
        for v in probe_values(vs):
            meta[len(probes)] = (ctx, k, v)
            probes.append({"id": len(probes), "settings": with_mode(wrap(ctx, k, v))})
    for team in ("allTeams", "team1", "team2"):
        meta[len(probes)] = ("team", team, None)
        probes.append(
            {
                "id": len(probes),
                "settings": with_mode({"heroes": {team: {"general": {"health%": SENTINEL}}}}),
            }
        )
    print(f"{len(probes)} probes", file=sys.stderr)
    base = set(lines(run([{"id": "b", "settings": with_mode({})}])["b"]["text"]))
    results = run(probes)
    # A number OverPy refuses (`team1Slots` is at most 12) is probed again
    # with a smaller one.
    retry = {
        pid: (ctx, k, SMALL)
        for pid, (ctx, k, v) in meta.items()
        if v == SENTINEL and "error" in results.get(pid, {})
    }
    again = run(
        [{"id": pid, "settings": with_mode(wrap(c, k, v))} for pid, (c, k, v) in retry.items()]
    )
    for pid, m in retry.items():
        meta[pid] = m
        results[pid] = again.get(pid, {})
    obs, refused = [], []
    for pid, (ctx, k, v) in meta.items():
        r = results.get(pid, {})
        if "error" in r:
            refused.append((ctx, k, json.dumps(v), r["error"].splitlines()[0]))
            continue
        new = [l for l in lines(r["text"]) if l not in base]
        obs.append((ctx, k, v, new))
    n = write(obs)
    print(f"{len(obs)} observations, {n} rows, {len(refused)} refused -> {OUT}", file=sys.stderr)
    if "--report" in sys.argv:
        for r in refused:
            print("\t".join(r))


# ---------------------------------------------------------------- table

def split(line: str) -> tuple[list[str], str, str | None]:
    """`a > b > Name: Value` as (path, name, value); a list item or `{}`
    has no value."""
    *path, last = line.split(" > ")
    if ": " in last:
        name, val = last.split(": ", 1)
        return path, name, val
    return path, last, None


def variant_rows(v: dict, item: str) -> set[tuple]:
    """Rows for a map with variants, `{"map": ["name", ...]}` written as
    `Map Name id ...`: the map's name, and each variant name's id."""
    rows: set[tuple] = set()
    if len(v) != 1:
        return rows
    (m, names), = v.items()
    if not isinstance(names, list):
        return rows
    if not names:
        # No variants: `Map Name ` (OverPy keeps the space).
        rows.add(("map", m, item.rstrip(" ")))
        return rows
    words = item.split(" ")
    ids = words[len(words) - len(names):]
    if len(ids) != len(names) or not all(i.isdigit() for i in ids):
        return rows
    rows.add(("map", m, " ".join(words[: len(words) - len(names)])))
    for n, i in zip(names, ids):
        if isinstance(n, str) and n != i:
            rows.add(("variant", m, n, i))
    return rows


def known_mode(ctx: str, title: str) -> bool:
    """A mode's name as written when it is enabled: not `disabled X`, and
    not a name OverPy copied because it does not know it."""
    return not title.startswith("disabled ") and title != ctx[5:]


def write(obs) -> int:
    rows: set[tuple] = set()
    for ctx, k, v, new in obs:
        # `"gamemodes": {" Clash 6v6": ...}` is a Workshop name OverPy
        # copies as written: not an OverPy name.
        if " " in ctx:
            continue
        if ctx == "team":
            for l in new:
                path, _, _ = split(l)
                if len(path) >= 2:
                    rows.add(("team", k, path[1]))
            continue
        if not new:
            continue
        if isinstance(v, list):
            # A list item is a whole line: `Watchpoint: Gibraltar` is a name.
            *path, item = new[0].split(" > ")
            if len(new) == 1 and path:
                rows.add(("list", ctx, k, path[-1]))
                if isinstance(v[0], dict):
                    rows.update(variant_rows(v[0], item))
                else:
                    rows.add(("map" if "map" in path[-1] else "hero", v[0], item))
                if ctx.startswith("mode:") and len(path) >= 2 and known_mode(ctx, path[1]):
                    rows.add(("mode", ctx[5:], path[1]))
            else:
                rows.add(("odd", ctx, k, json.dumps(v), " | ".join(new)))
            continue
        if len(new) != 1:
            rows.add(("odd", ctx, k, json.dumps(v), " | ".join(new)))
            continue
        path, name, val = split(new[0])
        if ctx.startswith("mode:") and len(path) >= 2 and known_mode(ctx, path[1]):
            rows.add(("mode", ctx[5:], path[1]))
        if ctx.startswith("hero:") and ctx != "hero:general" and len(path) >= 3:
            rows.add(("hero", ctx[5:], path[2]))
        if name == "{}" or val is None:
            rows.add(("block", ctx, k, json.dumps(v), " > ".join(path + [name])))
            continue
        if name == k:
            rows.add(("unknown", ctx, k))
            continue
        if val.startswith('"'):
            # Free text (a description, a mode name): written as a string.
            rows.add(("string", ctx, k, name))
        elif isinstance(v, bool):
            # `true%`: OverPy copied the value, so the key is not a switch.
            if str(v).lower() not in val:
                rows.add(("bool", ctx, k, name, str(v).lower(), val))
        elif isinstance(v, (int, float)):
            rows.add(("number", ctx, k, name, val.replace(str(int(v)), "{}", 1)))
        else:
            rows.add(("enum", ctx, k, name, v, val))
    # A key probed with a number because the corpus sets it by a macro may
    # be a switch or a choice; OverPy copies the number as it is then.
    typed = {(r[1], r[2]) for r in rows if r[0] in ("bool", "enum")}
    rows = {r for r in rows if not (r[0] == "number" and (r[1], r[2]) in typed)}
    OUT.parent.mkdir(exist_ok=True)
    with OUT.open("w", encoding="utf-8", newline="\n") as f:
        f.write(
            "# OverPy lobby settings, as OverPy writes them in Workshop text.\n"
            "# Generated by bench/opy_settings.py from black-box probes of OverPy\n"
            "# on the settings the corpus uses; do not edit by hand. Rows:\n"
            "#   number CTX KEY NAME FORMAT      ({} is the number)\n"
            "#   bool   CTX KEY NAME true|false WORD\n"
            "#   enum   CTX KEY NAME VALUE WORD\n"
            "#   string CTX KEY NAME              (free text, written quoted)\n"
            "#   list   CTX KEY LIST              (items: map / hero rows)\n"
            "#   map|hero|mode|team OPY WORKSHOP\n"
            "#   variant MAP NAME ID              (a map variant's id)\n"
            "#   block  CTX KEY VALUE PATH        (writes only an empty block)\n"
            "#   odd    CTX KEY VALUE LINES       (more than one line written)\n"
            "# CTX: main, lobby, mode:M, hero:H, heroes, top; M or H `general`\n"
            "# is every mode or hero. A key OverPy does not know in a context\n"
            "# (it copies the key as it is) has no row.\n"
        )
        kept = sorted(r for r in rows if r[0] != "unknown")
        for row in kept:
            f.write("\t".join(map(str, row)) + "\n")
    return len(kept)


if __name__ == "__main__":
    main()
