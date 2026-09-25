# Cloning the Git Extensions UI: study and strategy

- **Source:** `docs/researchs/gitextension_origin_windows/src/app/GitUI` (WinForms, `AutoScaleMode.Dpi`, 96-dpi baseline)
- **Target:** `apps/desktop` renderer + `@gitext/ui-dom` + `@gitext/tokens`
- **Date:** 2026-09-25
- **Question:** can the original UI be cloned fully, and how?

## 1. Answer in one paragraph

About **90% of the UI is mechanically convertible**, because the original is designer-generated and
the `*.Designer.cs` files are a regular, machine-readable description of every form. The remaining
~10% is custom-drawn (revision grid + graph, diff editor, file list, left tree, dashboard) and must be
built by hand. Separately from layout, every form has **code-behind** (event handlers, validation,
service calls) that cannot be generated and is the largest cost. "Fully" is therefore achievable for
structure, text, icons, colors and behavior. It is **not** achievable pixel-for-pixel for native
Windows control rendering, so the target should be a measured tolerance, not identity.

## 2. What the original contains (measured)

| Item | Count | Note |
|---|---|---|
| `*.Designer.cs` (forms + user controls) | 189 | 107 in `CommandsDialogs` (31.5k lines), 23 in `UserControls`, 9 `HelperDialogs`, plus left panel, commit info, editor |
| Settings pages | 26 | `CommandsDialogs/SettingsDialog/Pages` |
| Menu items (`ToolStripMenuItem`) | 407 | plus 103 separators, 43 toolbar buttons, 13 split buttons |
| Labels / Buttons / CheckBoxes / TextBoxes | 375 / 282 / 211 / 137 | standard controls |
| Layout containers | 170 `TableLayoutPanel`, 84 `FlowLayoutPanel`, 67 `GroupBox`, 51 `Panel`, 37 `SplitContainer`, 28 `TabPage` | |
| Also standard | 62 RadioButton, 60 ComboBox, 33 LinkLabel, 15 NumericUpDown, 12 DataGridView | |
| Custom controls | `FileViewer` 16, `FileStatusList` 7, `RevisionGridControl` 4, `CommitSummaryUserControl` 4, `EditNetSpell` 4 | |
| Owner-drawn / custom-paint files | 25 | revision grid columns, `GraphRenderer`, `FileViewerInternal`, `UserRepositoriesList`, `WaitSpinner`, `SplitButton`, push dialog |
| Icons | 259 in `Resources/Icons` | 236 are 16x16 PNG, 15 are 32x32; **raster only, no SVG** |
| Other resources | 502 files in `Resources` | dashboard backgrounds, help images, `ChangeLog.md` |
| Themes | `invariant.css` (89 color classes), `dark.css`, `light+.css`, `dark+.css` | already CSS |
| Translations | 72 `.xlf` files | 36 languages, app + plugins |
| Plugins | 11 (+ `GitUIPluginInterfaces`) | AutoCompileSubmodules, BackgroundFetch, BuildServerIntegration, CreateLocalBranches, DeleteUnusedBranches, FindLargeFiles, GitHub3, Gource, ProxySwitcher, ReleaseNotesGenerator, Statistics |

### 2.1 Why the layout is convertible

The designer output is semantic, not just coordinates. `FormClone.Designer.cs` shows the pattern:

```
tableLayoutPanel1.ColumnCount = 3;
tableLayoutPanel1.ColumnStyles.Add(new ColumnStyle());                          // auto
tableLayoutPanel1.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100F));    // 1fr
tableLayoutPanel1.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 100F));   // 100px
tableLayoutPanel1.Controls.Add(repositoryLabel, 0, 0);
_NO_TRANSLATE_From.Anchor = AnchorStyles.Left | AnchorStyles.Right;             // stretch horizontally
```

| WinForms | CSS |
|---|---|
| `TableLayoutPanel` + Column/RowStyles | `display: grid`, `grid-template-columns: auto 1fr 100px` |
| `FlowLayoutPanel` | `display: flex`, `flex-wrap` |
| `Dock` Top/Bottom/Left/Right/Fill | flex or grid areas |
| `Anchor` | `justify-self` / `align-self`, margins |
| `SplitContainer` (Orientation, SplitterDistance, FixedPanel) | `react-resizable-panels` (already in architect.md) |
| `AutoSize`, `MinimumSize`, `MaximumSize` | `min-content`, `min-*`, `max-*` |
| `TabControl` / `TabPage` | tabs component |

Absolute `Location`/`Size` values are also present, so they can serve as the **golden reference** for
checking the generated CSS layout.

### 2.2 Main window structure (`FormBrowse`)

`ToolStripMain` (about 30 items) above `MainSplitContainer` (left panel fixed) → `LeftSplitContainer`
(horizontal, `RepoObjectsTree` + a fixed lower panel) → `RightSplitContainer` (horizontal) →
`RevisionsSplitContainer` (revision grid + commit info, position configurable: below/left/right).
Tabs below: Commit / File tree / Diff / GPG / Console.

## 3. Where exact cloning stops

| Area | Why not exact | Mitigation |
|---|---|---|
| Native control rendering | Buttons, checkboxes, scrollbars, menus, tabs are drawn by Windows visual styles | A CSS "Windows skin" that matches metrics (1px borders, 23px text boxes, 75x25 buttons) and colors, within a diff tolerance |
| Fonts | Segoe UI does not exist on macOS | Keep the original size metrics (9pt = 12px); use the system UI font stack on macOS |
| DPI | 113 forms use `AutoScaleMode.Dpi` | Design at 1x = 100%, let Chromium zoom handle the rest |
| Icons on HiDPI | 16px rasters blur when scaled | `image-rendering: pixelated` at 2x, or redraw the ~60 most visible icons as SVG later |
| `&` mnemonics in captions (`"&Browse"`) | Windows accelerator keys | Convert to an underlined letter on Windows skin; strip on macOS |
| Scintilla editor | Monaco has different metrics, gutters and selection look | Style Monaco to match; custom blame margin and line-number gutters |
| Owner-drawn grid and graph | Drawn with GDI+ | Canvas port of `GraphRenderer` and the column providers (the lane layout already exists in `core/features/graph`) |
| Menu bar | Windows in-window `MenuStrip` vs macOS top-of-screen menu | Decision needed, see section 6 |

## 4. Proposed pipeline

### Step 1: extractor (`tools/ui-extract`)

Parse each `*.Designer.cs` (regular `obj.Prop = value;` statements, `new X()` declarations,
`Controls.Add`) into a JSON spec per form: control tree, type, name, text, layout, anchors, styles,
tab order, images. Also emit `menus.json` (407 items with name, text, shortcut keys, image, handler
name) and a control-type census so unsupported types fail loudly. Keep original control **names**
(`Ok`, `FromBrowse`, `_NO_TRANSLATE_From`): they are the binding keys and make diffing against upstream
possible when upstream changes.

### Step 2: `@gitext/ui-dom` primitives + Windows skin

Button, CheckBox, RadioButton, TextBox, ComboBox, NumericUpDown, Label, LinkLabel, GroupBox, Grid,
Flow, Split, Tabs, ListView, DataGrid, ToolStrip, MenuStrip, ContextMenu, StatusStrip. Each takes its
metrics and colors from `@gitext/tokens` (extend it with control metrics, not just the 56 `AppColor`s).

### Step 3: runtime `<DesignerForm spec bind>` renderer (recommended) vs code generation

- **Runtime spec:** the JSON is rendered by one component; hand-written code supplies behavior by
  control name (`bind={{ Ok: { onClick }, _NO_TRANSLATE_From: { value, onChange } }}`). Regenerating
  is a data diff, and 189 forms do not become 189 hand-edited `.tsx` files.
- **Codegen:** produces plain TSX but every regeneration collides with hand edits.

Recommendation: runtime spec for layout, hand-written `*.logic.tsx` for behavior.

### Step 4: golden screenshots from the original

Write a small C# harness (in a scratch project, not committed to the app) that instantiates each form
and calls `Form.DrawToBitmap`, saving one PNG per form at 100% and 150% DPI. This **needs a Windows
machine or VM**. Playwright then screenshots the same form in Electron and a pixel-diff report gates
each converted form (per-form tolerance, tracked in a table). Without this step "looks the same" is
opinion.

### Step 5: hand-built custom controls (the real design work)

Ordered by how much of the app depends on them:

1. **Revision grid + graph** (canvas, virtualized; port `RevisionGraphColumnProvider`, `GraphRenderer`,
   ref labels, `MessageColumnProvider`, avatar and build-status columns)
2. **Diff / file viewer** (Monaco skinned to match; blame margin, hunk and line staging gutter)
3. **`FileStatusList`** (grouping, icons, context menu, filter toolbar)
4. **`RepoObjectsTree`** (left panel: branches, remotes, tags, submodules, stashes)
5. **Commit info** panel (rich text with links)
6. **ToolStrip / SplitButton / MenuStrip** with images and shortcut text
7. Dashboard (`UserRepositoriesList`), spell checker (`EditNetSpell`), console (xterm.js)

### Step 6: behavior wiring

Each form's `.cs` code-behind is ported against the services in `@gitext/core`. This is where most of
the ~143k UI lines live, and it depends on services that are still missing (patch/hunk staging,
merge/rebase/cherry-pick, conflict resolution, credential prompt, full 316-key settings; see
`docs/plan/PROGRESS.md`). Conversion of a dialog is cheap only once its service exists.

## 5. Suggested order

| Stage | Deliverable | Gate |
|---|---|---|
| S0 | Extractor + spec schema + census; golden screenshot harness | all 189 forms parse; 189 reference PNGs |
| S1 | Primitives + Windows skin + `DesignerForm`; pilot on `FormClone` (simple), `FormCommit` (complex) | pilots within diff tolerance |
| S2 | `FormBrowse` shell: toolbar, menus, splitters, tabs, persisted layout | shell matches golden |
| S3 | Revision grid + graph, diff viewer, file list, left tree | scrolls 100k commits; visual parity on golden repo |
| S4 | Bulk-convert remaining dialogs, grouped by the service they need | per-dialog diff table green |
| S5 | Settings dialog (26 pages), themes (import `*.css`), i18n (import 72 `.xlf`), hotkeys | settings round-trip with `GitExtensions.settings` |

This is a **UI-parity track that runs across** phases 2 to 6 in `docs/plan`; when the cards are
reconciled, S3 maps to phase 2 (browse), S4 to phases 3 to 5, S5 to phase 6.

## 6. Decisions needed

1. **Fidelity target.** Windows skin on both OSes (looks like Git Extensions everywhere) **or** the same
   layout with a platform-native look on macOS. Recommendation: Windows skin by default, with a native
   option later; the layout spec is the same either way.
2. **macOS menu bar.** In-window menu (faithful) or the native top-of-screen menu built from
   `menus.json`. Recommendation: native on macOS, in-window on Windows.
3. **Reference machine.** Is a Windows machine or VM available to run the screenshot harness? Without
   it the diff gate cannot exist.
4. **Layout strategy.** Runtime spec (recommended) vs code generation.
5. **Icons.** Reuse the raster set as-is now, redraw as SVG later? (GPL-3 is already the project's
   license per `architect.md`, so reuse is allowed.)

## 7. Risks

- **Behavior cost is underestimated.** Layout generation is quick; each dialog's logic and its missing
  service are the schedule.
- **Golden images without Windows.** Cannot be produced on macOS.
- **Skin drift.** A CSS imitation of Windows controls will differ by a pixel here and there; agree on the
  tolerance up front.
- **Upstream changes.** Keeping control names and the extractor lets the spec be regenerated when the
  submodule (`P0-01`) moves.
