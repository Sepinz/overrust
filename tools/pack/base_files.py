"""Project files under failure: are overrust.toml and overrust.lock whole, and does the message tell the truth? Local git repositories only. files.py EXE..."""
import ctypes,os,re,shutil,stat,subprocess,sys,tempfile,threading,time
from pathlib import Path
WIN=os.name=="nt"; GIT=shutil.which("git")
if WIN: K=ctypes.WinDLL("kernel32",use_last_error=True); K.CreateFileW.restype=ctypes.c_void_p
class Hold:
    """Keeps a file open; others may do only what `share` allows (0 nothing, 1 read)."""
    """Only Windows lets a program forbid others; elsewhere this does nothing."""
    def __init__(s,p,share):
        s.ok=False
        if not WIN: return
        s.h=K.CreateFileW(str(p),0x80000000,share,None,3,0x80,None); s.ok=s.h not in (None,ctypes.c_void_p(-1).value)
    def close(s):
        if s.ok: K.CloseHandle(ctypes.c_void_p(s.h))
def git(d,*a): subprocess.run([GIT,"-c","user.name=t","-c","user.email=t@t","-c","core.autocrlf=false",*a],cwd=d,check=True,capture_output=True)
def rm(d):
    def f(fn,p,e): os.chmod(p,stat.S_IWRITE); fn(p)
    shutil.rmtree(d,onerror=f)
def lib(r,n,v,body):
    d=r/n; new=not d.exists(); d.mkdir(exist_ok=True)
    (d/"overrust.toml").write_text(f'[package]\nname = "{n}"\nversion = "{v}"\nentry = "lib.ovr"\n',newline="\n"); (d/"lib.ovr").write_text(body,newline="\n")
    if new: git(d,"init","-q")
    git(d,"add","."); git(d,"commit","-qm","v"+v); git(d,"tag","-f","v"+v)
def main(x):
    r=Path(tempfile.mkdtemp(prefix="ovrfiles")).resolve(); out=[]
    env={**os.environ,"OVERRUST_HOME":str(r/"home"),"OVERRUST_TEST_FILE_URLS":"1"}
    def run(*a): q=subprocess.run([x,*a],cwd=r/"p",env=env,capture_output=True,text=True,encoding="utf-8",errors="replace"); return q.returncode," ".join((q.stdout+q.stderr).split())
    lib(r,"kit","1.0.0","pub fn item() -> Number { 1 }\n"); lib(r,"two","1.0.0","pub fn item() -> Number { 2 }\n")
    u=lambda n:(r/n).as_uri()
    T,L=r/"p"/"overrust.toml",r/"p"/"overrust.lock"
    def fresh(dep=True):
        if (r/"p").exists(): rm(r/"p")
        subprocess.run([x,"new","p"],cwd=r,env=env,check=True,capture_output=True)
        if dep: c,o=run("add",u("kit")); assert c==0,o
        T.write_bytes(b"# mine, kept\r\n"+T.read_bytes().replace(b"\r\n",b"\n").replace(b"\n",b"\r\n"))
        return T.read_bytes(),(L.read_bytes() if L.exists() else None)
    def show(n,c,o,b):
        t,l=T.read_bytes(),(L.read_bytes() if L.is_file() else "none" if not L.exists() else "folder")
        left=[p.name for p in (r/"p").iterdir() if "new-" in p.name or p.name.endswith((".tmp",".bak"))]
        print(f"  {n}: exit {c}; toml {'same' if t==b[0] else 'CHANGED'}; lock {'same' if l==b[1] else l if isinstance(l,str) else 'CHANGED'}{'; LEFT '+str(left) if left else ''}\n      {o.replace(str(r),'R').replace(str(r).replace(chr(92),'/'),'R')[-260:]}")
    b=fresh(); show("add a repository that is not there",*run("add",u("nope"),"--version","1.0"),b)
    b=fresh(); show("add with --locked",*run("add",u("two"),"--locked"),b)
    b=fresh(); show("add, good",*run("add",u("two")),b); print("      comment and CRLF kept:",T.read_bytes().startswith(b"# mine, kept\r\n") and T.read_bytes().count(b"\n")==T.read_bytes().count(b"\r\n"))
    b=fresh(); os.chmod(T,stat.S_IREAD); show("add, toml read-only",*run("add",u("two")),b); os.chmod(T,stat.S_IWRITE)
    for k in ("add","remove","update"):
        b=fresh(); h=Hold(L,1); show(f"{k}, lock held against writing",*run(k,*{"add":[u("two")],"remove":["kit"],"update":[]}[k]),b); h.close()
    b=fresh(); h=Hold(T,1); show("add, toml held against writing",*run("add",u("two")),b); h.close()
    # Held right after the first change: the old text cannot be put back.
    b=fresh(); got=[]; stop=threading.Event()
    def grab():
        end=time.time()+20
        while time.time()<end and not stop.is_set():
            try:
                if T.read_bytes()!=b[0]:
                    h=Hold(T,1)
                    if h.ok: got.append(h); return
            except OSError: pass
    w=threading.Thread(target=grab,daemon=True); w.start(); c,o=run("add",u("nope"),"--version","1.0"); stop.set(); w.join(); [h.close() for h in got]; show(f"add fails and toml cannot be put back (held: {bool(got)})",c,o,b)
    # The tag moves upstream; the lock pins the old commit.
    def moved(how):
        for a in (["fetch"],["fetch","--locked"],["add",u("two")],["check"]):
            b=fresh(); lib(r,"kit","1.0.0",f"pub fn item() -> Number {{ {time.time_ns()} }}\n"); rm(r/"home") if a[0]=="fetch" and how is lock_readable and False else None
            good=L.read_bytes(); h=how(); now=(T.read_bytes(),good if h else L.read_bytes() if L.is_file() else "folder")
            c,o=run(*a)
            if h: h.close()
            pin=lambda t:sorted(set(re.findall(rb'[0-9a-f]{40}',t)))[:9]
            if L.is_file() and any(p not in L.read_bytes() for p in pin(good)): print('  !! the next line: the commit the lock recorded was replaced')
            show(how.__name__+", "+" ".join(a)[:14],c,o,now)
    def lock_readable(): return None
    def lock_not_utf8(): L.write_bytes(L.read_bytes()+b"# \xff\xfe\n")
    def lock_unparsable(): L.write_bytes(b"not a lock\n")
    def lock_is_folder(): L.unlink(); L.mkdir()
    def lock_held_against_reading(): return Hold(L,0)
    for how in (lock_readable,lock_not_utf8,lock_unparsable,lock_is_folder,lock_held_against_reading): moved(how)
    b=fresh(); L.write_bytes(b"\xff\n"); b=(T.read_bytes(),L.read_bytes()); show("remove the last one, lock not UTF-8",*run("remove","kit"),b)
    b=fresh(); L.unlink(); L.mkdir(); show("remove the last one, lock is a folder",*run("remove","kit"),b)
    rm(r)
for x in sys.argv[1:]: print("##",Path(x).name); main(x)
