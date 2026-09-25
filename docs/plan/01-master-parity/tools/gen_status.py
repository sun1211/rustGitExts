#!/usr/bin/env python3
"""Regenerates STATUS.md from the task cards in phase-*.md of one plan folder.

Keeps Status/Owner/PR/Notes of rows that already exist, so it is safe to run after adding or editing cards.
Usage:
  python3 docs/plan/01-master-parity/tools/gen_status.py                       # the master plan (default)
  python3 docs/plan/01-master-parity/tools/gen_status.py docs/plan/02-mac-native  # another plan folder
Card ids look like P1-05 (master plan) or M1-05 (mac-native plan): one letter, phase digit, number.
"""
import sys
import glob
import os
import re

# Default: the folder that contains tools/ (the master plan); an argument selects another plan folder
PLAN_DIR = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STATUS = os.path.join(PLAN_DIR, "STATUS.md")
CARD = re.compile(r"^### ([A-Z]\d-\d+[a-z]?) · (.+?)\n(.*?)(?=^### |\Z)", re.M | re.S)


def field(body: str, label: str) -> str:
    # Card metadata lines look like "- **Lane:** CORE-G · **Size:** M · ..."
    m = re.search(r"\*\*" + label + r":\*\*\s*([^·\n]+)", body)
    return re.sub(r"\s*\(.*?\)", "", m.group(1)).strip() if m else ""


def existing_state() -> dict:
    # Preserve the mutable columns (Status, Owner, PR, Notes) keyed by task ID
    state = {}
    if os.path.exists(STATUS):
        for line in open(STATUS, encoding="utf-8"):
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            if len(cells) == 10 and re.fullmatch(r"[A-Z]\d-\d+[a-z]?", cells[0]):
                state[cells[0]] = cells[6:10]
    return state


def main() -> None:
    state = existing_state()
    sections, counts = [], {}
    for path in sorted(glob.glob(os.path.join(PLAN_DIR, "phase-*.md"))):
        rows = []
        for tid, title, body in CARD.findall(open(path, encoding="utf-8").read()):
            status, owner, pr, notes = state.get(tid, ["todo", "", "", ""])
            rows.append(
                f"| {tid} | {title.replace('|', '/')} | {field(body, 'Lane')} | {field(body, 'Size')} "
                f"| {field(body, 'Agent fit')} | {field(body, 'Depends on') or '—'} | {status} | {owner} | {pr} | {notes} |"
            )
            counts[tid[1]] = counts.get(tid[1], 0) + 1
        sections.append((os.path.basename(path)[:-3], rows))

    out = [
        "# Status board",
        "",
        "One row per task card. Change **only your row** (AGENT_PROTOCOL §6). "
        "Status values: `todo`, `in-progress`, `blocked`, `in-review`, `done`, `dropped`.",
        "",
        "Regenerate after adding/editing cards: `python3 docs/plan/01-master-parity/tools/gen_status.py [plan-folder]` (keeps Status/Owner/PR/Notes).",
        "",
        "| Phase | Tasks |",
        "|---|---|",
    ]
    out += [f"| {p} | {c} |" for p, c in sorted(counts.items())]
    out += [f"| **Total** | **{sum(counts.values())}** |"]
    for name, rows in sections:
        out += ["", f"## {name}", "", "| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |",
                "|---|---|---|---|---|---|---|---|---|---|", *rows]
    open(STATUS, "w", encoding="utf-8").write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
