# UI parity status (Rust app vs Electron native pictures)

One row per card of `PLAN.md`. DONE needs: tests written first (red kept), implementation, `cargo xtask parity` verdict, the
evidence picture looked at, break-it run and restored, one commit. Last update: 2026-12-19, macOS arm64, mac-primary.

| Card | Status | Evidence |
|---|---|---|
| UI-K1 tokens, fonts, icons | **DONE** | Commit `541007d`. 18 kit tests (tokens re-read from the snapshot, fonts, icons); the translucent-token bug found later in UI-S5 (see below) is fixed in the same module |
| UI-S5 dashboard (state 001) | **DONE for 001** | `cargo xtask parity`: `001-dashboard-empty size ok, layout ok recall 97 % precision 96 % rows 12/12`. Pixel probes against the Electron picture: card border `(230,234,238)` on all four sides, divider `(230,234,238)` at x=988, button borders at y=147, label/title/hint text rows equal (see below). 1.04 % of pixels differ by more than 24/255 (glyph shapes) |
| UI-S1 browse frame + native toolbar | **DONE for the strip (0,0 1280×52)**; PARTIAL for states 002/003 | Layout suite: all 18 toolbar test ids of `003-…layout.json` within 1 px in the live app (`ui_s1_01`), pills show `demo-repo` / `main` and Commit counts 2 (`ui_s1_02`); 8 unit tests of the pure `slots()` geometry compare every rect with the dump. Pixel probes equal the reference: window bg `(246,248,250)`, hairline y=51, both dividers `(226,231,236)`, Commit fill `(9,105,218)`, Push/search/Fetch-divider borders `(209,217,224)`. 5.00 % of the strip's pixels differ by >24/255 (glyph shapes). `cargo xtask parity` 003: recall 19 %, precision 62 % (the body below the strip is still the classic grid) |
| UI-S2 left panel | **DONE for the panel (0,52 260×721)**; PARTIAL for states 002/003 | 12 model tests (`sidebar_model`: ids, grouping, search, hidden categories, tracking badges, worktrees/stashes/submodules), 7 kit tests (`sidebar` geometry from `mac.css` + picture probes, colours, ellipsis, dashed outline), 7 panel tests (every region equals its rect in the `003` dump: panel, tab list, tree, footer, 6 toggles, empty-row button; tree flow), 3 window tests, and e2e `layout` `ui_s2_01..05` (9/9 in the live app, 3/3 runs). Pixel probes equal the reference: search border `(209,217,224)`, divider `(226,231,236)`, tab shadow `(233,235,237)`, footer toggle fill `(222,234,246)` vs `(222,234,247)`, current row `(222,233,246)` vs `(221,234,247)`. Ink extents of icons, chevrons, tab elements and both buttons are identical to the pixel. `cargo xtask parity` 003: recall 19 % → 36 %, precision 62 % → 71 %, rows 21/28; 002: recall 17 % → 34 %, precision 64 % → 75 %. 4.57 % of the panel's pixels differ by >24/255 (text) |
| UI-S3 revision grid + graph | **DONE for the grid (261,52 1019×420), its rows, tints, graph and selection in the demo repository**; PARTIAL for states 002/003/007 (see "UI-S3 detail") | 12 model tests (`grid_model`: row plan, relative dates, pills, ahead/behind, dimming, authored), 14 painter tests (`graph_paint`: port of `graph-cell.tsx` incl. the pseudo-row lanes' HEAD relativity), 7 kit tests (`grid_cells`: a 50×18 tag pill within 1 px of the dump), 8 grid tests (geometry, tints, grid height, splitter), 1 request test (`the_history_is_requested_with_the_grids_default_query`), 1 refs test (`userEmail`), 1 fixture test, and e2e `layout` `ui_s3_01..03` (grid + 8 row rectangles vs the `003` dump; row tints, header rule, split handle and lower-area pixels vs the `002`/`003` pictures; stash order, click and ArrowDown selection) — layout 12/12, 3/3 runs. `cargo xtask parity`: 002 recall 34 % → **72 %**, precision 75 % → **90 %**, rows 23/31; 003 36 % → **66 %**, 71 % → 79 %, rows 23/28; 007 83 %/89 %; 001 unchanged (97 %/96 %). Row tints equal the reference within 1 level at all nine rows; header rule `(230,234,238)` and split handle `(230,234,238)` equal |
| UI-S4 lower pane | **DONE for the pane (261,473 1019×300), its tab strip, the Commit tab, the Diff tab's list/toolbar/empty states and the File tree tab, with real data in the demo repository**; PARTIAL for states 004–006 (see "UI-S4 detail") | 3 kit tests (`segmented_tabs`: tab widths 93/67/95 and the Unified/Split group 71/53 in a 130×30 track from the dump, track padding and gaps), 8 `lower_model` tests (en-US full date incl. noon/midnight/zone shift, children scan, authored/committed header, chip lengths, message split, truncated preview, uncommitted text, tab ids), 6 `diff_model` tests (status naming/letters/tones/icons, path split, filter, patch line kinds, context buttons), 3 `file_tree_model` tests (folders first, nesting, loading), 1 primary-row test, 1 pane-geometry test, and e2e `layout` `ui_s4_01..04` (the dump's rectangles for `lower-tabs`, the 3 tabs, `commit-info` + e-mail, hash chip, message card and refs row; the Diff tab's 12 rectangles; the File tree's toolbar/tree; and real behaviour: root listing `src`, `README.md`, `src` opens with ArrowRight, `app.ts` shows `export const a = 1;`) — layout 16/16, 3/3 runs. `cargo xtask parity`: 004 recall 94 % / precision 90 %, 005 95 % / 91 %, 006 95 % / 90 %; 003 66 % → **86 %**, 002 72 % → **93 %**, 007 87 %. Parity verdict stays "layout differs" for the reasons listed below |
| UI-S6 toolbar popovers (states 010/032, 011/026, 025) | **DONE for the three popovers' boxes, rows, shortcuts, search field and behaviour on the demo repository**; PARTIAL for the states as whole pictures (see "UI-S6 detail") | 8 kit tests (`popover_menu`: sizes 240×77 / 230×297 / 180×90 from the rows, placement incl. the 8 px slide at the right edge, row rectangles of dump `011`, shortcut → key icons, 11 px advance, opaque fill), 1 kit test per shared change (held pill, focus ring colours, shadow token), 5 `browse_filter` tests (`to-revision-filter.ts`), 9 `popovers` model tests, and e2e `layout` `ui_s6_01..06`: dump rectangles of 3 popovers (`popover`, search input, 9 + 3 + 3 rows), behaviour on the demo repository (list, search, Escape, scope row reloads the grid and drops the stash commit row, checkout, dashboard, switching to another recent repository) and pixels vs picture `011` (fill, focus ring, shadow, 5 label rows) — layout 22/22, 3/3 runs. `cargo xtask parity`: 010 recall 75 % / precision 56 %, 011 76 % / 65 %, 025 69 % / 50 % (026 and 032 are the same openers); popover interiors measured against the pictures: label ink rows equal on 4 of 5 labels (1 px on `feature/login`), x within 1 px. 001–007 unchanged |
| UI-S7 toolbar states 009, 012-016, 021, 030, 033 | **DONE for the sidebar-hidden layout, the filter field's focus ring and toggles, Smart mode and the Refresh jump to HEAD in the demo repository**; PARTIAL for the states as whole pictures (see "UI-S7 detail") | 5 kit/toolbar unit tests (hint per mode, Regex off+disabled in Smart, focus-within rule, 40 % faded ink = 190, on-chip accent border), 3 grid tests (`HeadJump`: waits for the newer page, leaves a moved selection, no HEAD row), and e2e `layout` `ui_s7_01..03`: dump `009` rectangles (hidden panel), 11 field-edge probes for the ring (012, 016, 021), 11 chip probes, chip label columns/ink vs picture, dimmed `.*` ink, HEAD row colour after Refresh. `cargo xtask parity`: 009 recall 96 % / precision 91 %, 012-016 96/91, 021 88/83 → **96/91**, 025 88/85 → 95/91, 026 90/86 → 96/92, 030 88/83 → 96/91, 032 88/85 → 95/91, 033 88/83 → 96/91; 001–007 unchanged (97/96, 93/89, 86/82, 94/90, 95/91, 95/90, 87/88) |
| UI-S8 grid row context click (state 008) | **DONE for the selection rule; the menu itself (native, not in the picture) is NOT STARTED** | 2 unit tests (`context_selection` outside/inside the selection), e2e `layout` `ui_s8_01` (007 tints → right click on row 0 → 008 tints → right click again unchanged), break-it red `row 0 tint at (806,98): Rust [241, 246, 253], Electron [223, 235, 250]`; `cargo xtask parity` 008: recall 95 % / precision 90 % (the reference's left panel is black in that picture: the capture was taken with the OS menu open) |
| UI-S10 dashboard recent row (state 040) | **DONE for the row of one recent repository** (icon, name, caption, chevron, favourite control); `~` for the home folder, the branch in the caption and the missing-folder row are NOT STARTED | 7 `dashboard` model tests (caption per elapsed time, icon per favourite flag, accent only on the first listed folder, star opacity, star name), e2e `layout` `ui_s10_01..03`: `dashboard-repo` 61,181 897×44 and `dashboard-favorite` 906,192 22×22 against dump `040`, ink boxes of icon, name, caption and chevron against picture `040`, behaviour (the star toggles the favourite without opening, the row opens). `cargo xtask parity`: 040 recall 95 % / precision 90 % (94 / 90 before; the rest is the temporary path text and the known heavier button labels), 001 unchanged 97 / 96 |
| UI-S11 panel dialog + Push dialog (states 019, 028) | **DONE for the dialog as photographed (Remote target, branch tab, nothing typed) and for its behaviour on the demo repository**; the Push tags / Push multiple branches bodies, the confirmations, "Manage remotes" and a plain Force push are NOT STARTED (see "UI-S11 detail") | 11 `push_dialog` model tests (default remote, target follows the branch, empty destination, command parameters, force refusal, other tabs, field enabling, tab index, options label, option fields, content height), 5 kit tests for `panel` (rects from the dump, title group centre 642, thumb), 2 for `form` (tab width = label + 48, disabled fill), e2e `layout` `ui_s11_01..05`: 11 rectangles vs dump `019`, 37 pixel probes + 24 ink boxes vs picture `019`, behaviour (opens filled with the keyboard in the first field, modal, Cancel/Escape/×, radios, lists, tabs, options, three refusals, a real push reaches the bare remote by button and by Enter, a changed target name creates that branch). `cargo xtask parity`: 019 recall 98 % / precision 95 % rows 12/12, 028 98 % / 94 % rows 13/13 (no picture before); 017/027/001 unchanged. 14 break-its red and restored (list in E2E-REPORT) |
| UI-S12 Create-new-repository sheet (state 037) | **DONE for the sheet as photographed (empty form, Create disabled) and for its behaviour**, reached from the dashboard's "Create Repository…" only; **NOT STARTED**: Browse (no way yet to hand a picked folder back to a dialog), the red border of an invalid name, the busy look while `git init` runs, a File menu / ⌘N entry (see "UI-S12 detail") | 5 `init_dialog` model tests (preview line texts, detected name vs typed name, Create needs a place and is bare for central, the answer decides what follows, error line height), 3 new kit tests (box snapped to whole pixels, close control only without a Cancel, disabled primary colours) + 1 (a disabled button's node says disabled), 1 core test (`workspace.init` clears the previous result), e2e `layout` `ui_s12_01..04`: 6 rectangles vs dump `037`, 23 pixel probes + 15 ink boxes vs picture `037` (inside the box), behaviour (opens empty with the keyboard in the location box, modal, no close control, typing, detected/typed name, bad name, Enter with nothing to create, Cancel/Escape), a real `git init` (personal repository created and opened by Enter, central repository bare and not opened with the name typed before the location, a file in the way shows the reason and the dialog stays). `cargo xtask parity`: 037 stays "not captured" (no opener in the capture suite); 001/017/019/027/028/040 unchanged. 12 break-its red and restored (list in E2E-REPORT) |
| UI-S13 Clone sheet (state 039) | **PARTIAL**: the form is DONE as photographed (empty form, Clone disabled) and its behaviour is tested, including a real `git clone` that is opened; **NOT STARTED**: progress and failure feedback for the clone (the original shows the operation sheet; the Rust process sheet is bound to a repository session, a clone has none), Browse, the preview line's look (no picture), File menu / ⌘N entry (see "UI-S13 detail") | 5 `clone_dialog` model tests (suggested folder, typed subdirectory stops following, Clone needs source and destination, command parameters, options and line heights), e2e `layout` `ui_s13_01..04`: 11 rectangles vs dump `039`, 30 pixel probes + 18 ink boxes vs picture `039` (inside the box), behaviour (opens empty with the keyboard in the source box, modal, no close control, the suggestion and the preview line, Enter with something missing, Cancel/Escape), a real `git clone` of the demo repository into `<destination>/demo-repo` that is opened, and a missing source that opens nothing. `cargo xtask parity`: 039 stays "not captured"; 001/017/019/027/028/040 unchanged. 11 break-its red and restored (list in E2E-REPORT) |
| UI-S14 Settings dialog (states 024 / 031 / 036) | **PARTIAL**: the frame, the page tree and the "Git Extensions" page (checklist) are DONE as photographed and tested against real git; **NOT STARTED**: the bodies of the other 12 pages (General, Appearance, Colors, Revision links, Scripts, Hotkeys, Advanced, Confirmations, Browse repository window, Git Config, Git Advanced, the Git intro), editing and saving (OK/Apply save nothing yet; Apply stays disabled), persisting "Check settings at startup", resizing, the File/Window menu and ⌘, entries (036), the hotkeys page (041), the one remaining parity row (see "UI-S14 detail") | core: 2 `config_effective` tests (real git: the merged config and the version; only the effective scope asks for the version) + 1 refusal test (red when the guard is removed); 7 `settings_dialog` model tests (tree, folding, search, redirect, checklist lines, waiting for the answer, opening); e2e `layout` `ui_s14_01..04`: 11 + 3 rectangles vs dump `031`, 36 pixel probes (4 on the resize grip) + 52 ink boxes vs picture `031` (inside the box), behaviour (opens on the first page with Apply disabled, modal, fold, select, search, checkbox, five ways to close and the next opening on the first page), the checklist reading the real repository config (merge/diff tool, editor, a missing user name) and the real git version. `cargo xtask parity`: **024 and 031 94/92, rows 41/42** (new rows: the capture suite opens them with the gear); 001/017/019/027/028/040 unchanged. 22 break-its red and restored (list in E2E-REPORT) |
| UI-S9 sheet + process dialog (states 017, 027) | **DONE for the finished (Done) sheet after Fetch in the demo repository**; the running and failed looks are PARTIAL (see "UI-S9 detail") | 5 kit tests (`sheet`: height 171 from a 39 px body, centred rect 430,301, body/footer/title-bar rectangles, scrim colours over white / strip / Commit button), 7 `process_sheet` model tests (title words, icon per verb, status line and tone, progress words, log text, which operation the sheet follows), e2e `layout` `ui_s9_01..03`: 5 dump rectangles (`process-dialog` 430,301 420×171, status, log, toggle, `dialog-ok` 761,421 68×32), 23 pixel probes vs picture `017` (scrim on 3 kinds of content, fill, 4 borders, 7 shadow points, ink boxes of "Done", icon, title, toggle and ×, Close fill), behaviour (Done, toggle label flips, the scrim takes a press on the sidebar toggle, Close / Escape / × close it). `cargo xtask parity`: 017 recall 96 % / precision 91 %, 027 97 % / 92 %; shadow ramp over 40 probes: mean error 0.78 levels, worst 3. 001–016, 021, 025–026, 030, 032–033 unchanged or higher |
| States 002, 003 (browse) | NOT DONE: size ok, layout differs | still the classic browse screen |
| States 004-042 | NOT STARTED: not captured | no screen exists for them |

## UI-S1 detail

Found by looking at real pictures, each fixed with a test (kit unit tests 27, screens 6 + 4 + 2, layout suite 4):

1. The Commit label was dark on the blue button: the text colour was baked in when the galley was laid out. Test
   `the_primary_button_draws_its_label_in_the_ink_of_its_tone`; break-it (bake the colour again) gave `left: #D4_DA_E0_EB right: #40_FE_00_80`, restored with `diff -q`.
2. The Commit badge pill was bright light blue: `Color32::from_white_alpha` premultiplies in linear space (same trap as the divider in UI-S5).
   New `css_color()` for every translucent colour; measured pill `(77,146,228)` = white at alpha 0.275 over the accent; test `the_badge_pill_blends_to_the_reference_colour`.
3. The branch pill and the Commit count were empty: nothing read the status when a repository opened (the classic Refresh button hid it).
   `browse()` now requests `status.refresh` once per session next to `revisions.load` (`browse_requests_history_and_status_once_per_session`).
4. The area below the strip was dark grey (no panel fill with the native frame); it is the window colour now.
5. The e2e demo repository lived in a folder called `repo`, the reference in `demo-repo` (the pill shows it): `TempRepo::in_folder`, `demo()` uses `demo-repo`.
6. Fetch runs `remote.fetch` (native-toolbar spec: "the Fetch button fetches a commit pushed by someone else"); the classic Pull stays `remote.pull`.

Open inside this card's scope (not done, said plainly):

- The repository pill, branch pill, Fetch menu arrow, filter options, settings and "more" open nothing yet: their popovers and dialogs are states 009-033 and P6/P7.
- The sidebar toggle hides and shows the left panel (UI-S2, `ui_s2_04`).
- No ahead/behind arrows next to Fetch/Push: the status slice carries no ahead/behind counts.
- The filter field accepts text and the four toggles switch; filtering the grid is not wired.
- The way back to the dashboard: the repository pill's popover is a later card; UI-S2's tab close button (`repo-tab-close`) is the native way back now, and `walking_skeleton` runs in the native layout (3/3).
- Pill widths follow their text; the padding constants (11 and 8.75) were calibrated so that `demo-repo` and `main` give 135 and 93 px with this font.
- The ✦ is a small solid star icon (no installed font has the glyph); the gear is drawn at 18 px like the reference; text weights look a little heavier than the reference.

## UI-S2 detail

Found by running the real app and looking at its picture, each fixed with a failing test first:

1. `refs.load` was rejected by the kernel (`Params = ()` is read from `null`, not `{}`): the panel's Branches/Remotes/Tags were empty. Seen in a screenshot and as `timed out waiting for widget tag:v1.0` in 5 e2e cases; the same screenshot showed egui's "Second use of ScrollArea ID" (child UIs without their own `id_salt`), fixed with distinct salts.
2. `browse-split-left` started at y=55: egui adds 3 px item spacing under the strip. The body is now `window − 52 px` (`body_rect`, tested).
3. The reference's empty-section message is 12.5 px (the dump's computed font), not the tree's 13.5 px.
4. **egui draws fonts in height-pixel steps**: the size is multiplied by Inter's (ascent−descent)/em = 1.21 and rounded, so at scale 1 a 12 px and a 12.5 px text are the same size (12.4 px), as are 13 and 13.5 (13.2 px). Measured: "No submodules" is 90.53 px at 12 and at 12.5 px, 98.97 at 13 and 13.5; the font's advances give 92.47 at 12.5. This Mac runs its display at scale 1, so it is real here, not a capture artefact. `fonts::drawn_size` / `designed_width` (tested) let layout that places something after a text follow the design size; the glyphs themselves keep egui's step. The toolbar's calibrated pill paddings (UI-S1) hide the same effect and could use it later.
5. One of my e2e expectations was wrong (the demo's `origin` has only `main`); the test was corrected, with the reason, not the app.

Open inside this card's scope (said plainly):

- Right-click menus on rows (`left-panel.test.ts` "context menus"), double-click on remote branches / worktrees / submodules (dialogs and repositories of later cards), "Select in left panel", clicking a ref to jump the grid to its commit, tooltips, keyboard navigation (`step_row` exists in the kit), the persisted category toggles (`leftpanel.visible`) and a draggable divider are not done; the refresh after a ref change made outside depends on the existing `RepoChanged` subscription (not re-verified here).
- "Open another repo…" runs the folder picker + `workspace.open`; the original opens its own dialog. Switching between several tabs is not built (one tab shows).
- Text: Electron's tree labels are narrower than Inter at the same CSS size (e.g. "On main: WIP on app" ink 123 px vs 131 px); the dashed chip's dash phase differs by 1–2 px; text baselines differ by ±1 px. Font residual, not a layout error.
- The parity verdict for 002/003 stays "layout differs" until the lower pane (UI-S4) exists (the grid is UI-S3, see below).

## UI-S3 detail

Spec used: `revision-grid.tsx`, `graph-cell.tsx`, `grid-cells.tsx`, `ref-labels.tsx`, `avatar.tsx`, `browse-window.tsx` (`buildGridRows`, the bottom split), `format.ts`, `mac.css`, `styles.css`, `virtual-grid.tsx` (`navigate`), `grid-filter.ts`, `layout.ts`; numbers measured from `003-browse-commit-selected.png/.layout.json`.

Found by running the real app and its picture, each with a test first (red kept in the E2E report):

1. The history was requested with `{"filter": {}}`; the grid's default query is `allBranches:true, firstParentOnly:false, maxCount:1000, previewBodies:true` (stash rows come from `git log --all`). Red: `left: … allBranches Bool(false)` when broken.
2. My assumption "the grid is always 420 px high" was wrong: the lower pane is the split's fixed 300 px panel + 1 px splitter (`minFirst 120`, `minSecond 100`); the grid takes the rest. Test rewritten before the code.
3. The pseudo (working-tree) rows borrow HEAD's lanes and must keep HEAD's highlight flags; red `left: Some(true) right: Some(false)`.
4. "Authored" rows are tinted by the configured `user.email`; the overview now carries it (`Overview.user_email`, red `left: None right: Some("First@Example.com")`), and the demo repository sets `user.email dev@example.com` / `user.name Demo Dev` like the capture script (red `e2e@example.com` vs `dev@example.com`). Tints then equal the picture within 1 level (e.g. `(241,246,253)` vs `(240,246,253)`).
5. Pill and subject positions: egui draws 11/14 px text at whole-pixel steps, so widths are measured at the design size (`pill_extent`); remaining width differences to the dump are ≤1.8 px (a browser kerns, egui rounds advances). **My first tolerance (1 % of the width) was 0.2 px too tight for the `v1.0` row; I replaced it by a fixed 2 px after computing the font's own advances (model 162.62 vs dump 162.0), and wrote that in the test.**
6. The id cell is cut by its edge, not ellipsized (reference picture), 12 px mono.
7. Pixel (700,472) was `(226,231,236)` vs `(230,234,238)`: the area under the grid was the window colour, not the content surface; the content area is now filled with the content colour and the split handle is drawn (red/green/break-it in the E2E report).
8. Two of my own test expectations were wrong and were corrected to the spec, not the app: the pointer left over a row shows the hover tint (`mac.css:524`, so the e2e parks the pointer first), and "ArrowDown skips the working-tree row" (`virtual-grid.tsx navigate` steps through every row).

**Finding, not fixed (BLOCKED): the reference repository's commit ids cannot be reproduced.** I ran the capture script's recipe with `GIT_AUTHOR_DATE/GIT_COMMITTER_DATE = 2025-03-01T10:00:00±HHMM` for every whole-hour offset from −12:00 to +14:00 and the :30 and :45 variants of each with an isolated git config: neither the merge commit (`7f470d6`) nor the stash index commit (`7fccb9ee`) matched, and the root commit (`5f907aec`) matched for no offset either, so the cause is not the time zone (what else differs in the capture machine is not in the repository). Consequences: the id column text, the stash subject `index on main: <id> …` and the **graph colours** (picked by hashing the commit id) differ from the picture; the layout case compares that one row by position and height only. An id-equality test I wrote for this was never green and was removed, not loosened.

Open inside this card's scope (said plainly):

- The card text says "avatar 16 px"; the picture and `avatar.tsx` measure 18 px, which is what is drawn (the measured value wins over the plan's text). Avatars are coloured initials, not the reference's Gravatar images (no network fetch); no hover card (state 003 shows one over rows 1–3; P4 tooltips); column resize is not built (cues are drawn); right-click menus on rows (state 008) and the find bar (034) are later cards; spans for graphs wider than the visible lanes are not drawn; relative dates repaint every 60 s (not e2e-tested); only ArrowDown is e2e-tested (the other keys are covered by the existing `navigate` unit tests); the lower pane that follows the selection is UI-S4.
- What `cargo xtask parity` still lists for 002: boundaries at y=578, y=620 and y=478 (x 275–531), all inside the lower pane (UI-S4); the grid region has no listed miss.
- Not run on this machine: `tools/check-comments.mjs` and `tools/gen-tokens.mjs` (npm packages are not installed: `ERR_MODULE_NOT_FOUND`); `tools/gen-design-tokens.mjs --check` passes. The comment rule was followed by hand.

## UI-S4 detail

Spec used: `browse-window.tsx` (the lower tabs), `commit-info.tsx`, `diff-tab.tsx`, `file-viewer.tsx`, `file-status-list.tsx`, `status-name.ts`, `file-tree-tab.tsx`, `format.ts` (`formatFullDate`), `mac.css` (`.cim-*`, `.chip-hash`, `.file-status-*`, `.file-badge-*`) and `skins/mac.css` (`.ui-tabs-segmented`); numbers from the `004`/`005`/`006` dumps and pictures.

New in the kit: `widgets/segmented_tabs.rs` (the pill group on a quiet track, with or without glyphs). New assets (the original's own icons, listed in `ATTRIBUTION.md`): `diff`, `file-tree`, `zoom-in`, `zoom-out`, `wrap`, `whitespace-ignore`, `show-entire-file`, `minus`, `file-status-{added,copied,modified,removed,renamed}`. New dependencies of `gx-screens`, no new crate in the build: `chrono` (already built for `gx-search`; the commit time is shown in this machine's zone like `toLocaleString()`), `gx-feature-files`, `gx-git-parsers`; `cargo xtask layers`: 53 crates, 0 violations.

Found by running the real app and looking at its pictures, each corrected in the code, not in the expectation:

1. Rows came out 27 px apart instead of 24: egui adds 3 px item spacing inside a scroll area; the three lists set it to 0 (seen in the 006 picture).
2. Names in the tree and file list are 12.5 px, the list hints 12 px, the tree's detail hint 13 px, the diff toolbar's count 12 px in `label-2` (read off the pictures).
3. The group-by glyph is the document-with-lines icon (`file-text`), not the plain `file`.
4. Tabs, e-mail and chips that follow text accumulate the shaping difference measured in UI-S3: `tab-tree` x 440.3 vs 439.0 and the e-mail width 136.4 vs 134.0 (font model 135.0: the browser kerns, egui rounds advances). The suite now has a separate, named tolerance for positions that follow text (`assert_layout_following_text`, 2.5 px) and the width allowance is 2.5 px (was 2.0); fixed positions (pane, divider, buttons) keep 1 px.
5. My own test expectations that were wrong and were corrected: a row filter that also matched left-panel nodes (`ui_s4_04`), and a break-it of 1 px on the list width that did **not** fail (the layout tolerance is 1 px); it was repeated with 10 px (`diff-file-list w: Rust 270.0, Electron 280.0`).
6. `file_tree_model` was written together with its tests, not test-first; it has its break-it (folders-first order flipped: `left: ["docs", "README.md", "src", "Zed.md"]`).

Break-its, each red then restored with `diff -q`: tab padding 13→12 (`Commit: 91.66 vs 93`), tree order flipped, hash chip 11→10 (`left: "aaaaaaaaaa"`), Diff list width 280→270 (e2e red).

Open inside this card's scope (said plainly):

- Diff tab: the Split layout, the whitespace menu, the wrap toggle and the group-by menu are drawn but do nothing (the Unified/Split control changes state only); the viewer shows the commit file's patch as coloured monospace lines without line numbers, syntax colours, hunk or line staging, file header, copy-path button or status badge; the file list is flat (no grouping), its filter is a case-insensitive substring (the original compiles a regex), `+7 −2` counts are not shown; for the working-tree and index rows the list is shown but their file diffs are not requested.
- Commit tab: parent/child chips are not links (no "go to revision"), the "Contained in / Remotes / Tags" pill rows and the header's branch pills use 18 px pills (spec 16 px), no "Show all", no "Links" row, no context menu, no loading skeleton, the avatar is the initials fallback (Gravatar image not fetched).
- File tree: ArrowUp/ArrowDown and Enter, breadcrumb segments as links, the file header with File history / Blame buttons, the context menu and the draggable split are not built; files over 8 MiB and binaries show a one-line message.
- `cargo xtask parity` still lists for 004–006: the left panel's 1-level shadow row above the tab card at y=67 (`(245,247,249)`; UI-S2's panel), a grid region present from state 003 on (+13 px, same in every state, not in the lower pane), and for 005/006 two edge rows in the toolbar/tree region (y=521–544 and y=550–570) that I could not attribute to one widget.

## UI-S6 detail

Spec used: `repo-popover.tsx`, `branch-popover.tsx`, `more-menu.tsx`, `packages/ui-dom/src/popover.tsx` (`placePopover`), `skins/mac.css` (`.ui-popover`, `.ui-search:focus-within`), `mac.css` (`.popover-menu-*`, `.branch-pill.toolbar-pill-pressed`), `to-revision-filter.ts`, `browse-types.ts`; numbers from the `010`, `011`, `025` dumps and pictures.

New in the kit: `widgets/popover_menu.rs` (box, rows, rules, search fields, key-icon shortcuts, placement), `NativeButton.held` (pill pressed while its popover is open), `EditBox` + the focus ring of every search field built by `search_input_boxed`, `token_shadow_rgba`. New icons (listed in `ATTRIBUTION.md`): `branch-create`, `branch-checkout`, `command-log`, `console` (the original's), `check-bold` (the original's inline SVG), `key-command`, `key-option`, `key-shift` (downloaded from the lucide repository, ISC; read as text before use). New in screens: `browse_filter.rs` (branch scope, reflog and first-parent → `revisions.load` params, Refresh now loads under the same filter), `popovers.rs` (what each popover lists and what a row does). New dependency of `gx-screens`: `gx-feature-hotkeys` (the shortcut texts come from the keymap, as the original reads them); `cargo xtask layers`: 53 crates, 0 violations.

Found by looking at the real pictures, each corrected in the code and not in an expectation:

1. **Fill**: the spec's 94 % fill rests on a 24 px backdrop blur. In egui, 94 % lets the shadow (painted under the whole box; CSS clips it) darken the interior to (250,250,251) against the reference (254,255,255) and lets the grid's text show. The fill is opaque `--content` (deviation, see below).
2. **Shortcuts**: Inter has no `⌥` (an empty box) and `⌘` came from a fallback font, cramped. Modifier keys are icons now: the reference's `⇧⌘D` measures 9 px of ink per key with 2 px gaps (`KEY_ADVANCE` 11).
3. **Check mark** was thin and grey: the original's SVG has stroke width 3 and the label's ink.
4. **Text rows** 2 px low (first ink rows 62/97/292/63 against 60/95/290/61); `TEXT_NUDGE_Y` −2 gives 60/95/290/61.
5. **Search input** `[319.1, 58, 170, 18]` against the dump's `[317, 57, 171, 20]`: the popover's field has its own insets (`EDIT_POPOVER`).
6. **Focus ring** did not exist: accent border plus a 3 px `--focus` ring (probes (289,67), (286..288,67), (400,53..56), (400,77..80)). It is in the shared search widget, so the left panel's filter and the Diff list's filter show it when focused too (not captured in any reference state; spec `.ui-search:focus-within`). Parity for 001–007 was re-measured after the change: identical.
7. A unit-test expectation of mine was off by one level (255 × 0.55 + 105 × 0.45 = 187.5: the helper rounds to 188, the browser to 187); the test now compares within 1 level and says why. One clippy lint on my own test (an unused binding) fixed.

Break-its, each red then restored with `diff -q`: rule block 11→10, key advance 11→10, scope row without reload, text nudge −2→0, a recent row that does nothing. The e2e for switching repositories passed on its first run, so its break-it was done before counting it.

Open inside this card's scope (said plainly):

- **Deviation**: no backdrop blur (egui cannot); the fill is opaque. A real macOS capture may show the page through the 94 % fill.
- "New Branch…", "Checkout…", "Stash…" and "Command Log" only close the popover (their dialogs are P6-04/P6-05/P7); "Open in Terminal" only closes it too: `external.openTerminal` needs an app or command that comes from a setting this card does not wire, and the e2e must not start a real terminal.
- "Show reflog" sends `--walk-reflogs` as the spec says; it was **not** exercised in the live app, and the grid's own handling of reflog rows (`buildCommitRows(…, showReflog)`) is not ported. The branch-name field of "Filtered branches" exists and reloads the history per keystroke; it is covered by model tests only, not by an e2e.
- No arrow-key navigation inside the popovers, no hover state in the pictures (the reference pointer was over the opener), the branch pill's "ahead" badge is not drawn, the View menu's filter check marks (`menu.rs`) are not tied to the popover's filter yet.
- `cargo xtask parity` keeps "layout differs" for 010/011/025/026/032: the numbers come from the page *behind* the popover (grid ids and graph colours that cannot be reproduced, the left panel's shadow row, the toolbar's other open items), not from the popovers.

## UI-S7 detail

Spec used: `filter-toggles.tsx`, `styles.css` (`.ui-search-toggle*`), `skins/mac.css` (`.ui-search:focus-within`), `browse-window.tsx` (`refreshAndFocusHead`), dumps `009`, `012`, `016`, `021` and their pictures.

Found by looking at the real pictures (Electron left, Rust right), each fixed in the code and not in an expectation:

1. **Focus ring** on the toolbar field (`draw_search` has its own frame): accent border + 3 px ring while the focus is inside the field, kept while a toggle inside is pressed and dropped when a press lands outside (`focus_within`). Red first: the probes at (392,26) read `[246, 248, 250]` against `[139, 184, 236]`.
2. **Smart mode**: hint "Smart search commits…" (`getFilterPlaceholder`); `.*` shows off and disabled (it keeps its setting), drawn at 40 % (`faded_ink`: the picture's darkest ink is 193, an enabled chip's about 103).
3. **On-chips** had no accent border: `016 chip background at (598,17): Rust [230, 240, 251], Electron [194, 218, 246]`, then with the border `[86, 152, 230]` at the corner: corners are anti-aliased differently, so the test probes flat edges and the inside.
4. **Chip labels** were too wide: 12 px / weight 500 gave `Rust (600, 615, 10206), Electron (601, 613, 6693)` (columns and total ink); 11 px / weight 400 gives columns 601..613 and 6959 against 6693 (Inter is wider than the reference's system font; rows 21..28 against 21..29 stay one row short).
5. **Refresh** left the stash row selected; the original selects HEAD's row once the reload arrived and the selection did not move (`HeadJump`, started by the toolbar's Refresh, applied by the grid). Break-it (no request): `021 HEAD row background at (900,194): Rust [241, 246, 253], Electron [223, 235, 250]`.
6. State 009 needed no code: `ui_s7_01` passed against the dump on its first run except the stash index row's width (its text holds a commit id that cannot be reproduced, STATUS UI-S3), which that case now leaves out.

Break-its, each red then restored with `diff -q`: chip label 11 px/400 → 12 px/500, `focus_within` without the "press inside keeps it" branch, no head-jump request. The three e2e cases and their break-its were run before counting them.

Open inside this card's scope (said plainly):

- The grid does not scroll to HEAD after Refresh (the original does; HEAD is on screen in the demo).
- Refresh does not fetch from the remotes first (the original runs `fetch({ all: true })`, silent on failure); it reloads local history and status.
- Chip label rows are one row shorter than the reference's; the unfocused-grid "inactive selection" tint (`.ui-grid:not(:focus-within)`) was not compared in 021/033 (HEAD row colour matches the picture's).
- 017-020, 022-024, 027-029, 031 (dialogs, Fetch menu, Finder, filter options, settings) are not built; the parity suite does not capture them (no picture for a state that does not exist).

## UI-S8 detail

Spec used: `revision-grid.tsx` `handleContextMenu`, `virtual-grid.tsx` (`onContextMenu`), dump and picture `008`.

1. Rust treated only the primary button on a row; a secondary click did nothing. `draw_row` now reports `RowClick::Primary(modifiers)` or `RowClick::Secondary`; `context_selection` decides the selection (a row outside the selection is selected alone, a selected row keeps the whole selection) and the shift-click anchor stays where it was, as in the original.
2. The e2e client got `right_click_id_with_label` (the control channel already accepted a label for `ui.rightClickId`).
3. The parity suite photographs 008 with the real right click; the first version of the suite used a left click for that state.

The e2e case passed on its first run, so its break-it was done before counting it: with the application of the context click removed it failed with `008-context-menu-commit-row: row 0 tint at (806,98): Rust [241, 246, 253], Electron [223, 235, 250]`; restored with `diff -q`.

Open inside this card's scope (said plainly):

- The context menu itself (its items, `grid-context-menu.ts`, and the native drawing) does not exist: a right click selects and nothing opens. The picture does not show it either (OS-drawn).
- Right click inside a multi-row selection is covered by the unit test only; the e2e has no modifier-click to build a multi-row selection.

## UI-S14 detail

Spec used: `settings/settings-dialog.tsx`, `settings/custom-pages.tsx` (`ChecklistPage`), `mac.css` `.settings-*` / `.checklist-*`, `skins/mac.css` tree and banner, `libs/settings-model` `settings_pages()`.

- **The gear did nothing.** `native_intents("toolbar-settings")` is empty; the button now opens the dialog (`settings_dialog::open`) and asks the core for the merged config of the open repository.
- **Core.** The checklist reads the merged config (`getConfigEntries()` without a scope) and the git version (`getAppInfo().git`). `settings.loadConfig` had only `local` and `global`; it now takes `effective` (repository over global over system,
  read-only: `settings.setConfig` / `settings.unsetConfig` refuse it with `settings.configReadOnly` before git runs) and returns the version (`2.43.0`; the screen shows `git version 2.43.0`) with the effective scope only. Commit `c1638c7`.
- **First rectangle run:** one difference, `checklist h: Rust 176.0, Electron 172.0` (my arithmetic: the list ends under the checkbox's 20 px line, not 26 px below the last row); then all 14 rectangles equal the dump.
- **First pixel run (28 differences), found and fixed one by one:** the pane's rule was drawn over white instead of over the pane's own colour (`tree pane right border at (340,400): Rust [230, 234, 238], Electron [226, 231, 236]`);
  the title and tree "General"/"Config" icons are the original `Settings.svg` (a larger gear), not the kit's lucide one (`title icon ink box … Rust (606, 618, 50, 62, 12439), Electron (606, 620, 49, 63, 14539)`); the root marker is a rotated 8 px square with
  2 px corners, drawn as a 4-arc polygon (`root Git Extensions marker ink box … Rust (169, 180, 125, 136, …), Electron (171, 179, 123, 132, …)`); a depth-2 one-line label sits 1 px lower (`Colors label vertical ink centre: Rust 213.16, Electron 214.16`);
  the title is 4 px lower than the standard placement (`page title vertical ink centre: Rust 107.07, Electron 111.03 (diff -3.96)`), the paragraph 2 px higher (`+1.88`), the details 1 px higher (`+0.87`); **egui rounds a three-line galley's height up to whole
  pixels (48 instead of 46.875), so every row under "Browse repository window" drifted 1–2 px down** (`root Git label vertical ink centre … diff +1.00`, `Config icon … 462..478 vs 460..476`): the row height now comes from the line count, and an icon's box
  is put on the whole pixel below its fractional top as the browser does. A one-pixel probe inside the checkbox's check was dropped: it lands on an anti-aliased pixel (`Rust [255, 255, 255], Electron [81, 149, 229]` one run, the reverse the next); the checkbox's ink box stays.
- **A shared defect the parity row exposed:** the resize handle was drawn one pixel right of both pictures and in a token grey: `resize grip start at (967,613): Rust [211, 213, 215], Electron [98, 99, 100]` (Push, 019) and
  `(1137,728)` (Settings, 031). The browser draws two crisp diagonals (7 and 3 pixels) in (98, 99, 100) and (77, 78, 79); egui draws a one pixel rectangle or line as nothing, so each pixel is a one-quad mesh. Probes added to `ui_s11_02` and `ui_s14_02`
  (red first, 4 differences each), 2 break-its.
- **Evidence picture** (`evidence-031.png`, Rust above, Electron below) looked at: the same dialog; Rust text slightly heavier and wider (the long labels about 2–3 %), git version `2.47.1` (this machine) against the reference's `2.43.0`.
- **Open (NOT STARTED, not claimed):** the one remaining parity row: the first line of the wrapped "Browse repository window" label sits 1 px higher than the reference's (rows `373..382` against `374..382`; lines 2 and 3 equal; the ink-box and vertical-centre
  checks pass within their stated tolerance); the other 12 pages' bodies and every edit/save path (OK/Apply write nothing; `settings.update` is not called); "Check settings at startup" is not persisted (the original keeps it in the persisted UI state);
  resizing the dialog; the Windows-only "shell" page (hidden: screens cannot test the platform); keyboard navigation of the tree (arrows, Home/End); hover look of rows (drawn, no picture); the search box's focus look (no picture); the checklist's pending
  look (a spinner while "Checking…", no picture); File ▸ Settings / ⌘, (036) and Help ▸ Keyboard shortcuts (041); dark theme.
- **Workspace tests** (`cargo test --workspace --no-fail-fast`): 2140 passed, 21 failed: the 19 of the UI-S13 run (17 known mac-primary baselines + the two file-watcher tests that also fail on the committed HEAD) and 2 more, `compose_builds_a_kernel_that_opens_a_real_repository_and_records_it` and `intents_run_commands_answer_pickers_and_report_failures` (`apps/gitext/tests/compose.rs`, `assertion failed: composed.kernel.settle(std::time::Duration::from_secs(20))`). **Not caused by this card, cause of the slowness not found:** the same test binary runs in 0.12 s from the scratchpad, from a sibling folder, from `target/zz-probe` and from `$TMPDIR`, and in 3-5 s from `target/debug/deps` (14.6 s for all six tests; over 20 s when the suite runs them in parallel with others). Evidence: the binary built from `c1638c7` (core change only, no screen change) takes 0.13-0.33 s from the scratchpad and fails from `deps`; the binary built from `e96875e` (the commit whose full run passed these two tests) now takes 0.19 s from the scratchpad and 14.56 s from `target/debug/deps`; with this card's changes stashed the committed HEAD fails the same way in the main tree. The same git commands run in both cases (`GIT_TRACE`: 13 each); the time is an idle wait inside `Kernel::settle` (a thread sample shows every worker thread parked), and a scratch folder holding 40,000 empty files beside the binary already costs 0.35 s against 0.12 s, while `target/debug/deps` holds 292,263 entries. Not proven: which code waits, and why these two passed in the UI-S13 run. NOT STARTED: finding it (clearing stale build artifacts would be the first thing to try; not done here, `target/` is 17 GB and the user did not ask for it).

## UI-S13 detail

Spec used: `dialogs/remote-dialogs.tsx` (`CloneDialog`), `skins/mac.css` (checkbox), `icons-mac/CloneRepoGit.svg`, `libs/repo-model` `folder_name_of`, `join_folder_path`, core `remote.clone`.

- **The old button could not work.** `dashboard-clone` ran `remote.clone` with `{path}`; the command takes `from` and `to`. It now opens the dialog.
- **Same sheet as UI-S12.** Nothing new in the kit's geometry: the box is 519.5 px high at y 126.75 and snaps to rows 127..645 exactly as the Init sheet does, and the body, rules and radios sit at offsets read from the dump and the picture's ink bands.
- **Found by the first pixel run (9 differences):** the checkbox check was drawn with the lucide `check` at 10 px (stroke 0.83 px, dark blue on the accent: `checkbox 1 check at (350,536): Rust [126, 164, 209], Electron [255, 255, 255]`); the original's glyph is `skins/glyphs/check-white.svg` (stroke 3.4 of 24, 1.4 px, white), now `assets/icons/check-white.svg` (UI-S11's checkbox look had no picture; this is the first). The title icon was lucide `folder-down` (`Rust (341, 358, 149, 163, …), Electron (342, 357, 151, 162, …)`); the original is `CloneRepoGit.svg`, already in the kit as `clone`. Then the same per-element 1 px text shifts as UI-S12 (captions "Repository to clone" -0.91 and "Destination" -0.92, "Repository type" -1.09, the second "Browse" -1.05, "Cancel" -1.05; the other captions, the first "Browse", the radio and checkbox labels were within 0.5), each a named constant.
- **Node of a checkbox.** The test id spans the box and its label (a click on the label toggles); the dump's `clone-submodules` is the 15 px input, so `ui_s13_01` compares x, y and height only. The dump's empty preview paragraph (0 px) has no node here while it is empty.
- **Behaviour I could not verify against a picture:** the preview line once it has text (the dialog grows by one 18 px line: derived from the paragraph being 0 px high when empty, so not measured) and the error line's look (copied from Push's).
- **Real clone.** Typing a repository path and a destination, then Clone: the dialog closes, `remote.clone {from, to: <destination>/demo-repo, bare: false, initSubmodules: true, open: true}` runs `git clone`, the working files exist and the repository is opened (`toolbar-push` appears). A missing source leaves no folder and opens nothing.
- **Workspace tests** (`cargo test --workspace --no-fail-fast`): 2132 passed, 19 failed: exactly the 19 of the UI-S12 run (the 17 known mac-primary baselines and the two file-watcher tests that also fail on the committed HEAD, see "UI-S12 detail"); no failure is new.
- **Open (NOT STARTED, not claimed):** progress and failure feedback: the original closes the dialog and shows the operation sheet (running, Done / failed with the log); the Rust process sheet reads a repository session's operations and a clone has none, so a failed clone is silent (the core keeps `CloneState.last()`); Browse for both boxes ("Browse is not available yet." as in UI-S12); the clone's credential prompts (the core has an askpass broker, no dialog); File menu / ⌘N entry; a bare clone is opened as the original does (`open: true`) but was not run; dark theme. Evidence picture (`evidence-039.png`) looked at: the same dialog; Rust text slightly heavier and the focused box shows the caret of the moment.

## UI-S12 detail

Spec used: `dialogs/repo-tools-dialogs.tsx` (`InitRepositoryDialog`, `createRepository`), `dialogs/dialog-kit.tsx` (`OperationDialog`: Create is disabled and shows a spinner while the operation runs, an error stays under the form), `skins/mac.css` (`.ui-dialog-sheet`, `.ui-button-primary:disabled`, the close-control rule), `libs/repo-model` `resolve_repository_target`.

- **Which dialog it is.** Not the panel of UI-S11: a left-aligned 16 px title, no title rule, no footer rule, radius 12, no × (the CSS shows the control only when the footer has no `dialog-cancel`): the sheet of UI-S9 with a form in it. The kit's `show_sheet` gained: whole-pixel snapping of its rectangles (the box is 427.5 px high at y 172.75 and Chrome paints rows 173..599; unsnapped, every edge was a half-covered row), the close-control rule, `FooterButton.enabled`, and `SheetSpec.footer_label_dy`.
- **Disabled primary.** `button_colors` gave a disabled primary the text colour `label-3` on the accent; the CSS says `color-mix(accent 45%, control)` with white 70 % text and no border. Unit test first: fill (144,188,238) as in the picture.
- **A disabled button said it was enabled.** `ui.inspect` (what the e2e suites and a screen reader read) took `enabled` from egui's `Response`, which does not know a button drawn disabled by its own state. Unit test red (`the disabled button's node says enabled`), then `tag_with`.
- **Core.** `workspace.init` left the previous result in `WorkspaceState`, so a dialog waiting for its own answer could take an old one (the same path twice). Test red first (`the old result must be gone while the new init runs`), then the result is cleared when the command starts.
- **First focus was lost.** The sheet draws no body on its first frame (it does not know the height yet) and I cleared the "opening" flag after the call; the location box never got the keyboard. Found by the first pixel run (`location box focus border at (600,250): Rust [209, 217, 224], Electron [9, 105, 218]`); the flag is now taken where the body asks for the focus. Break-it: always false → red.
- **Text positions.** First run of `ui_s12_02`: 17 differences. Besides focus and the probes of mine that were wrong (a single pixel between the radio's ring and dot: Chrome's dot is crisp, egui's feathers 0.2 at the edge; a pixel at the ring's left extreme, 129 against 132), the vertical ink centres showed per-element 1 px offsets that follow the browser's rounding of fractional layout (the box sits at 172.75): "Location" -0.93, "Repository type" -1.09, "Browse" and "Cancel" -1.05, the first radio's label +0.89, the paragraph's second line -2.12 (egui's 16 px row against the paragraph's 18 px line height; set with `line_height`). Each got its measured named shift (`LOCATION_CAPTION_DY` …); "Name", the placeholder, the preview line and the second radio's label needed none, and a reflection that the rule would be "frac(top) ≥ 0.25" was dropped because "Name" and "Location" captions have the same fraction and differ.
- **Text widths.** egui draws 13 px text at 13.2 px and rounds glyph advances, so long 13 px lines are 2.4-3.8 % wider than the reference (hint 516 against 502, preview 246 against 237, radio label 383 against 374) and the 16 px title 1.8 % narrower. The ink-box check lets a long text's free edge differ by 4 % of the reference width (at least 2 px); a size error of 13 against 14 px (7.7 %) and the ink band still fail. Not hidden: the hint wraps at the same words as the picture.
- **Entry point.** The native layout has no menu strip and no hotkey routing, so File ▸ New Repository… (the picture's route) does not exist; the dashboard button opens the dialog (its test id, label and icon are unchanged). The picture has the repository window behind the dialog and the Rust app the dashboard, so 037 gets no parity picture; `ui_s12_02` compares inside the box only (scrim and shadow are the sheet's, `ui_s9_02`).
- **Harness note.** The e2e click focuses a text box with its whole text selected, so a test that appends to the detected name presses End first (as the Push test does for its target box).
- **Workspace tests** (`cargo test --workspace --no-fail-fast`): 2127 passed, 19 failed. 17 are the known pre-existing list (mac-primary baselines). The other 2, `check_now_on_a_quiet_repository_raises_one_worktree_change` and `opening_a_repository_starts_its_watchers_and_closing_it_stops_them`, are file-watcher tests in `features/domain/status/tests/status.rs`; run alone they failed 3 of 3 times with my changes and 2 of 2 on the committed HEAD with my changes stashed (4 and 6 failures per run, the set varies: `a_commit_made_in_a_terminal_becomes_a_watcher_change` and `a_file_saved_outside_the_app_becomes_a_repo_changed_and_a_fresh_status` fail every time). They passed in the UI-S11 run, so they depend on this machine's file watching, not on this card; not investigated further (not this card).
- **Open (NOT STARTED, not claimed):** Browse (`Intent::PickFolder` runs a command with the folder; a dialog needs the folder handed back: pressing Browse says "Browse is not available yet." like Push's "Manage remotes"); the error border of an invalid name (`invalid` on the name box; no picture); the busy look (spinner on Create) while `git init` runs (Create is disabled, no picture); the error line's look (12 px in the danger colour, copied from Push's, no picture); File menu / ⌘N entry; dark theme. The evidence picture (`evidence-037.png`, Rust left, Electron right) was looked at: the same dialog; Rust text is slightly heavier and the focused box shows the caret of the moment.

## UI-S11 detail

Spec used: `dialogs/remote-dialogs.tsx` (`PushDialog`, `getDefaultRemote`), `skins/mac.css` (`.ui-dialog-panel*`, `.ui-groupbox`, `.ui-textbox`, `.ui-select`, radios, `.ui-tabs-underline`), `styles.css` (`.ui-dialog-titlebar`, `.push-tabs`); dump and picture `019` (`028` is the same dialog on a second press: the same numbers). New kit modules: `widgets/panel.rs` (modal panel: scrim, box, 38 px title bar, scrolling body with an overlay thumb, footer with the grip), `widgets/form.rs` (text box, select, radio/checkbox, underline tabs); `sheet.rs` shares its scrim; `popover_menu` can draw a list above a dialog. The select's chevron is the original's `select-chevron.svg` (listed in `ATTRIBUTION.md`). The toolbar's Push now opens the dialog and runs nothing; the dialog's Push runs `remote.push` and opens the process sheet.

Found by looking at the real picture and measuring it, each fixed in the code and not in an expectation:

1. **Radio and checkbox ring**: the CSS border is 1.4 px, Chrome draws 1 px; and egui strokes a circle *outside* its radius (`tessellate_circle`: `PathStroke::outside`), which had put the ring half a pixel too far out. Ring ink was 1.27 / 1.32 of the reference; now 1.04 / 0.95.
2. **Title group**: `.ui-dialog-titlebar { padding: 0 4px 0 8px }` is not symmetric, so the icon and title centre on x 642, not 640 (the icon's stem was 2 px left).
3. **Text box node**: egui's `TextEdit` response leaves its margin out (`push-url` came out 395×18 at x 541); `tag_in` records the whole field and the field's text is the node's label.
4. **14 px button labels inside dialogs sit about 1 px low**: vertical ink centre `+0.95` (Cancel), `+0.96` (Manage remotes), `+0.72` (Show options), and white-on-accent `+0.95` for Push (019) and Close (017, **the UI-S9 sheet**, whose ±1 px ink-box test did not see it). The dashboard's 14 px buttons match with the same code (0.00 / 0.03 / 0.03). A 17 px high label centres on a half pixel; the dialog's box lies on y 151.5 in the browser. `NativeButton::label_dy` with `DIALOG_LABEL_DY = -1` is set for the sheet's and the panel's footer buttons and the dialog's own buttons; parity 017/027 did not change (96/91, 97/92).
5. **Tabs**: egui's glyph step made `tab-branch` 139.6 wide (reference 138.0): tab widths follow `designed_width`; the labels sit 2 px above the standard placement (`TAB_TEXT_LIFT`, measured: ink rows 343..351 against 345..353).
6. **My expectations that were wrong** (changed with the reason, listed in E2E-REPORT): two single-pixel probes on anti-aliased edges, single-pixel ring probes (now an ink band), the text ink band (Inter's stems are wider: 1.15 to 1.37 of the reference's ink for regular 13 px text), and a thumb scan that returned the rules' rows for both pictures (found because its break-it stayed green).

Open inside this card's scope (said plainly):

- A plain **Force push** is refused ("A force push needs a confirmation, which is not available yet."): core requires `confirmed`, and the confirmation dialog is not built. Force with lease is sent unconfirmed (core allows it). Nothing runs in either refusal.
- "Push tags" and "Push multiple branches" show no body; their Push says "This tab is not available yet." "Manage remotes" says "Manage remotes is not available yet."
- The options (Replace tracking reference, Force with lease, Force push) and the lists have no picture in the reference states; they follow the original's spec only. The checkbox's own look is not photographed.
- The select's list is a plain popover list under the field (the reference's is the browser's native one and is not in the picture). Arrow-key navigation inside it is not built.
- Hover and focus rings of the radios, the checkboxes, the tabs and the buttons, the text weight (Inter is heavier), the resize grip's behaviour (drawn only), dark theme.
- Parity precision of state 040 reads 89 or 90 on captures of identical code (three captures of this card's code gave 89, 90, 89; UI-S10 recorded 90); the table values for 040 are therefore ±1.
- The title, "Done" and the details toggle of the UI-S9 sheet were found here to sit about 0.9 px *higher* than the reference; fixed afterwards in its own commit (see "UI-S9 detail", point on text heights).

## UI-S10 detail

Spec used: `dashboard.tsx` (`renderRepoRow`, `renderRepoText`, `renderFavoriteToggle`, `formatOpened`, `abbreviateHome`), `mac.css` `.dashboard-repo*`, `styles.css` `.dashboard-favorite`; dump and picture `040`. The kit gains the icon `dashboard-folder-git` (copied from `icons-mac`, listed in `ATTRIBUTION.md`); the row is drawn in `screens/dashboard.rs` and reuses `grid_model::relative_date` and the sidebar's `ellipsize`.

Found by looking at the real picture, each fixed in the code and not in an expectation:

1. The first look at 040 (94 / 90) showed a grey folder, a caption with the path only and no chevron: the walking-skeleton row drew `folder` at 16 px in `--label-3`.
2. **Chevron stroke**: the CSS border is 1.6 px; Chrome snaps it to 1 device pixel. With 1.6 px the Rust line had 37 % more ink than the reference (`chevron ink amount: Rust 2649 Electron 1939`); the geometry itself (box 942..946 × 198..207) already matched. The stroke is 1 px and its centre line 0.5 px inside the square's edges.
3. **Name width**: "demo-repo" is 2 px wider in Inter than in the reference's system font (`Rust (102, 178, …), Electron (102, 176, …)`); the right edge of the name gets the suite's text-width allowance, every other edge stays at 1 px.
4. **Colour probe I dropped**: my first test compared the darkest pixel of the chevron (`Rust [150, 152, 154], Electron [129, 131, 134]`). Along the reference's own 45° line the strongest pixels read 131 to 148, so one pixel is not a colour reading; the chevron's colour is covered by the ink-amount check, which a wrong token turns red (`ratio 1.48` with `--label`).
5. One break-it edit of mine did not match the formatted source and aborted, so that run was not a break-it; redone with the real text (the red is `timed out waiting for the star is on`: the star's press opened the repository and the dashboard was gone).

Open inside this card's scope (said plainly):

- The caption has no `~` for the home folder (the original shortens `/Users/me/app` to `~/app`; no home lookup exists outside the platform layer) and no branch (the original loads it lazily; the reference shows none).
- Pinned and Recent both list a favourite (the original moves it to Pinned only), no groups or categories, no context menu, no missing-folder row with "Locate…".
- The star's gold/grey look is the text colour at 0.45 / 1 opacity: the mac skin has no other rule for it. Its hover and focus rings are not drawn.
- The row's hover tint and the star's opacity are not photographed (the reference has no hovered row).

## UI-S9 detail

**Text heights (found while measuring UI-S11, fixed in a separate commit).** The ink boxes of `ui_s9_02` allow 1 px and hid it: the vertical centre of the ink (new `ui_s9_04`, background subtracted) read `title text: Rust 331.41, Electron 332.34 (diff -0.93)`, `status "Done": … -0.92`, `details toggle: … -0.89`; the raw rows agree (toggle ink rows 431..440 in Rust, 432..441 in the picture). The three texts carried the standard `TEXT_NUDGE_Y` (-1), which this sheet's texts do not want; the nudge is gone from those three placements. A first version of the probe returned -0.68 / -0.64 because the sheet body is not white and its constant background weight pulled the centre to the box's middle; the helper now subtracts the box's own background. The Close label (14 px, white on accent) was +0.95 low until `DIALOG_LABEL_DY` (UI-S11) and is checked here as well. Break-its, red then restored with `diff -q`: the -1 put back on each of the three (`-0.93`, `-0.89`, `-0.92`). Parity 017 96 / 91 and 027 97 / 92 are unchanged (a 1 px text shift is below what the coarse score resolves).

Spec used: `dialogs/basic-dialogs.tsx` (`ProgressSheet`, `renderProgressStatus`, `getOperationIcon`, `getProcessTone`), `dialogs/progress-title.ts`, `packages/ui-dom/src/dialog.tsx`, `skins/mac.css` `.ui-dialog*`, `.ui-button`, `mac.css` `.process-*`; dump and picture `017` (`027` has the same rectangles).

New in the kit: `widgets/sheet.rs` (scrim, box, title bar with icon, title and close control, body area, footer with a leading text button and right-aligned buttons; geometry is pure and tested). New icons (listed in `ATTRIBUTION.md`): `pull-fetch`, `push`, `clone`, `status-waiting` (copied from `icons-mac`), `dialog-close` (the glyph `dialog.tsx` draws inline). New in screens: `process_sheet.rs` (rules + drawing) and a dependency of `gx-screens` on `gx-feature-operations`; `cargo xtask layers`: 53 crates, 0 violations. The toolbar's Fetch press opens the sheet; the sheet follows the operation whose id was not known when it opened.

Found by looking at the real pictures, each fixed in the code and not in an expectation:

1. **Shadow**: egui ramps a shadow linearly across `blur`, CSS blurs with a gaussian. With the token's 44 the strip right under the box was 5 levels too dark and 30 px away 5 too light; fitted on 40 probes: 60 → mean 1.0, 66 → mean 0.78, 80 → mean 1.32. `SHADOW_BLUR` is 66.
2. **Scrim** reaches the toolbar too (my first guess was "below the toolbar"); I also wrote an expectation from a probe I had not looked at ((181,182,185) is the Commit button, not the strip); the unit test uses the measured values over white, the strip and the Commit button within 2 levels.
3. **Details toggle**: 72.7 px wide against 70 and 0.5 px high: the original draws `▴` as a glyph; Inter has no good one, so it is a 6 × 5 triangle placed from the picture's ink columns (515-520, rows 436-440); the row rounds to 430.
4. **Close button** was 59.8 px wide against 68: `.ui-button` has a 14 px label and 14 px padding plus the border.
5. **× glyph**: thin and light with lucide `x`; the original draws its own path at stroke 2.2 (`dialog-close`). My first SVG declared `width="11"` and egui drew it twice as big; it declares 24 like every other icon.
6. **Slow test**: my pixel test decoded the reference PNG for every pixel (the suite went from 2 to 8 minutes); it decodes once now.
7. A **break-it that did not break**: making the scrim `interactable(false)` kept the test green, because the Area still blocks presses; removing the Area is the real break (`a press on the page below reached it`). The comment in `show_sheet` says what was checked.
8. A test of mine used Refresh to detect a leaked press; its effect depends on an async reload and could not be seen; the sidebar toggle (its effect is immediate) is the probe now.

Break-its, each red then restored with `diff -q`: body padding 12 → 11 (`process-dialog h: Rust 169.0, Electron 171.0`), scrim not painted (`scrim over the grid at (1000,420): Rust [255, 255, 255], Electron [183, 184, 185]`), scrim Area removed (`a press on the page below reached it`).

Open inside this card's scope (said plainly):

- Running state has no picture in the reference: no progress bar, no live log (the operation's live output is not read), Stop is a 32 px button (the original's is 26 px), the spinner is not drawn.
- If the press never becomes an operation (a rejected command), the sheet reads "Working…" until it is closed; the original shows a failure.
- The log does not scroll (the original caps it at 220 px and scrolls); the sheet's open animation and `process.details` persistence are not built; the first frame of a sheet draws nothing (its body height is measured once).
- Only the toolbar's Fetch opens a sheet; the Push button still runs `remote.push` directly (the original opens a Push dialog first: states 019 / 028, next cards). A fetch started from elsewhere (menu, auto-refresh) opens none.
- Title, toggle and Close label sit 1 px away from the picture in places (ink boxes are tested within 1 px).

## UI-S5 detail

Defects found by comparing real pixels, each with a test written first:

1. **Translucent colours vanished on white** (`--separator`, hover layers, shadows). egui's `Color32::from_rgba_unmultiplied`
   premultiplies in linear space, egui's shader blends `src + dst*(1-a)` on sRGB values, so `rgba(209,217,224,.55)` became
   `(160,166,171,140)` and the divider painted as pure white. Test `a_translucent_token_composites_over_white_like_css`
   (red: `left: [255, 255, 255] right: [230, 232, 233]`; my expected triple was wrong arithmetic, correct is `[230, 234, 238]`).
   The probe afterwards: divider pixel `(230, 234, 238)` in both pictures.
2. **Stray white row** at y=316 across the whole window: the e2e-only `ui.separator()` was drawn even when the harness widgets were
   hidden. It now lives inside `Pump::draw_harness`.
3. **Search field advanced the layout by 22 px instead of 26** (`ui.put` moved the cursor back). Test red `left: 22.0 right: 26.0`.
4. **My own tolerance hid a 2 px error**: the layout test was tightened from 2 to 1 px; it then failed with `dashboard-open y: Rust 150.0, Electron 147.0`
   until the section label got its specified 16 px line box.
5. Card border colour was `separator-strong`; the snapshot's `.card` uses `--separator`. Border sits 1 px outside the inner box (x=30, y=26, x=1249, y=742).
6. The empty-state sentence was raw painter text, invisible to the e2e inspector and assistive technology; it is a labelled widget again.
   The old test asked for `No repositories yet`; the reference picture shows `No repositories yet. Open or clone one to get started.`, the test now asks for that.

Known residual differences (not fixed, by design or by lack of a source):

- Text runs are 2-4 % wider than in the Electron pictures (e.g. `RECENT REPOSITORIES` 152 px vs 144 px). Electron was captured on Linux with an
  unknown fallback face for `-apple-system`; the identity of that face is not in the repository, so the glyph widths cannot be matched.
- Button text looks a little heavier than the reference (weight 500 rendered by egui without gamma-correct text blending).
- The reference buttons have a faint shadow under them (rows 179-181); not drawn yet.
- Light theme only: no dark Electron pictures exist.

## Findings outside the cards (not caused by this work)

On the baseline commit `6d6c73a` (before this session) and on `rust_migrate` alike, `cargo test --workspace --no-fail-fast` on this Mac has
17 failing tests, identical on both (checked by running the same test binaries on a clean worktree of `6d6c73a`):

| Binary | Failing | Observed cause |
|---|---|---|
| `gx-platform` `tests/repo_watch.rs` | 8 | file-watcher events not seen (macOS FSEvents behaviour, not investigated) |
| `gx-platform` `tests/watch.rs` | 3 | same family |
| `gx-feature-status` `tests/status.rs` | 2 | watcher-driven refresh not seen |
| `gx-feature-revisions` `tests/commit_graph.rs` | 2 | graph-cache age tests (`a_graph_just_under_a_day_old_is_still_fresh`, `at_open_a_day_old_graph_gets_a_split_write…`) |
| `gx-feature-remote` `tests/remote.rs` | 1 | `clone_over_http_asks_for_the_password…` (test starts a local HTTP git server; cause not investigated) |
| `gx-feature-commit` `tests/commit.rs` | 1 | `reads_the_template…`: this Mac's `~/.gitconfig` sets `commit.template=/Users/tam/.stCommitMsg`, the test does not isolate the global git config, so "not configured" is false here |

These are P0/P4 mac-primary baseline items (stages board §5); none belongs to a UI card.

**An e2e test that needed the OS to call the window focused (fixed in UI-S10).** `ui_s6_05_branch_popover_pixels` failed 3 of 3 in a layout run and
18 of 20 when its test binary was run in a loop, on clean `HEAD` as on my working tree (`HEAD: pass=2 fail=18`, `current: pass=2 fail=18`), after
passing in every earlier run: `011-toolbar-toolbar-branch: focus ring at (289,67): Rust [209, 217, 224], Electron [9, 105, 218]`. egui's
`Response::has_focus()` is `ctx.input(|i| i.focused) && memory.has_focus(id)` and `input.focused` is false until the OS calls the window focused (a
window started from a test process, with another application in front, is not). A first-frame `ViewportCommand::Focus` only moved it to 6 of 20. The e2e
build now sets `raw_input.focused = true` in `raw_input_hook` (`apps/gitext/src/main.rs`, behind the `e2e` feature): 20 of 20 pass. Every test that looks at a
focus ring or typed text depended on this; the harness never made sure of it.

One more watcher test failed in three of the full `cargo test --workspace --no-fail-fast` runs (after UI-S7, UI-S9 and UI-S10) and passed when run alone:
`opening_a_repository_starts_its_watchers_and_closing_it_stops_them` (same file-event timing family; no code of it was touched by these cards). Likewise the e2e `harness` case `an_idle_app_draws_no_frames_once_settled` failed twice, each time directly after heavy cargo runs (after the UI-S9 workspace run, and after the UI-S10 clippy runs, the second time already with the focus fix) and passed in 8 of 8 reruns on a quiet machine; the dashboard it measures does not run any UI-S9 or UI-S10 code.
