"""Programs with repeated statements, where one copy fails: does `test --goal size` name the same lines as --no-opt? lines.py EXE N SEED [--show]"""
import json,random,re,subprocess,sys,tempfile
from concurrent.futures import ThreadPoolExecutor as P
from pathlib import Path
E,N,SEED=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]); show="--show" in sys.argv; OLD=next((x[6:] for x in sys.argv if x.startswith("--old=")),None)
ACT=["g = g + {n};","h = h * 2 + {n};","l = l + g + {n};","small_message(all_players(), format!(\"s{n} {{}}\", g));","big_message(all_players(), format!(\"b{n} {{}}\", h));","small_message(all_players(), \"plain{n}\");","set_objective_description(all_players(), format!(\"o{n} {{}}\", l));"]
def lines(R,k): return [R.choice(ACT).format(n=R.randint(1,3)) for _ in range(k)]
def prog(n):
    return deep(n) if "--deep" in sys.argv else flat(n)
def deep(n):
    """Shared runs inside shared runs: helpers called by helpers, loops, started subroutines, player rules, a wait in between."""
    R=random.Random(SEED*200003+n); a,b,c=lines(R,R.randint(3,5)),lines(R,R.randint(3,5)),lines(R,R.randint(2,4))
    I=lambda x,k=1:["    "*k+y for y in x]; spin=["while bad == me {","    l = l + 1;","    h = h + 1;","    g = l + h;","}"] if R.random()<.3 else []
    src=["global g: Number = 0;","global h: Number = 0;","global l: Number = 0;","global go: Number = 0;","global me: Number = 0;","global bad: Number = -1;","global i: Number = 0;","player pv: Number = 0;",""]
    src+=["fn low() {"]+I(a)+["}","","fn mid() {"]+I(c)+["    low();"]+I(b)+["}","","fn other() {"]+I(b)+["    low();","}",""]
    src+=["#[subroutine]","fn sub1() {"]+I(R.choice([a+b,b,c+a]))+(["    wait(0.1);"]+I(a) if R.random()<.5 else [])+["}","","#[subroutine]","fn sub2() {"]+I(b+a)+["    mid();","}",""]
    parts=[["low();"],["mid();"],["other();"],["sub1();"],["sub2();"],a+b,c+a+b,b+a+spin,["start_rule(sub1, StartRuleBehavior::RestartRule);"],["start_rule(sub2, StartRuleBehavior::DoNothing);"],["for i in 0..2 {"]+I(a+b)+["}"],["if g > 2 {"]+I(a+b)+["} else {"]+I(c+a+b)+["}"],["for i in 0..2 {","    mid();","}"]]
    rules=R.randint(3,5)
    for k in range(1,rules+1):
        pl=R.random()<.35
        src+=[f"rule \"r{k}\" "+("on each_player " if pl else "")+f"when go == {k} {{",f"    me = {k};"]
        for _ in range(R.randint(2,4)): src+=[f"    l = l + {R.randint(10,99)};"]+I(R.choice(parts))+(["    wait(0.05);"] if R.random()<.2 else [])
        src+=["}",""]
    for t in range(2):
        src+=["#[test(players: 1)]",f"fn t{t}() {{","    wait(0.1);"]
        if spin and R.random()<.6: src+=[f"    bad = {R.randint(1,rules)};"]
        for k in R.sample(range(1,rules+1),R.randint(1,3)): src+=[f"    go = {k};",f"    wait({R.choice(['0.2','0.032','0.1'])});"]
        src+=[R.choice(["    assert(g < -5, \"end\");","    assert_eq(h, -3);","    wait(20);"]),"}",""]
    return "\n".join(src)
def flat(n):
    """Rules with equal runs of statements; the test starts them in some order, then fails. A third of the programs stop in an endless loop of one copy."""
    R=random.Random(SEED*100003+n); inner=lines(R,R.randint(3,6)); outer=lines(R,R.randint(2,4)); loop=R.random()<.34
    spin=["while bad == me {","    l = l + 1;","    h = h + 1;","    g = l + h;","}"] if loop else []
    chunks=[inner+spin,outer+inner+spin,inner+spin+outer]; rules=R.randint(3,5)
    src=["global g: Number = 0;","global h: Number = 0;","global l: Number = 0;","global go: Number = 0;","global me: Number = 0;","global bad: Number = -1;",""]
    if R.random()<.4: src+=["fn help() {"]+["    "+x for x in inner]+["}",""]; chunks.append(lines(R,2)+["help();"])
    for c in range(1,rules+1):
        src+=[f"rule \"r{c}\" when go == {c} {{",f"    me = {c};"]
        for _ in range(R.randint(1,2)):
            src+=[f"    l = l + {R.randint(10,99)};"]+["    "+x for x in R.choice(chunks)]
            if R.random()<.3: src+=["    if g > 3 {"]+["        "+x for x in inner]+["    }"]
            if R.random()<.25: src+=["    wait(0.05);"]
        src+=["}",""]
    for t in range(2):
        src+=["#[test]",f"fn t{t}() {{","    wait(0.1);"]
        if loop and R.random()<.7: src+=[f"    bad = {R.randint(1,rules)};"]
        for c in R.sample(range(1,rules+1),R.randint(1,min(3,rules))): src+=[f"    go = {c};","    wait(0.2);"]
        src+=["    assert(g < -5, \"end\");" if R.random()<.85 else "    assert(g > -5);","}",""]
    return "\n".join(src)
def run(p,*o):
    q=subprocess.run([E,"test",p.name,*o],cwd=p.parent,capture_output=True,text=True,encoding="utf-8",errors="replace",timeout=120)
    return q.returncode,re.sub(r"\d+(\.\d+)? ?ms|in \d+\.\d+ ?s","T",q.stdout+q.stderr)
def places(s,src):
    """Lines named in the report; a stop in an endless loop counts as the loop's first line, as the statement that meets the limit depends on the optimisation."""
    L=src.split("\n"); out=[]
    for m in re.finditer(r"main\.ovr:(\d+)(: the server would crash)?",s.split("warning[")[0]):
        k=int(m[1])
        if m[2]:
            while k>1 and not L[k-1].strip().startswith("while"): k-=1
            k=("loop",k)
        out.append(k)
    return out
def job(n):
    with tempfile.TemporaryDirectory() as d:
        p=Path(d)/"main.ovr"; p.write_text(prog(n),encoding="utf-8",newline="\n")
        r={k:run(p,*o) for k,o in {"ref":["--no-opt"],"def":[],"size":["--goal","size"],"speed":["--goal","speed"],"json":["--goal","size","--message-format","json"]}.items()}
        if OLD:
            m=lambda q:(q[0],re.sub(r"  \[main[^\]]*\]|main\.ovr:\d+( via main\.ovr:\d+)*:? ?","",q[1]))
            global E
            o=subprocess.run([OLD,"test","main.ovr","--goal","size"],cwd=d,capture_output=True,text=True,encoding="utf-8",errors="replace"); o=(o.returncode,re.sub(r"\d+(\.\d+)? ?ms|in \d+\.\d+ ?s","T",o.stdout+o.stderr))
            r["verdict"]=m(o)==m(r["size"])
        r["shared"]=b"_outline" in subprocess.run([E,"compile","main.ovr","-q","--goal","size"],cwd=d,capture_output=True).stdout
        return n,r
c={}; bad=[]
with P(6) as ex:
    for n,r in ex.map(job,range(N)):
        a=r["ref"]; k="error" if a[0] not in(0,1) or "error[" in a[1] else "fails" if a[0] else "passes"; c[k]=c.get(k,0)+1; c["verdict same as old"]=c.get("verdict same as old",0)+r.get("verdict",0); c["shared"]=c.get("shared",0)+r["shared"]
        if show and n<2: print(prog(n)); print(a[1]); print(r["size"][1]); print(r["json"][1][:900])
        if k=="error": print(a[1][:400]) if c[k]==1 else 0; continue
        for g in("def","size","speed"):
            if r[g][0]!=a[0]: c[g+" exit differs"]=c.get(g+" exit differs",0)+1
            elif places(r[g][1],prog(n))!=places(a[1],prog(n)): c[g+" lines differ"]=c.get(g+" lines differ",0)+1; bad.append((n,g))
            elif re.sub(r'main\.ovr:\d+','L',r[g][1].split('warning[')[0])!=re.sub(r'main\.ovr:\d+','L',a[1].split('warning[')[0]): c[g+" text differs"]=c.get(g+" text differs",0)+1
print(json.dumps({"programs":N,**c})); print("first:",bad[:12])
