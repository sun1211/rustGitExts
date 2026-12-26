#!/usr/bin/env python3
"""Measurement aid (not product code): samples the running gitext process from /proc while a command runs.

Usage: sample_proc.py OUT.csv -- command [args...]
One row per 0.5 s for each process named gitext or gitext-e2e. cpu_percent is of ONE core. Memory in MB.
"""
import os, subprocess, sys, time

TICK = os.sysconf("SC_CLK_TCK")
PERIOD = 0.5


def read(path):
    with open(path) as f:
        return f.read()


def field(text, name):
    for line in text.splitlines():
        if line.startswith(name):
            return int(line.split()[1])
    return 0


def apps():
    for pid in filter(str.isdigit, os.listdir("/proc")):
        try:
            if read(f"/proc/{pid}/comm").strip() in ("gitext", "gitext-e2e"):
                yield int(pid)
        except OSError:
            pass


def sample(pid):
    stat = read(f"/proc/{pid}/stat").rsplit(")", 1)[1].split()
    cpu_s = (int(stat[11]) + int(stat[12])) / TICK
    roll = read(f"/proc/{pid}/smaps_rollup")
    status = read(f"/proc/{pid}/status")
    return cpu_s, (field(roll, "Rss:"), field(roll, "Pss:"),
                   field(roll, "Private_Dirty:") + field(roll, "Swap:"), field(status, "Threads:"))


def main():
    out, command = sys.argv[1], sys.argv[sys.argv.index("--") + 1:]
    child = subprocess.Popen(command)
    before, start = {}, time.monotonic()
    with open(out, "w") as f:
        f.write("t_s,pid,cpu_percent,rss_mb,pss_mb,private_dirty_mb,threads\n")
        while child.poll() is None:
            for pid in apps():
                try:
                    cpu, (rss, pss, dirty, threads) = sample(pid)
                except (OSError, IndexError):
                    continue
                now = time.monotonic()
                if pid in before:
                    old_cpu, old_now = before[pid]
                    f.write(f"{now - start:.1f},{pid},{100 * (cpu - old_cpu) / (now - old_now):.1f},"
                            f"{rss / 1024:.1f},{pss / 1024:.1f},{dirty / 1024:.1f},{threads}\n")
                before[pid] = (cpu, now)
            time.sleep(PERIOD)
    sys.exit(child.returncode)


if __name__ == "__main__":
    main()
