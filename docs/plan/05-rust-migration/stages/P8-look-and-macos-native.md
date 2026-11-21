# P8 · Same look and the macOS native skin

**Goal:** the Rust app looks like v1.2 in every screen state, in the classic skin and in the macOS native skin, in
light and dark mode. The native skin covers the menu bar, toolbar, sheets, system colours and the dock. The owner signs
off on a side-by-side sheet.

**Read first:** `../ARCHITECTURE.md` §14 (skins), §17 (visual level); README D8 (visual bar). `$SRC` UI paths are under
`apps/desktop/src/renderer/`, and E2E files are under `apps/desktop/e2e/`.

**Visual check (D8):**

- `cargo xtask visual` captures every screen state listed in `fixtures/visual/states.toml` from the Rust app, with the
  same window size, fixture repo, data dir and fake clock as the `$SRC` capture.
- It compares each capture with the `$SRC` PNG: pixels differing by more than 16 in any channel count as changed.
- Each state passes at **≤ 3 %** changed pixels.
- It writes `target/visual/sheet.html`: `$SRC` | Rust | diff for every state, so the owner can look at all of them.

## Steps

| Step | Do | Port from (`$SRC`) | Tests | Done when |
|---|---|---|---|---|
| P8-01 | Export the `$SRC` screenshots of every screen state: run `$SRC` (`main` @ `89f2a32` worktree) with a capture script that opens each state (every dialog, every settings page, every browse layout, dashboard, utility windows) in classic + native skin, light + dark, at the `$SRC` window sizes, with fixed fixture repo, data dir and clock. Write `fixtures/visual/states.toml` (state id, how to reach it as control-channel steps, window size) | `e2e/visual/mac-visual.test.ts` (7 states) and `__screenshots__/mac-darwin27/` as the model; dialog list of P6 + P7 | `fixtures/visual/src/<skin>-<theme>/<state>.png` + `README.md` with the exact command | every dialog (64), settings page (14), browse layout and window has a state; `ls fixtures/visual/src/*/ \| wc -l` matches `states.toml` × 4 |
| P8-02 | Window sizes, minimum sizes and remembered bounds per window kind and skin, from `desktop-model` window chrome; sheets sized as `$SRC` sheets | `apps/desktop/src/main/{window-state,utility-windows}.ts`, `features/window-chrome.ts` | E2E `native-windows` **9**; write: bounds restored after restart, off-screen bounds moved back on screen | `cargo xtask e2e --suite native_windows` → 9/9 |
| P8-03 | Classic-skin visual parity: kit first (every widget state in a kitchen-sink window against `$SRC` `ui-dom` pages), then screen by screen in the order of `states.toml`. Fix tokens, padding, fonts, icon sizes; never change behaviour here. Port `$SRC` visual cases | `packages/ui-dom/src/*.css`, `apps/desktop/src/renderer/**/*.css`, `theme.ts` | `cargo xtask visual --skin classic` over all states (light + dark); E2E `ui-components`, `misc-components` stay green | every classic state ≤ 3 % (report lists the worst 10 with %); a state over the bar is fixed or listed for the owner in README §6 with its % |
| P8-04 | macOS native skin: `muda` menu bar (app menu, Window menu, Services), unified toolbar look, sheets for dialogs, system accent + label colours (`SystemColors`), vibrancy where `$SRC` has it, dock menu + badge, SF Symbols-equivalent icons; native menu host behaviour (menu item → command in the focused window, enabled state from `enabled()`) | `apps/desktop/src/main/{native-menu,system-colors,os-integration}.ts`, `renderer/{skin.ts,mac/*}`, `packages/ui-dom/src/native-menu-host*` | E2E `native-menu` 15, `native-toolbar` 14, `native-ui` 18, `native-dashboard` 9, `native-diff` 6, `mac-components` 7, `mac-design` 25 = **94**; unit `native-menu-host` **3**, `mac-icons` **5**; `e2e/visual/mac-visual.test.ts` **7** | `cargo xtask e2e --suite native_menu --suite native_toolbar --suite native_ui --suite native_dashboard --suite native_diff --suite mac_components --suite mac_design --repeat 3` → 94/94; `cargo xtask visual --skin native` every state ≤ 3 % |
| P8-05 | Accessibility and keyboard: every interactive widget has an AccessKit role + name; full keyboard path through browse window and every dialog (Tab order = `$SRC`); VoiceOver reads the grid row (subject, author, date); focus ring visible; respects "reduce motion" and "increase contrast" | `$SRC` `aria-*` attributes; `app-dialogs` › "rules every dialog follows" | write test `a11y_tree`: walk the AccessKit tree of every state in `states.toml`, fail on an unnamed interactive node; write E2E `keyboard_paths` (browse + 5 dialogs by keyboard only) | `cargo xtask e2e --suite a11y_tree --suite keyboard_paths` → pass; VoiceOver check on 3 screens recorded in the Result note (owner or VERIFIER with screen recording) |
| P8-06 | Owner visual sign-off: the master sends `target/visual/sheet.html` (classic + native, light + dark) and a 5-minute screen recording of the daily flow; the owner approves or lists screens to fix | — | — | owner's "approved" written in README §6 with date; any listed fix becomes a new step `P8-03b` |

## Phase done result

- [ ] 8 native suites (**94** + `native-windows` 9 = 103 cases) green 3× on `mac-primary`.
- [ ] Visual: every state in `states.toml`, both skins and both themes, ≤ 3 %. The exceptions are approved in README §6.
- [ ] Unit: `native-menu-host` 3, `mac-icons` 5 ported. Visual cases: 7 `$SRC` mac-visual states included.
- [ ] Owner sign-off recorded.
