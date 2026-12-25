# Names the callers of each large block of a trace. Usage: owners.py <program> <trace>
import sys,subprocess,collections
prog,trace=sys.argv[1:3]
rows=[]; addrs=set(); slide=None
for l in open(trace):
    b,sl,fr,th=l.rstrip("\n").split(" ",3); slide=sl; fr=fr.split(","); rows.append((int(b),fr,th)); addrs.update(fr)
addrs=sorted(addrs); names={}
for i in range(0,len(addrs),500):
    part=addrs[i:i+500]
    out=subprocess.run(["atos","-o",prog,"-s",slide,"-fullPath"]+part,capture_output=True,text=True).stdout.splitlines()
    assert len(out)==len(part),(len(out),len(part)); names.update(zip(part,out))
def short(n):
    f=n.split(" (in ")[0]; at=n.rsplit("(",1)[-1].rstrip(")") if "(in " in n else ""
    return f[:110]+(" @"+"/".join(at.split("/")[-3:]) if ":" in at else "")
skip=("alloc_trace","__rust","__rustc","alloc::alloc","alloc::raw_vec","RawVec","<alloc::vec","alloc::vec","finish_grow","hashbrown::raw","core::ptr","core::ops")
g=collections.OrderedDict()
for b,fr,th in rows:
    own=[short(names[a]) for a in fr if not any(s in names[a].split(" (in ")[0] for s in skip)][:6]
    k=(tuple(own),th); g.setdefault(k,[]).append(b)
for (own,th),bs in sorted(g.items(),key=lambda x:-max(x[1])):
    print(f"\n{len(bs)} x, largest {max(bs)/2**20:.1f} MiB, sum {sum(bs)/2**20:.1f} MiB, thread {th}")
    for o in own: print("   ",o)
