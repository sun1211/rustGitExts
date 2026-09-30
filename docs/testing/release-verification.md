# Verifying a release

Use this list every time you ship. It has three parts: what the machine checks (about 10 minutes,
mostly waiting), what a person checks (about an hour on a Mac), and the release mechanics. Copy it into
the release issue and tick as you go. Record the build/commit, macOS versions, and findings in a copy of
[`../review/desktop-feature-checklist.md`](../review/desktop-feature-checklist.md) (its sign-off table).

## 0. Before you start

- [ ] Working tree is the commit you are releasing (`git status` clean, `git log -1`)
- [ ] `pnpm install --frozen-lockfile`
- [ ] No stray app processes: `pkill -f "dist/main/index.mjs"` (a leftover app can make tests hang)
- [ ] Note the versions under test: macOS version(s), `git --version`, Node, Electron (`apps/desktop/package.json`)

## 1. Automated verification (must be all green)

| # | Command | Expect |
|---|---|---|
| 1 | `pnpm check` | all turbo tasks successful |
| 2 | `pnpm lint:render` | no output beyond the banner |
| 3 | `pnpm boundaries` | “no dependency violations found” |
| 4 | `pnpm check:e2e-coverage` and `pnpm --filter @gitext/desktop build` | no untested UI test id; build succeeds |
| 5 | `pnpm --filter @gitext/desktop test:e2e` | every file passes (macOS: 40 files, 651 tests; Linux: 582 run, the 69 macOS-only tests are skipped). `it.fails` tests count as passing; see [`known-defects.md`](known-defects.md) |
| 6 | macOS: `pnpm --filter @gitext/desktop test:visual` | 4 pass. A failing diff is either a bug or an intended change: look at `test-results/*-diff.png`; if intended, re-record (`UPDATE_SNAPSHOTS=1`) and commit |
| 7 | macOS: `pnpm --filter @gitext/desktop dist:mac:dir`, then `npx vitest run --config vitest.e2e.config.ts e2e/packaged-app.test.ts` (in `apps/desktop`) | packaged app passes |
| 8 | CI: push the branch and wait for `.github/workflows/ci.yml` | `check`, `e2e` (Linux, macOS 13, macOS 14) and `packaged-mac` green |

Sign the run off with [`verification-checklist.md`](verification-checklist.md). Run 5 twice. A test that passes once and fails once is a flaky test: fix or quarantine it, do not ship
on “it passed the second time”. See [`troubleshooting.md`](troubleshooting.md).

## 2. Verify what changed in this release

1. List the features and fixes in the release notes.
2. For each, find its checklist lines (`docs/review/desktop-feature-checklist.md`, search for the feature name).
   Lines tagged `E2E:` are covered by step 1; still open the app and try it once.
3. If a feature has **no** test, add one now if feasible ([`writing-tests.md`](writing-tests.md)), otherwise
   do it manually and note it in the review copy.
4. Any new menu item, dialog, setting or shortcut must be in the checklist; add the lines if missing.

## 3. Manual verification (a person, on a Mac)

Do these on the **packaged** build where marked 📦 (`pnpm dist:mac:dir`, open `release/mac-*/GitExt.app`).
Use a real repository with branches, merges, tags, a remote, a submodule, a stash and uncommitted changes.

### 3.1 Smoke (every release, both layouts)

- [ ] Launch: Dashboard appears, no console errors, window position/size restored on second launch
- [ ] Open a repository (⌘O): history and **graph** draw for all branches; select a commit; Commit/Diff/File-tree tabs work
- [ ] Commit a change with the commit dialog; amend it; push it to a remote
- [ ] Create a branch, switch, merge (also a conflict: resolve and continue), delete it
- [ ] Fetch / pull / push with credentials over HTTPS (first prompt, then remembered by the credential helper) and over SSH
- [ ] Stash and pop; cherry-pick; revert; interactive rebase (reword + drop)
- [ ] Settings ▸ change and Cancel; theme Light/Dark/System
- [ ] Quit while a fetch runs → asked first (macOS)
- [ ] Repeat the first three items with **Interface style = Classic** (Settings ▸ Appearance ▸ General, restart)

### 3.2 macOS native chrome (what no test can see) 📦

- [ ] Menu bar at the top of the screen: all menus present, correct enabled state on the Dashboard vs a repository
- [ ] **Real key presses** for the shortcuts in checklist §28.1: each fires once, from the grid, the sidebar and the Dashboard; ⌘C/⌘V/⌘Z and ⌘↑/↓ still edit text
- [ ] Traffic lights sit in the toolbar; drag the window by the empty toolbar; double-click zooms; full screen removes the inset
- [ ] Sidebar looks translucent; selection turns gray when the window is inactive
- [ ] Right-click menus are native; confirmations are sheets (destructive ones default to Cancel); small dialogs slide from the toolbar
- [ ] Dock: menu with recent repositories, badge (turn on in Settings), quit guard; drop a folder on the Dock icon
- [ ] Notification appears when a fetch finishes while another app is frontmost (Settings ▸ Appearance ▸ Notifications)
- [ ] Light/dark switch and accent-color change while the app runs → window follows immediately
- [ ] Reduce motion / reduce transparency / increase contrast behave as in the accessibility script

### 3.3 Accessibility and other systems

- [ ] Run [`../review/macos-accessibility-script.md`](../review/macos-accessibility-script.md) (VoiceOver, keyboard, display settings)
- [ ] Repeat 3.1 on the oldest supported macOS (12) and the newest available; Intel and Apple Silicon if you have both
- [ ] Two displays: unplug the one the window was on, relaunch: the window appears on the remaining display
- [ ] Windows / Linux: run step 1.5 on each OS (CI covers Linux) and do the 3.1 smoke by hand

## 4. Release mechanics

- [ ] Version bumped (`apps/desktop/package.json`), changelog written (shortcut changes called out: see `docs/plan/02-mac-native/menu-spec.md` §5)
- [ ] `docs/release/mac-signing.md` prerequisites in place (certificate, notarization key, repository secrets)
- [ ] Tag `vX.Y.Z` → `release-mac.yml` builds the universal DMG + zip
- [ ] On a **clean Mac** (or a fresh user): open the DMG, drag to Applications, first launch shows no Gatekeeper warning beyond the standard one
- [ ] `codesign --verify --deep --strict`, `spctl --assess`, `xcrun stapler validate` pass (the workflow prints them)
- [ ] Update path: install the previous release, publish the new feed, **Check for Updates…** finds it, download, restart, new version runs
- [ ] Both architectures launch (universal): `lipo -archs GitExt.app/Contents/MacOS/GitExt` → `x86_64 arm64`

## 5. If something fails

1. Reproduce by hand, then write a failing test first ([`writing-tests.md`](writing-tests.md)).
2. Fix, rebuild, rerun the affected suite and then the whole of step 1.
3. Note the bug and the test in the review copy. A release is done only when step 1 is green and every
   manual item is ticked or explicitly waived in writing.
