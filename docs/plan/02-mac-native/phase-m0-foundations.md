# Phase M0: Foundations (platform service, command registry, menu model, keymaps)

**Goal:** the shared pieces every later phase needs, delivered **without any visible change** on
Windows and Linux and without changing macOS yet. After M0 the in-window menu strip renders from a
declarative model, shortcuts come from per-platform keymaps, and the renderer knows the platform and
window state.

**Gate:**
- Menu model, keymap and glyph formatting unit-tested in `@gitext/core`.
- The Windows/Linux `MenuStrip` (browse window and dashboard) renders from the model with the same
  items, order, enabled/checked state and shortcuts as today; `pnpm --filter @gitext/desktop` e2e (64
  tests) green.
- `pnpm check`, `pnpm lint:render`, `pnpm boundaries` green.

**Waves:** **A:** M0-01, M0-02 · **B:** M0-03 · **C:** M0-04, M0-05 (parallel after M0-03).

**Rules for every card in this plan:** follow `CLAUDE.md` (all logic in core, no inline JSX
conditions, `undefined` not `null`, comments on non-trivial logic, `.js` import extensions, no default
exports). UI cards add component tests for each visual state. Anything platform-specific in the
renderer hangs off `data-platform` or the `usePlatform()` hook, never off `navigator` sniffing
scattered in components.

---

### M0-01 · ADR: platform skins and the native menu (decisions Q1–Q7)
- **Lane:** DOCS · **Size:** S · **Agent fit:** any (owner reviews)
- **Depends on:** — · **Unblocks:** all · **Parallel-safe with:** M0-02
- **Read first:** this plan's `README.md` §3, §7; `../../architect.md` §6.1; `../../convention.md` §5–§6; `research-current-state.md`.
- **Creates / modifies:** `docs/adr/00NN-platform-skins-and-native-menu.md` (next free number), `docs/architect.md` (short "Platform skins" note under §6.1), this plan's `README.md` §7 (fill the answers).
- **Steps:**
  1. Record: menu = one model, two renderers (G1); skin selected by `data-platform` (G2); OS-provided colors (G3); interface-style setting (G6).
  2. Record the open questions with the owner's answers: min macOS version, icon set + license, Apple Developer credentials, shortcut set, vibrancy, terminal choice, multi-window deferral.
  3. State the dependency rule: native/Electron code only in `apps/desktop/src/main`; the model and keymaps in `@gitext/core`; skins in `@gitext/ui-dom` and `@gitext/tokens`.
- **Acceptance:**
  - [ ] ADR merged; Q1–Q7 each have a decided answer or an explicit "deferred to <card>".
  - [ ] `architect.md` links the ADR.
- **Verify:** review by owner.
- **Out of scope:** any code.
- **Notes:** blocks M6-01/02 only through Q3 (credentials); everything else can start.

### M0-02 · Platform service: platform info, appearance and window-state events
- **Lane:** DESK + PROTO + UI · **Size:** M · **Agent fit:** local-mac
- **Depends on:** — · **Unblocks:** M1-04, M2-01, M2-02, M3-02, M5-* · **Parallel-safe with:** M0-01, M0-03
- **Read first:** `apps/desktop/src/main/{index,service-map}.ts`, `src/preload/index.ts`, `src/renderer/{services,theme,main}.ts*`, `packages/protocol` event publishing (`publishEvent`); Electron docs: `nativeTheme`, `systemPreferences`, `BrowserWindow` events.
- **Creates / modifies:**
  - `packages/core/src/domain/platform.ts`: `PlatformInfo { platform: "mac"|"windows"|"linux"; osVersion; isDark; accentColor?: string; reducedMotion; reducedTransparency; highContrast; isFullScreen; isWindowFocused }` and `WindowState`.
  - `apps/desktop/src/main/platform-service.ts`: builds `PlatformInfo`, watches `nativeTheme "updated"`, `systemPreferences "accent-color-changed"`, window `enter-full-screen/leave-full-screen/focus/blur`; publishes `platformChanged`.
  - `service-map.ts` + `renderer/services.ts`: `getPlatformInfo()`.
  - `apps/desktop/src/renderer/platform.ts`: `usePlatform()` hook; on mount and on `platformChanged` sets `data-platform`, `data-window-state` (`active|inactive|full-screen`), `data-appearance` (`light|dark`) and `data-reduced-motion|transparency|contrast` on `document.documentElement`.
- **Steps:**
  1. Pure mapping function `toPlatformInfo(raw)` in core with a unit test (fake inputs for all three platforms).
  2. Main service reads real values; on Windows/Linux returns the same shape with mac-only fields `undefined`.
  3. Renderer applies the attributes before first paint (read synchronously from a `getPlatformInfoSync` exposed by preload, else flash of wrong skin).
  4. Comment why the attribute route is used (CSS-only skinning, no per-component JS branching).
- **Acceptance:**
  - [ ] `document.documentElement.dataset.platform` is `mac` on macOS, `windows`/`linux` elsewhere, set before first paint.
  - [ ] Toggling system dark mode, accent color, full screen and window focus updates the attributes live (manual on macOS; unit test with a fake emitter).
  - [ ] No behavior change anywhere yet.
- **Verify:** `pnpm --filter @gitext/core test -- platform`; e2e `platform.test.ts` reads the dataset (all OSes).
- **Out of scope:** using the attributes for styling (M2/M3).
- **Notes:** hot files: `service-map.ts`, `services.ts`: append one method, keep sorted.

### M0-03 · Command registry: stable command ids for every action
- **Lane:** CORE-F + UI · **Size:** L · **Agent fit:** any
- **Depends on:** — · **Unblocks:** M0-04, M1-*, M4-01 · **Parallel-safe with:** M0-02
- **Read first:** `apps/desktop/src/renderer/browse/{commands,menus,toolbars}.tsx`, `revision-grid/grid-context-menu.ts`, `left-panel/repo-objects-tree.tsx`, `packages/core/src/features/hotkeys/commands.ts`; `menu-spec.md` (the command ids).
- **Creates / modifies:**
  - `packages/core/src/domain/app-command.ts`: `AppCommandId` string-literal union (dot notation) covering every id in `menu-spec.md`, toolbar buttons, context-menu items and today's `HotkeyCommand`s; `AppCommand { id; args? }` with serializable `args` (strings, numbers, booleans, string arrays).
  - `apps/desktop/src/renderer/browse/command-registry.ts`: `createCommandRegistry(commands, deps)` returning `run(cmd: AppCommand): void | Promise<void>`; one table `id → handler`; unknown id throws a typed error (tested).
  - Refactor `menus.ts`, `toolbars.tsx`, `grid-context-menu.ts`, `repo-objects-tree.tsx`, `file-status-list.tsx`, `diff-tab.tsx` to build entries as `{ command: { id, args }, ... }` and resolve `onSelect` through the registry (a helper `entryFor(commandId, label, opts)`), **keeping the visible behavior identical**.
  - `dispatchHotkey` in `commands.tsx` becomes `registry.run({ id: hotkeyToCommand[...] })`.
- **Steps:**
  1. Define ids (naming: `<area>.<verb>`: `repo.refresh`, `branch.checkout`, `remote.pull`, `stash.save`, `history.goCommit`, `view.column`, …).
  2. Write the id union + a completeness test: every id has a registry handler; every handler id exists in the union.
  3. Migrate one menu at a time; run e2e after each (they exercise menus and context menus heavily).
  4. Keep `BrowseCommands` as the implementation; the registry only maps ids to it.
- **Acceptance:**
  - [ ] No menu/toolbar/context entry constructs a closure that calls `commands.*` directly; they carry a command id.
  - [ ] Registry completeness test green; 64 e2e green.
  - [ ] `pnpm lint:render` clean (helpers, not inline conditions).
- **Verify:** `pnpm --filter @gitext/core test -- app-command`; `pnpm --filter @gitext/desktop build && npx vitest run --config vitest.e2e.config.ts`.
- **Out of scope:** the native menu (M1); changing which commands exist.
- **Notes:** the largest refactor of the plan; split into sub-PRs per menu if needed (`M0-03a/b`). Hot files: `commands.tsx`, `menus.ts`.

### M0-04 · Menu spec and model in core (one definition, two renderers)
- **Lane:** CORE-F + UI · **Size:** L · **Agent fit:** any
- **Depends on:** M0-03 · **Unblocks:** M1-01, M1-02, M1-03, M4-01 · **Parallel-safe with:** M0-05
- **Read first:** `menu-spec.md`; `packages/ui-dom/src/{menu-model,menu}.ts*`; current `browse/menus.ts`; `packages/core/src/domain/rules/repo-state-gating.ts`.
- **Creates / modifies:**
  - `packages/core/src/features/app-menu/{context,spec,model,index}.ts`:
    - `MenuContext` (fields in `menu-spec.md` §4).
    - `MenuSpecItem { id; label; command?; args?; accelerator?: AppCommandId; when?: Predicate; checked?: (ctx) => boolean; children?: … ; dynamic?: (ctx) => MenuSpecItem[]; role?: MenuRole }`; `Predicate` is a named rule (`hasRepo`, `notDetached`, `selectedCount(n)`, `inState(...)`) so specs stay declarative and serializable.
    - `buildMenuModel(spec, context, platform, keymap): MenuModelNode[]` returns a **serializable** tree with `label`, `command`, `enabled`, `checked`, `accelerator` (already resolved and glyph-formatted for display), `children`, `role`, `separator`.
    - Two specs: `WINDOWS_MENU_SPEC` (today's structure, wording and mnemonics) and `MAC_MENU_SPEC` (`menu-spec.md`).
  - `apps/desktop/src/renderer/browse/menus.ts`: `buildMainMenus` becomes `toMenuStrip(buildMenuModel(WINDOWS_MENU_SPEC, ctx, platform, keymap), registry)`; adapter converts model nodes to `MenuEntry` for `MenuStrip`.
  - Dashboard menu uses the same adapter (its own context: `hasRepo:false`).
- **Steps:**
  1. Implement context, predicates and model builder with tests for every rule in `menu-spec.md` §4 (table-driven).
  2. Port today's menus into `WINDOWS_MENU_SPEC` (labels, mnemonics, icons, shortcuts, order); snapshot test the built model for a representative context set (no repo, repo, detached, merging, rebasing, bisecting, 2 selected, recents present).
  3. Add the adapter and switch the in-window strip to it; compare the rendered menu DOM before/after with a Playwright script on Windows/Linux CI (identical item text/order/disabled state).
  4. Write `MAC_MENU_SPEC` (data only; not rendered yet) and test its structural invariants: every command id exists in the registry union; every original entry is present (a mapping-table test built from `menu-spec.md` §3); no duplicate accelerators.
- **Acceptance:**
  - [ ] `MenuModelNode` is JSON-serializable (test round-trips it).
  - [ ] Windows/Linux strip unchanged (DOM comparison green).
  - [ ] Mac spec passes the invariants test.
- **Verify:** `pnpm --filter @gitext/core test -- app-menu`; e2e menus (`browse.test.ts`) green.
- **Out of scope:** native rendering (M1-02); IPC of the context (M1-01).
- **Notes:** core must not import DOM/Electron; icons are names only. Hot files: `menus.ts`.

### M0-05 · Per-platform keymaps, glyph formatting, conflict and text-field rules
- **Lane:** CORE-F + UI · **Size:** M · **Agent fit:** any
- **Depends on:** M0-03 · **Unblocks:** M1-05 · **Parallel-safe with:** M0-04
- **Read first:** `packages/core/src/features/hotkeys/{commands,keymap}.ts` and tests; `renderer/use-hotkeys.ts`; `settings/custom-pages.tsx` (hotkeys page); `menu-spec.md` §5; research F4–F6, F11–F13.
- **Creates / modifies:**
  - `keymap.ts`: `DEFAULT_KEYMAP_BY_PLATFORM { windows, linux, mac }`; effective keymap = platform defaults + user overrides (existing settings storage; overrides stay valid across platforms by command id).
  - Fix the two scope collisions on all platforms (`goToCurrentRevision` → mod+Shift+H, `checkoutRevision` → mod+Shift+K) and the label/behavior mismatch for Commit (menu shows the real binding).
  - `formatAccelerator(binding, platform)` → `⇧⌘G` on mac, `Ctrl+Shift+G` elsewhere; `toElectronAccelerator(binding)` → `Shift+CommandOrControl+G`; both unit-tested; used by the menu model, tooltips and the Hotkeys page (replace the local formatter in `custom-pages.tsx`).
  - `use-hotkeys.ts`: a modified key press inside a text field (INPUT/TEXTAREA/contentEditable) fires only if the binding is marked `allowInTextFields` (default false; true for `Enter`-based commit and `F`-keys); fixes F11.
  - Conflict checker `findConflicts(keymap, scopesActiveTogether)` and reserved-key list (macOS system + text-editing keys from `menu-spec.md` §5).
- **Steps:**
  1. Write tests first: no in-scope conflicts in any default keymap; no mac default uses a reserved key; every accelerator round-trips through both formatters.
  2. Implement platform maps from the `menu-spec.md` §5 table.
  3. Settings → Hotkeys page: show glyphs on mac; warn on conflict/reserved key when the user records a binding.
- **Acceptance:**
  - [ ] ⌘↓ in the commit message box no longer triggers Pull (e2e: type in the box, press the combo, assert nothing happened).
  - [ ] Conflict + reserved-key tests green for all three platforms.
  - [ ] Windows/Linux shortcuts identical except the two documented collision fixes.
- **Verify:** `pnpm --filter @gitext/core test -- hotkeys`; e2e `commit.test.ts` + a new `hotkeys.test.ts`.
- **Out of scope:** native accelerators (M1-05).
- **Notes:** user overrides saved earlier keep working (keyed by command id); document the two changed defaults in release notes.
