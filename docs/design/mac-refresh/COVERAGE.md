# Design refresh: coverage

Where each screen and component of this folder lives in the app, what was decided where the design is
silent or ambiguous, and which layouts of the shipped UI have **no design at all**. All 17 layouts
below are now built; verified by `e2e/mac-design.test.ts` (structure and flows), the screenshot
baselines `e2e/visual` (look), and `test/mac-icons.test.ts` (icons). `pnpm check` is green and the full
e2e suite passes except the pre-existing, environment-only failures (remote/credential tests needing
real network/OS-keychain access, and the submodule "details" test) — none are regressions from this
work. The original per-screen mocks (`window.html`, `diff-*.html`, `dialogs-*.html`, `templates-*.html`,
`icons-*.html`, `colors.html`, `sidebar-dashboard-*.html`, `settings-*.html`, `commit-remotes-*.html`,
`git-dialogs-*.html`, `history-blame-*.html`, `repo-tools-*.html`) were later consolidated into a single
`design-system.html`, which is now the authoritative reference for anything added since (items 11–17
below).

The design's colors are **fallbacks**: on macOS the app asks the OS for label, window, content,
separator, control and accent colors first (ADR 0017, decision 3); `theme.css` values apply when the OS
gives none, and to everything the OS has no color for (tints, diff, git-domain colors).

## Size revision pass (`docs/design/design-system.html`, current HEAD)

The top-level `docs/design/design-system.html` was later revised with a systematic ~15-20% metric
bump (buttons 28→32px, segmented/tabs 22→26px, toolstrip pills/buttons 26→32px, sidebar rows 25→29px,
sidebar section headers 22→24px, settings nav rows 26→34px, grid header 26→30px, grid rows 28→32px,
filter bar 34→38px) plus a `white-space: nowrap; flex: none` fix on ref pills. This pass updated every
enumerated, load-bearing component rule in `packages/ui-dom/src/skins/mac.css` and
`apps/desktop/src/renderer/mac.css` (plus `MAC_ROW_HEIGHT`/`headerHeight` in `revision-grid.tsx`) to
match, and re-recorded the `e2e/visual` baselines. It does **not** attempt an exhaustive sweep of every
`.text-*` utility class in the design doc — those utility class names are not literally used in the
app's CSS, which instead bakes font sizes into each named component rule directly; every such rule this
session could identify was updated. `docs/design/mac-refresh/theme.css` (the original source of truth
the skin was built from) was **not** updated to match, so it and the top-level `design-system.html` now
disagree on scale; this is a pre-existing drift (the two files were already out of sync before this
pass) that a future pass should reconcile.

Structural changes in the same revision — the main toolbar's repo-pill-as-popover with a recent-repo
switcher and "Open Dashboard…", the relocated/widened commit filter field, and a "More" (⋯) overflow
menu for Stash/Command Log — are now implemented (`apps/desktop/src/renderer/browse/repo-popover.tsx`,
`more-menu.tsx`, `toolbars.tsx`'s `buildMacMainItems`). The design's menu also lists "History"; the app
has no separate history view to open (the browse window's own commit grid already is the history), so
it is omitted — the same call made for the toolbar's bin icon below. The design's right-anchored
`.popover-body-right` caret variant was not ported: this app's `Popover` (`packages/ui-dom/src/popover.tsx`)
has no drawn caret at all and positions itself dynamically from the trigger's own bounding box, clamped
inside the viewport on every edge — so the "runs off-screen when right-anchored" problem the design's
variant solves for a static CSS popover does not occur here.

## Built, screen by screen


| Design | Built as | Code |
|---|---|---|
| `theme.css` tokens | Fallbacks + derived tokens (`--c-accent-tint`, `--c-selection-tint`, `--c-separator-strong`, shadows…) | `packages/ui-dom/src/skins/mac.css` |
| `colors.html`, git colors | Already in `@gitext/tokens` (refined light/dark, branch families) | `packages/tokens` |
| Components: buttons, fields, checkbox/radio, segmented, tabs, badges, banners, tooltip, progress | 26 px buttons, 24 px fields with ring and error state, custom checkbox/radio, `SegmentedControl`, `TabControl variant`, `SearchField`, `TooltipHost` | `ui-dom/src/{controls,tab-control,segmented-control,tooltip,tool-strip}.tsx`, `skins/mac.css` |
| `window-*`: toolbar | Sidebar toggle · repo/branch pills · Refresh · Fetch ▾ · Push · Commit · Stash · Finder · Terminal · Filter… | `browse/toolbars.tsx`, `branch-popover.tsx` |
| `window-*`: filter bar | "Branches: All ▾" pill, commit filter, count, funnel menu | `buildMacFilterItems` |
| `window-*`: sidebar | Repo row, chevron section headers, tinted current branch + dot | `left-panel/repo-objects-tree.tsx`, `mac.css` |
| `sidebar-dashboard-*.html`: sidebar extras (§14 item 1) | Category toggles moved to a footer strip (one per category), "Search branches, tags, remotes…" field, Worktrees (primary worktree excluded, matching `WorktreesDialog`'s convention) and Submodules sections, empty-section rows ("No additional worktrees"/"No submodules"/"No stashes") with an Add Worktree…/Add Submodule… action (Stashes has none: no single "add a stash" flow) | `left-panel/repo-objects-tree.tsx`, `browse/commands.tsx`, `mac.css` |
| `sidebar-dashboard-*.html`: dashboard (§14 item 2) | Card container with rounded corners and a shadow; the "Get started"/Contribute rail moved to the right via `flex-direction: row-reverse` (DOM/tab order unchanged); a generated subtitle line; recent-repository rows end in a chevron | `dashboard.tsx`, `mac.css` |
| `settings-*.html` (§14 item 3) | ~200px nav rail beside one page at a time (pages/controls already shared, mac-styled `ui-dom` components — `FormRow`, `GroupBox`, `CheckBox`… — so this pass is the settings-window chrome only); Hotkeys/Scripts' list+editor split (`.two-pane`, `.push-grid`) restyled to bordered/rounded panes; hotkey-conflict tint; the Git Extensions checklist rows | `settings/settings-dialog.tsx`, `mac.css` (the registry's real page tree is deeper than the mock's flat 7 pages — kept, restyled only) |
| `commit-remotes-*.html`: Commit window (§14 item 4) | Staged/unstaged `FileStatusList`s (already mac-styled from the Diff tab), diff pane; the action row moved from a left rail below the message box, `order`ed Amend (+ its Reset soft/Reset author extras) on the left, Stash/Reset all in the middle, **Commit** / **Commit & push** grouped in their own wrapper on the right so the pair wraps together instead of splitting or clipping when the window narrows | `dialogs/commit-dialog.tsx`, `mac.css` |
| `commit-remotes-*.html`: Remote dialogs (§14 item 5) | Push (still its own tabs: branch/tags/multiple — the mock only shows the single-branch case), Pull and Clone keep the shared `Dialog`/`FormRow`/`GroupBox` look; Manage remotes' remote-name list restyled to a bordered/rounded rail (`.remotes-master`/`.remotes-list`) beside its detail form, matching the Settings nav-rail treatment; the multi-branch/behavior grids reuse `.push-grid` from Settings | `dialogs/remote-dialogs.tsx`, `mac.css` |
| `git-dialogs-*.html`: history-changing dialogs (§14 item 6) | Merge, Checkout, Reset, Cherry-pick, Revert, Tag and multi-branch Delete were already built from the same mac-styled `GroupBox`/`FormRow`/`RadioGroup`/`CheckBox`/banner components as everywhere else, so this pass covers the few containers the mock draws distinctly: the multi-branch Delete pick-list (bordered/rounded, row hover), Merge's "advanced options" panel (a left rule instead of a full nested `GroupBox`), and the interactive-rebase todo grid (dropped rows dim + strike through, reword/squash/fixup tint their action cell) | `dialogs/{branch,revision,rebase}-dialogs.tsx`, `mac.css` |
| `history-blame-*.html`: history dialogs + Blame/Find/merge resolver (§14 items 7, 10) | File history, Reflog and Choose-commit already use the mac-styled `VirtualGrid` (`.ui-grid`) for free; Compare's `SplitContainer`/`FileStatusList`/`FileViewer` likewise. This pass covers what the mock draws distinctly: the standalone Blame dialog's monospace gutter/line rows (age-tinted, hover highlight), the floating **Find in list** bar (an absolutely-positioned card over the revision grid instead of an inline toolbar row), Compare's BASE/Compare side tint (danger/success tokens, like the diff's −/+), and Grep's bordered/rounded monospace results panel | `dialogs/history-dialogs.tsx`, `mac.css` |
| `window-*`: grid + graph | 28 px rows, 26 px uppercase header, circle nodes, dashed uncommitted node, ref pills with HEAD/tag glyphs | `revision-grid.tsx`, `graph-cell.tsx`, `ref-labels.tsx` |
| `window-*`: details pane | Avatar, author + time, hash/parent chips, message card, contained-in pills | `commit-info/commit-info.tsx` |
| `window-*`: lower tabs | Segmented Commit / Diff / File tree | `browse-window.tsx` |
| `diff-*` | File list with `+7 −2` and M/A/D pills and the summary; toolbar (context, Unified/Split, whitespace, wrap, Stage all); file header with stage checkbox; hunk header; gutters; word highlights; "⋯ N unchanged lines" | `diff/diff-tab.tsx`, `diff/file-viewer.tsx`, `file-status/file-status-list.tsx` |
| `design-system.html` `#line-staging`: Diff details (§14 item 11) | Per-line checkboxes (free, from the unscoped mac checkbox rule); the "Stage/Unstage N selected line(s)" bar restyled to the mock's floating accent pill, shown only once a line is checked; each "⋯ N unchanged lines" gap gets the mock's two chevrons, widening the shared toolbar context window (no core API to expand one gap independently) | `diff/diff-tab.tsx`, `diff/file-viewer.tsx`, `mac.css` |
| `design-system.html` `#screen-notifications-*`: Notifications (§14 item 12) | Toasts, native alerts mapped to in-page destructive-confirm sheets on macOS (ADR 0017), the quit guard, and dialog-internal error boxes as the danger banner style | `toasts.tsx`, `dialogs/basic-dialogs.tsx`, `mac.css` |
| `design-system.html` `#screen-about-utility-windows`: Utility windows (§14 item 13) | About, Changelog and Command log open as their own real `BrowserWindow`s (`.util-window`/`.util-titlebar`/`.util-body`) instead of in-app dialogs; Donate and Check for updates stay in-app (no separate window in the mock beyond these three) | `main/utility-windows.ts`, `main/utility-ipc.ts`, `renderer/utility/*` |
| `design-system.html` `#skeleton-empty-state`: Empty and loading states (§14 item 14) | `.empty-state`/`.skeleton` building blocks added; the revision grid's filtered-empty case ("No commits match '…'" + Clear Filter) is the concrete example built against them | `browse/revision-grid/revision-grid.tsx`, `mac.css` |
| `dialogs-*`: form sheet | Icon + title, stacked captions, 28 px fields, footer | `ui-dom/src/dialog.tsx`, `skins/mac.css` |
| `dialogs-*`: destructive confirm | Badge, question, consequence, optional "don't ask again"; Cancel focused | `dialogs/basic-dialogs.tsx` |
| `dialogs-*`: progress sheet | Live bar, status line, log, Show/Hide details, Stop | `ProgressSheet`, core streaming |
| `dialogs-*`: popover | Search, check mark, actions with shortcuts | `branch-popover.tsx` |
| `missing-flows-*` (4 items) | Destructive confirm, progress, file-tree stats, revision card: all done | see above, `dialogs/pickers.tsx` |
| `icons-*` | The 62 design icons + the check and grid glyphs of `window.html`, generated from their SVG | `scripts/mac-design-icons.mjs` |
| `templates-*` | Sheet form / confirm / progress, popover, banner, toolbar group, grid row, ref badge, avatar | as above |
| `repo-tools-*.html`: Repository tools (§14 item 8) | Submodules, Worktrees, Stash and (now-panel-sized) Format/Apply patch already get the mock's "big tool window" centered titlebar + bordered footer for free, from the existing `resizable`/`width ≥ 700` panel-presentation rule — no bespoke CSS needed, just widened `ApplyPatchDialog` to match; Submodules gets a status dot per row (`isDirty`); Bisect keeps its small Start/Stop sheet, with the mock's good→current→bad progress dots moved onto the persistent bisect **banner** (the real live Good/Bad/Skip/Stop control), since the dialog itself is not the live-marking surface | `dialogs/repo-tools-dialogs.tsx`, `dialogs/stash-patch-dialogs.tsx`, `browse/banners.tsx`, `mac.css` |
| `repo-tools-*.html`: File tree tab (§14 item 9) | A breadcrumb toolbar (short revision id + selected path segments) above the tree/viewer split, and a file header above the text viewer with File History/Blame quick actions | `browse/file-tree/file-tree-tab.tsx`, `mac.css` |

## Decisions where the design is silent or ambiguous

| Topic | What the design shows | What was built, and why |
|---|---|---|
| **Fetch** | The split button is labelled **Fetch** | Its click is a real fetch; the Pull dialog, Pull (merge/rebase) and Fetch all/prune stay in its menu. A behavior change from the old Pull-dialog click; a behind count shows as `↓n` on the button |
| **Toolbar bin icon** | A trash-shaped icon after the separator, no action named | Not built. Show in Finder and Open in Terminal stay (they exist and have icons in the set) |
| **Two filter fields** | "Filter commits, files…" in the toolbar (32px, widened to 200px) and "Filter commits…" in the filter bar | The revised design keeps both explicitly, so both stay: bound to the same commit text filter, they mirror each other |
| **More menu "History"** | Listed alongside Stash and Command Log in the toolbar's "More" overflow menu | Not built: the app has no separate history view to open — the browse window's own commit grid already *is* the history. Stash and Command Log (both real commands) are the menu's only two rows |
| **Discard hunk** | A trash button in the *file* header | Each *hunk* header has it: it discards that hunk, after a confirmation. (A file-level button has no single hunk to act on) |
| **Progress log** | `dialogs` shows "Show details ▾" (collapsed); `missing-flows` recommends the full log always visible | Visible by default, remembered per machine, `Hide details ▴` collapses it. **Stop** replaces Close while running |
| **Progress title** | "Pushing to origin/main…" | Built from the operation name (`getProgressTitle`); an operation with no known verb keeps its name plus "…" |
| **Sidebar repo row** | An accent-tinted row with the repository name | A static title (no click action defined) |
| **New Branch shortcut** | `⌘⇧N` | The app's real binding is shown (`⌘⇧B`) |
| **Dates** | "10:41 AM", "Yesterday", "Mon" | The app's date format setting (relative / ISO / locale) still decides |
| **Uncommitted rows** | One "Uncommitted changes · 3 files" row | The two rows stay (working tree = "Uncommitted changes", index = "Staged changes"): they are different diffs |
| **Untracked files** | `+64` on an added file | `git diff` does not list untracked files, so they show the `?` pill and no count until staged |
| **Sheet shape** | Floating, rounded on every corner | Attached to the top edge and sliding down (the design's own caption: "sheet slides from the toolbar edge"), rounded at the bottom |
| **Merged-branch delete** | Confirmation with "don't ask again" | Only when deleting **one** branch from a menu on macOS; the multi-select Delete dialog keeps asking about unmerged branches only |
| **Dashboard rail order** | The mock's "Get started"/"Pinned"/Contribute column sits to the right of the recent-repositories list | Built with `flex-direction: row-reverse` on the existing markup, so the DOM/tab order (and the `dashboard-list`/"Pinned" group testing contract) is unchanged — only the visual position moves |
| **Dashboard "Pinned"** | A separate mini-panel in the rail, with its own empty state | The app's Pinned group already lives at the top of the main list (`dashboard-list`); kept there rather than split into a second panel, so pinning/search/reopen keep working exactly as tested |
| **Dashboard categories, Contribute links** | Not shown in the mock (which only has recent repos + Get started + Pinned) | Kept: these are real features the mock doesn't model, not things the design asked to remove |
| **Dashboard "Locate…" (missing folder)** | A row with a warning icon and a "Locate…" button for a repo whose folder no longer exists | Not built: the app has no "does this path still exist" check to source this from; needs a data change first, like the four `missing-flows-*.html` items did |
| **Settings page tree** | A flat list of 7 pages (General, Git, Appearance, Diff & Blame, Confirmations, Hotkeys, Scripts, Advanced) | The registry has ~20 pages, several nested (e.g. Appearance ▸ Colors/Sorting/Fonts, Advanced ▸ Confirmations/Detailed): kept the real tree and its existing search/collapse behavior, restyled with the mock's nav-row look |
| **Commit message box** | Split into a title row and a description box | Kept the single message textarea (title+body, matching the real message-history/template features): splitting it is a behavior change, not a restyle |
| **Commit window buttons** | One row: Amend checkbox, a char counter, Commit ▾, Commit & Push | The real dialog also has Stash and Reset all changes, and Amend reveals Reset soft/Reset author — all kept and ordered left→right (Amend group, Stash, Reset all, Commit/Commit & push) rather than dropped to match the mock |
| **Push dialog** | One remote/branch pair with tags/force checkboxes | The real dialog keeps its branch/tags/multiple-branches tabs (a richer feature than the mock models); the multi-branch grid now uses the same bordered `.push-grid` look as Settings' Hotkeys page |
| **Rebase todo editor** | Drag handles to reorder, double-click a colored verb pill to change the action | The real editor uses ↑/↓ buttons (no drag-and-drop implementation exists) and an always-editable dropdown (no hidden double-click gesture); the row itself carries the mock's tint instead — dimmed+struck-through for drop, accent-colored action cell for reword/squash/fixup |
| **Merge "advanced options"** | Not distinctly framed in the mock beyond spacing | Given a left rule (like a lightweight nested group) since the real dialog has substantially more advanced options (strategy, log messages, custom message) than the mock shows |
| **Grep results** | Bold-highlighted matches inline in each result line | Kept as a bordered/rounded monospace panel with plain text (no per-match highlighting exists in the real grep output parsing); still a restyle, not a new parser |
| **Merge-conflict resolver** | A per-hunk view: accept ours/theirs per conflicting hunk, inline diff with conflict markers highlighted | The real dialog resolves per **file** (choose ours/theirs/manual/delete) plus a raw-text manual-edit tab; building true per-hunk resolution is a new feature, not a restyle, so it is left as a documented gap |
| **Submodules/Worktrees/Stash/Patches as "window-modal panels"** | Each opens as a large, centered-title tool window | Already true for free: `resolvePresentation` (`ui-dom/src/dialog.tsx`) resolves any `resizable`/`width ≥ 700` dialog to the "panel" presentation, which is the same chrome as the mock's `.panel-header`/`.tool-toolbar`. `ApplyPatchDialog` was widened (620→700, made resizable) to match `FormatPatchDialog`/`ViewPatchDialog`; the rest needed no change |
| **Bisect** | A big panel with a Good/Current/Bad progress row and a start-form | The small `BisectDialog` only starts/stops a bisect; the actual live marking UI is the persistent **bisect banner** (`browse/banners.tsx`), which already has Good/Bad/Skip/Stop. The mock's 3-dot progress strip was added to the banner's message instead of rebuilding the dialog into a panel — no core API exposes `git bisect log`'s full step history, so only the fixed good→current→bad markers are shown, not a per-step timeline |
| **Verify/Cleanup/Archive** | Simple 3–4 field sheets | Kept as the real, richer features they already are (`VerifyDialog` is a full lost-object recovery workflow at 900×640; `CleanupDialog`/`ArchiveDialog` have real path/exclude/diff-based selection) rather than downgraded to match the mock |
| **Patches (Format/Apply)** | One panel with a segmented Format/Apply switch | Kept as two separate dialogs (`FormatPatchDialog`, `ApplyPatchDialog`), reachable from separate menu items — merging them is a menu/command restructuring, not a restyle. `ApplyPatchDialog` was resized to match `FormatPatchDialog`'s panel presentation for visual consistency |
| **File tree tab** | A breadcrumb toolbar, a file header with Go to file…/Open in Editor/Show in Finder | Built the breadcrumb and a file header with File History/Blame (both existing commands). "Go to file…" search and per-file Open in Editor/Show in Finder were not built: no existing feature/IPC command to source them from |

## Layouts of the shipped UI with no design

Items 1–17 all have a design pass (static mocks, light + dark, built from `theme.css` only, items 1–14
in the per-screen mocks and 16–17 in `design-system.html`'s own gap-coverage audit) — see the file
column. All are struck through and marked **Built**: wired into the app like everything in the "Built,
screen by screen" table above.

| # | Layout | Design file |
|---|---|---|
| 1 | ~~**Sidebar extras**: the row of category toggles (moved to a footer strip), the "Search branches, tags…" field (restyled as the design's search field), Worktrees and Submodules sections, and empty sections (the design shows a "No stashes" row only for Stashes).~~ **Built** — see "Built, screen by screen" above. | `sidebar-dashboard-*.html` |
| 2 | ~~**Dashboard** (welcome window: recent repositories, create/open/clone, contribute links).~~ **Built** — see "Built, screen by screen" above. | `sidebar-dashboard-*.html` |
| 3 | ~~**Settings** (page tree, pages, Hotkeys, Scripts, Colors…).~~ **Built** — see "Built, screen by screen" above. | `settings-*.html` |
| 4 | ~~**Commit window** (staged/unstaged lists, diff, message box, Commit / Commit & push / Amend / Stash / Reset, status strip).~~ **Built** — see "Built, screen by screen" above. | `commit-remotes-*.html` |
| 5 | ~~**Remote dialogs**: Push (tabs: branches, tags, multiple), Pull, Clone, Manage remotes.~~ **Built** — see "Built, screen by screen" above. | `commit-remotes-*.html` |
| 6 | ~~**History-changing dialogs** beyond Create branch: Merge, Rebase (and the todo editor), Cherry pick, Revert, Reset (branch/another/changes/file), Checkout branch/revision, Rename, Delete branch (multi-select), Create/Delete tag.~~ **Built** — see "Built, screen by screen" above. | `git-dialogs-*.html` (Rename stays the generic form-sheet pattern in `templates-*.html`) |
| 7 | ~~**History dialogs**: File history, Blame, Compare, Reflog, Grep, Go to commit, Choose commit list.~~ **Built** — see "Built, screen by screen" above. | `history-blame-*.html` |
| 8 | ~~**Repository tools**: Submodules, Worktrees, Cleanup, Verify, Archive, Stash dialog, Bisect, Patches.~~ **Built** — see "Built, screen by screen" above (sparse checkout, Maintenance, Add files, and editing repo files stay open — no design for them yet). | `repo-tools-*.html` |
| 9 | ~~**File tree tab** (browsing the repository at a revision): the design covers only the *changed*-files tree.~~ **Built** — see "Built, screen by screen" above. | `repo-tools-*.html` |
| 10 | ~~**Blame view**, **Find in list** bar, **Merge-conflict resolver**.~~ **Built** — see "Built, screen by screen" above (the merge-conflict resolver stays whole-file, not per-hunk — see "Decisions" above). | `history-blame-*.html` |
| 11 | ~~**Diff details**: the per-line staging checkboxes, the "Stage N selected line(s)" bar, and the context +/− controls.~~ **Built** — see "Built, screen by screen" above (the mock's entire-file expand isn't a separate control: the same chevrons widen the shared context window). | `design-system.html` (`#line-staging`) |
| 12 | ~~**Notifications**: toasts, native alerts, the quit guard, error boxes inside dialogs (mapped to the danger banner style).~~ **Built** — see "Built, screen by screen" above. | `design-system.html` |
| 13 | ~~**Utility windows**: About, Changelog, Donate, Check for updates, Command log.~~ **Built** — see "Built, screen by screen" above (Donate and Check for updates stay in-app dialogs; only About/Changelog/Command log get their own window). | `design-system.html` |
| 14 | ~~**Empty and loading states** ("No commits.", "Select a file to see its diff.", "Loading…").~~ **Built** — see "Built, screen by screen" above. | `design-system.html` |
| 15 | **Native pieces** (no page design applies): the menu bar, context menus, drop-downs, folder pickers, Quick Look, Dock. | — |

Two further passes, past the original 14 layouts above, came from `design-system.html`'s own
`#gap-coverage` audit table (a self-check the design added listing what it still didn't cover):

| # | Layout | Design file |
|---|---|---|
| 16 | ~~Residual base-style gaps across already-"Built" areas: Dashboard empty/error states, Settings Hotkeys key-chip styling, Settings instant-apply/error banner, Commit templates two-pane layout, Stash dialog/Choose-commit list styling, the revision grid's message-column subject+preview (a real feature, not just CSS), the branch-popover trigger's pressed state, revision-picker/multi-branch-delete empty-state styling, the File tree tab's text-viewer gutter metrics, File History's Commit tab styling, the About dialog's `<table>`→definition-list markup, and toast tone-variant left-border colors.~~ **Built** — see "Built, screen by screen" above (row 9 of the audit, the credential prompt, is item 17 below). | `design-system.html` (`#gap-coverage`) |
| 17 | ~~The credential prompt (askpass): the one dialog with no design anywhere.~~ **Built** — restyled title ("Sign in to \<host\>", parsed from git's askpass text), the Lock icon, a "Sign In" primary button, and the design's `.credential-prompt-text` sheet-form CSS. The single dynamic field (vs. the mock's two static fields) stays: real askpass prompts arrive one at a time. | `design-system.html` (`#gap-coverage`, row 9) |
