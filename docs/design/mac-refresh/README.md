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
- `flow-gaps-*.html` — audited against the shipped app, not just the other screens: for each flow that's
  missing or structured differently from this refresh (a dialog layout, a badge that isn't shown, a
  popover's field styling), a side-by-side "current app" vs. "proposed" mock, built only from
  `theme.css` tokens/classes. The note under each names what's safe to restyle vs. what needs a data
  change first (e.g. per-file diff stats). Tagged `Done` once shipped, so this stays the historical
  record of the full audit rather than only a to-do list.
- `missing-flows-*.html` — the same 4 outstanding items from `flow-gaps-*.html`, pulled out on their
  own (destructive confirm dialog, progress-bar sheet, changed-file-tree stats, revision-picker
  summary card) with a "Where" note naming the exact file/component each one touches. This is the
  current implementation punch list; check it before `flow-gaps-*.html` when picking up work.
- `components-*.html`, `templates-*.html`, `icons-*.html` — reference sheets: every control in every
  state, the reusable shell each sheet/popover/menu/row is built from, and the full SVG icon set.
- `colors.html` — every `--token` in `theme.css`, light and dark side by side, swatch-driven from the
  live CSS variable (not redrawn), grouped the way a developer would consume it.
- `branch-colors.html` — **proposed, not decided.** A Material-Design-derived palette keyed to branch
  name prefix (`main`/`develop`/`feature/*`/`release/*`/`hotfix/*`/`bugfix|fix/*`/`chore/*`/
  `refactor/*`/`docs/*`), adapted to this app's light/dark tokens.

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
