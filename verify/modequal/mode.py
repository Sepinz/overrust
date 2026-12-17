"""The mode under qualification: where its source is, its scenarios, and the copies the harness builds.

A mode is a folder (with `main.ovr`, or an `overrust.toml` package whose entry is `src/main.ovr`) or one
`.ovr` file. Its scenarios are `#[test]` functions in `scenarios.ovr` with what the event log must show in
`scenarios.toml`, found beside the mode (`<mode>/scenarios/`) or under `verify/modequal/modes/<name>/`.
The harness never edits the mode: scenarios and faults go into copies under the output folder."""

import os
import re
import shutil
import tomllib
from dataclasses import dataclass, field

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, "..", ".."))
TEST_FN = re.compile(r"^\s*#\[test(?:\([^)]*\))?\]\s*(?:#\[ignore\]\s*)?fn\s+(\w+)", re.M)
TEST_ATTR = re.compile(r"#\[test(?:\(([^)]*)\))?\]\s*(?:#\[ignore\]\s*)?fn\s+(\w+)")


@dataclass
class Scenario:
    test: str               # the #[test] function
    covers: str             # the plan's words for it
    seconds: float          # its own `seconds:` (or 10)
    players: int
    log: list = field(default_factory=list)     # [{action, text, min, max, after, before}]
    max_texts: int = None
    max_entities: int = None


@dataclass
class Mode:
    name: str
    folder: str             # the folder copied (the mode's own files)
    entry: str              # the entry file, absolute
    sources: list           # every .ovr of the mode, absolute
    single: bool = False    # one file given: only it is copied
    scen_dir: str = None
    scen_source: str = ""
    scenarios: list = field(default_factory=list)
    config: dict = field(default_factory=dict)

    @property
    def entry_rel(self):
        return os.path.relpath(self.entry, self.folder)

    def own_tests(self):
        """Names of the #[test] functions in the mode's own files."""
        names = []
        for f in self.sources:
            names += TEST_FN.findall(read(f))
        return names


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def locate(path, scenarios=None):
    """The mode at `path` with its scenarios (from `scenarios` if given)."""
    path = os.path.abspath(path)
    if os.path.isfile(path) and os.path.basename(path) == "main.ovr":
        # A main.ovr is the entry of the mode in its folder: copy its modules too (a mode split into
        # files, such as examples/flagship, compiles only with them).
        path = os.path.dirname(path)
        if os.path.basename(path) == "src" and os.path.isfile(os.path.join(os.path.dirname(path), "overrust.toml")):
            path = os.path.dirname(path)
    if os.path.isfile(path):
        folder, entry = os.path.dirname(path), path
        name = os.path.basename(folder) if os.path.basename(path) == "main.ovr" else os.path.splitext(
            os.path.basename(path))[0]
        sources = [entry]
    elif os.path.isdir(path):
        folder, name = path, os.path.basename(path)
        entry = os.path.join(path, "src", "main.ovr") if os.path.isfile(os.path.join(path, "overrust.toml")) \
            else os.path.join(path, "main.ovr")
        if not os.path.isfile(entry):
            raise SystemExit(f"modequal: no entry file ({entry}) in {path}")
        sources = sorted(os.path.join(d, f) for d, dirs, files in os.walk(path) for f in files
                         if f.endswith(".ovr") and "scenarios" not in os.path.relpath(d, path).split(os.sep)
                         and "target" not in os.path.relpath(d, path).split(os.sep))
    else:
        raise SystemExit(f"modequal: no mode at {path}")
    m = Mode(name, folder, entry, sources, single=os.path.isfile(path))
    for cand in ([scenarios] if scenarios else [os.path.join(folder, "scenarios"),
                                                 os.path.join(HERE, "modes", name)]):
        if cand and os.path.isfile(os.path.join(cand, "scenarios.toml")):
            load_scenarios(m, os.path.abspath(cand))
            break
    return m


def load_scenarios(m, folder):
    m.scen_dir = folder
    with open(os.path.join(folder, "scenarios.toml"), "rb") as f:
        m.config = tomllib.load(f)
    src = os.path.join(folder, m.config.get("source", "scenarios.ovr"))
    m.scen_source = read(src)
    attrs = {name: settings(args or "") for args, name in TEST_ATTR.findall(m.scen_source)}
    for s in m.config.get("scenario", []):
        name = s["test"]
        if name not in attrs:
            raise SystemExit(f"modequal: scenarios.toml names `{name}`, which {src} has no #[test] for")
        a = attrs[name]
        m.scenarios.append(Scenario(name, s.get("covers", name), float(a.get("seconds", 10)),
                                    int(a.get("players", 4)), list(s.get("log", [])), s.get("max_texts"),
                                    s.get("max_entities")))


def settings(text):
    out = {}
    for part in text.split(","):
        if ":" in part:
            k, v = part.split(":", 1)
            out[k.strip()] = v.strip()
    return out


def copy_mode(m, dest, scenarios=True, replace=None):
    """Copy the mode to `dest`; append the scenarios to the entry file; `replace` maps an absolute source
    path to the text to write in its place (a fault). Returns the entry file of the copy."""
    if os.path.exists(dest):
        shutil.rmtree(dest)
    if m.single:
        os.makedirs(dest)
        shutil.copy2(m.entry, dest)
    else:
        shutil.copytree(m.folder, dest, ignore=shutil.ignore_patterns("target", "scenarios", ".git", "*.ow"))
    for src, text in (replace or {}).items():
        write(os.path.join(dest, os.path.relpath(src, m.folder)), text)
    entry = os.path.join(dest, m.entry_rel)
    if scenarios and m.scen_source:
        base = read(entry)
        write(entry, base.rstrip("\n") + "\n\n// ---- appended by verify/modequal: scenarios ----\n\n"
              + m.scen_source)
    return entry


def line_offset(m, dest_entry):
    """The line of the copy's entry file where the appended scenarios begin."""
    return len(read(m.entry).rstrip("\n").split("\n")) + 4
