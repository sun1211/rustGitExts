# Color schema

GitExt uses the original Git Extensions color schema as it is: the same 53 `AppColor` names, the same
values in the four original themes, the same `colorblind` variation, and the same rules for choosing
which color a branch line gets. Nothing here is a GitExt invention, so a user who knows Git Extensions
sees the colors they know.

Original sources (`$ORIG` = `docs/researchs/gitextension_origin_windows`):
`GitExtUtils/GitUI/Theming/AppColor.cs` (names), `GitUI/Themes/{invariant,light+,dark,dark+}.css` (values),
`GitUI/UserControls/RevisionGrid/Graph/{LaneInfo,RevisionGraphLaneColor}.cs` (lane colors),
`GitUI/UserControls/RevisionGrid/RevisionGridRefRenderer.cs` (ref labels).

## Where things live

| What | Where |
|---|---|
| The 53 names and the values of the 4 themes and the `colorblind` variation | `packages/tokens/src/original-palette.ts`. **Generated**: `python3 packages/tokens/scripts/gen-original-palette.py` reads the original's css files (follows `@import`), so no color is typed by hand |
| Resolving a theme (`light`, `light+`, `dark`, `dark+`) with variations | `resolveOriginalPalette` / `resolveTheme` in `packages/tokens/src/index.ts` |
| CSS variables | `theme.ts` (desktop) writes every original color as `--gitext-app-<kebab-name>` (e.g. `--gitext-app-graph-branch-1`) and the semantic `--gitext-*` tokens derived from them |
| Which theme is active | Settings ▸ Colors ▸ Theme (System / Light / Light+ / Dark / Dark+) and **Colorblind**; System follows the OS; `light+`/`dark+` set the OS appearance to light/dark |
| Lane colors of the graph | `layoutRevisionGraph` in `packages/core/src/features/graph/layout.ts` |
| Dimming of other branches | `packages/core/src/features/graph/relatives.ts` |

The macOS skin (`mac.css`) does **not** override any git-domain color (graph, branches, tags, diff); it only
maps chrome (backgrounds, accent, danger…) to system colors.

## Branch line colors (`LaneInfo`)

- Seven usable colors: `GraphBranch1`..`GraphBranch7`. `GraphBranch8` is declared without a value in every
  theme, so its slot is unused (the old 8th gray was wrong).
- A branch tip starts a new colored line. Its color slot is `hash(commit) xor hash(first parent)` moved on
  until it differs from the colors of the lanes on its left and right.
- A commit continues the color of the line above it; its first parent continues the same color.
- A parent that a merge brings in on a new lane gets a new slot (seed `hash(parent)`), different from both
  neighbors and from the branch it merges into. A lane already waiting for that parent keeps its color.
- The hash is a stable FNV-1a of the id (the original's `GetHashCode` changes every run); a repository
  therefore always looks the same.
- Commits and lines that are not ancestors of HEAD are drawn in `GraphNonRelativeBranch`
  (light `#d3d3d3`, dark `#707070`) when *Draw non relatives graph gray* is on; their row text fades with
  *Draw non relatives text gray*.

## How each color is used

| AppColor | CSS variable | Used for |
|---|---|---|
| `GraphBranch1`–`7` | `--gitext-app-graph-branch-N` | Lane lines and commit nodes |
| `GraphNonRelativeBranch` | `--gitext-app-graph-non-relative-branch` | Lines and nodes of branches that are not HEAD's ancestry |
| `Branch` | `--gitext-app-branch` | Local branch labels |
| `RemoteBranch` | `--gitext-app-remote-branch` | Remote-tracking labels (unless the remote has its own color) |
| `Tag` | `--gitext-app-tag` | Tag labels |
| `OtherTag` | `--gitext-app-other-tag` | Other refs (stash…) |
| `PanelBackground` | `--gitext-app-panel-background` | Window surface in `light+` and `dark+` |
| `EditorBackground` | `--gitext-editor-background` | File/diff viewer |
| `LineNumberBackground` | `--gitext-line-number-background` | Diff line-number gutter |
| `AuthoredHighlight` | `--gitext-authored-highlight` | Rows authored by the configured `user.email` (*Highlight authored revisions*) |
| `Selection` | `--gitext-accent-subtle` | Hover / soft selection |
| `InactiveSelectionHighlight` | `--gitext-accent-inactive` | Selected row while the grid is not focused |
| `HighlightAllOccurences` | `--gitext-highlight-occurrences` | Defined; the viewers do not highlight occurrences yet |
| `DiffSection` | `--gitext-diff-hunk-header-background` | Diff hunk headers |
| `AnsiTerminalGreenBackNormal` / `…ForeBold` | `--gitext-diff-added-background` / `-foreground` | Added lines (as `DiffHighlightService`) |
| `AnsiTerminalRedBackNormal` / `…ForeBold` | `--gitext-diff-removed-background` / `-foreground` | Removed lines |
| `AnsiTerminalRed/Green/Yellow…` (normal) | `--gitext-danger`, `--gitext-success`, `--gitext-warning` | Error, success and warning text |
| All other `AnsiTerminal*` | `--gitext-app-ansi-terminal-*` | Defined for the console/process-output ANSI translation; the process dialog does not render ANSI yet |

Per-remote color: `remote.<name>.color` in the local git config (Remotes dialog ▸ Color), as in the original;
it replaces `RemoteBranch` for that remote's labels.

Ref labels: text is the label color, on a background 8% tinted (fading to 0.8%) when *Fill git ref labels*
is on; otherwise the text is the color darkened by 25% and the background is plain. The frame is the color
mixed toward the window color (17% filled, 50% not).

## Adding or changing a color

1. Do not edit `original-palette.ts`. If the original changed a value, run the generator.
2. To use a color in a style, use `var(--gitext-app-<name>)` or the derived `--gitext-*` token.
3. To add a GitExt-only color, add a semantic key to `APP_COLOR_KEYS` in `packages/tokens/src/index.ts` and give
   it a value in `resolveTheme` for every theme.
4. Verify with `apps/desktop/e2e/graph-highlight.test.ts` and `settings-dashboard.test.ts`.
