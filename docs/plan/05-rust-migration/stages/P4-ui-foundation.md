# P4 · UI foundation and walking skeleton

**Goal:** these parts work in the real app on macOS:

- the egui widget kit (port of `packages/ui-dom`);
- the shell (windows, menus, hotkeys, modals);
- the composition root;
- the E2E harness.

The thinnest real slice proves it: start → dashboard → open a repo → see its history → quit → restart → the repo is in
Recent. It must pass 20 runs out of 20.

**Read first:** `../ARCHITECTURE.md` §7.3 (feature UI + screen pattern), §14, §17.3–§17.4; `../RULES.md` §2.1 rule 4.

```
 P4-01 tokens + i18n + icons ─► P4-02 ui-kit part 1 ─► P4-03 ui-kit part 2 ─┐
                                                                             ├─► P4-04 shell + composition root
                                                      P3-10 (all features) ─┘        └─► P4-05 control channel + E2E harness
                                                                                               └─► P4-06 walking skeleton
```

**Widget rule:**

- Every widget takes a `TestId` with the `$SRC` `data-testid` value and writes it into its AccessKit node.
- Every widget has an AccessKit role and label.
- Every widget draws only from its arguments.
- Every widget has `egui_kittest` tests.

## Steps

| Step | Do | Port from (`$SRC`) | Rust target | Tests (port → write) | Done when |
|---|---|---|---|---|---|
| P4-01 | Tokens: colours (light, dark, `original-palette`), spacing, radius, type scale, graph lane colours, generated into `ui-kit::theme`. i18n: English catalog with the **same keys** as `$SRC`, lookup with placeholders, missing-key check in `cargo xtask ci`. Fonts: OS UI font where licensed, bundled open fonts for fallback (CJK, emoji), `ATTRIBUTION.md`. Icons: `lucide-static` + GitExt icons from `$SRC` rasterised at build time | `packages/tokens/src/{index,original-palette}.ts`; `packages/i18n/src/index.ts`; `apps/desktop/src/renderer/{icons.ts,theme.ts,i18n.ts}` + `assets/` | `crates/ui-kit/src/{theme,icons,fonts}/`, `crates/kernel/src/i18n.rs`, `assets/` | `packages/tokens/test/index.test.ts` **14**, `packages/i18n/test/index.test.ts` **7**; + every `$SRC` i18n key exists in the Rust catalog (a test that reads `$SRC` keys) | `cargo nextest run -p gx-ui-kit -E 'test(theme) \| test(i18n)'` → pass; `cargo xtask ci` fails when a key is removed (red check) |
| P4-02 | Widgets part 1: button, icon button, checkbox, radio, text field, text area, number field, combo, link, label (`controls.tsx`); `Modal` + `Sheet` + dialog buttons + inline `dialog-error`, Escape closes only the top modal, Enter = default button, OK disabled until valid (`dialog.tsx`); list box; popover; tooltip; segmented control; tab control | `packages/ui-dom/src/{controls,dialog,list-box,popover,tooltip,segmented-control,tab-control}.tsx` | `crates/ui-kit/src/widgets/` | controls 26, dialog 4, list-box 7, popover 7, tooltip 6, segmented-control 4, tab-control 6 = **60** (DOM-only checks such as CSS class names are ported as the behaviour they guard: focus, keyboard, disabled, role) | `cargo nextest run -p gx-ui-kit` → 60 ported + edge pass |
| P4-03 | Widgets part 2: menu + menu model (submenus, separators, accelerators, disabled reason), tool strip (overflow menu), tree view (lazy children, keyboard, context menu), split container (drag, min sizes, remembered ratio), virtual grid (`show_rows`, column resize, keyboard selection, multi-select) | `packages/ui-dom/src/{menu,menu-model,tool-strip,tree-view,split-container,virtual-grid}.tsx`; spike B code | `crates/ui-kit/src/widgets/` | menu-model 7, tool-strip 3, tree-view 5, split-container 4, virtual-grid 4 = **23**; + virtual grid with 100k rows draws only visible rows (kittest counts rows drawn) | `cargo nextest run -p gx-ui-kit` → 83 ported + edge pass |
| P4-04 | `crates/shell`: viewport registry (browse window per repo session; utility windows), window chrome from `desktop-model` (1280×800 default, min 900×560), `window-state.json` bounds; menu strip built from `menu-model` + command metadata; hotkey dispatch from the keymap (scopes); modal stack per window; banner area; context-menu host; IPC-only `service-map` methods become shell code (`setMenuContext`, `setWindowInfo`, `runAppCommand`, `showContextMenu`, `showMessageSheet`, `setAppBadge`, `pickDirectory`, `pickSaveFile`, `pickOpenFile`). `apps/gitext`: composition root (ARCHITECTURE §9.1), `askpass` mode, single-instance forward (basic), `--smoke-exit` | `apps/desktop/src/main/{index,menu,menu-controller,command-dispatcher,window-state,desktop-hooks}.ts`; `apps/desktop/src/renderer/{App.tsx,app-commands.tsx,command-registry.ts,menu-context-store.ts,use-hotkeys.ts,keymap-store.ts,use-persisted-state.ts,app/*}` | `crates/shell`, `apps/gitext/src/{main,askpass,cli}.rs` | no direct `$SRC` unit file; write kittests: menu item disabled with the reason from `enabled()`; hotkey in dialog scope does not fire the browse command; Escape with 2 stacked modals closes 1 | `cargo nextest run -p gx-shell -p gitext` → pass; `cargo run -p gitext -- --smoke-exit` → exit 0; idle app draws 0 frames in 10 s (frame counter test) |
| P4-05 | `crates/control` (from spike D, ARCHITECTURE §17.3), only with feature `e2e`; `crates/e2e-client` with the `$SRC` helper names (`launch_app`, `open_repo`, `click_menu`, `run_menu_label`, `wait_for`, `callBridge` → `engine_execute`); `test-support`: fixture repos from `fixtures/repos`, git HTTP server; `xtask e2e` (build e2e binary, isolated data dir/HOME per test, run suites, write results); `apps/gitext/tests/e2e/E2E-REPORT.md` with every `$SRC` suite and case listed as "not yet ported" + owner step | `apps/desktop/e2e/support/{harness,ui,layout,git-http-server}.ts`; `apps/desktop/e2e/E2E-REPORT.md`; `apps/desktop/scripts/run-e2e.mjs` | `crates/{control,e2e-client,test-support}`, `xtask/src/e2e.rs`, `apps/gitext/tests/e2e/` | write suite `harness`: launch + quit, `ui.inspect` finds a widget by test id, click, type, key chord, `engine.execute`, screenshot of one window, fake folder picker answer, settled wait | `cargo xtask e2e --suite harness` → all pass 20/20; `cargo xtask ci` confirms release build has no `gx-control` |
| P4-06 | Walking skeleton through real features: dashboard (empty) → `repo.open` with a picked folder → browse window shows the revision grid with the repo's commits (subject, author) → quit → restart with the same data dir → dashboard Recent lists the repo → open it from Recent | `apps/desktop/src/renderer/{dashboard.tsx,browse/browse-window.tsx}`; `e2e/dashboard.test.ts` case 1, `e2e/browse.test.ts` case 1 (expected values) | minimal `features/domain/{workspace,browse,revisions}/src/ui/`, `features/core/recent/src/ui/` | new E2E suite `walking_skeleton` (checks the grid shows exactly the recipe's commit subjects in order, and `repositories.json` contains the path) | `cargo xtask e2e --suite walking_skeleton --repeat 20` → **20/20**; E2E-REPORT updated |

## Phase done result

- [ ] 83 ui-dom cases + 21 tokens/i18n cases ported and passing (`native-menu-host` 3 moves to P8-04).
- [ ] The control channel drives the real app by `$SRC` test ids, with no sleep.
- [ ] `walking_skeleton` 20/20 on `mac-primary` (run record in the P4-06 Result note: machine, OS, display, git
  version).
