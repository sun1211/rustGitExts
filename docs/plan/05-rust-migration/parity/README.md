# Parity reference: the Electron app (v1.2.0, `main` @ 89f2a32)

`electron/` holds 85 full-window screenshots (1280x800, classic layout, Linux/Xvfb, light theme) and one
`*.layout.json` per screenshot (every `data-testid`/dialog/popup element: rect, font, colour, background) taken from
the real built Electron app. `index.json` lists them with a note. Use them as the side-by-side reference for P5..P8
(UI parity is judged against these, not against memory).

Covered: Dashboard (empty) and its Start/Tools/Help menus; browse window (no selection, commit selected, worktree row);
lower-pane tabs (Commit, Diff, File tree); commit-row context menu; toolbar buttons (branch, branch filter, pull,
push, commit, settings, refresh); find bar; every enabled entry of the Start, Dashboard, Repository, Commands,
Navigate, View, Tools and Help menus (dialog or result it opens).

Not covered (be honest in reviews): macOS native layout and macOS visuals (no macOS here); dark theme; entries the
crawler skipped on purpose because they are destructive or leave the app (Exit, Clean, Delete, Reset, Bash, Terminal,
Undo, Abort, Skip, Update, Check, Gc, Verify); submenus; Settings pages one by one; dialogs reached only from the
context menu or from conflict/rebase states; other window sizes.

Taken from a demo repository (branches, tags, one annotated tag, a stash, a remote, a merge, working-tree changes).
Dates show "a year ago" because the demo commits are from 2025-03-01.

## Reproduce

```bash
git worktree add /tmp/main-wt origin/main && cd /tmp/main-wt
pnpm install --frozen-lockfile && pnpm --filter @gitext/desktop... build
cp <this folder>/tools/capture-electron.mjs apps/desktop/capture.mjs && cd apps/desktop
xvfb-run -a -s "-screen 0 1400x900x24" node capture.mjs <out-dir> classic
```

`pnpm install` runs the `prepare` script, which sets `core.hooksPath` in the shared git config; unset it afterwards
in the repository you work in.
