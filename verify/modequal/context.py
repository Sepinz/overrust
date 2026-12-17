"""What every part of a run shares: the runner, the mode, the output folder, and helpers that run one
kind of command and keep its result."""

import json
import os
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field

import mode as modes
import tracelog
from tool import Runner, rel

GOALS = {"default": [], "size": ["--goal", "size"], "no-opt": ["--no-opt"]}
FLAGSETS = {**GOALS, "experimental-all": ["--experimental", "all"]}
PASS, KNOWN, FAIL, NOT_RUN = "PASS", "KNOWN", "FAIL", "NOT RUN"
ORDER = {PASS: 0, NOT_RUN: 1, KNOWN: 1, FAIL: 2}


def worst(*verdicts):
    """The verdict of a part from its checks': FAIL over KNOWN (and not run) over PASS."""
    vs = [v for v in verdicts if v]
    if not vs:
        return PASS
    top = max(vs, key=lambda v: ORDER[v])
    return KNOWN if top == NOT_RUN else top


@dataclass
class Ctx:
    r: Runner
    mode: modes.Mode
    out: str
    workers: int = 4
    compare_exe: str = None
    compare_source: str = None      # C5: the mode as --compare-exe can build it
    quiet_machine: bool = False
    dx_runs: int = 20
    faults: int = 60
    fault_seed: int = None
    cost_seconds: int = 60           # performance: the length of each `cost` run
    lsp_latency: str = None
    combined_dir: str = None        # the copy of the mode with the scenarios appended
    traces: dict = field(default_factory=dict)      # (test, flags name) -> trace JSON
    tests: dict = field(default_factory=dict)       # flags name -> {test: result dict}
    test_cmd: dict = field(default_factory=dict)    # flags name -> cmd id

    # Paths ---------------------------------------------------------------------------------------
    @property
    def entry(self):
        """The mode's own entry file (never edited)."""
        return self.mode.entry

    @property
    def combined(self):
        """The entry file of the copy with scenarios, relative to `combined_dir` (commands run there)."""
        return self.mode.entry_rel if not self.mode.single else os.path.basename(self.mode.entry)

    def tmp(self, *parts):
        p = os.path.join(self.out, "build", *parts)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        return p

    def pool(self, fn, items):
        with ThreadPoolExecutor(max_workers=max(1, self.workers)) as ex:
            return list(ex.map(fn, items))

    # Commands ------------------------------------------------------------------------------------
    def run_tests(self, flags_name, cwd=None, entry=None, runner=None):
        """`test --message-format json` of the copy with scenarios: {name: {result, message, ...}}, cmd id."""
        r = (runner or self.r).run(["test", entry or self.combined, "--message-format", "json", "-q",
                                    *FLAGSETS[flags_name]], cwd=cwd or self.combined_dir, limit=600)
        return parse_tests(r), r

    def trace(self, test, no_opt=False, cwd=None, entry=None, keep=True):
        """The full trace (with values) of one test in the test world, or None and the result."""
        args = ["trace", entry or self.combined, "--test", test, "--values", "--message-format", "json",
                "--limit", "2000000"] + (["--no-opt"] if no_opt else [])
        r = self.r.run(args, cwd=cwd or self.combined_dir, limit=300)
        try:
            t = tracelog.load(r.out) if r.code == 0 else None
        except ValueError:
            t = None
        if keep and t is not None:
            self.traces[(test, "no-opt" if no_opt else "default")] = (t, r.cmd)
        return t, r

    def stats(self, src, flags=(), runner=None, exe=None):
        r = (runner or self.r).run(["stats", src, "--json", "--variables", "--by-function", "--top", "0", "-q",
                                    *flags], exe=exe)
        try:
            return json.loads(r.out), r
        except ValueError:
            return None, r

    def show(self, path):
        return rel(path, self.r.root)


def parse_tests(r):
    """{test name: its JSON line} from `test --message-format json`; {} when nothing could be read."""
    out = {}
    for line in r.out.splitlines():
        line = line.strip()
        if line.startswith("{"):
            try:
                j = json.loads(line)
            except ValueError:
                continue
            if j.get("type") == "test":
                out[j["name"]] = j
    return out


def json_lines(text):
    out = []
    for line in text.splitlines():
        line = line.strip()
        if line.startswith("{"):
            try:
                out.append(json.loads(line))
            except ValueError:
                pass
    return out
