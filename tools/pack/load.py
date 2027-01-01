"""Eight `check` runs read a project while `add` and `remove` change it, 25 rounds: does any reader or writer fail, and are the files whole after? many.py EXE"""
import sys
from concurrent.futures import ThreadPoolExecutor as P
s=open("base_files.py",encoding="utf-8").read(); i=s.index('    b=fresh(); show("add a repository')
s=s[:i]+'''    fresh(); stop=threading.Event(); bad=[]; n=[0]
    def reader():
        while not stop.is_set():
            c,o=run("check"); n[0]+=1
            if c: bad.append(o[-200:])
    ts=[threading.Thread(target=reader) for _ in range(8)]; [t.start() for t in ts]; w=[]
    for _ in range(10):
        for a in (["add",u("two")],["remove","two"]):
            c,o=run(*a)
            if c: w.append(o[-200:])
    stop.set(); [t.join() for t in ts]
    print("reads",n[0],"failed",len(bad),"| writes 20 failed",len(w)); [print("   ",x.replace(str(r),"R")) for x in sorted(set(bad+w))[:6]]
    print("left:",sorted(p.name for p in (r/"p").iterdir()),"locked check:",run("check","--locked")); rm(r)
for x in sys.argv[1:]: print("##",x[-34:]); main(x)
'''
exec(compile(s,"many","exec"))
