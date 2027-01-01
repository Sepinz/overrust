"""run.py EXE [quick]: the package and report checks on this platform. Last line: PASS or FAIL. Only the repository's own generated programs."""
import json, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
H = Path(__file__).resolve().parent; X = str(Path(sys.argv[1]).resolve()); Q = "quick" in sys.argv; n = lambda a, b: str(a if Q else b)
def go(*a):
    t = time.time(); r = subprocess.run([sys.executable, "-B", "-X", "utf8", *a], cwd=H, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=1500)
    print(f"== {' '.join(a[:1] + tuple(x for x in a[1:] if x != X))}: exit {r.returncode}, {time.time() - t:.0f} s\n{(r.stdout + r.stderr)[-7000:]}", flush=True); return r.returncode, r.stdout
num = lambda p, s: int(re.search(p, s)[1]); bad = []
def need(ok, what): bad.append(what) if not ok else None
# Under load first, alone; then what does not depend on time.
c, o = go("race.py", n(10, 90), "1", X); need(c == 0 and [num(k + r" (\d+)", o) for k in ("stale lock", "checks failed", "changes failed")] == [0, 0, 0], "race")
c, o = go("load.py", X); need(c == 0 and re.search(r"reads \d+ failed 0 \| writes 20 failed 0", o) and "locked check: (0," in o, "load")
c, o = go("editor.py", X, n(4, 40), n(6, 16)); need(c == 0 and num(r"wrong in an open file (\d+)", o) == 0, "editor")
c, o = go("base_files.py", X); need(c == 0 and "panicked" not in o, "files")
for d in ([], ["--deep"]):
    c, o = go("classify.py", X, X, n(20, 300), "2100", *d); need(c == 0 and not set(json.loads(o.splitlines()[0])) - {"right", "right place, caller left out", "old report unchanged", "in programs with a fn"}, "classify " + " ".join(d))
c, o = go("chains.py", X, n(20, 300), "2200"); need(c == 0 and "WRONG" not in json.loads(o.splitlines()[0]) and "no line" not in json.loads(o.splitlines()[0]), "chains")
print("FAIL " + ", ".join(bad) if bad else "PASS")
