# Mac design language for GitExt

What "looks and feels like a Mac app" means concretely for this app, and how each rule maps to code.
Values marked *ref* are approximate reference values for the classic macOS look; the real values are
read from the OS at runtime (§3), so nothing here is hard-coded except fallbacks.

Scope: applies when `data-platform="mac"` and the setting **Interface style = Native**. Classic
(Windows-style) UI stays available and is the default elsewhere.

## 1. Window anatomy

```
┌───────────────────────────────────────────────────────────────────────────────────────────┐
│ ● ● ●  [◧]  my-repo ▾  ⎇ main ▾            [↓ Fetch ▾] [↑ Push] [✓ Commit 3] [▤ Stash ▾]  ⌕ Filter │  ← unified toolbar (title bar), 52 px
├─────────────────┬─────────────────────────────────────────────────────────────────────────┤
│ SIDEBAR         │  Filter bar: branches ▾ · text · path                                   │  ← 30 px, below toolbar
│ (source list,   ├─────────────────────────────────────────────────────────────────────────┤
│  vibrancy)      │  Revision grid (graph, message, author, date, id)                       │
│                 │                                                                         │
│ BRANCHES        ├─────────────────────────────────────────────────────────────────────────┤
│  ⎇ main         │  [ Commit | Diff | File tree ]  ← segmented control                     │
│  ⎇ feature/x    │  details pane                                                           │
│ REMOTES  TAGS…  │                                                                         │
└─────────────────┴─────────────────────────────────────────────────────────────────────────┘
```

| Element | Rule | Implementation |
|---|---|---|
| Title bar | Hidden inset: traffic lights inside the toolbar row; no title text (the repo/branch are toolbar controls) | `titleBarStyle: "hiddenInset"`, `trafficLightPosition {x:16,y:18}` (M2-01) |
| Toolbar | Part of the title bar, 52 px tall, draggable except its controls; left padding 78 px for the traffic lights, removed in full screen | `-webkit-app-region: drag` on the row, `no-drag` on children; `data-window-state="full-screen"` (M0-02, M2-02) |
| Sidebar | Source list on the left, translucent (vibrancy), section headers in small caps gray, disclosure triangles, 24-px rows, monochrome icons; toggled with ⌥⌘S | `vibrancy: "sidebar"` + transparent window background; `[data-platform=mac] .repo-tree` (M2-04) |
| Content | Opaque `control-background`; 1-px separators (no bevels/borders) | tokens (M3-01) |
| Lower pane | Segmented control (Commit · Diff · File tree) instead of a tab strip | `SegmentedControl` in ui-dom (M2-05) |
| Split dividers | 1-px line, 9-px hit area, resize cursor | `SplitContainer` mac variant (M2-05) |
| Window states | Inactive window: toolbar/sidebar dim, selection turns gray (`unemphasized-selected-content-background`) | `data-window-state="inactive"` from `browser-window blur/focus` (M0-02) |
| Full screen | Traffic lights hidden → drop the inset; menu bar auto-hides | `enter-full-screen`/`leave-full-screen` events (M0-02) |
| Size | Default 1280×800 (as today), min 900×560, remembered per launch | M2-01 |
| Title / proxy icon | `setRepresentedFilename(repoPath)`, window title "repo — branch" (VoiceOver, Mission Control) even though hidden | M2-03 |

## 2. Toolbar contents (mac)

Same commands as today's toolbars, regrouped for a unified toolbar.

| Zone | Controls |
|---|---|
| Leading | Sidebar toggle · repository popup (name ▾: recents, Open…, Close) · branch popup (name ▾: branches, New Branch…, Checkout…) |
| Center (flexible) | Operation status text / progress (replaces the status area) |
| Trailing | Refresh · **Fetch/Pull** split button (▾ menu: Pull, Pull merge, Pull rebase, Fetch, Fetch all, Fetch and prune) · **Push** (badge ↑n) · **Commit** (badge count) · **Stash** split · Show in Finder · Terminal · filter search field |
| Second row | Filter bar: branches mode, text filter kind, path filter, advanced filter, reset (as the current filter toolbar) |

Buttons are icon-only with tooltips and accessible names; text labels appear for Commit/Push/Pull.
Scripts toolbar items join the trailing zone (overflow `»` menu when narrow).

## 3. Colors

**Principle G3: ask the OS.** Main reads `systemPreferences.getColor(name)` for the semantic colors
below plus `getAccentColor()`, sends them to the renderer as CSS custom properties on `:root`, and
refreshes them on `nativeTheme "updated"` and `accent-color-changed`. `nativeTheme.themeSource` is set
from the app's theme setting (`system | light | dark`), so native menus, scrollbars and form controls
follow it too.

| CSS token | macOS source (`getColor` name) | Use | Fallback *ref* light / dark |
|---|---|---|---|
| `--c-label` | `label` | primary text | rgba(0,0,0,.85) / rgba(255,255,255,.85) |
| `--c-label-secondary` | `secondary-label` | secondary text, hints | rgba(0,0,0,.50) / rgba(255,255,255,.55) |
| `--c-label-tertiary` | `tertiary-label` | disabled, placeholders | rgba(0,0,0,.25) / rgba(255,255,255,.25) |
| `--c-window` | `window-background` | window/toolbar background | #ececec / #323232 |
| `--c-content` | `control-background` | lists, grid, text fields | #ffffff / #1e1e1e |
| `--c-separator` | `separator` | 1-px lines | rgba(0,0,0,.10) / rgba(255,255,255,.10) |
| `--c-control` | `control` | button face | #ffffff / #4a4a4a |
| `--c-selection` | `selected-content-background` | selected row (active window) | accent |
| `--c-selection-text` | `selected-menu-item-text` | text on selection | #ffffff |
| `--c-selection-inactive` | `unemphasized-selected-content-background` | selected row, inactive window | #dcdcdc / #464646 |
| `--c-accent` | `getAccentColor()` | buttons, focus, checkboxes | #007aff |
| `--c-link` | `link` | links | #0068da / #419cff |
| `--c-focus` | `keyboard-focus-indicator` | focus ring (3 px, 50 % accent) | accent @ 50 % |
| `--c-find-highlight` | `find-highlight` | search matches | #ffff00 |

Semantic **git colors** (added/deleted/modified, graph lanes, ref labels, diff background) keep their
own palette in `@gitext/tokens` but get mac-tuned variants for both appearances (M3-05), because
system colors do not define them.

`::selection` uses `selected-text-background`. Transparency: sidebar uses vibrancy; if
`prefers-reduced-transparency` is set (or `nativeTheme.prefersReducedTransparency`) it becomes solid
`--c-window`.

## 4. Typography

| Role | Spec |
|---|---|
| UI font | `-apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", sans-serif`; **13 px** body, 11 px secondary/captions, 12 px sidebar rows and table cells, 15–17 px dashboard titles |
| Monospace | `ui-monospace, "SF Mono", Menlo, monospace`, 12 px for diff/blame/log/hashes |
| Weights | Regular body, Semibold for sidebar section headers and selected current branch, no all-caps except sidebar section headers (11 px, tracking +0.4 px, `secondary-label`) |
| Rendering | `-webkit-font-smoothing: antialiased`, `text-rendering: optimizeLegibility`; tabular numerals for counts/dates (`font-variant-numeric: tabular-nums`) |
| Sentence case | Labels use macOS sentence/title-case (`Show in Finder`), ellipsis `…` only when a dialog follows |

## 5. Controls

Skin overrides under `[data-platform="mac"]` in `@gitext/ui-dom` (M3-03). Component APIs do not change.

| Control | Mac behavior |
|---|---|
| Button | 22-px height (toolbar 28), radius 6, 1-px hairline border + subtle shadow, `--c-control` face; **default button** is filled with `--c-accent` and white text; pressed darkens; disabled uses `tertiary-label`; icon buttons borderless until hover |
| Split button | Button + attached chevron segment with a native-looking popup |
| Text field | 22-px height, radius 5, inset hairline, focus ring 3 px `--c-focus`; search variant with magnifier and clear ✕ |
| Select / combo | Chromium renders native `<select>` popups on macOS; keep them, skin the closed state as a pop-up button |
| Checkbox / radio | Native appearance via `accent-color: var(--c-accent)`; label 13 px; group label to the left, aligned column |
| Switch | Not used for git options (they are checkboxes); allowed for on/off settings pages if needed |
| Segmented control | New component for 2–4 mutually exclusive options (lower pane tabs, pull mode merge/rebase/fetch-only, cone mode) |
| Tabs | Segmented control (top-level) or toolbar-style tabs; settings dialog uses a **sidebar list** instead of a tree strip |
| Group box | No border; a bold 13-px header above the block and a 12-px gap (macOS form style); use a separator line between sections |
| Form layout | Labels right-aligned in a fixed-width column, controls left-aligned, 8-px row gap; hints in `secondary-label` below the field |
| List/table/tree | 22–24-px rows, no gridlines, header row 22 px with `secondary-label` text and a bottom separator, selection `--c-selection` (gray when inactive), alternate-row tint optional (setting) |
| Tooltip | Chromium/native tooltip via `title`; no custom tooltips |
| Badge | Rounded pill, 11 px, `secondary-label` on `--c-content`; accent when actionable (ahead/behind) |
| Progress | Native-looking indeterminate bar/spinner; determinate bar 6 px |
| Scrollbars | Chromium uses the macOS overlay scrollbars automatically; do not restyle |
| Focus | System focus ring (`--c-focus`), never the Windows dotted outline |

## 6. Icons

| Rule | Detail |
|---|---|
| Set | Monochrome template icons (decision Q2: Lucide, ISC license), 16 px in lists/sidebar, 18 px in the toolbar, stroke 1.5, `currentColor` so they follow tint/selection/disabled/dark mode |
| Mapping | A table original-icon-name → mac-icon-name in `apps/desktop/src/renderer/icons.ts` (M3-04); missing names fall back to the classic colored icon so nothing renders empty |
| Semantic color | Only ref/branch/status glyphs may carry color (added green, deleted red, conflict orange) via tokens, not baked into SVG |
| App icon | macOS-style squircle `.icns` with all sizes (16…1024 @1x/@2x) (M5-01, human asset) |
| Attribution | Record the icon set and license in `NOTICE` |

## 7. Dialogs and sheets

| Kind | Mac presentation |
|---|---|
| Alert / Confirm (yes/no, destructive) | **Native message sheet** (`dialog.showMessageBox(win)`): app icon, bold message, informative text, buttons right-to-left with the default rightmost; destructive action is never the default; Esc/⌘. cancels; optional "Don't ask again" checkbox mapped to Settings → Confirmations (M4-02) |
| Prompt (single text) | In-window sheet (Electron has no native text-input sheet) styled like NSAlert with an accessory field (M4-03) |
| Simple forms (create branch, rename, tag, remote…) | **Sheet**: slides from the toolbar edge, no title bar/× , modal to the window, primary button rightmost and accent-filled, Cancel to its left, ⏎ = default, Esc and ⌘. = cancel (M4-03) |
| Big tools (commit, rebase editor, settings, stash, history, blame, compare, command log) | Regular **window-modal panel or sheet with a title**, resizable, positions remembered. Settings uses a sidebar list layout. Command log stays a non-modal utility window |
| Process/progress | Sheet with progress bar, live log (collapsible "Show details"), Stop button |
| File/folder pickers | Native `showOpenDialog(win)` as a sheet, `createDirectory` allowed, default `~/Developer` if it exists (M4-05) |
| Small pickers (branch/commit selectors) | Popover anchored to the button (M4-04) |
| Button order | `[Help?]  ····  [Cancel] [Primary]`; destructive primary uses red text/fill only in confirmation sheets |

Keyboard: Esc and ⌘. cancel; ⏎ default; ⌘⏎ commits/accepts in multi-line contexts; Tab cycles
controls; full keyboard access respected.

## 8. Context menus

Native `NSMenu` via Electron `Menu.popup` (M4-01): system font/animation, template icons optional,
checked items with ✓, submenus, separators, disabled items, VoiceOver support, and the system adds
Services. Same `MenuEntry` model as the in-window popups, so the left-panel, grid, file-list, tree and
commit-info menus need no separate definitions.

## 9. Motion

| Where | Motion |
|---|---|
| Sheets | 200 ms slide/fade from the toolbar edge |
| Popovers/menus | native |
| Sidebar toggle | 180 ms width transition |
| Row insert/remove | none (performance on big lists) |
| Reduced motion | `prefers-reduced-motion` removes slides and transitions (M3-07) |

## 10. macOS behaviors checklist

| Behavior | Note |
|---|---|
| ⌘Q, ⌘W, ⌘H, ⌘M, ⌘, work as in any Mac app | menu roles + M1 |
| Closing the window keeps the app running; Dock click reopens (already true) | M5-02 |
| Drag a folder onto Dock icon or window opens it as a repository | M4-06, M5-03 |
| Dock menu lists recent repositories; badge shows changed-file count (setting) | M5-02 |
| Right-click / ⌃-click / two-finger tap opens context menus everywhere | M4-01 |
| Trackpad smooth scrolling, no rubber-band on chrome, pinch does not zoom | M3-06 |
| Text: spell check in commit messages, no smart-quote substitution in code fields | M3-06 |
| Space on a selected file → Quick Look | M4-07 |
| Notifications when a long operation finishes in the background | M5-07 |
| Passwords in Keychain via git's `osxkeychain` helper, prompt only when missing | M5-06 |
| Follows system appearance live (light/dark/accent/contrast/reduced motion/transparency) | M3-02 |

## 11. Accessibility

- Native menu bar and context menus give VoiceOver and ⌃F2 for free.
- Every icon-only control has an accessible name and tooltip; roles for toolbar (`toolbar`), sidebar
  (`tree`/`outline`), grid (`grid`), segmented control (`tablist`).
- Focus order: toolbar → sidebar → grid → details; ⌃F7/Full Keyboard Access tested.
- Contrast ≥ 4.5:1 for text in both appearances and with "Increase contrast" (`prefers-contrast`).
- Reduced motion and reduced transparency honored.
- Verified in M6-05 with a written VoiceOver script.
