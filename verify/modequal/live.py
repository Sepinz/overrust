"""C9 live arguments: a value the game re-evaluates must not be read from a compiler temporary.

A creation action (`Create HUD Text`, `Create Effect`, ...) and the other actions with a re-evaluation option
keep evaluating some of their arguments after they run. If the compiler computes part of such an argument into
a variable first (a helper inlined with a `match` on a parameter, an early `return`, a subroutine's result) and
the action reads that variable, the game re-reads a value that never changes: the shown value is frozen
(defect C1, rc.4 and rc.5). `compare` and the tests see only the creation, not the later re-evaluation.

The check reads the compiled Workshop text and its source map (docs/source-maps.md) in each flag set:

* the actions and the arguments each part of their option re-evaluates: `CREATIONS`, ported from
  crates/overrust-workshop/src/sim/reeval.rs (the simulator's table, tested against the catalog's parameter
  names), and `OTHERS`, from the parameter names of catalog/actions.def;
* for each such action, the variables (global or player) its re-evaluated arguments read that an earlier action
  of the same thread wrote (earlier in the rule's actions, or in a subroutine called before it);
* such a write is a compiler temporary when the variable is not one the program declares (`global`/`player`,
  with the fields of struct variables) and the source map puts the write in the creating action's own source
  statement or in code inlined into it (its origin chain ends with the creation's chain), or the write was made
  inside a subroutine the statement called, or the write has no source line at all (the optimiser's glue).

A finding whose argument the option re-evaluates FAILS; one whose argument the program's own option leaves
out (the author opted out of re-evaluating it) is KNOWN. The optimiser's re-evaluation pass (O8) drops only
parts whose arguments are constant, so an argument that reads a variable and is not re-evaluated was left out by
the author.

    python -I verify/modequal/live.py FILE.ovr... [--exe rc5.exe] [--out DIR]     # programs, outside a run
"""

import argparse
import json
import os
import re
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from context import FAIL, FLAGSETS, KNOWN, PASS      # noqa: E402

# (re-evaluation parameter, default option, {part: covered parameters}, parameter names)
# The seven creations: crates/overrust-workshop/src/sim/reeval.rs `CREATIONS` (a part may cover more than its
# name: an in-world text's scale goes with Position, a progress bar's text and sort order with Values, a beam's
# positions with Radius). Names and defaults: catalog/actions.def.
CREATIONS = {
    "Create HUD Text": (9, "Visible To and String", {
        "Visible To": [0], "String": [1, 2, 3], "Sort Order": [5], "Color": [6, 7, 8]},
        ["visible_to", "header", "subheader", "text", "location", "sort_order", "header_color",
         "subheader_color", "text_color", "reevaluation", "spectators"]),
    "Create In-World Text": (5, "Visible To Position and String", {
        "Visible To": [0], "String": [1], "Position": [2, 3], "Color": [6]},
        ["visible_to", "header", "position", "scale", "clipping", "reevaluation", "text_color", "spectators"]),
    "Create Progress Bar HUD Text": (7, "Visible To Values and Color", {
        "Visible To": [0], "Values": [1, 2, 4], "Color": [5, 6]},
        ["visible_to", "value", "text", "location", "sort_order", "progress_bar_color", "text_color",
         "reevaluation", "non_team_spectators"]),
    "Create Progress Bar In-World Text": (8, "Visible To Values and Color", {
        "Visible To": [0], "Values": [1, 2], "Position": [3, 4], "Color": [6, 7]},
        ["visible_to", "value", "text", "position", "scale", "clipping", "progress_bar_color", "text_color",
         "reevaluation", "non_team_spectators"]),
    "Create Icon": (3, "Visible To and Position", {"Visible To": [0], "Position": [1], "Color": [4]},
                    ["visible_to", "position", "icon", "reevaluation", "icon_color", "show_when_offscreen"]),
    "Create Effect": (5, "Visible To Position and Radius", {
        "Visible To": [0], "Color": [2], "Position": [3], "Radius": [4]},
        ["visible_to", "type", "color", "position", "radius", "reevaluation"]),
    "Create Beam Effect": (5, "Visible To Position and Radius", {
        "Visible To": [0], "Position": [2, 3], "Radius": [2, 3], "Color": [4]},
        ["visible_to", "type", "start_position", "end_position", "color", "reevaluation"]),
}
# The other actions with a re-evaluation option (catalog/actions.def): each part covers the parameters it
# names; a Bool option (True) covers the value parameters. The simulator models none of them.
OTHERS = {
    "Create Projectile Effect": (6, "Visible To Position Direction and Size", {
        "Visible To": [0], "Friendly To": [2], "Position": [3], "Direction": [4], "Size": [5]},
        ["visible_to", "projectile_type", "friendly_to", "position", "direction", "oversize", "reevaluation"]),
    "Set Objective Description": (2, "Visible To and String", {"Visible To": [0], "String": [1]},
                                  ["visible_to", "header", "reevaluation"]),
    "Start Facing": (4, "Direction and Turn Rate", {"Direction": [1], "Turn Rate": [2]},
                     ["player", "direction", "turn_rate", "relative", "reevaluation"]),
    "Start Accelerating": (5, "Direction Rate and Max Speed", {"Direction": [1], "Rate": [2], "Max Speed": [3]},
                           ["player", "direction", "rate", "max_speed", "relative", "reevaluation"]),
    "Start Throttle In Direction": (5, "Direction and Magnitude", {"Direction": [1], "Magnitude": [2]},
                                    ["player", "direction", "magnitude", "relative", "behavior", "reevaluation"]),
    "Start Damage Modification": (3, "Receivers Damagers and Damage Percent", {
        "Receivers": [0], "Damagers": [1], "Damage Percent": [2]},
        ["receivers", "damagers", "damage_percent", "reevaluation"]),
    "Start Healing Modification": (3, "Receivers Healers and Healing Percent", {
        "Receivers": [0], "Healers": [1], "Healing Percent": [2]},
        ["receivers", "healers", "healing_percent", "reevaluation"]),
    "Start Assist": (2, "Assisters and Targets", {"Assisters": [0], "Targets": [1]},
                     ["assisters", "targets", "reevaluation"]),
    "Chase Global Variable At Rate": (3, "Destination and Rate", {"Destination": [1], "Rate": [2]},
                                      ["variable", "destination", "rate", "reevaluation"]),
    "Chase Global Variable Over Time": (3, "Destination and Duration", {"Destination": [1], "Duration": [2]},
                                        ["variable", "destination", "duration", "reevaluation"]),
    "Chase Player Variable At Rate": (4, "Destination and Rate", {"Destination": [2], "Rate": [3]},
                                      ["player", "variable", "destination", "rate", "reevaluation"]),
    "Chase Player Variable Over Time": (4, "Destination and Duration", {"Destination": [2], "Duration": [3]},
                                        ["player", "variable", "destination", "duration", "reevaluation"]),
    "Start Forcing Player Position": (2, "False", {"True": [1]}, ["player", "position", "reevaluation"]),
    "Start Scaling Player": (2, "True", {"True": [1]}, ["player", "scale", "reevaluation"]),
    "Start Scaling Barriers": (2, "True", {"True": [1]}, ["player", "scale", "reevaluation"]),
    "Start Modifying Hero Voice Lines": (2, "True", {"True": [1]}, ["player", "pitch_scalar", "reevaluation"]),
    "Add Health Pool To Player": (4, "True", {"True": [2, 3]},
                                  ["player", "health_type", "max_health", "recoverable", "reevaluation"]),
}
LIVE = {**CREATIONS, **OTHERS}

STRING = re.compile(r'"(?:[^"\\]|\\.)*"')
ASSIGN = re.compile(r"\s([+\-*/%^]?)=\s")
FUNC_WRITE = re.compile(r"^(Set|Modify|For|Chase) (Global|Player) Variable\b")
DECL = re.compile(r"^\s*(?:pub\s+)?(global|player)\s+([A-Za-z_]\w*)\s*:\s*([^=;]+)", re.M)
STRUCT = re.compile(r"\bstruct\s+([A-Za-z_]\w*)\s*(?:<[^>]*>)?\s*\{([^}]*)\}", re.S)
FIELD = re.compile(r"(?:^|,|\n)\s*(?:pub\s+)?([A-Za-z_]\w*)\s*:\s*([^,\n]+)")
STD = os.path.join(HERE, "..", "..", "crates", "overrust-compiler", "std")


# The compiled text --------------------------------------------------------------------------------------

def mask(text):
    """`text` with the inside of every string literal blanked (same length), so commas, dots and brackets in
    strings are not read as code."""
    return STRING.sub(lambda m: '"' + " " * (len(m.group(0)) - 2) + '"', text)


def split_args(text, start):
    """The top-level arguments of the call whose `(` is at `start`: [(begin, end)] offsets into `text`."""
    m = mask(text)
    out, depth, begin = [], 0, start + 1
    for i in range(start, len(m)):
        ch = m[i]
        if ch in "([":
            depth += 1
        elif ch in ")]":
            depth -= 1
            if depth == 0:
                if text[begin:i].strip():
                    out.append((begin, i))
                return out
        elif ch == "," and depth == 1:
            out.append((begin, i))
            begin = i + 1
    return out


def depth0(text):
    """`text` masked, with everything inside brackets blanked too: only the top level is left."""
    m, out, depth = mask(text), [], 0
    for ch in m:
        if ch in "([":
            depth += 1
            out.append(" ")
        elif ch in ")]":
            depth -= 1
            out.append(" ")
        else:
            out.append(ch if depth == 0 else " ")
    return "".join(out)


def target(lhs):
    """(scope, name) of an assignment's left side: `Global.x`, `Global.x[i]`, `Event Player.x`, `P.x[i]`."""
    s = lhs.strip()
    while s.endswith("]"):
        d, i = 0, len(s) - 1
        while i >= 0:
            d += {"]": 1, "[": -1}.get(s[i], 0)
            if d == 0:
                break
            i -= 1
        s = s[:i].rstrip()
    m = re.search(r"\.([A-Za-z_]\w*)$", s)
    if not m:
        return None
    return ("global" if re.fullmatch(r"Global\.\w+", s) else "player", m.group(1))


def once(m):
    """Masked text with the inside of every `Evaluate Once(...)` blanked: what it reads is read once, at
    creation, by the program's (or the compiler's) explicit choice, so it is never a live argument."""
    while True:
        k = m.find("Evaluate Once(")
        if k < 0:
            return m
        depth, j = 0, k + len("Evaluate Once")
        for j in range(j, len(m)):
            depth += {"(": 1, ")": -1}.get(m[j], 0)
            if depth == 0:
                break
        m = m[:k] + " " * (j + 1 - k) + m[j + 1:]


def reads(text):
    """The variables an expression reads live: {(scope, name)}, outside `Evaluate Once`."""
    m, out = once(mask(text)), set()
    for x in re.finditer(r"\.([A-Za-z_]\w*)", m):
        before = m[:x.start()]
        scope = "global" if re.search(r"(?:^|[^\w.])Global$", before) else "player"
        if scope == "player" and not re.search(r"[\w)\]]$", before):
            continue
        out.add((scope, x.group(1)))
    return out


def action(line, number):
    """One action line as a dict: its name, the call's arguments, what it writes."""
    s = line.strip()
    if s.startswith("disabled "):
        s = s[len("disabled "):]
    a = {"line": number, "text": s, "name": None, "args": [], "writes": None}
    top = depth0(s)
    m = ASSIGN.search(top)
    if m:
        lhs = s[:m.start()]
        a["writes"] = target(lhs)
        a["name"] = "assignment"
        a["rhs"] = s[m.end():].rstrip(";")
        return a
    p = s.find("(")
    name = (s[:p] if p >= 0 else s.rstrip(";")).strip()
    a["name"] = name
    if p >= 0:
        a["args"] = [s[b:e].strip() for b, e in split_args(s, p)]
    w = FUNC_WRITE.match(name)
    if w and a["args"]:
        idx = 0 if w.group(2) == "Global" else 1
        if len(a["args"]) > idx:
            a["writes"] = (w.group(2).lower(), a["args"][idx].strip())
    return a


def parse(text):
    """{rule title: {"sub": name or None, "actions": [action]}} in order, and {subroutine name: title}."""
    rules, subs, cur, section, depth = [], {}, None, None, 0
    lines = text.split("\n")
    for n, raw in enumerate(lines, 1):
        s = raw.strip()
        m = re.match(r'^(?:disabled )?rule\("((?:[^"\\]|\\.)*)"\)$', s)
        if m and depth == 0:
            cur = {"title": m.group(1), "sub": None, "actions": []}
            rules.append(cur)
            section = None
            continue
        if cur is None:
            continue
        if s == "{":
            depth += 1
            continue
        if s == "}":
            depth -= 1
            if depth == 1:
                section = None
            if depth == 0:
                cur = None
            continue
        if depth == 1 and s in ("event", "conditions", "actions"):
            section = s
            continue
        if section == "event" and depth == 2 and s == "Subroutine;":
            cur["sub"] = ""
        elif section == "event" and depth == 2 and cur["sub"] == "":
            cur["sub"] = s.rstrip(";")
            subs[cur["sub"]] = cur
        elif section == "actions" and depth == 2 and s:
            cur["actions"].append(action(raw, n))
    return rules, subs


class SourceMap:
    def __init__(self, data):
        self.sources = data.get("sources", [])
        self.origins = data.get("origins", [])
        self.at = {line: o for line, o in data.get("lines", [])}

    def chain(self, line):
        """The origin chain of an output line, innermost first: [(source, line, column)], [] when unknown."""
        o = self.at.get(line)
        out = []
        while o is not None and o >= 0:
            s, ln, col, parent = self.origins[o]
            out.append((s, ln, col))
            o = parent
        return out

    def name(self, c):
        return f"{os.path.basename(self.sources[c[0]]) if c[0] < len(self.sources) else '?'}:{c[1]}"

    def where(self, line):
        ch = self.chain(line)
        if not ch:
            return "no source line"
        return self.name(ch[0]) + "".join(f" via {self.name(c)}" for c in ch[1:])


def within(inner, outer):
    """Whether chain `inner` is the statement `outer` or code inlined into it."""
    return bool(outer) and len(inner) >= len(outer) and inner[len(inner) - len(outer):] == outer


def parts(option, table):
    """The parameters an option's spelling re-evaluates (None: a spelling with a part not known here)."""
    if option in ("None", "False"):
        return set()
    if option == "True":
        return set(table.get("True", []))
    rest, out = option.strip(), set()
    names = sorted(table, key=len, reverse=True)
    while rest:
        name = next((n for n in names if rest.startswith(n)), None)
        if name is None:
            return None
        out |= set(table[name])
        rest = rest[len(name):].strip()
        if rest.startswith("and "):
            rest = rest[4:].strip()
    return out


# Declarations of the program -------------------------------------------------------------------------

def declared(sources):
    """{(scope, name)} the program declares, with the fields of struct variables (`hill_center`)."""
    texts = []
    for f in sources:
        with open(f, encoding="utf-8") as fh:
            texts.append(fh.read())
    std = []
    if os.path.isdir(STD):
        for f in sorted(os.listdir(STD)):
            if f.endswith(".ovr"):
                with open(os.path.join(STD, f), encoding="utf-8") as fh:
                    std.append(fh.read())
    structs = {}
    for t in std + texts:
        for name, body in STRUCT.findall(t):
            structs[name] = [(f, ty.strip()) for f, ty in FIELD.findall(body)]
    out = set()

    def add(scope, name, ty, depth=0):
        out.add((scope, name))
        base = re.sub(r"^(?:Array|Option)<(.*)>$", r"\1", ty.strip())
        base = re.sub(r"<.*", "", base).strip()
        if base in structs and depth < 6:
            for f, fty in structs[base]:
                add(scope, f"{name}_{f}", fty, depth + 1)

    for t in texts:
        for scope, name, ty in DECL.findall(t):
            add(scope, name, ty)
    return out


# The check ---------------------------------------------------------------------------------------------

def earlier_writes(rule, i, subs, via=None, seen=None):
    """Writes the same thread makes before action `i` of `rule`: (action, the Call Subroutine it went through
    in `rule`, or None)."""
    seen = set() if seen is None else seen
    for a in rule["actions"][:i]:
        if a["writes"]:
            yield a, via
        if a["name"] == "Call Subroutine" and a["args"]:
            name = a["args"][0].strip()
            sub = subs.get(name)
            if sub is not None and name not in seen:
                seen.add(name)
                yield from earlier_writes(sub, len(sub["actions"]), subs, via or a, seen)


def scan(text, smap, own):
    """The findings of one compiled text: re-evaluated (or opted-out) arguments reading a temporary."""
    rules, subs = parse(text)
    found, live = [], 0
    for rule in rules:
        for i, a in enumerate(rule["actions"]):
            spec = LIVE.get(a["name"])
            if not spec:
                continue
            live += 1
            param, default, table, names = spec
            option = a["args"][param].strip() if len(a["args"]) > param else default
            covered = parts(option, table)
            here = smap.chain(a["line"])
            temps = {}
            for w, via in earlier_writes(rule, i, subs):
                var = w["writes"]
                if var in own:
                    continue
                wc = smap.chain(w["line"])
                if here and within(wc, here):
                    how = "written by the creating statement" + (" (inlined code)" if len(wc) > len(here) else "")
                elif via is not None and here and within(smap.chain(via["line"]), here):
                    how = f"written in subroutine called by the creating statement ({via['text'].rstrip(';')})"
                elif smap.origins and not wc and (via is None or not smap.chain(via["line"])):
                    how = "written by code with no source line (optimiser glue)"
                else:
                    continue
                temps.setdefault(var, (w, how))
            if not temps:
                continue
            for k, arg in enumerate(a["args"]):
                if k == param:
                    continue
                for var in sorted(reads(arg) & set(temps)):
                    w, how = temps[var]
                    re_eval = None if covered is None else k in covered
                    found.append({
                        "rule": rule["title"] + (f" (subroutine {rule['sub']})" if rule["sub"] else ""),
                        "action": a["name"], "line": a["line"], "source": smap.where(a["line"]),
                        "argument": f"{k} ({names[k] if k < len(names) else '?'})", "option": option,
                        "param": names[k] if k < len(names) else None,
                        "at": [smap.name(c) for c in here],
                        "reevaluated": re_eval, "verdict": KNOWN if re_eval is False else FAIL,
                        "variable": ("Global." if var[0] == "global" else "player ") + var[1],
                        "write": w["text"], "write_line": w["line"], "write_source": smap.where(w["line"]),
                        "how": how})
    return found, live


# The compiler's own warning for an argument computed once (W0114, phase3/dev from 7dc64ac4): the argument's
# parameter, the action, and where the statement is.
WARNED = re.compile(r"warning\[W0114\]: the `(\w+)` argument of `(\w+)`[^\n]*\n\s*--> ([^\n]+?):(\d+):\d+")


def warnings(text):
    """The W0114 warnings of a compile's output: {(file name, line, parameter)}."""
    return {(os.path.basename(f.strip()), int(ln), param) for param, _, f, ln in WARNED.findall(text or "")}


def warned(found, said):
    """A FAIL the compiler warns of (W0114 on that statement and parameter) is told to the author: KNOWN."""
    for f in found:
        keys = {(at.rsplit(":", 1)[0], int(at.rsplit(":", 1)[1]), f["param"]) for at in f.get("at", [])}
        if f["verdict"] == FAIL and keys & said:
            f["verdict"], f["warned"] = KNOWN, True
            f["how"] += "; the compiler warns of it (W0114)"
    return found


def compile_scan(runner, src, out_dir, name, flags, own, cwd=None):
    """Compile `src` with `flags` and a source map, and scan it: a row. Not quiet, so W0114 is seen."""
    ow = os.path.join(out_dir, f"{name}.ow")
    mp = os.path.join(out_dir, f"{name}.map.json")
    os.makedirs(out_dir, exist_ok=True)
    r = runner.run(["compile", src, "-o", ow, "--source-map", mp, *flags], cwd=cwd)
    if not r.ok or not os.path.isfile(ow) or not os.path.isfile(mp):
        return {"flags": name, "ok": False, "cmd": r.cmd, "findings": [], "live_actions": 0,
                "error": (r.err or r.out)[-500:]}
    with open(ow, encoding="utf-8") as f:
        text = f.read()
    with open(mp, encoding="utf-8") as f:
        smap = SourceMap(json.load(f))
    said = warnings((r.err or "") + "\n" + (r.out or ""))
    found, live = scan(text, smap, own)
    found = warned(found, said)
    return {"flags": name, "ok": True, "cmd": r.cmd, "findings": found, "live_actions": live,
            "w0114": len(said),
            "output": os.path.relpath(ow, out_dir)}


def judge(rows):
    bad = [f"{r['flags']}: the build failed" for r in rows if not r["ok"]]
    fails = sum(1 for r in rows for f in r["findings"] if f["verdict"] == FAIL)
    known = sum(1 for r in rows for f in r["findings"] if f["verdict"] == KNOWN)
    for r in rows:
        for f in r["findings"]:
            if f["verdict"] == FAIL:
                bad.append(f"{r['flags']}: rule \"{f['rule']}\", {f['action']} ({f['source']}) argument "
                           f"{f['argument']} reads {f['variable']}, {f['how']} ({f['write_source']}): frozen, "
                           f"though `{f['option']}` re-evaluates it")
    verdict = FAIL if bad else KNOWN if known else PASS
    return verdict, bad, {"fail": fails, "known": known,
                          "live_actions": {r["flags"]: r["live_actions"] for r in rows}}


RULE = ("each action with a re-evaluation option (the seven creations of the simulator's table, "
        "crates/overrust-workshop/src/sim/reeval.rs, and the others of catalog/actions.def) in the compiled "
        "text of every flag set; an argument that reads a variable written before it in the same thread by a "
        "compiler temporary (not a declared variable, and written by the action's own source statement or code "
        "inlined into it, or in a subroutine that statement called, or by code with no source line, by the "
        "source map) is frozen: FAIL when the action's option re-evaluates that argument, KNOWN when the "
        "program's option leaves it out or the compiler warns of that argument on that statement (W0114)")


def c9(ctx):
    """C9 on the mode in each flag set."""
    own = declared(ctx.mode.sources)
    out_dir = os.path.dirname(ctx.tmp("c9", "mode.ow"))
    rows = ctx.pool(lambda item: compile_scan(ctx.r, ctx.entry, out_dir, item[0], item[1], own),
                    list(FLAGSETS.items()))
    verdict, bad, counts = judge(rows)
    return {"verdict": verdict, "rows": rows, "failures": bad, "counts": counts, "rule": RULE}


def main(argv=None):
    from tool import Runner
    p = argparse.ArgumentParser(prog="verify/modequal/live.py", description=__doc__,
                                formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("files", nargs="+")
    p.add_argument("--exe", default=r"C:\OverRust-durable\bin\left-rounds\rc5.exe")
    p.add_argument("--out", help="folder for the compiled texts (default: a temporary folder)")
    o = p.parse_args(argv)
    out = os.path.abspath(o.out) if o.out else tempfile.mkdtemp(prefix="c9-")
    os.makedirs(out, exist_ok=True)
    r = Runner(os.path.abspath(o.exe), os.path.normpath(os.path.join(HERE, "..", "..")), limit=120,
               disk_path=out)
    r.check_disk(force=True)
    code = 0
    for f in o.files:
        res = check_program(r, os.path.abspath(f), out)
        print(f"{os.path.basename(f)}: {res['verdict']} ({res['counts']['fail']} FAIL, {res['counts']['known']} "
              f"KNOWN findings over {len(res['rows'])} flag sets)")
        for row in res["rows"]:
            for x in row["findings"]:
                print(f"  {row['flags']}: {x['verdict']} {x['action']} arg {x['argument']} reads {x['variable']} "
                      f"<- `{x['write']}` ({x['how']}; {x['write_source']})")
            if not row["ok"]:
                print(f"  {row['flags']}: build failed: {row['error']}")
        code = max(code, {PASS: 0, KNOWN: 1, FAIL: 2}[res["verdict"]])
    return code


def check_program(runner, path, out):
    """C9 on one program file in every flag set (for the controls and for programs outside a run)."""
    own = declared([path])
    base = os.path.splitext(os.path.basename(path))[0]
    rows = [compile_scan(runner, path, os.path.join(out, base), n, f, own) for n, f in FLAGSETS.items()]
    verdict, bad, counts = judge(rows)
    return {"verdict": verdict, "rows": rows, "failures": bad, "counts": counts}


if __name__ == "__main__":
    sys.exit(main())
