"""`add` and at once `remove` while six `check` runs start at random moments; when all are done, is the lock the one the manifest needs? race.py SECONDS SEED EXE"""
import sys,random
SECS,SEED=int(sys.argv[1]),int(sys.argv[2])
s=open("base_files.py",encoding="utf-8").read(); i=s.index('    b=fresh(); show("add a repository')
s=s[:i]+'''    fresh(); run("add",u("two")); run("remove","two"); R=random.Random(SEED); n=stale=fail=wr=0; end=time.time()+SECS
    while time.time()<end:
        res=[]
        def one(d,*c): time.sleep(d); res.append((c[0],*run(*c)))
        ts=[threading.Thread(target=one,args=(R.random()*.35,"check")) for _ in range(6)]+[threading.Thread(target=lambda:(one(.03,"add",u("two")),one(0,"remove","two")))]
        [t.start() for t in ts]; [t.join() for t in ts]; n+=1
        wr+=sum(1 for q in res if q[1] and q[0]!="check"); fail+=sum(1 for q in res if q[1] and q[0]=="check")
        for q in res:
            if q[1]: print("   ",q[0],q[2].replace(str(r),"R")[-200:])
        if run("check","--locked")[0]: stale+=1; run("check")
    print(f"rounds {n} stale lock {stale} checks failed {fail} changes failed {wr}"); rm(r)
main(sys.argv[3])
'''
s=s.split("for x in sys.argv[1:]: print")[0]
exec(compile(s,"race","exec"))
