# Timeline of the main thread from a Time Profiler export. Usage: tp.py <xml> [end_ms]
import sys,re,collections,xml.etree.ElementTree as E
root=E.parse(sys.argv[1]).getroot(); ids={}
for e in root.iter():
    if "id" in e.attrib: ids[e.attrib["id"]]=e
def d(e): return ids[e.attrib["ref"]] if e is not None and "ref" in e.attrib else e
rows=[]
for r in root.iter("row"):
    t=int(d(r.find("sample-time")).text)/1e6; th=d(r.find("thread")).attrib.get("fmt",""); w=int(d(r.find("weight")).text)/1e6
    b=next((d(c) for c in r if c.tag in ("tagged-backtrace","backtrace")),None)
    if b is None: fr=[]
    else:
        bt=b if b.find("backtrace") is None else d(b.find("backtrace")); fr=[d(f).attrib.get("name","?") for f in bt.findall("frame")] if bt is not None else []
    rows.append((t,th,w,fr))
rows.sort(key=lambda r:r[0]); main=[r for r in rows if "Main Thread" in r[1] or "main" in r[1].lower()]
t0=main[0][0]; end=float(sys.argv[2]) if len(sys.argv)>2 else 400
m=[(t-t0,w,f) for t,_,w,f in main if t-t0<=end]
print("main samples",len(m),"running ms",round(sum(w for _,w,_ in m)),"threads",{re.sub(r'\(.*','',r[1])[:30]:0 for r in rows if r[0]-t0<=end}.keys())
def short(f): return re.sub(r"<[^<>]*>","",re.sub(r"::h[0-9a-f]{16}$","",f))[:100]
# 1. inclusive time by function
inc=collections.Counter(); 
for _,w,f in m:
    for n in set(map(short,f)): inc[n]+=w
print("\n-- inclusive (ms)"); [print(f"{v:7.0f} {k}") for k,v in inc.most_common(70)]
# 2. ten-ms steps: running time and the deepest known frame of ours
print("\n-- timeline, 10 ms steps: running ms | most common app or toolkit frame")
for s in range(0,int(end),10):
    x=[(w,f) for t,w,f in m if s<=t<s+10]; c=collections.Counter()
    for w,f in x:
        n=next((short(a) for a in f if re.search(r"gitext|gx_|eframe|egui|winit|glutin",a)),short(f[0]) if f else "?"); c[n]+=w
    print(f"{s:4d} {sum(w for w,_ in x):4.0f} |",c.most_common(2))
