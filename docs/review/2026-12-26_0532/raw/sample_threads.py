# Per thread name: processor seconds used while the scroll scenario runs.
import os, subprocess, sys, time, collections
TICK = os.sysconf("SC_CLK_TCK")
child = subprocess.Popen(sys.argv[1:], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
seen = {}
while child.poll() is None:
    for pid in filter(str.isdigit, os.listdir("/proc")):
        try:
            if open(f"/proc/{pid}/comm").read().strip() not in ("gitext", "gitext-e2e"):
                continue
            for tid in os.listdir(f"/proc/{pid}/task"):
                s = open(f"/proc/{pid}/task/{tid}/stat").read()
                name, rest = s[s.index("(") + 1:s.rindex(")")], s.rsplit(")", 1)[1].split()
                seen[(tid, name)] = (int(rest[11]) + int(rest[12])) / TICK
        except OSError:
            pass
    time.sleep(0.2)
total = collections.Counter()
for (tid, name), v in seen.items():
    total[name] += v
for name, v in total.most_common(10):
    print(f"{name:20s} {v:7.1f} s")
print(f"{'all':20s} {sum(total.values()):7.1f} s")
