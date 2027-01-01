"""Every caller a size report names is a true one. The reference is the same program with #[subroutine] blanked out (so --no-opt writes every function in place and names the whole chain); start_rule(f, ..) is a plain call in both. chains.py NEW N SEED"""
import sys
N0,CNT,SEED0=sys.argv[1:4]
s=open("lines.py",encoding="utf-8").read().split("c={}; bad=[]")[0]; sys.argv=["x",N0,"0",SEED0,"--deep"]; exec(compile(s,"l","exec"))
def sub(a,b):
    i=iter(b); return all(x in i for x in a)
def one(n):
    src=re.sub(r"start_rule\((\w+), [^)]*\);",r"\1();",prog(n)); ref=src.replace("#[subroutine]","")
    def f(text,*o):
        with tempfile.TemporaryDirectory() as d:
            (Path(d)/"main.ovr").write_text(text,encoding="utf-8",newline="\n"); return subprocess.run([N0,"test","main.ovr",*o],cwd=d,capture_output=True,text=True,encoding="utf-8",errors="replace").stdout.splitlines()
    ch=lambda u:re.findall(r"main\.ovr:(\d+)",u); tx=lambda u:re.sub(r"\[main[^\]]*\]","",u)
    a,c,m=f(ref,"--no-opt"),f(src,"--goal","size"),f(src,"--no-opt"); r=[]
    if [tx(x) for x in a if "[main" in x]!=[tx(x) for x in c if "[main" in x]: return [("runs differ, not compared",n)]
    for x,y,z in zip([u for u in a if "[main" in u],[u for u in c if "[main" in u],[u for u in m if "[main" in u]):
        X,Y,Z=ch(x),ch(y),ch(z)
        r.append(("whole chain" if X==Y else "part of the chain, same place" if Y and X[0]==Y[0] and sub(Y,X) else "no line" if not Y else "WRONG",n))
        if len(Y)>len(Z): r.append(("more than --no-opt",n))
        if len(Y)<len(Z): r.append(("less than --no-opt",n))
    return r
c={}; ex={}
with P(6) as e:
    for r in e.map(one,range(int(CNT))):
        for k,n in r: c[k]=c.get(k,0)+1; ex.setdefault(k,set()).add(n)
print(json.dumps(c)); [print(k,sorted(ex[k])[:8]) for k in ("WRONG","no line","runs differ, not compared") if k in ex]
