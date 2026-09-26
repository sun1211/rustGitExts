# GitExt macOS design refresh — static screens

Static export of the design canvas, and the spec the macOS skin is built to. **It is implemented**: see
[`COVERAGE.md`](COVERAGE.md) for where each screen lives in the code, the decisions taken where the design
is silent, and the layouts of the app that have no design. These are plain, self-contained HTML files
(no build step, no framework), so they can be opened directly in a browser and edited/diffed like any
other file in the repo.

Open `index.html` for a linked index of every screen, or open
[`design-system.html`](design-system.html) for the whole thing as **one file**: every color token
(light/dark side by side), the component/icon/template reference sheets, the branch-family palette,
and every screen layout, with a single top-bar toggle that switches all of them between light and
dark appearance at once. It reuses `theme.css` via a normal `<link>` — nothing is duplicated or
re-implemented — and pulls in the exact markup of every `*-light.html` screen below (the `*-dark.html`
files were byte-identical apart from one class, so the toggle reproduces them by adding/removing
`.dark` on each screen's root `.app` element). Regenerate it after editing any individual screen with
`node build-design-system.mjs` (see that script's header for how the assembly works).

## What's here

- `theme.css` — the shared token/component stylesheet every screen links to. This is the single
  source of truth for the palette, type scale and component styles shown; edit it and every screen
  picks the change up on reload.
- `main-*.html`, `window-*.html`, `diff-*.html`, `dialogs-*.html` — the four "real" screens (overview,
  main window, diff + file tree, sheets/warnings), each in a `-light` and `-dark` variant.
- `flow-gaps-*.html` — audited against the shipped app, not just the other screens: for each flow that's
  missing or structured differently from this refresh (a dialog layout, a badge that isn't shown, a
  popover's field styling), a side-by-side "current app" vs. "proposed" mock, built only from
  `theme.css` tokens/classes. The note under each names what's safe to restyle vs. what needs a data
  change first (e.g. per-file diff stats). Tagged `Done` once shipped, so this stays the historical
  record of the full audit rather than only a to-do list.
- `missing-flows-*.html` — the 4 items that were still open in `flow-gaps-*.html` (destructive confirm
  dialog, progress-bar sheet, changed-file-tree stats, revision-picker summary card) with a "Where"
  note naming the file each touches. All four are now **Done**; kept as the record.
- `sidebar-dashboard-*.html`, `settings-*.html`, `commit-remotes-*.html`, `git-dialogs-*.html`,
  `history-blame-*.html`, `repo-tools-*.html`, `feedback-states-*.html` — the design pass for
  `COVERAGE.md`'s "Layouts of the shipped UI with no design" (items 1–14; see "Newly covered areas"
  below). Implemented one item at a time — see `COVERAGE.md` for which are shipped.
- `components-*.html`, `templates-*.html`, `icons-*.html` — reference sheets: every control in every
  state, the reusable shell each sheet/popover/menu/row is built from, and the full SVG icon set.
- `colors.html` — every `--token` in `theme.css`, light and dark side by side, swatch-driven from the
  live CSS variable (not redrawn), grouped the way a developer would consume it.
- `branch-colors.html` — **proposed, not decided.** A Material-Design-derived palette keyed to branch
  name prefix (`main`/`develop`/`feature/*`/`release/*`/`hotfix/*`/`bugfix|fix/*`/`chore/*`/
  `refactor/*`/`docs/*`), adapted to this app's light/dark tokens.

## Newly covered areas

These files close the 14 gaps called out as "inherit the new controls and colors but have nothing to
be checked against":

| # | Area | File |
|---|---|---|
| 1 | Sidebar category-toggle footer strip, search field, Worktrees/Submodules sections, empty-section states | `sidebar-dashboard-*.html` |
| 2 | Dashboard | `sidebar-dashboard-*.html` |
| 3 | Settings, Hotkeys, Scripts | `settings-*.html` |
| 4 | Commit window | `commit-remotes-*.html` |
| 5 | Push, Pull, Clone, Manage remotes | `commit-remotes-*.html` |
| 6 | Merge, Rebase (+ todo editor), Cherry-pick, Revert, Reset, Checkout, Rename, multi-branch Delete, Tag | `git-dialogs-*.html` (Rename reuses the generic form sheet in `templates-*.html`) |
| 7 | File history, Blame, Compare, Reflog, Grep, Choose-commit list | `history-blame-*.html` |
| 8 | Repository tools: Submodules, Worktrees, Cleanup, Verify, Archive, Stash, Bisect, Patches | `repo-tools-*.html` |
| 9 | File tree tab (browsing files at a revision) | `repo-tools-*.html` |
| 10 | Blame view, Find-in-list bar, merge-conflict resolver | `history-blame-*.html` |
| 11 | Diff line-staging checkboxes, "Stage N selected line(s)" bar, context +/− controls | `feedback-states-*.html` |
| 12 | Toasts, native alerts, quit guard, error boxes inside dialogs | `feedback-states-*.html` |
| 13 | About, Changelog, Donate, Check for updates, Command log | `feedback-states-*.html` |
| 14 | Empty and loading states | `feedback-states-*.html` |

Same rules as the rest of this folder: nothing here is implemented, everything is built from
`theme.css` tokens/components only (a handful of new component classes were added for this pass — tab
strips, the settings sidebar-list nav row, toasts, spinner/skeleton loading, rebase todo rows, the
merge-conflict block, and the empty-state pattern), and every screen has a light and dark variant.

## Relationship to the shipped code

- `theme.css` is the source for the fallback tokens in `packages/ui-dom/src/skins/mac.css`; the OS's own
  colors win when available (ADR 0017, decision 3).
- The git-domain colors (branches, tags, diff, graph lanes, branch families) are in `packages/tokens`
  (`applyRefinedGitColors`, `classifyBranchFamily` in core). `branch-colors.html`'s prefix families color
  the ref **badges**; the graph **lines** keep the existing distinct-per-lane algorithm
  (`layoutRevisionGraph`), because it guarantees neighboring lanes differ.
- The icon set is generated from `icons-*.html` by `apps/desktop/scripts/mac-design-icons.mjs`
  (`node scripts/gen-mac-icons.mjs`); the test compares every generated file with the design's SVG.
- Where a flow needed data the app did not have (per-file line counts, live progress, hunk discard),
  the data was added to `@gitext/core` first; see `docs/plan/02-mac-native/IMPLEMENTATION.md`.

## Changing the design later

Edit `theme.css` and the affected `.html` pages together, then the matching code in `skins/mac.css`
(controls) or `apps/desktop/src/renderer/mac.css` (screens). Re-record the baselines with
`UPDATE_SNAPSHOTS=1 pnpm --filter @gitext/desktop test:visual` and review the images.
