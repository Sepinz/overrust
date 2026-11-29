#!/usr/bin/env python3
"""Observe how OverPy spells every element of our catalog; write catalog/overpy.tsv.

  python bench/overpy_names.py

OverPy's name tables are not read or copied. The names are observed from
OverPy's behaviour, by black-box experiments on the installed package
(bench/setup_competitors.py):

1. Backward: `cargo run --example overpy_probe` writes Workshop text that
   uses each catalog element once, every argument a distinct variable
   (`Global.p3` is argument 3). OverPy's decompiler turns it into OverPy
   source, which shows the element's OverPy name, whether it is written as
   a member call (`p0.getSpeed()`: the receiver is argument 0), and where
   each argument goes.
2. Forward: OverPy compiles each name called with only its required
   arguments; the Workshop text it writes shows the defaults it fills in.

The result is our own data file, in our own format (see the header written
below). Elements OverPy writes as syntax (operators, assignment, control
flow, `x if c else y`) are recorded as `syntax`; the OverRust front end
implements them from OverPy's documentation. Elements OverPy does not
know are left out and listed at the end.
"""
from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parent
OVERPY = BENCH / "competitors" / "overpy" / "node_modules" / "overpy"
OUT = ROOT / "catalog" / "overpy.tsv"

DECOMPILE_JS = r"""
const fs = require('fs'), path = require('path');
(async () => {
  const opy = require(path.resolve(process.argv[2])); await opy.readyPromise;
  const src = fs.readFileSync(process.argv[3], 'utf8');
  const i = src.indexOf('rule ('); const head = src.slice(0, i);
  const out = {};
  for (const r of src.slice(i).split(/\n(?=rule \()/)) {
    const name = r.match(/rule \("([^"]*)"\)/)[1];
    try { out[name] = await opy.decompileAllRules(head + r, 'en-US'); }
    catch (e) { out[name] = { error: String(e.message || e).split('\n')[0] }; }
  }
  fs.writeFileSync(process.argv[4], JSON.stringify(out));
})();
"""

COMPILE_JS = r"""
const fs = require('fs'), path = require('path');
(async () => {
  const opy = require(path.resolve(process.argv[2])); await opy.readyPromise;
  const jobs = JSON.parse(fs.readFileSync(process.argv[3], 'utf8'));
  const out = {};
  for (const [k, src] of Object.entries(jobs)) {
    try { out[k] = (await opy.compile(src, 'en-US', process.cwd() + path.sep, 'x.opy')).result; }
    catch (e) { out[k] = { error: String(e.message || e).split('\n')[0] }; }
  }
  fs.writeFileSync(process.argv[4], JSON.stringify(out));
})();
"""


# Every Workshop extension, so that constants gated behind one verify.
EXTENSIONS = "".join(
    f"#!extension {e}\n"
    for e in (
        "buffStatusEffects", "debuffStatusEffects", "buffAndDebuffSounds", "energyExplosionEffects",
        "kineticExplosionEffects", "explosionSounds", "playMoreEffects", "spawnMoreDummyBots",
        "beamEffects", "beamSounds", "projectiles",
    )
)


def split_args(s: str) -> list[str]:
    """Top-level comma split (brackets and strings respected)."""
    out, depth, cur, q = [], 0, "", None
    for ch in s:
        if q:
            cur += ch
            if ch == q:
                q = None
            continue
        if ch in "\"'":
            q = ch
        elif ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth -= 1
        elif ch == "," and depth == 0:
            out.append(cur.strip())
            cur = ""
            continue
        cur += ch
    if cur.strip():
        out.append(cur.strip())
    return out


def body(text: str) -> str:
    lines = text[text.find("rule "):].split("\n")[1:]
    return " | ".join(l.strip() for l in lines if l.strip() and not l.strip().startswith("#"))


def catalog_dump() -> dict:
    """Kinds, idents, Workshop names and parameters of the catalog."""
    r = subprocess.run(
        ["cargo", "run", "-q", "--release", "-p", "overrust-catalog", "--example", "overpy_probe", "--", "--dump"],
        cwd=ROOT, capture_output=True, text=True, encoding="utf-8", check=True,
    )
    return json.loads(r.stdout)


def main() -> int:
    cat = catalog_dump()
    tmp = Path(tempfile.mkdtemp(prefix="opynames"))
    probe = tmp / "probe.ow"
    probe.write_text(
        subprocess.run(
            ["cargo", "run", "-q", "--release", "-p", "overrust-catalog", "--example", "overpy_probe"],
            cwd=ROOT, capture_output=True, text=True, encoding="utf-8", check=True,
        ).stdout,
        encoding="utf-8",
    )
    (tmp / "dec.js").write_text(DECOMPILE_JS, encoding="utf-8")
    (tmp / "comp.js").write_text(COMPILE_JS, encoding="utf-8")
    subprocess.run(["node", str(tmp / "dec.js"), str(OVERPY), str(probe), str(tmp / "dec.json")], check=True)
    dec = json.loads((tmp / "dec.json").read_text(encoding="utf-8"))

    rows: list[str] = []
    unknown: list[str] = []
    funcs: dict[str, dict] = {}
    for kind, key in (("action", "a"), ("value", "v")):
        for i, f in enumerate(cat[kind + "s"]):
            d = dec.get(f"{key}:{i}")
            if isinstance(d, dict) or d is None:
                unknown.append(f"{kind} {f['ident']}: {d['error'] if d else 'missing'}")
                continue
            line = body(d)
            if kind == "value":
                line = re.sub(r"^out = ", "", line)
            m = re.fullmatch(r"(?:p(\d+)\.)?([A-Za-z_][\w.]*)(?:\((.*)\))?", line)
            if not m or (m.group(1) is None and m.group(3) is None and re.fullmatch(r"p\d+", line)):
                rows.append(f"syntax\t{kind}\t{f['ident']}\t{line}")
                continue
            recv, name, inner = m.group(1), m.group(2), m.group(3)
            # A value with no parentheses and no receiver is a name (`eventPlayer`).
            order: list[str] = []
            raw: list[str | None] = []
            lits = [k for k, p in enumerate(f["params"]) if p["literal"]]
            used_lits = 0
            ok = True
            for a in split_args(inner) if inner else []:
                kw = None
                km = re.fullmatch(r"([A-Za-z_]\w*)=(.*)", a)
                if km:
                    kw, a = km.group(1), km.group(2)
                pm = re.fullmatch(r"p(\d+)", a)
                if pm:
                    k = int(pm.group(1))
                elif not re.fullmatch(r"[A-Z]\w*\.[A-Z0-9_]+", a):
                    ok = False
                    break
                else:
                    # A constant where the catalog takes a bare constant:
                    # constants keep the catalog's relative order.
                    if used_lits >= len(lits):
                        ok = False
                        break
                    k = lits[used_lits]
                    used_lits += 1
                order.append(f"{kw}={k}" if kw else str(k))
                if not kw:
                    raw.append(None if pm else a)
            if not ok:
                rows.append(f"syntax\t{kind}\t{f['ident']}\t{line}")
                continue
            entry = {
                "kind": kind, "ident": f["ident"], "name": name,
                "recv": recv, "order": order, "params": f["params"],
                "call": inner is not None, "raw": raw,
            }
            funcs[f"{kind}:{f['ident']}"] = entry

    # Forward: the defaults OverPy fills in for omitted arguments.
    jobs = {}
    for k, e in funcs.items():
        if not e["call"]:
            continue
        # With the first n arguments given (distinct variables), for every n:
        # the smallest n OverPy accepts shows the defaults of the rest.
        recv = "p0." if e["recv"] is not None else ""
        positional = [o for o in e["order"] if "=" not in o]
        for n in range(len(positional) + 1):
            given = [e["raw"][j] or f"q{j}" for j in range(n)]
            call = f"{recv}{e['name']}({', '.join(given)})"
            stmt = f"out = {call}" if e["kind"] == "value" else call
            decls = "".join(f"globalvar q{j} {j + 1}\n" for j in range(n))
            jobs[f"{k}#{n}"] = (
                "#!disableOptimizations\nglobalvar p0 0\nglobalvar out 30\n" + decls
                + "playervar p0 0\n"
                + f"rule \"x\":\n    {stmt}\n    out = 1\n"
            )
    (tmp / "jobs.json").write_text(json.dumps(jobs), encoding="utf-8")
    subprocess.run(["node", str(tmp / "comp.js"), str(OVERPY), str(tmp / "jobs.json"), str(tmp / "comp.json")],
                   check=True, cwd=tmp)
    comp = json.loads((tmp / "comp.json").read_text(encoding="utf-8"))
    for k, e in funcs.items():
        e["defaults"] = {}
        e["required"] = None
        n = 0
        while f"{k}#{n}" in comp and not isinstance(comp[f"{k}#{n}"], str):
            n += 1
        r = comp.get(f"{k}#{n}")
        if not isinstance(r, str):
            continue
        e["required"] = n
        acts = re.search(r"actions \{\s*(.*?);\s*\n", r, re.S)
        if not acts:
            continue
        text = acts.group(1).strip()
        wname = next(f["wname"] for f in cat[e["kind"] + "s"] if f["ident"] == e["ident"])
        if e["kind"] == "value":
            m = re.fullmatch(r"Set Global Variable\(out, (.*)\)", text, re.S)
            if not m:
                continue
            text = m.group(1)
        if not text.startswith(wname + "("):
            continue
        args = split_args(text[len(wname) + 1:-1])
        if len(args) != len(e["params"]):
            continue
        for i, a in enumerate(args):
            if e["recv"] is not None and i == int(e["recv"]) or re.fullmatch(r"(Global\.)?q\d+|p0|Global\.p0", a):
                continue
            e["defaults"][i] = a

    header = [
        "# OverPy's spelling of each catalog element, observed from OverPy 9.7.21's",
        "# decompiler and compiler by bench/overpy_names.py (regenerate it there).",
        "# Our own data: no OverPy table is read or copied.",
        "#",
        "# Tab-separated. Rows:",
        "#   fn      <action|value> <ident> <OverPy name> <receiver> <order> <required> [<k>=<default>]...",
        "#           receiver: catalog parameter written before the dot (p.f()), or -",
        "#           order: catalog parameters in OverPy's argument order (`name=k`: keyword)",
        "#           name only (no parentheses): `order` is `=`",
        "#           required: how many arguments (after the receiver) OverPy requires, - if unknown",
        "#           k=default: Workshop text OverPy writes for parameter k when omitted",
        "#   syntax  <action|value> <ident> <how OverPy writes it, p<k> = parameter k>",
        "#   const   <enum> <variant ident> <OverPy spelling>",
        "#   event   <event ident> <OverPy spelling>",
    ]
    for k, e in funcs.items():
        order = ",".join(e["order"]) if e["call"] else "="
        cols = ["fn", e["kind"], e["ident"], e["name"], e["recv"] if e["recv"] is not None else "-", order or "-"]
        cols.append("-" if e["required"] is None else str(e["required"]))
        cols += [f"{i}={d}" for i, d in sorted(e["defaults"].items())]
        rows.append("\t".join(cols))

    # Constants. Each candidate spelling is verified forward: OverPy
    # compiles `x = Enum.CONST` to the constant's Workshop name, and fails
    # on an unknown constant. Candidates are the constants the decompiler
    # wrote in the enum's probes, and for every variant
    # `<prefix>.<WORKSHOP_NAME_IN_UPPER_SNAKE>` with each prefix seen.
    cands: dict[int, set[str]] = {}
    for key, d in dec.items():
        if not key.startswith("e:") or isinstance(d, dict):
            continue
        ei = int(key.split(":")[1])
        cands.setdefault(ei, set()).update(re.findall(r"\b[A-Z][A-Za-z0-9]*\.[A-Z0-9_]+\b", body(d)))
    # Constants written in the real-world corpus (bench/opy_corpus.py), if
    # fetched: spellings that differ from the Workshop name.
    corpus_consts: set[str] = set()
    for f in (BENCH / "competitors" / "opy-corpus").glob("**/*.opy"):
        text = f.read_text(encoding="utf-8", errors="replace")
        corpus_consts.update(re.findall(r"\b[A-Z][A-Za-z0-9]*\.[A-Z][A-Z0-9_]*\b", text))
    jobs = {}
    for ei, cs in cands.items():
        en = cat["enums"][ei]
        prefixes = {c.split(".")[0] for c in cs}
        cs |= {c for c in corpus_consts if c.split(".")[0] in prefixes}
        for w in en["wnames"]:
            snake = re.sub(r"[^A-Za-z0-9]+", "_", w).strip("_").upper()
            cs |= {f"{p}.{snake}" for p in prefixes}
        for c in cs:
            jobs[c] = f'#!disableOptimizations\n{EXTENSIONS}globalvar x\nrule "x":\n    x = {c}\n'
    (tmp / "consts.json").write_text(json.dumps(jobs), encoding="utf-8")
    subprocess.run(["node", str(tmp / "comp.js"), str(OVERPY), str(tmp / "consts.json"), str(tmp / "consts_out.json")],
                   check=True, cwd=tmp)
    cres = json.loads((tmp / "consts_out.json").read_text(encoding="utf-8"))
    seen: set[tuple[str, str]] = set()
    for ei, cs in sorted(cands.items()):
        en = cat["enums"][ei]
        for c in sorted(cs):
            r = cres.get(c)
            if not isinstance(r, str):
                continue
            m = re.search(r"Set Global Variable\(x, (.*)\);", r)
            if not m:
                continue
            w = m.group(1)
            # Typed constants come wrapped: `Hero(Ana)`, `Color(Red)`.
            inner = re.fullmatch(r"[A-Za-z ]+\((.*)\)", w)
            lower = [x.lower() for x in en["wnames"]]
            for text in (w, inner.group(1) if inner else None):
                if text is not None and text.lower() in lower:
                    v = en["variants"][lower.index(text.lower())]
                    if (en["name"], c) not in seen:
                        seen.add((en["name"], c))
                        rows.append(f"const	{en['name']}	{v}	{c}")
                    break
    # Constants that are not values (`x = C` does not compile), verified in
    # an argument position instead: OverPy prefix -> (catalog enum, probe
    # statement, regex for the Workshop name it writes).
    ctx = {
        "HeroStat": ("Statistic", "x = eventPlayer.getHeroStatistic(Hero.ANA, {c})", r"Hero\(Ana\), (.*)\)\);"),
        "Throttle": ("ThrottleBehavior", "eventPlayer.startForcingThrottle(0, 1, 0, 1, 0, {c})", r"0, 1, 0, ([^,]*)\);"),
        "AsyncBehavior": ("StartRuleBehavior", "async(sub, {c})", r"Start Rule\(sub, (.*)\);"),
        "ChaseReeval": ("ChaseRateReevaluation", "chase(x, 5, rate=1, {c})", r"At Rate\(x, 5, 1, (.*)\);"),
        "ChaseReeval ": ("ChaseTimeReevaluation", "chase(x, 5, duration=1, {c})", r"Over Time\(x, 5, 1, (.*)\);"),
    }
    by_name = {e["name"]: e for e in cat["enums"]}
    cjobs: dict[str, str] = {}
    cmeta: dict[str, tuple[dict, str, str]] = {}
    for prefix, (ename, probe, rx) in ctx.items():
        en = by_name.get(ename)
        if en is None:
            continue
        p = prefix.strip()
        cs = {c for c in corpus_consts if c.split(".")[0] == p}
        for w in en["wnames"]:
            snake = re.sub(r"[^A-Za-z0-9]+", "_", w).strip("_").upper()
            cs.add(f"{p}.{snake}")
            cs.add(f"{p}.{snake.rsplit('_', 1)[0]}")  # `ADD_TO_EXISTING(_THROTTLE)`
        for c in cs:
            key = f"{prefix}|{c}"
            cjobs[key] = ('#!disableOptimizations\n' + EXTENSIONS + 'globalvar x\nsubroutine sub\n'
                          'rule "x":\n    @Event eachPlayer\n    ' + probe.format(c=c) + "\n")
            cmeta[key] = (en, rx, c)
    (tmp / "ctx.json").write_text(json.dumps(cjobs), encoding="utf-8")
    subprocess.run(["node", str(tmp / "comp.js"), str(OVERPY), str(tmp / "ctx.json"), str(tmp / "ctx_out.json")],
                   check=True, cwd=tmp)
    xres = json.loads((tmp / "ctx_out.json").read_text(encoding="utf-8"))
    for key in sorted(cjobs):
        en, rx, c = cmeta[key]
        r = xres.get(key)
        m = re.search(rx, r) if isinstance(r, str) else None
        if not m:
            continue
        lower = [w.lower() for w in en["wnames"]]
        if m.group(1).lower() in lower and (en["name"], c) not in seen:
            seen.add((en["name"], c))
            rows.append(f"const	{en['name']}	{en['variants'][lower.index(m.group(1).lower())]}	{c}")
    for key, d in dec.items():
        if key.startswith("ev:"):
            if isinstance(d, dict):
                unknown.append(f"{key}: {d['error']}")
                continue
            ev = cat["events"][int(key[3:])]
            m = re.search(r"@Event (\w+)", d)
            rows.append(f"event	{ev['ident']}	{m.group(1) if m else 'global'}")

    OUT.write_text("\n".join(header + rows) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {OUT.relative_to(ROOT)}: {len(rows)} rows")
    print(f"{len(unknown)} catalog elements OverPy does not accept:")
    for u in unknown:
        print("  ", u)
    return 0


if __name__ == "__main__":
    sys.exit(main())
