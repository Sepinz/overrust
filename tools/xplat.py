"""Cross-platform identity: hash what one build prints for every public program, so two platforms' lists can be diffed.

    python3 tools/xplat.py EXE OUT.tsv

For each .ovr/.opy under examples, crates, verify, docs and tools/xplat-cases (not target/): compile (default, --goal size, --goal speed),
cost, test (JSON) when the file has tests, and for .ovr the debugger's stops, stacks and locals over 40 steps (default, --goal size). Each line: command, path, exit code, sha256 of stdout (for compile, of stderr too).
Each run is killed after 120 s. Standard library only."""
import hashlib
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

EXE, OUT = str(Path(sys.argv[1]).resolve()), sys.argv[2]
ROOT = Path(__file__).resolve().parent.parent
FILES = sorted(p for d in ("examples", "crates", "verify", "docs", "tools/xplat-cases") for ext in ("*.ovr", "*.opy")
               for p in (ROOT / d).rglob(ext) if "target" not in p.parts)
STEPS = Path(tempfile.mkdtemp()) / "steps.txt"
STEPS.write_bytes(b"step\nbt\nlocals\n" * 40 + b"quit\n")
COMMANDS = {
    "compile": ["compile", "-q"],
    "compile-size": ["compile", "-q", "--goal", "size"],
    "compile-speed": ["compile", "-q", "--goal", "speed"],
    "cost": ["cost"],
    "debug": ["debug", "--seconds", "2", "--commands", "STEPS"],
    "debug-size": ["debug", "--seconds", "2", "--goal", "size", "--commands", "STEPS"],
    "test": ["test", "--message-format", "json"],
}


def run(job):
    name, path = job
    rel = path.relative_to(ROOT).as_posix()
    args = [EXE, COMMANDS[name][0], path.name, *(str(STEPS) if a == "STEPS" else a for a in COMMANDS[name][1:])]
    try:
        r = subprocess.run(args, capture_output=True, timeout=120, cwd=str(path.parent))
        out = r.stdout.replace(b"\r\n", b"\n")
        if name.startswith(("compile", "debug")):  # what it says of the program too
            out += b"\0" + r.stderr.replace(b"\r\n", b"\n")
        return f"{name}\t{rel}\t{r.returncode}\t{hashlib.sha256(out).hexdigest()[:16]}"
    except subprocess.TimeoutExpired:
        return f"{name}\t{rel}\ttimeout\t-"


jobs = [(c, p) for p in FILES for c in COMMANDS
        if (c != "test" or b"#[test" in p.read_bytes()) and (not c.startswith("debug") or p.suffix == ".ovr")]
# A first compile writes overrust.lock, and another process may read it half written: packages one at a time.
alone = {j for j in jobs if any((d / "overrust.toml").exists() for d in j[1].parents if ROOT in d.parents)}
done = {j: run(j) for j in jobs if j in alone}
with ThreadPoolExecutor(4) as ex:
    done.update(zip([j for j in jobs if j not in alone], ex.map(run, [j for j in jobs if j not in alone])))
lines = [done[j] for j in jobs]
print(f"{len(alone)} runs alone")
Path(OUT).write_text("\n".join(lines) + "\n", encoding="utf-8")
print(f"{len(FILES)} files, {len(lines)} runs, {sum('timeout' in l for l in lines)} timeouts")
