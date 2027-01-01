"""Per failed test: right lines, the old report unchanged (the second build was not used), no line given, or another wrong line. classify.py OLD NEW N SEED [--deep]"""
import sys
O,N0,CNT,SEED0=sys.argv[1:5]; rest=sys.argv[5:]
s=open("lines.py",encoding="utf-8").read().split("c={}; bad=[]")[0]; sys.argv=["x",N0,"0",SEED0]+rest; exec(compile(s,"l","exec"))
def split(t): return {m[1]:m[2] for m in re.finditer(r"test (\w+) \.\.\. FAILED\n((?:    .*\n)*)",t)}
def one(n):
    with tempfile.TemporaryDirectory() as d:
        p=Path(d)/"main.ovr"; src=prog(n); p.write_text(src,encoding="utf-8",newline="\n"); f=lambda e,*o: split(subprocess.run([e,"test","main.ovr",*o],cwd=d,capture_output=True,text=True,encoding="utf-8",errors="replace").stdout)
        a,b,c=f(N0,"--no-opt"),f(O,"--goal","size"),f(N0,"--goal","size"); out=[]
        for t in a:
            A,B,C=a[t],b.get(t,""),c.get(t,"")
            x,z=places(A,src),places(C,src)
            rows=[(re.sub(r"  \[main.*","",u),u) for u in C.splitlines()]; lost=sum(1 for u in C.splitlines() if re.match(r"\s+\d+\.\d+ s",u) and "[main.ovr" not in u)
            inn=lambda t:[places(u,src)[:1] for u in t.splitlines() if "main.ovr" in u]
            k="right" if x==z else "right place, caller left out" if inn(A)==inn(C) else "old report unchanged" if B==C else "a line missing" if lost else "another wrong line"
            out.append((k,n,t))
            if k=="right" and B!=C: out.append(("of those, wrong before",n,t))
        return out
c={}; ex={}
with P(6) as e:
    for r in e.map(one,range(int(CNT))):
        for k,n,t in r:
            if "of those" not in k and "fn " in prog(n).split("rule ")[0]: c["in programs with a fn"]=c.get("in programs with a fn",0)+1
            c[k]=c.get(k,0)+1; ex.setdefault(k,[]).append((n,t))
print(json.dumps(c)); [print(k,v[:8]) for k,v in ex.items() if "right" not in k and "of those" not in k]
