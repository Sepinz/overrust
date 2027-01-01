"""Three programs on two packages (b; a uses b; m1 uses a; m2 uses a and b; m3 uses b and has a mod file), random work in the editor: edits saved or not, open, close, changes on disk. After each step the last list per file must be a fresh server's with the same open texts. many.py EXE SEEDS STEPS"""
import json, random, subprocess, sys, shutil
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
X, N, STEPS = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]); O = Path(__file__).resolve().parent / "many"; shutil.rmtree(O, ignore_errors=True)
import threading, queue, time
class Srv:
    def __init__(s, root):
        s.p = subprocess.Popen([X, "lsp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL); s.q = queue.Queue(); s.d = {}; s.i = 0; threading.Thread(target=s.read, daemon=True).start()
        s.req("initialize", {"processId": None, "rootUri": root.as_uri(), "capabilities": {}}); s.note("initialized", {})
    def read(s):
        while True:
            n = 0
            while (l := s.p.stdout.readline()) not in (b"\r\n", b""):
                if l.lower().startswith(b"content-length"): n = int(l.split(b":")[1])
            if not n: return
            s.q.put(json.loads(s.p.stdout.read(n)))
    def send(s, m): b = json.dumps({"jsonrpc": "2.0", **m}).encode(); s.p.stdin.write(b"Content-Length: %d\r\n\r\n" % len(b) + b); s.p.stdin.flush()
    def note(s, m, p): s.send({"method": m, "params": p})
    def take(s, m):
        if m.get("method") == "textDocument/publishDiagnostics": s.d[m["params"]["uri"].lower().replace("%3a", ":")] = m["params"]["diagnostics"]
        elif "id" in m and "method" in m: s.send({"id": m["id"], "result": None})
    def req(s, m, p):
        s.i += 1; s.send({"id": s.i, "method": m, "params": p})
        while True:
            r = s.q.get(timeout=30)
            if r.get("id") == s.i and "method" not in r: return r
            s.take(r)
    def settle(s, quiet=.7):
        while True:
            try: s.take(s.q.get(timeout=quiet))
            except queue.Empty: return {u: sorted((str(x.get("code")), x["message"], json.dumps(x["range"], sort_keys=True)) for x in v) for u, v in s.d.items() if v}
    def end(s): s.p.kill(); s.p.wait()

DEPS = {"b": [], "a": ["b"], "m1": ["a"], "m2": ["a", "b"], "m3": ["b"]}
def text(f, R):
    P = lambda: R.choice(["pub ", "pub ", ""]); bad = R.choice([""] * 7 + ["fn broken( { }\n", "fn wrong() -> Number { nothere }\n"])
    return {"b/lib.ovr": f"mod more;\n{P()}fn low() -> Number {{ deep() }}\n{P()}const K: Number = {R.choice(['2', '3', 'true'])};\n", "b/more.ovr": f"{P()}fn deep() -> Number {{ {R.choice(['4', '5', 'gone'])} }}\n",
            "a/lib.ovr": f"use b::*;\n{P()}fn mid() -> Number {{ low() + K }}\n{P()}struct S {{ v: Number }}\n", "m1/main.ovr": "use a::*;\nglobal o: Number;\nrule \"r\" { " + R.choice(["o = mid();", "o = low();", "let s = S { v: 1 }; o = s.v;"]) + " }\n",
            "m2/main.ovr": "use a::mid;\nuse b::K;\nglobal o: Number;\nrule \"r\" { " + R.choice(["o = mid() + K;", "o = b::low();", "o = K"]) + " }\n", "m3/main.ovr": "mod hud;\nuse b::*;\nglobal o: Number;\nrule \"r\" { o = help2(); }\n", "m3/hud.ovr": "fn help2() -> Number { " + R.choice(["low()", "K", "1"]) + " }\n"}[f] + bad
F = ["b/lib.ovr", "b/more.ovr", "a/lib.ovr", "m1/main.ovr", "m2/main.ovr", "m3/main.ovr", "m3/hud.ovr"]
def session(seed):
    R = random.Random(seed); d = O / str(seed); out = []; disk = {}; opened = {}
    class Good:  # first texts without faults, so that the lock files can be written
        def choice(s, x): return x[0]
    for p, q in DEPS.items(): (d / p).mkdir(parents=True); (d / p / "overrust.toml").write_text(f'[package]\nname = "{p}"\nversion = "0.1.0"\n\n[dependencies]\n' + "".join(f'{z} = {{ path = "../{z}" }}\n' for z in q))
    for f in F: disk[f] = text(f, Good()); (d / f).write_text(disk[f])
    for p in DEPS:
        r = subprocess.run([X, "check", "lib.ovr" if p in "ab" else "main.ovr"], cwd=d / p, capture_output=True, text=True, encoding="utf-8", errors="replace")
        if r.returncode: return [("setup", p, r.stderr[:300])], 0
    U = lambda f: (d / f).as_uri(); ver = 1
    def op(s, f, t): s.note("textDocument/didOpen", {"textDocument": {"uri": U(f), "languageId": "overrust", "version": 1, "text": t}})
    s = Srv(d); log = []
    for f in R.sample(F, 4): opened[f] = disk[f]; op(s, f, disk[f])
    s.settle(1)
    for n in range(STEPS):
        for _ in range(R.choice([1, 1, 1, 2, 3])):
            f = R.choice(F); q = R.random(); ver += 1
            if f in opened and q < .6:
                t = text(f, R); opened[f] = t; s.note("textDocument/didChange", {"textDocument": {"uri": U(f), "version": ver}, "contentChanges": [{"text": t}]}); log.append(("edit", f))
                if R.random() < .5: disk[f] = t; (d / f).write_text(t); s.note("textDocument/didSave", {"textDocument": {"uri": U(f)}}); s.note("workspace/didChangeWatchedFiles", {"changes": [{"uri": U(f), "type": 2}]}); log.append(("save", f))
            elif f in opened and q < .8: del opened[f]; s.note("textDocument/didClose", {"textDocument": {"uri": U(f)}}); log.append(("close", f))
            elif f not in opened and q < .6: opened[f] = disk[f]; op(s, f, disk[f]); log.append(("open", f))
            else: disk[f] = text(f, R); (d / f).write_text(disk[f]); s.note("workspace/didChangeWatchedFiles", {"changes": [{"uri": U(f), "type": 2}]}); log.append(("disk", f, "open" if f in opened else ""))
        got = s.settle(1)
        def fresh():
            g = Srv(d); [op(g, f, opened[f]) for f in F if f in opened]; w = g.settle(1); g.end(); return w
        want = fresh()
        if got != want: got = s.settle(3); want = fresh()
        if got != want:
            sh = lambda r: {k.split(f"/{seed}/")[-1]: [(e[0], e[1].splitlines()[0][:60]) for e in v] for k, v in r.items()}; a, b = sh(got), sh(want)
            out.append((seed, n, "last steps", log[-6:], "open", sorted(opened), "DIFF", {k: ("server", a.get(k), "fresh", b.get(k)) for k in sorted({*a, *b}) if a.get(k) != b.get(k)}, {k: opened.get(k, disk[k]) for k in a if a.get(k) != b.get(k)}))
    s.end(); return out, STEPS
if __name__ == "__main__":
    with ThreadPoolExecutor(5) as ex: R_ = list(ex.map(session, range(N)))
    bad = [b for x, _ in R_ for b in x]; op_ = [b for b in bad if b[0] == "setup" or any(k in b[5] for k in b[7])]; print("wrong in an open file", len(op_), "| only in files not open", len(bad) - len(op_)); print(X.split("overrust-")[-1], "steps", sum(n for _, n in R_), "differ", len(bad)); [print(str(b)[:1100]) for b in op_[:4]]
    from collections import Counter
    kind = lambda s, f: "missing" if not s else "extra" if not f else "other list"
    print(Counter(kind(v[1], v[3]) + " in a file not open" for b in bad for v in b[7].values()))
    [print(str(b)[:900]) for b in [b for b in bad if any(kind(v[1], v[3]) != "missing" for v in b[7].values())][:3]]
    for b in bad:
        for f, v in b[7].items():
            if v[1] and not v[3]: print("extra", b[0], b[1], f, v[1], "| the file on disk has it:", all(any(w in b[8][f] for w in ([e[1].split("`")[1]] if e[0] == "E0410" else ["true"] if e[0] == "E0313" else ["broken"])) for e in v[1]))
