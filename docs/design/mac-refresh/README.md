# GitExt macOS design refresh — static screens

Design-only export. **Nothing here is implemented in the app yet.** These are plain, self-contained
HTML files (no build step, no framework) rendering the same screens reviewed on the design canvas, so
they can be opened directly in a browser and edited/diffed like any other file in the repo.

Open `index.html` for a linked index of every screen.

## What's here

- `theme.css` — the shared token/component stylesheet every screen links to. This is the single
  source of truth for the palette, type scale and component styles shown; edit it and every screen
  picks the change up on reload.
- `main-*.html`, `window-*.html`, `diff-*.html`, `dialogs-*.html` — the four "real" screens (overview,
  main window, diff + file tree, sheets/warnings), each in a `-light` and `-dark` variant.
- `sidebar-dashboard-*.html`, `settings-*.html`, `commit-remotes-*.html`, `git-dialogs-*.html`,
  `history-blame-*.html`, `repo-tools-*.html`, `feedback-states-*.html` — the areas that previously had
  no design pass (see "Newly covered areas" below), each in a `-light` and `-dark` variant.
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

The app already has a real, tested, ported-from-`$ORIG` branch/graph color system
(`packages/core/src/features/graph/layout.ts`'s `pickLaneColor` — a deterministic, hash-seeded color
per lane that's always kept distinct from its neighbors; `docs/color-schema.md` covers the ref-badge
side). `branch-colors.html`'s prefix-based scheme is a **different, competing idea**, not a drop-in
replacement:

- Applying it to ref **badges** (sidebar rows, grid pills, details pane) is additive and safe — badges
  always carry the branch name as text, so two same-family badges stay unambiguous.
- Applying it to graph **lines** would give up the existing algorithm's one guarantee — that
  neighboring lanes are always visually distinct — since two sibling `feature/*` branches would share
  the same purple.

Recommended hybrid (see the banner on `branch-colors.html`): family color for badges, keep the
existing distinct-per-lane algorithm for graph lines, fall back to the existing 8-color lane palette
for any branch name that matches no known prefix. This needs a decision before it's built — see the
open question noted in chat / an ADR if adopted.

## Next steps toward real implementation

1. Reconcile `theme.css`'s tokens into `packages/tokens` and `packages/ui-dom/src/skins/mac.css`
   (values only — the mac skin already reads system colors first, these are the fallbacks and the
   git-domain colors).
2. Decide the branch-color-by-prefix question above; if adopted, add a pure `classifyBranchFamily`
   function to `packages/core` (data-only palette stays in `packages/tokens`), tested, and wire it into
   ref-badge rendering.
3. Regenerate the mac template icon set (`apps/desktop/scripts/gen-mac-icons.mjs`) to cover the new
   names in `icons.html` that aren't in the current 130-icon set.
4. Work through `docs/plan/02-mac-native/phase-m3-visual-language.md`'s cards for the rest (revision
   grid/graph/diff styling, control skins) against these screens, updating visual-regression baselines
   as each lands.
