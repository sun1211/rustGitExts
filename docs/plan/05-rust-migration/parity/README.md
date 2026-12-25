# Parity reference: the Electron app (v1.2.0, `main` @ 89f2a32)

Memory, CPU, start-up time and size are not compared here: see `../resource/PLAN.md` and `../resource/STATUS.md`.

Two sets of full-window screenshots (1280x800, Linux/Xvfb, light theme, demo repository with branches, tags, a stash,
a remote, a merge and working-tree changes), each with one `*.layout.json` per image (every `data-testid`, dialog and
popup: rect, font, colour, background) and an `index.json`.

| Folder | Skin | What it is |
|---|---|---|
| `electron-native/` | **native (the new layout, macOS look)**: in-window toolbar, left panel with sections, pill tabs | the target look for P8; 42 states |
| `electron-classic/` | classic (menu strip + toolbar, the Windows/Linux look) | the old layout; 85 states |

Native set covers: Dashboard, browse (no selection, commit selected, worktree row), lower-pane tabs, toolbar buttons,
find bar, and every enabled item of the native application menu (`native-menu-items.json` lists all leaves with ids
and enabled state; each enabled non-destructive item was run and screenshotted). Classic set covers the same plus
every Start/Dashboard/Repository/Commands/Navigate/View/Tools/Help entry.

### Captured on macOS (2026-12-24, P8-01)

`electron-native/mac-<light|dark>-<menu entry>.png` + `.layout.json`: 28 states in each theme, 1280 x 773, from the app at `89f2a32`
on macOS arm64 with its own native skin (nothing spoofed). Made with `tools/capture-electron-mac-dialogs.mjs`, Node 22 (under Node 24
Electron 33's installer stops half way without an error), `--use-mock-keychain`, a `HOME` of its own.

- The left panel is see-through on macOS and the system draws what is behind it: in these pictures it is washed out or black. **Do
  not compare the left panel** with them.
- Avatars were downloaded by the old app; the Rust app shows initials (owner's decision).
- The Command log, Settings, About, Changelog, Clone and New repository are only in the first set.

## Honest limits


- The native skin only exists on macOS. These shots were made on Linux by letting only the app's own code see
  `process.platform === "darwin"` (`tools/spoof-mac.mjs`; Electron internals keep the real platform). Layout and
  components are the app's real native skin; **OS-drawn parts are not in the images**: the menu bar, real traffic
  lights/title bar, native context menus and sheets, system colours and the system font (SF). A real macOS capture
  is still needed for P8 sign-off.
- Light theme only; no dark theme; one window size.
- Skipped on purpose (destructive or leaves the app): Exit, Clean, Delete, Reset, Bash, Terminal, Undo, Abort, Skip,
  Update, Check, Gc, Verify; submenus and Settings pages were not walked one by one.
- Dates read "a year ago" because the demo commits are from 2025-03-01.

## Reproduce

```bash
git worktree add /tmp/main-wt origin/main && cd /tmp/main-wt
pnpm install --frozen-lockfile && pnpm --filter @gitext/desktop... build
cp <this folder>/tools/capture-electron-*.mjs apps/desktop/ && cp <this folder>/tools/spoof-mac.mjs apps/desktop/dist/main/
cd apps/desktop
xvfb-run -a -s "-screen 0 1400x900x24" node capture-electron-classic.mjs <out> classic
CAPTURE_MAIN=dist/main/spoof-mac.mjs xvfb-run -a -s "-screen 0 1400x900x24" node capture-electron-native.mjs <out> native
```

`pnpm install` runs `prepare`, which sets `core.hooksPath` in the shared git config; unset it afterwards.
