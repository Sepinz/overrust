"""Shared runner for the std qualification checks (stdlib only, run with python -I).

Every call of the compiler goes through `run_overrust`, which always passes a
time limit and kills the process on expiry, so no run is left behind.
"""

from __future__ import annotations

import hashlib
import json
import os
import subprocess
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
STD = REPO / "crates" / "overrust-compiler" / "std"
DEFAULT_TIMEOUT = 120
FORBIDDEN_IN_PASTES = ("F4" + "g",)  # the game's filter refuses the whole import


class OverrustError(RuntimeError):
    pass


def binary(explicit: str | None = None) -> str:
    """The overrust binary: named explicitly or by $OVERRUST, never guessed."""
    path = explicit or os.environ.get("OVERRUST")
    if not path:
        raise OverrustError("name the overrust binary with --overrust or $OVERRUST")
    if not Path(path).is_file():
        raise OverrustError(f"no such binary: {path}")
    return path


def sha256_file(path: str | Path) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def run_overrust(exe: str, args: list[str], timeout: int = DEFAULT_TIMEOUT) -> subprocess.CompletedProcess:
    try:
        return subprocess.run(
            [exe, *args], capture_output=True, text=True, encoding="utf-8",
            errors="replace", timeout=timeout,
        )
    except subprocess.TimeoutExpired as exc:  # subprocess.run kills the child
        raise OverrustError(f"overrust {' '.join(args)} timed out after {timeout}s") from exc


@dataclass
class TestResult:
    name: str
    result: str  # passed | failed | ignored
    message: str = ""
    assumptions: list = field(default_factory=list)


@dataclass
class TestRun:
    file: str
    results: list[TestResult]
    summary: dict
    stderr: str
    exit_code: int

    @property
    def failed(self) -> list[TestResult]:
        return [r for r in self.results if r.result == "failed"]


def run_tests(exe: str, source: str | Path, timeout: int = DEFAULT_TIMEOUT,
              extra: list[str] | None = None) -> TestRun:
    """`overrust test --message-format json`, parsed. A compile error is an error."""
    proc = run_overrust(exe, ["test", str(source), "--message-format", "json", *(extra or [])], timeout)
    results, summary = [], {}
    for line in proc.stdout.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        obj = json.loads(line)
        if obj.get("type") == "test":
            msg = obj.get("message") or obj.get("failure") or ""
            if isinstance(msg, dict):
                msg = json.dumps(msg, sort_keys=True)
            results.append(TestResult(obj["name"], obj["result"], str(msg), obj.get("assumptions", [])))
        elif obj.get("type") == "summary":
            summary = obj
    if not summary:
        raise OverrustError(f"test {source}: no summary (exit {proc.returncode}): {proc.stderr[-2000:]}")
    if any(r.result == "failed" and not r.message for r in results):
        # the JSON line may not carry the message: take it from the human run
        human = run_overrust(exe, ["test", str(source), "--color", "never"], timeout)
        _attach_messages(results, human.stdout)
    return TestRun(str(source), results, summary, proc.stderr, proc.returncode)


def _attach_messages(results: list[TestResult], text: str) -> None:
    current = None
    by_name = {r.name: r for r in results}
    for line in text.splitlines():
        if line.startswith("test ") and " ... " in line:
            current = by_name.get(line[5:].split(" ... ")[0])
        elif current is not None and current.result == "failed" and line.startswith("    ") \
                and not current.message and ".ovr:" in line:
            current.message = line.strip()


def compile_text(exe: str, source: str | Path, extra: list[str] | None = None,
                 timeout: int = DEFAULT_TIMEOUT) -> str:
    proc = run_overrust(exe, ["compile", str(source), "--color", "never", *(extra or [])], timeout)
    if proc.returncode != 0:
        raise OverrustError(f"compile {source} failed: {proc.stderr[-2000:]}")
    return proc.stdout


def stats_json(exe: str, source: str | Path, timeout: int = DEFAULT_TIMEOUT) -> dict:
    proc = run_overrust(exe, ["stats", str(source), "--json"], timeout)
    if proc.returncode != 0:
        raise OverrustError(f"stats {source} failed: {proc.stderr[-2000:]}")
    return json.loads(proc.stdout)


def cost_json(exe: str, source: str | Path, scenario: str, seconds: int,
              prices: str | None = None, timeout: int = DEFAULT_TIMEOUT) -> dict:
    args = ["cost", str(source), "--json", "--scenario", scenario, "--seconds", str(seconds)]
    if prices:
        args += ["--prices", prices]
    proc = run_overrust(exe, args, timeout)
    if proc.returncode != 0:
        raise OverrustError(f"cost {source} failed: {proc.stderr[-2000:]}")
    return json.loads(proc.stdout)


def write_temp(text: str, name: str, folder: str | Path | None = None) -> Path:
    folder = Path(folder) if folder else Path(tempfile.mkdtemp(prefix="stdq-"))
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / name
    path.write_text(text, encoding="utf-8", newline="\n")
    return path
