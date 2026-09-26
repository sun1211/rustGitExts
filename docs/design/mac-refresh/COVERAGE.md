# Design refresh: coverage

Where each screen and component of this folder lives in the app, what was decided where the design is
silent or ambiguous, and which layouts of the shipped UI have **no design at all**. Built on
2026-09-26; verified by `e2e/mac-design.test.ts` (structure and flows), the screenshot baselines
`e2e/visual` (look), and `test/mac-icons.test.ts` (icons).

The design's colors are **fallbacks**: on macOS the app asks the OS for label, window, content,
separator, control and accent colors first (ADR 0017, decision 3); `theme.css` values apply when the OS
gives none, and to everything the OS has no color for (tints, diff, git-domain colors).

## Built, screen by screen

| Design | Built as | Code |
|---|---|---|
| `theme.css` tokens | Fallbacks + derived tokens (`--c-accent-tint`, `--c-selection-tint`, `--c-separator-strong`, shadows…) | `packages/ui-dom/src/skins/mac.css` |
| `colors.html`, git colors | Already in `@gitext/tokens` (refined light/dark, branch families) | `packages/tokens` |
| Components: buttons, fields, checkbox/radio, segmented, tabs, badges, banners, tooltip, progress | 26 px buttons, 24 px fields with ring and error state, custom checkbox/radio, `SegmentedControl`, `TabControl variant`, `SearchField`, `TooltipHost` | `ui-dom/src/{controls,tab-control,segmented-control,tooltip,tool-strip}.tsx`, `skins/mac.css` |
| `window-*`: toolbar | Sidebar toggle · repo/branch pills · Refresh · Fetch ▾ · Push · Commit · Stash · Finder · Terminal · Filter… | `browse/toolbars.tsx`, `branch-popover.tsx` |
| `window-*`: filter bar | "Branches: All ▾" pill, commit filter, count, funnel menu | `buildMacFilterItems` |
| `window-*`: sidebar | Repo row, chevron section headers, tinted current branch + dot | `left-panel/repo-objects-tree.tsx`, `mac.css` |
| `window-*`: grid + graph | 28 px rows, 26 px uppercase header, circle nodes, dashed uncommitted node, ref pills with HEAD/tag glyphs | `revision-grid.tsx`, `graph-cell.tsx`, `ref-labels.tsx` |
| `window-*`: details pane | Avatar, author + time, hash/parent chips, message card, contained-in pills | `commit-info/commit-info.tsx` |
| `window-*`: lower tabs | Segmented Commit / Diff / File tree | `browse-window.tsx` |
| `diff-*` | File list with `+7 −2` and M/A/D pills and the summary; toolbar (context, Unified/Split, whitespace, wrap, Stage all); file header with stage checkbox; hunk header; gutters; word highlights; "⋯ N unchanged lines" | `diff/diff-tab.tsx`, `diff/file-viewer.tsx`, `file-status/file-status-list.tsx` |
| `dialogs-*`: form sheet | Icon + title, stacked captions, 28 px fields, footer | `ui-dom/src/dialog.tsx`, `skins/mac.css` |
| `dialogs-*`: destructive confirm | Badge, question, consequence, optional "don't ask again"; Cancel focused | `dialogs/basic-dialogs.tsx` |
| `dialogs-*`: progress sheet | Live bar, status line, log, Show/Hide details, Stop | `ProgressSheet`, core streaming |
| `dialogs-*`: popover | Search, check mark, actions with shortcuts | `branch-popover.tsx` |
| `missing-flows-*` (4 items) | Destructive confirm, progress, file-tree stats, revision card: all done | see above, `dialogs/pickers.tsx` |
| `icons-*` | The 62 design icons + the check and grid glyphs of `window.html`, generated from their SVG | `scripts/mac-design-icons.mjs` |
| `templates-*` | Sheet form / confirm / progress, popover, banner, toolbar group, grid row, ref badge, avatar | as above |

## Decisions where the design is silent or ambiguous

| Topic | What the design shows | What was built, and why |
|---|---|---|
| **Fetch** | The split button is labelled **Fetch** | Its click is a real fetch; the Pull dialog, Pull (merge/rebase) and Fetch all/prune stay in its menu. A behavior change from the old Pull-dialog click; a behind count shows as `↓n` on the button |
| **Toolbar bin icon** | A trash-shaped icon after the separator, no action named | Not built. Show in Finder and Open in Terminal stay (they exist and have icons in the set) |
| **Two filter fields** | "Filter…" in the toolbar and "Filter commits…" in the filter bar | Both are bound to the same commit text filter, so they mirror each other. Drop one when the design is settled |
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

## Layouts of the shipped UI with no design

Items 1–14 now have a design pass (static mocks, light + dark, built from `theme.css` only) — see the
file column. **Design only, not implemented yet**: none of this is wired into the app, unlike the
"Built, screen by screen" table above.

| # | Layout | Design file |
|---|---|---|
| 1 | **Sidebar extras**: the row of category toggles (moved to a footer strip), the "Search branches, tags…" field (restyled as the design's search field), Worktrees and Submodules sections, and empty sections (the design shows a "No stashes" row only for Stashes). | `sidebar-dashboard-*.html` |
| 2 | **Dashboard** (welcome window: recent repositories, create/open/clone, contribute links). | `sidebar-dashboard-*.html` |
| 3 | **Settings** (page tree, pages, Hotkeys, Scripts, Colors…). | `settings-*.html` |
| 4 | **Commit window** (staged/unstaged lists, diff, message box, Commit / Commit & push / Amend / Stash / Reset, status strip). | `commit-remotes-*.html` |
| 5 | **Remote dialogs**: Push (tabs: branches, tags, multiple), Pull, Clone, Manage remotes. | `commit-remotes-*.html` |
| 6 | **History-changing dialogs** beyond Create branch: Merge, Rebase (and the todo editor), Cherry pick, Revert, Reset (branch/another/changes/file), Checkout branch/revision, Rename, Delete branch (multi-select), Create/Delete tag. | `git-dialogs-*.html` (Rename stays the generic form-sheet pattern in `templates-*.html`) |
| 7 | **History dialogs**: File history, Blame, Compare, Reflog, Grep, Go to commit, Choose commit list. | `history-blame-*.html` |
| 8 | **Repository tools**: Submodules, Worktrees, Cleanup, Verify, Archive, Stash dialog, Bisect, Patches. | `repo-tools-*.html` (sparse checkout, Maintenance, Add files, and editing repo files are still open) |
| 9 | **File tree tab** (browsing the repository at a revision): the design covers only the *changed*-files tree. | `repo-tools-*.html` |
| 10 | **Blame view**, **Find in list** bar, **Merge-conflict resolver**. | `history-blame-*.html` |
| 11 | **Diff details**: the per-line staging checkboxes, the "Stage N selected line(s)" bar, and the context +/−/entire-file controls. | `feedback-states-*.html` |
| 12 | **Notifications**: toasts, native alerts, the quit guard, error boxes inside dialogs (mapped to the danger banner style). | `feedback-states-*.html` |
| 13 | **Utility windows**: About, Changelog, Donate, Check for updates, Command log. | `feedback-states-*.html` (Recent repositories settings is still open) |
| 14 | **Empty and loading states** ("No commits.", "Select a file to see its diff.", "Loading…"). | `feedback-states-*.html` |
| 15 | **Native pieces** (no page design applies): the menu bar, context menus, drop-downs, folder pickers, Quick Look, Dock. | — |
