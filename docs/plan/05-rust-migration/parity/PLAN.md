# UI parity plan: the Rust app against the Electron native layout

Method copied from the ShareX Rust rebuild (`/Users/tam/data/ai/shareX_Rust/docs/plan/v6/`: `PROMPTS_ui_parity_fix_loop.md`,
`ui-parity/04-implementation-plan.md`). Spec in order of authority: (1) the Electron pictures in `electron-native/` and their
`*.layout.json` (rect, font, colour of every test id); (2) the design system `docs/design/design-system-artifact-snapshot.html`
(tokens, component rules); (3) `$SRC` component source. Never a value taken from the current Rust code.

## 0. Rules for this plan

1. Never change a test, an expected value, a threshold (`xtask/src/parity_image.rs` `Params::default()`) or a reference picture
   to make something pass. A threshold change needs the owner.
2. Tests come from the spec: sizes and positions from `*.layout.json` (±2 px), colours from the design tokens, texts from the
   pictures. Each card writes its tests first and keeps the failing output.
3. Done for a state = `cargo xtask parity` says `size ok, layout ok` **and** the behaviour test passes **and** the evidence
   picture (`target/parity/evidence/<id>.png`, Electron left, Rust right) was looked at. The tool compares block boundaries and
   content rows only; icons, colours, weight and text are checked by eye and by the colour/behaviour tests.
4. A state that the screen cannot reach has no Rust picture ("not captured"), never a picture of another state.
5. One Conventional Commit per finished card, footer `Refs: <card>`, no AI trailer. Update `apps/gitext/tests/e2e/E2E-REPORT.md`
   for every E2E added or re-run.
6. Limits that stay open: light theme only (no dark Electron pictures exist); fonts and OS chrome (title bar, native menu,
   native context menus) are not in the pictures; Electron was captured on Linux (Inter-like fallback font, no SF).

## 1. How to run it

```sh
cargo xtask e2e --suite parity          # photograph the Rust app in the reference states -> target/parity/rust/<id>.png + .json
cargo xtask parity [--ids a,b]          # measure -> target/parity/report.json, evidence/<id>.png, overlay/<id>.{electron,rust}.png
```

The window is resized to 1280 x 773 logical px (the Electron pictures are the content area of a 1280 x 800 window). The
sidecar holds the display scale the app drew at (`ui.screenshot` reports `scale`); the tool never guesses it.

## 2. Baseline (macOS arm64, 2026-12-18, commit `7e9d1ce`)

| State | Result |
|---|---|
| 001 dashboard | size ok, layout differs (recall 1 %, precision 3 %) |
| 002 browse, nothing selected | size ok, layout differs (recall 1 %, precision 8 %) |
| 003 browse, commit selected | size ok, layout differs (recall 3 %, precision 15 %) |
| 004..042 | not captured: the screen has no `tab-*`, `row-worktree`, toolbar popovers, context menu, find bar, native menu |

Cause (looked at in `evidence/003-…png`): the Rust window is the classic walking skeleton (menu strip, flat text toolbar, a
three-column list). The target is the native layout: 52 px in-window toolbar, 260 px left panel, graph + 4-column grid,
pill-tabbed lower pane. Zero of the 42 states is signed off.

## 3. Cards (order = dependency order)

Numbers are `x,y w×h` from `electron-native/003-…layout.json` (window content coordinates).

### UI-K1 · Tokens, font, icons (shared; changes every screen)
- **Evidence:** Rust draws egui's default visuals and font; the pictures use the design system's light palette and Inter-like type 13 px.
- **Expected:** `--window #f6f8fa`, `--content #fff`, `--separator rgba(209,217,224,.55)`, `--label rgba(31,35,40,.92)`, `--accent #0969da`,
  `--selection-tint rgba(9,105,218,.13)`, radius 6 / 8, font Inter (OFL) 13 px, mono `ui-monospace`. Icons are lucide (ISC), 14-16 px.
- **Tests (first):** every colour of the light theme equals the design token (hex from the snapshot); the visuals use them (panel fill,
  selection fill, accent button fill); the font family list starts with Inter; each icon name used by a screen resolves to a drawable SVG.
- **Done when:** unit tests pass and a screenshot of the dashboard shows the new fill (`#f6f8fa` window, white card).

### UI-S1 · Browse frame and toolbar (states 002, 003 top strip; 009-033 later)
- **Expected rects:** toolbar 0,0 1280×52; toggle-left 78,10 32×32; repo 135,11 135×30; branch 278,11 93×30; search 421,11 170×30 with
  inline toggles Aa/ab/.*/✦ at 597,15 21×22 · 620 · 642 · 664; Fetch 702,11 87×30 + menu 789,11 26×30; Push 824,10 85×32; Commit
  918,10 126×32 (accent fill, count badge); refresh 1069,10 · file-explorer 1109 · filter-options 1149,10 37×32 · settings 1194 · more 1234
  (32×32 white, radius 6). Below it a 1 px separator at y=51.
- **Test ids:** `browse-window`, `toolbars`, `toolbar-*` as listed; macOS shows no menu strip in the window (native menu is P8-04).
- **Tests (first):** each id exists with the rect above ±2 px at 1280×773; Commit button fill is `#0969da`; classic strip still available
  with `GITEXT_INTERFACE_STYLE=classic` (existing `menu_toolbar` suite runs in that mode).
- **Done when:** the layout tests pass; parity row 002/003 strip region improves (the `y=51` boundary matches).

### UI-S2 · Left panel (260 px)
- **Expected:** `left-panel` 0,52 260×721; `sidebar-repo-tabs` 0,62 260×83 (repo card with close ×, dashed "Open another repo…", search
  "Search branches, tags, remotes…"); `repo-tree` 0,175 260×563 with sections BRANCHES (feature ▸ folder, **main** ● selected),
  REMOTES (origin ▸), TAGS (v1.0, v1.1), STASHES (On main: WIP on app), WORKTREES / SUBMODULES empty states with a `+` button;
  `left-panel-footer` 0,738 260×35 with six 22×22 toggles. Vertical divider at x=260.
- **Tests (first):** ids and rects; section order; a tag row per tag, a stash row per stash from the kernel (real git, demo repo); filter
  narrows the tree; double-click on a branch runs `branches.checkout`.

### UI-S3 · Revision grid and graph
- **Expected:** `revision-grid` 261,52 1019×420; header 29 px (MESSAGE · AUTHOR · DATE · ID, 11 px caps, label-3); rows 32 px
  (`row-commit` 19 px high text at x=333); graph lanes in x 261-330 (lane colours `--lane-1..8`, 10 px nodes, merge squares);
  working-tree row `row-worktree` "Uncommitted changes 2 files"; stash rows ("On main: WIP on app", index row) before HEAD;
  ref badges (`v1.0`, `feature/login`, `HEAD main origin/main v1.1`); avatar 16 px; relative dates ("1 year ago"); hover card.
- **Tests (first):** row count and order for the demo repo; ref labels per row; relative-date text; selection of row 2 shows the
  lower pane; graph painter unit tests (lane assignment from `gx-graph`, shapes at known coordinates).

### UI-S4 · Lower pane
- **Expected:** `lower-tabs` 261,473 1019×300; pill tabs `tab-commit` 275,480 93×26, `tab-diff` 370,480 67×26, `tab-tree` 439,480 95×26;
  `commit-info` 261,512 (author link, `<email>`, "committed 3/1/2025, 10:00:00 AM", Hash/Parents/Children chips in mono,
  message card, "Derives from"); Diff tab: `diff-file-list` 261,512 280×261 + `file-viewer` 542,512 738×261 with
  `diff-layout` Unified/Split; File tree tab: `file-tree-toolbar` 32 px + `file-tree` 300×229.

### UI-S5 · Dashboard (state 001)
- **Expected:** `dashboard` fills the window on `#f6f8fa`; white card 31,27 1218×716 radius 8; title "GitExt" 22 px/600; subtitle;
  RECENT REPOSITORIES + `dashboard-search` 61,145 897×26 + `dashboard-list`; right column GET STARTED with `dashboard-open`
  1019,147 200×32, `dashboard-clone` 187, `dashboard-create` 227; PINNED with star empty state; vertical divider at x=988.

### UI-S6 · Toolbar popovers: repository, branch, "more" (states 010/032, 011/026, 025)
- **Evidence:** the pills and the "…" button open nothing (STATUS UI-S1). Spec: `repo-popover.tsx`, `branch-popover.tsx`, `more-menu.tsx`,
  `packages/ui-dom/src/popover.tsx` (`placePopover`), `skins/mac.css` `.ui-popover`, `mac.css` `.popover-menu-*`.
- **Expected (dumps `010`, `011`, `025`, window coordinates):** popover = fill `--content` at 94 %, 1 px `--separator` border, radius 10,
  padding 8, shadow `0 10px 30px` of `rgba(20,20,22,.22)`, 4 px under its anchor, left edge on the anchor's, slid 8 px inside the window.
  `repo-popover` 135,45 240×77 (item 144,54 222×24; rule; `repo-popover-dashboard` 144,89 222×24 with "⇧⌘D"); `branch-popover` 278,45 230×297
  (`branch-popover-filter` input 317,57 171×20 focused; items 287,84 / 108 212×24; New Branch… 143, Checkout… 167; scope rows 202 / 226 / 250;
  Show reflog 285, Show only first parent 309); `more-menu` 1092,46 180×90 (rows 55 / 79 / 103, 162×24). Rows: 24 px high, 8 px side padding,
  8 px gap, 15 px check column, 12.5 px label, 11 px `--label-3` shortcut right-aligned, hover = `--selection` fill with white text;
  rule = 1 px, 5 px above and below, 2 px side inset.
- **Behaviour (spec):** the repo pill lists the open repository (checked), up to 5 other recents (a click opens it), "Open Dashboard…" goes to the
  dashboard; the branch pill lists local branches sorted, the current one checked, the field filters them, a click on another checks it out; the
  scope rows, "Show reflog" and "Show only first parent" are the grid's filter (`to-revision-filter.ts`); Escape or a press outside closes;
  the pill looks pressed while its popover is open.
- **Tests (first):** kit geometry (popover size from its rows equals 240×77 / 230×297 / 180×90; placement left/top/slide), row model tests,
  e2e `layout` rectangles of every id above against the dumps, behaviour tests on the demo repository (branches listed, checkout, filter
  narrows the list, Escape closes, open recent), break-its on padding / row height / gap.
- **Done when:** the three popovers' rectangles equal the dumps in the live app, pictures `010/011/025` are captured and compared.
- **Not in this card (needs P6/P7 dialogs):** "New Branch…", "Checkout…", "Stash…", "Command Log" open their dialogs.

### UI-S7 · Toolbar states the reference passes through: sidebar hidden, filter focus and toggles, Smart mode, Refresh (states 009, 012-016, 021, 030, 033)
- **Evidence:** the reference clicks the toolbar controls one after the other without resetting (STATUS UI-S6 detail), so these pictures
  carry the state of the earlier clicks: the left panel hidden from 009 on, Smart on from 016 on. Side by side (`target/parity/evidence`):
  Rust had no focus ring on the toolbar field, the Smart hint still read "Filter commits, files…", `.*` looked like an enabled chip,
  on-chips had no accent border, chip labels were 3 px wider ("Aa" 16 columns against 13), and Refresh left the stash row selected where
  the reference selects HEAD's row (parity 021: recall 88 % / precision 84 %).
- **Spec:** `filter-toggles.tsx` (`getFilterPlaceholder`: "Smart search commits…"; `isRegexPressed`; Regex `disabled` in Smart mode),
  `styles.css` `.ui-search-toggle-on` (1 px accent border, accent tint) and `:disabled { opacity: .4 }`, `skins/mac.css`
  `.ui-search:focus-within`, `browse-window.tsx` `refreshAndFocusHead` ("Only jump back to HEAD when the user didn't move the selection
  while it was fetching").
- **Expected (picture / dump pixels):** field focused: 1 px `(9,105,218)` border + 3 px ring `(139,184,236)` at x 392..395, y 7..10 / 41..44,
  x 692..695; on-chip edges `(9,105,218)`, inside `(230,240,251)`; dimmed `.*` darkest ink g 193 (enabled ≈ 103); chip labels 13 columns
  wide; 009 rectangles (`revision-grid` 0,52 1280×420, `lower-tabs` 0,473, `file-tree` 0,544 300×229, `row-commit` x 72); after Refresh the
  HEAD row background is `(223,235,250)` and the first row's `(240,246,253)`.
- **Tests (first):** unit `the_hint_names_the_mode`, `regex_is_off_and_disabled_in_smart_mode`, `the_focus_ring_follows_focus_within_the_field`,
  `a_disabled_chip_fades_to_forty_percent`, `an_on_chip_has_an_accent_border`, `refresh_selects_head_once_the_new_page_arrives_and_nothing_moved`,
  `refresh_leaves_a_selection_the_user_moved`, `refresh_without_a_head_row_is_dropped`; e2e `layout` `ui_s7_01..03` against the dumps and
  pictures above; break-its on label size, focus-within, the jump request.
- **Not in this card:** 017-020 / 024 / 031 (pull, push, commit, settings dialogs, Fetch menu), 022 (opens Finder), 023 (filter options),
  the grid scrolling to HEAD after Refresh, the fetch that the original's Refresh runs first (Rust's Refresh reloads local history and status).

### UI-S8 · Grid row context click (state 008)
- **Evidence:** the reference's 008 shows the first commit row selected after a right click (the working-tree row was selected in 007); the
  menu itself is drawn by the OS and is not in the picture. Rust ignored secondary clicks on rows.
- **Spec:** `revision-grid.tsx` `handleContextMenu` ("Right-clicking outside the selection selects that row first (standard list
  behaviour)"; inside the selection the selection stays; the shift-click anchor is not moved).
- **Expected:** row tints at x 806 of picture `008` (first row `(223,235,250)`, the working-tree row back to its own tint).
- **Tests (first):** unit `a_right_click_outside_the_selection_selects_that_row`, `a_right_click_inside_the_selection_keeps_it`; e2e `layout`
  `ui_s8_01` (007 tints, right click → 008 tints, right click again → unchanged); client `right_click_id_with_label`; break-it: no selection change.
- **Not in this card:** the context menu's items and its drawing (native menu, P4/P8), multi-row right clicks in the e2e.

### UI-S9 · Sheet and process dialog (state 017; 027 is the same dialog on a second Fetch)
- **Evidence:** the Fetch button runs `remote.fetch` and shows nothing (STATUS UI-S1). The reference shows a modal sheet over a dimmed window.
  Spec: `dialogs/basic-dialogs.tsx` (`ProgressSheet`, `renderProgressStatus`, `getOperationIcon`, `getProcessTone`), `dialogs/progress-title.ts`
  (`Fetch` → "Fetching…"), `skins/mac.css` `.ui-dialog*` (sheet), `mac.css` `.process-*`, `--c-overlay`.
- **Expected (dump `017`, window coordinates, 1280×773):** `process-dialog` 430,301 420×171 (centred); title bar 42 px (padding 18/20/2, icon 18, gap 8, title
  16 px/22 semibold, close control 20 px round, 7 px from the right); `process-status` 451,356 378×15 (11 px, "Done" in `--success`); gap 12;
  `process-output` 451,383 378×12 (empty: padding 6/8, 11 px, background `--diff-gutter-bg`, radius 6); `process-details-toggle` 451,430 70×15
  ("Hide details ▴", 11 px, `--label-2`); `dialog-ok` 761,421 68×32 labelled "Close" (primary); box = `--window` fill, 1 px `--separator` border,
  radius 12, shadow-3; scrim = `--overlay` over the whole window (white content reads (183,184,185), the toolbar (181,182,185)).
  Height = 2 + 42 + (12 + body + 12) + (14 + 32 + 18) = 171 for a 39 px body.
- **Behaviour (spec):** the press opens the sheet at once; while the operation runs: accent icon, spinner + "Working…" (or git's own "Writing objects: 62% (186/300)"),
  Stop; when it ends: success icon/"Done" (green), "Failed (exit code N)" (red) or "Stopped", the output log (stdout and stderr), no Stop; Close, ×, Escape and Enter
  close it; the toggle hides/shows the log; the page below does not react while it is open.
- **Tests (first):** kit geometry (height 171 for a 39 px body, centred rect 430,301, body/footers rectangles, scrim colour over white = (183,184,185)),
  screens model (title per label, status text per state, tone per state, which operation the sheet follows), e2e `layout` rectangles of every id above against dump
  `017` plus pixels (scrim, fill, border, shadow, title ink, "Done" ink) against picture `017`, behaviour (Fetch opens it, Close/Escape close it, the toggle hides the
  log), break-its on body gap / footer padding / scrim.
- **Not in this card:** the running state is compared to no picture (the reference has none) and has no progress bar, no live log and a 32 px Stop button (the
  original's is 26 px); Push/Pull/Clone dialogs with their own forms (019 and 028 are the Push dialog: next cards), the sheet's open animation (scale 0.97 → 1 in
  200 ms), the log's scroll (max 220 px), dark theme pictures.

### UI-S10 · Dashboard with a recent repository (state 040)
- **Evidence:** the parity suite now photographs 040 (the pill's "Open Dashboard…" with the demo repository in the history): 94 % / 90 %. The picture shows a
  blue folder, the name over a one-line caption `<path> · opened just now`, and a chevron; Rust draws a grey folder, the path alone, no chevron.
  Spec: `dashboard.tsx` (`renderRepoRow`, `renderRepoText`, `renderFavoriteToggle`, `formatOpened`), `mac.css` `.dashboard-repo*`, `styles.css`
  `.dashboard-favorite`.
- **Expected (dump `040`, window coordinates):** `dashboard-repo` 61,181 897×44 (padding 0 30 0 10, gap 8, radius 6, hover `--control-hover`);
  folder icon `DashboardFolderGit` 23 px, accent on the first row of the Recent group, `--label-2` on the others and in Pinned (a favourite shows `star`);
  name 14 px/20 semibold `--label` at x 102; caption 12 px/16 `--label-2`: `<path> · opened <just now | N units ago | yesterday>`;
  chevron (7 px square, 1.6 px `--label-3` border rotated −45°, 12 px from the right edge): ink 942..946 × 198..207; `dashboard-favorite` 906,192 22×22
  (invisible until the row is hovered, gold when on), a click toggles `recent.setFavorite` and does not open the repository.
  Picture ink boxes: icon 73..91 × 195..211 (accent (9,105,218)), name 102..176 × 190..202, caption top 208 bottom 219 (width follows the path),
  chevron colour (129,131,134), caption colour (89,92,96).
- **Tests (first):** screens model (`repo_caption` per elapsed time: under a minute "just now", a day to two "yesterday", otherwise the grid's relative text;
  `row_icon` per favourite flag; `icon_tint` first Recent row accent), e2e `layout` rectangles of `dashboard-repo` and `dashboard-favorite` against dump `040`,
  pixels (icon, name, caption, chevron ink boxes within 1 px, colours within 2 levels), behaviour (the star toggles the favourite and does not open the
  repository; a click on the row opens it), break-its on icon colour and chevron.
- **Not in this card:** `~` for the home folder (no home lookup exists outside the platform layer), the current branch in the caption (the original reads it
  lazily and the reference shows none), the missing-folder row with "Locate…", groups/categories, context menu.

### UI-S11 · Panel dialog and the Push dialog (states 019 and 028, the same dialog on a second press)
- **Evidence:** the toolbar's Push button runs `remote.push` at once (STATUS UI-S1); the reference opens the Push dialog first, over a dimmed window, and the
  parity suite photographs nothing there. Spec: `dialogs/remote-dialogs.tsx` (`PushDialog`, `renderPushOptions`, `getDefaultRemote`), `skins/mac.css`
  (`.ui-dialog-panel*`, `.ui-groupbox`, `.ui-form-row`, `.ui-textbox/.ui-select`, `input[type=radio]`, `.ui-tabs-underline`, `.ui-button-flat`), `styles.css`
  (`.push-tab`, `.push-tabs { height: 250px; margin-top: 6px }`).
- **Expected (dump `019`, window coordinates):** `push-dialog` 310,152 660×470 (centred; radius 12, `--window`, 1 px `--separator`, shadow-3, over the `--overlay` scrim);
  title bar 38 px with its rule at y 190 (icon `push` 15 px `--label-2`, "Push" 13 px/600, both centred; × at x 949..955, y 168..174); body padding 12, content
  x 323..944 (622 wide) from y 203 on, scrolling; `push-remote` 532,270 265×24; `push-url` 532,301 413×24 (disabled: opacity 0.5); "Manage remotes" 803,266 142×32;
  tabs `tab-branch` 331,334 138×32 (selected: weight 600, 2 px accent underline at y 364..365), `tab-tags` 471,334 106×32, `tab-multiple` 579,334 186×32 (padding 14 + an
  empty 14 px icon slot + 6, so width = text + 48), rule at y 366; `push-local-branch` 535,378 158×24; `push-remote-branch` 717,378 220×24; `push-show-options` 331,409
  606×32 (flat); footer rule at y 564, `dialog-cancel` 805,577 76×32, `dialog-ok` 890,577 63×32 (primary); overlay scrollbar thumb x 960..965, y 194..531, (226,231,236)
  (content 405 px in a 372 px body). Ink boxes of the picture are the test's probes (legend, radios 15 px with accent ring and 7 px dot, labels, chevrons 6×4 at the
  select's right, tab labels). The first field (`push-remote`) has the keyboard: accent border and 3 px ring.
- **Behaviour (spec):** Push opens it; Remote/URL radios enable one of the two fields; the remote list is the repository's, default the current branch's upstream remote,
  else `origin`; the branch select lists local branches, default the current one, and the target text follows it; Push with an empty destination says "Specify a remote
  or URL to push to."; otherwise it closes the dialog and runs `remote.push` (`fromBranch`, `toBranch` only when it differs, `track`, force mode), then the process sheet
  follows the operation; Cancel, ×, Escape close it, Enter submits; the page below does not react while it is open.
- **Tests (first):** kit geometry (panel rects from the dump, title/body/footer positions, tab widths = text + 48), screens model (default remote, default branch, target follows the
  branch, empty destination error, argument set of the push command), e2e `layout` rectangles of every id above against dump `019`, pixels (scrim, fill, border, rules, ink boxes,
  focus ring, disabled fill, thumb), behaviour (Push opens it, radios switch the enabled field, Cancel/Escape/× close it, Push runs and opens the sheet), break-its.
- **Built beyond the picture (spec, no picture):** the options toggle ("Show options" / "Hide options") with its three checkboxes (Replace tracking reference → `track`, Force with lease →
  `force: "force-with-lease"`, Force push), the remote and branch lists (a plain list under the field: the reference's is the browser's native select and is not in the picture), the error line
  under the tab block (node `push-error`). A plain **Force push is refused** with "A force push needs a confirmation, which is not available yet." because core requires `confirmed`
  (`CommandError::NeedsConfirm("remote.confirmForce")`) and the confirmation dialog is not built; nothing runs. The other two tabs show no body and their Push says "This tab is not available yet."
- **Not in this card:** the "Push tags" and "Push multiple branches" tab bodies, the force-push and push confirmations, "Manage remotes" (the button says "Manage remotes is not available yet."),
  the resize grip's behaviour (it is drawn), the options' own picture (there is none: no reference state shows them open), the hover/focus rings of the other controls, dark theme pictures.

### UI-S12 · Create-new-repository sheet (state 037)
- **Evidence:** the dashboard's "Create Repository…" asks for a folder and runs `git init` there at once (STATUS UI-S5); the reference opens a form first
  (picture/dump `037`, reached through File ▸ New Repository…, which the native layout does not have: the dialog is reachable from the dashboard button only).
  Spec: `dialogs/repo-tools-dialogs.tsx` (`InitRepositoryDialog`, `createRepository`, `TARGET_PROBLEM_TEXT`), `dialogs/dialog-kit.tsx` (`OperationDialog`,
  `useDialogOperation`), `skins/mac.css` (`.ui-dialog-sheet*`, `.ui-button-primary:disabled`, `.ui-dialog-close` rule for sheets with a Cancel), `libs/repo-model`
  `resolve_repository_target` (already ported).
- **Expected (dump/picture `037`, window coordinates):** `init-dialog` 350,173 580×428 (box rows 173..599, i.e. 427.5 px laid out at y 172.75 and snapped); body from
  x 371, y 228 (538 wide, 295.5 high): caption "Location" 11 px `--label-2`, `init-directory` 371,250 452×24 (focused: accent border + 3 px ring), Browse 829,246 80×32;
  caption "Name", `init-name` 371,309 538×24 with the placeholder "Detected from the location"; the hint paragraph (13 px, two lines 18 px apart from y 349),
  `init-target` 371,404 538×18; the rule at y 448 and "Repository type" (13 px/600) with two radios at y 482 and 503 (15 px, accent ring and 7 px dot on the first);
  footer `dialog-cancel` 750,549 76×32, `dialog-ok` 834,549 75×32 (disabled primary: fill (144,188,238) = accent 45 % into white, text white 70 %, no border). No close
  control (the footer has a Cancel).
- **Behaviour (spec):** the location box takes the keyboard when it opens; the name box shows the name detected from the location until one is typed, a typed name makes
  the location its parent folder; the preview line shows the folder or what is missing ("Choose where to create the repository.", "Enter a name for the repository.", the
  bad-character text); Create is disabled while something is missing and Enter then does nothing; Create runs `workspace.init {path, bare}` (central = `--bare --shared=all`),
  a personal repository is opened afterwards, a central one is not; a failure keeps the dialog and shows the reason; Cancel and Escape close it, a started `git init` is not undone.
- **Needs from outside the screen:** `workspace.init` must clear the previous result when it starts (core test first); the kit's sheet snaps its edges, hides the close control
  when the footer has a Cancel, and draws a disabled primary button as the CSS does and reports it disabled.
- **Tests first / done when:** the cases of STATUS UI-S12; `cargo xtask parity` has no 037 row (no opener in the capture suite); the evidence picture is looked at.

### UI-S13 · Clone sheet (state 039)
- **Evidence:** the dashboard's "Clone Repository…" asked for a folder and ran `remote.clone` with `{path}`, which the command does not take (it needs `from` and `to`), so it
  could not work; the reference opens a form (picture/dump `039`, File ▸ Clone Repository…, not built: the dialog is reachable from the dashboard button only). Spec:
  `dialogs/remote-dialogs.tsx` (`CloneDialog`), `skins/mac.css` (`.ui-dialog-sheet*`, `input[type=checkbox]`, the check glyph `skins/glyphs/check-white.svg`), `icons-mac/CloneRepoGit.svg`,
  `libs/repo-model` `folder_name_of` / `join_folder_path`, core `remote.clone` (`from`, `to`, `bare`, `initSubmodules`, `branch`, `depth`, `open`).
- **Expected (dump/picture `039`):** `clone-dialog` 320,127 640×520 (box rows 127..645: 519.5 px laid out at y 126.75, snapped); body from x 341, y 182 (598 wide, 387.5 high with an empty
  preview line); captions 11 px; `clone-from` 341,205 512×24 (focused: accent border + ring) with Browse 859,201 80×32; `clone-to` 341,267 512×24 with `clone-to-browse` 859,263;
  `clone-subdirectory` 341,326 598×24; `clone-branch` 341,381 598×24; rule at y 427, "Repository type" (13 px/600), two radios at y 461 and 482; rule at y 519; `clone-submodules` and
  `clone-full-history` checkboxes 15×15 at 341,529 and 517,529 (accent fill, white check 10 px, 1.4 px stroke); the preview line `clone-target` at y 565 (0 px high while empty);
  `dialog-cancel` 786,595 76×32, `dialog-ok` "Clone" 870,595 69×32 (disabled primary). Title icon `clone` (the original `CloneRepoGit`). No close control.
- **Behaviour (spec):** the source box takes the keyboard when it opens; the source suggests the subdirectory (last segment without `.git`) until the user types one; the preview line is the destination
  joined with the subdirectory; Clone is disabled without a source and a destination, Enter then says "Specify the repository to clone and a destination folder."; Clone closes the dialog and runs
  `remote.clone` (trimmed source, target, `bare`, `initSubmodules`, `branch` only when typed, `depth` 1 only without the full history, `open`) and the repository is opened when it worked;
  Cancel and Escape close.
- **Needs from outside the screen:** the kit's checkbox draws the original check glyph (`check-white`), and the sheet title uses the original clone icon.
- **Tests first / done when:** the cases of STATUS UI-S13; `cargo xtask parity` has no 039 row (no opener in the capture suite); the evidence picture is looked at.

### UI-S14 · Settings dialog: frame, page tree and the "Git Extensions" checklist (states 024 / 031 / 036)
- **Evidence:** the toolbar's gear did nothing (`native_intents("toolbar-settings")` is empty); the reference opens a 1000×700 panel (dump/picture `031`, identical in `024` and `036`). Spec:
  `settings/settings-dialog.tsx` (`SettingsDialog`, `buildTree`, `redirectToFirstChild`, `MAC_PAGE_ICONS`), `settings/custom-pages.tsx` (`ChecklistPage`), `mac.css` (`.settings-*`, `.checklist-*`,
  `.check-ok/.check-bad`), `skins/mac.css` (`.ui-banner`, `.ui-tree-row*`, `.ui-tree-twisty`), `libs/settings-model` `settings_pages()`; core `settings.loadConfig`.
- **Expected (dump/picture `031`):** `settings-dialog` 140,37 1000×700 (panel: centred gear icon and "Settings", rules at rows 75 and 679, close ×, the browser's resize grip at the bottom right); left pane 200 px
  (window colour, 1 px rule on its right, corners 10 px at the left); `settings-search` 149,86 183×24 "Type to find"; `settings-tree` 149,116 183×553: roots 28 px with a twisty, an amber 8 px diamond (2 px corners, turned
  45°) and a bold label, sub-pages 28 px (a depth-2 label wraps, "Browse repository window" is three lines, the row 52.875 px) with a 17 px icon and 12.5 px labels, the selected row in the selection tint with an accent
  label; page pane from x 369: title 16 px/600, `settings-instant-note` 369,127 742×39 (accent tint, accent-strong text), `settings-page` 369,176 742×487, `checklist` 369,180 736×172 with five 26 px rows
  (check or cross 15 px, 13 px label, 12 px detail against the right edge) and the "Check settings at startup" checkbox; footer `settings-ok` 911,692 50×32 (primary), `settings-cancel` 970,692, `settings-apply` 1054,692
  (disabled).
- **Behaviour (spec):** the gear opens the dialog on "Git Extensions" and asks the core for the merged config of the open repository and the git version; a row selects its page (a page that only groups others opens its
  first sub-page); a twisty folds; the search keeps the matches and what leads to them and unfolds everything; the checklist: git found (`git version <v>`), user name and e-mail (`name <email>`), merge tool, diff tool, editor
  (`not set`, `not set (git will use its default)`), each green with its value or red; OK, Cancel, ×, Escape and Enter close (nothing can be changed on the pages built, so there is nothing to save); Apply is disabled until
  something changes.
- **Needs from outside the screen:** core `settings.loadConfig` takes `scope: "effective"` (merged view, read-only: a set or unset is refused) and answers the git version; the kit's panel takes a plain body (no padding, no scrolling)
  and draws the browser's resize handle exactly (pixel by pixel, in its own two greys, one pixel further left than before); the original icons `settings-gear`, `theme-system`, `external-link`, `key`, `information` and the checklist's
  check and cross.
- **Tests first / done when:** the cases of STATUS UI-S14; `cargo xtask parity` has 024 and 031 rows (the capture suite opens them with the gear); the evidence picture is looked at.

### UI-S15 · Commit dialog: frame, both file lists, viewer, message area (states 020 / 029)
- **Evidence:** the toolbar's Commit button only shows a count; the reference opens a 1080×720 panel (dump/picture `020`, identical in `029`: `020` and `029` differ in no node). Spec: `dialogs/commit-dialog.tsx`
  (`CommitDialog`, `stagedToolbar`, `messageEditor`, `renderStatusStrip`), `browse/file-status/file-status-list.tsx` (`FileStatusList`, `buildNodes`, `renderHeading`, `renderSummary`), the file viewer of the Diff
  tab, `styles.css` `.commit-*`, `mac.css` `.commit-*` / `.file-status-*` / `.file-viewer-*`.
- **Expected (dump `020`):** `commit-dialog` 100,27 1080×720 (the kit's panel: centred check icon and "Commit", close ×, resize grip); left column 380 wide, a 1 px rule, right column 697: `commit-unstaged` 101,66 380×260
  (group-by button 109,72 49×24, filter 24 px high with 12 px sides, heading "UNSTAGED CHANGES (2)" at 11 px/600 upper case, `commit-unstaged-tree` 101,158 380×131 with 24 px rows: a folder row "src" with its twisty, `app.ts` under it with an
  "M" pill, `notes.txt` with a "?" pill, `file-status-summary` 101,290 380×36 "2 files changed"); the staging strip 109,334 (`toolbar-stage-all` 32×32, `toolbar-stage` 91×32 "Stage", `toolbar-unstage-all`, `toolbar-unstage` 108×32);
  `commit-staged` 101,366 380×340 (heading "STAGED CHANGES (0)", `commit-staged-tree` 101,458 380×247 "No staged changes."); `file-viewer` 482,66 697×428 (the Diff tab's viewer toolbar, "Select a file to see its changes.");
  the message area from y 494 (1 px rule, window colour): `toolbar-commit-message-menu` 498,509 184×32, `toolbar-commit-templates` 688,509 189×32, `toolbar-commit-options` 884,509 98×32, `commit-message` 498,547 665×67 (placeholder "Commit message"),
  `commit-amend` 498,630 15×15 "Amend commit", `commit-subject-counter` 625,630 "0/72", `commit-stash` 663,622 200×32, `commit-reset-all` 875,622 169×32, `commit-button` 898,662 104×32, `commit-push-button` 1009,662 154×32 (primary);
  footer: `commit-status-strip` 117,719 1046×15 "Demo Dev <dev@example.com>", "Branch: main", "Staged: 0", "Ln 1 Col 1" right aligned.
- **Behaviour (spec, this card):** the button opens the dialog; the lists are the status snapshot split into unstaged (not in the index) and staged (in the index), as a path tree; a click selects a file and shows its diff in the viewer (unstaged
  untracked files with a plain diff of the new file); Stage / Unstage and a double-click move the selected files (all with the "all" buttons) through the core; the counter shows the subject length against 72; Commit with an empty message says
  "Please enter a commit message.", with nothing staged "There are no staged changes to commit." (both in `commit-error`); otherwise `commit.create`, the message clears; Escape and × close.
- **Not in this card (NOT STARTED, recorded in STATUS):** Commit & push, Amend and its extras, Stash staged changes, Reset all changes, the message/templates/options menus, group-by menu, context menus, applying single lines, persisted split
  sizes and resizing, the conflict button, keyboard shortcuts of the dialog, the regular-expression filter (029 differs in nothing; the strip's Ln/Col follow the caret in this card).
- **Tests first / done when:** the cases of STATUS UI-S15; `cargo xtask parity` has 020 and 029 rows; the evidence picture is looked at.

### Later (NOT STARTED in this round): states 008 context menu items (the menu itself is native and not in the picture), 017-020/022-024/027-029/031 other toolbar states, 034 find bar, 035-042 native menu dialogs,
the dark theme, native macOS menu bar and sheets (P8-04), every dialog of P6/P7.

## 4. Status

Single board: `parity/STATUS.md` (one row per card: DONE / PARTIAL / BLOCKED: reason / NOT STARTED, with the command output).
