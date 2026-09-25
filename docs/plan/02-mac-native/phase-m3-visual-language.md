# Phase M3: Visual language (system colors, type, controls, icons, motion)

**Goal:** the app uses the OS's colors and appearance, macOS typography and control styling, template
icons, and honors the user's accessibility settings, live.

**Gate:**
- Screenshot baselines (light, dark, high-contrast) for: dashboard, browse window, commit dialog, settings, a confirm sheet, a context menu (renderer-drawn parts). Reviewed by the owner.
- Live switch of light/dark and accent color updates the window without reload (manual + unit test with a fake platform emitter).
- Windows/Linux screenshots unchanged.

**Waves:** **A:** M3-01 · **B:** M3-02, M3-03, M3-04, M3-06 · **C:** M3-05, M3-07.

Depends on M0-02. M3-01 should land early because M2 and M4 consume its tokens.

---

### M3-01 · System color provider and mac tokens
- **Lane:** DESK + DATA + UI · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M0-02 · **Unblocks:** M3-02..M3-05, M2-*, M4-03 · **Parallel-safe with:** M3-06
- **Read first:** `design-language.md` §3; `packages/tokens/src/index.ts`; `renderer/theme.ts`; Electron `systemPreferences.getColor`, `getAccentColor`.
- **Creates / modifies:**
  - `main/system-colors.ts`: `readSystemColors(): SystemColors` for the token table (label, secondary/tertiary label, window-background, control-background, separator, control, selected-content-background, unemphasized-selected-content-background, link, keyboard-focus-indicator, find-highlight, accent); each value converted to `rgba()`; unknown names are skipped.
  - `packages/tokens`: `MAC_FALLBACK_TOKENS` light and dark (the "ref" values in the design doc) and `toMacCssProperties(systemColors, fallback)`.
  - `renderer/theme.ts`: on mac/native applies system colors through CSS custom properties (`--c-*` and the existing `--gitext-*` names mapped to them so old CSS keeps working); on other platforms behaves as today.
  - `platformChanged` carries `systemColors`.
- **Steps:**
  1. Probe test (macOS only): a script prints every `getColor` name for light and dark to `docs/plan/02-mac-native/system-colors-probe.md` (values used to tune fallbacks).
  2. Implement provider + token mapping; unit test the mapping with fake color data and with missing names (fallback used).
  3. Map git-domain tokens (ref labels, graph lanes, diff add/del) to mac-tuned palettes for light/dark (M3-05 refines).
- **Acceptance:**
  - [ ] Changing macOS accent color and appearance updates `--c-accent`, `--c-selection`, `--c-window`, … live.
  - [ ] Every `--gitext-*` token used by existing CSS still resolves (no missing variable; a test scans the CSS for undefined variables).
  - [ ] Windows/Linux still use the static tokens.
- **Verify:** `pnpm --filter @gitext/tokens test`; manual live switch.
- **Out of scope:** component restyling (M3-03).

### M3-02 · Native appearance: `nativeTheme`, contrast, motion, transparency
- **Lane:** DESK + UI · **Size:** S · **Agent fit:** local-mac
- **Depends on:** M0-02, M3-01 · **Unblocks:** M3-07, M6-05 · **Parallel-safe with:** M3-03
- **Read first:** `renderer/theme.ts`, settings `appearance.theme`; Electron `nativeTheme` (`themeSource`, `shouldUseHighContrastColors`, `prefersReducedTransparency`).
- **Creates / modifies:** main sets `nativeTheme.themeSource` from the theme setting (`system|light|dark`) on start and on `settingsChanged`; `PlatformInfo` exposes contrast/motion/transparency; renderer sets `data-reduced-motion|transparency|contrast`.
- **Acceptance:**
  - [ ] Setting Theme = Dark makes native menus, scrollbars, form controls and the window frame dark, regardless of system setting; System follows macOS.
  - [ ] High contrast bumps separators and disables vibrancy.
- **Verify:** unit test for the settings → `themeSource` mapping; manual.
- **Out of scope:** new themes.

### M3-03 · Control skins for the mac platform (ui-dom)
- **Lane:** UI · **Size:** L · **Agent fit:** local-mac
- **Depends on:** M3-01 · **Unblocks:** M4-03 · **Parallel-safe with:** M3-04, M3-06
- **Read first:** `design-language.md` §5; `packages/ui-dom/src/{controls,list-box,tree-view,virtual-grid,tab-control}.tsx`, `styles.css`.
- **Creates / modifies:** `packages/ui-dom/src/skins/mac.css` (imported from `styles.css`), selectors under `[data-platform="mac"]`: Button (default/primary/danger/flat/icon), TextBox/TextArea/NumberBox/search, Select, CheckBox/Radio (`accent-color`), GroupBox (header + separator), FormRow (right-aligned label column), ListBox/Grid/Tree rows and headers, Badge, Progress/Spinner, Banner (inline notice style), focus ring; new `SegmentedControl` (from M2-05) styles.
- **Steps:**
  1. One rule set per control with a comment listing the macOS behavior it mimics; no `!important`.
  2. A dev-only route `#/kitchen-sink` (not shipped in packaged builds) that renders every control state for both appearances; screenshot baselines from it.
  3. Verify keyboard focus visibility, disabled and pressed states.
- **Acceptance:**
  - [ ] Kitchen-sink route baselines reviewed and accepted (light/dark).
  - [ ] No layout regressions in existing dialogs (e2e green; check the layout spot list in the checklist §24).
  - [ ] Windows/Linux unaffected (skin file only matches `data-platform=mac`).
- **Verify:** component tests + screenshots; `pnpm lint:render`.
- **Out of scope:** dialog/sheet presentation (M4-03).
- **Notes:** hot file: `packages/ui-dom/src/styles.css` (import line only).

### M3-04 · Template icon set and platform icon resolution
- **Lane:** UI + DATA · **Size:** L · **Agent fit:** any (owner picks the set, Q2)
- **Depends on:** M0-01 · **Unblocks:** M2-02, M2-04 · **Parallel-safe with:** M3-03
- **Read first:** `renderer/icons.ts`, `packages/ui-dom/src/icon.tsx`, `renderer/assets`; the checklist §24 (icon coverage).
- **Creates / modifies:** `apps/desktop/src/renderer/assets/icons-mac/*.svg` (or a package import), `icons.ts` mapping table `classicName → macName`, `Icon` resolves by platform with fallback to classic; SVGs use `currentColor`; `NOTICE` entry; a test listing every icon name used in menus/toolbars/tree/dialogs and asserting a mac mapping or an explicit "keep classic" exception.
- **Steps:**
  1. Inventory used icon names (script over the source).
  2. Map to Lucide (or the chosen set); draw missing ones as SVG in the same stroke style.
  3. Colored semantic glyphs (added/deleted/conflict, ref/branch types) use token colors via CSS, not SVG fills.
  4. App icon is separate (M5-01).
- **Acceptance:**
  - [ ] No missing/blank icon on mac (test + kitchen-sink page shows all).
  - [ ] Icons follow text color, selection, disabled, dark mode.
  - [ ] License recorded.
- **Verify:** unit test for the mapping; screenshots.
- **Out of scope:** changing classic icons.

### M3-05 · Revision grid, graph and diff styling for mac
- **Lane:** UI · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M2-05, M3-01, M3-03 · **Unblocks:** — · **Parallel-safe with:** M3-07
- **Read first:** `renderer/browse/revision-grid/*`, `browse/diff/*`, `packages/core/src/features/graph` colors, `design-language.md` §5.
- **Creates / modifies:** row height 22–24, header 22 px, hairline separators, selection colors per window state, ref label pills (local/remote/tag/current) with mac-tuned colors in both appearances, graph lane palette tuned for light/dark, diff add/delete backgrounds and word-level highlights tuned, monospace 12 px SF Mono, artificial rows styling, avatar 20 px rounded.
- **Acceptance:**
  - [ ] Contrast of every text/background pair ≥ 4.5:1 in light and dark (a script computes it from the token table).
  - [ ] Graph and diff remain legible on the fixture repo screenshot in both appearances.
- **Verify:** screenshots; contrast script in CI.
- **Out of scope:** graph algorithm.

### M3-06 · Typography and web-view behavior resets
- **Lane:** UI · **Size:** S · **Agent fit:** local-mac
- **Depends on:** M0-02 · **Unblocks:** — · **Parallel-safe with:** M3-01
- **Read first:** `renderer/styles.css` (font vars), `research-current-state.md` F22, F26; `design-language.md` §4.
- **Creates / modifies:** font stack and sizes for mac, `font-variant-numeric: tabular-nums` for counts/dates/hashes, `overscroll-behavior: none`, `webContents.setVisualZoomLevelLimits(1, 1)`, `-webkit-app-region` defaults, chrome `user-select: none` and `cursor: default` (keep selectable text in message, diff, blame, log), native spell check on commit message and notes with smart quotes/dashes disabled in code-like fields (`spellcheck`, `autocorrect="off"`, `autocapitalize="off"`).
- **Acceptance:**
  - [ ] No rubber-band on toolbars/sidebar; pinch does not zoom; text in commit info, diff and message is selectable and copyable; misspelled words underlined only in message fields.
- **Verify:** e2e checks attributes; manual.
- **Out of scope:** colors.

### M3-07 · Motion and accessibility media features
- **Lane:** UI · **Size:** S · **Agent fit:** any
- **Depends on:** M3-02 · **Unblocks:** M4-03 · **Parallel-safe with:** M3-05
- **Read first:** `design-language.md` §9; existing CSS transitions.
- **Creates / modifies:** motion tokens (`--dur-sheet:200ms`, `--dur-sidebar:180ms`), sheet/popover/sidebar transitions, `@media (prefers-reduced-motion: reduce)` and `[data-reduced-motion]` overrides, `prefers-reduced-transparency` and `prefers-contrast` rules (solid backgrounds, stronger separators).
- **Acceptance:**
  - [ ] With reduced motion on, no transition or animation runs (test asserts computed `transition-duration: 0s` on sheet and sidebar).
  - [ ] Reduced transparency removes vibrancy dependence (solid backgrounds).
- **Verify:** component/e2e computed-style tests.
- **Out of scope:** new animations beyond the table.
