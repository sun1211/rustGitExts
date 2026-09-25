# Implementation notes (mac-native plan)

What was built for phases M0-M6, where it differs from the cards, how each part is verified, and what
is left. Status per card: [`STATUS.md`](STATUS.md). Decisions: [ADR 0017](../../adr/0017-platform-skins-and-native-menu.md).

## Where things are

| Concern | Code |
|---|---|
| Command ids | `packages/core/src/domain/app-command.ts` |
| Menu spec, model, context, hotkey map | `packages/core/src/features/app-menu/` (`windows-spec.ts`, `mac-spec.ts`, `model.ts`, `context.ts`, `hotkey-map.ts`) |
| Per-platform keymaps, glyphs, accelerators, reserved keys | `packages/core/src/features/hotkeys/keymap.ts`, `services/hotkey-service.ts` (stores overrides only) |
| Window chrome and state rules | `packages/core/src/features/window-chrome.ts` |
| OS-integration rules (open URL, terminal argv, Dock badge, notifications, title) | `packages/core/src/features/os-integration.ts` |
| Native dialog descriptors (context menu, message sheet) | `packages/core/src/features/native-dialogs.ts` |
| Update rules | `packages/core/src/features/updates.ts` |
| Platform info | `packages/core/src/domain/platform.ts`, `apps/desktop/src/main/{platform-service,system-colors}.ts` |
| Native menu, window, Dock, updater | `apps/desktop/src/main/{native-menu,menu-controller,menu,window-state,native-ui,os-integration,updater,command-dispatcher,desktop-hooks,index}.ts` |
| Renderer wiring | `renderer/{platform,command-registry,app-commands,menu-model,menu-context-store,keymap-store,use-hotkeys}.ts(x)`, `browse/browse-command-handlers.ts` |
| Skin | `packages/ui-dom/src/skins/mac.css`, `apps/desktop/src/renderer/mac.css`, `dialog.tsx` (sheet/panel), `native-menu-host.tsx`, `popover.tsx`, `icon.tsx` (mono icons) |
| Icons | `apps/desktop/scripts/gen-mac-icons.mjs` → `renderer/assets/icons-mac/` |
| Packaging | `apps/desktop/electron-builder.yml`, `build/{icon.*,entitlements.mac.plist}`, `.github/workflows/`, `docs/release/` |

## Deviations from the cards

| Card | Planned | Built | Why |
|---|---|---|---|
| M0-03 | Every menu, toolbar and context entry carries a command id | Menus, hotkeys and the native menu run through the registry; toolbar buttons and context menus keep their closures | Context menus are serialized by item id with the callbacks kept in the page (`native-menu-host.tsx`), so they never needed command ids; converting them would only add risk |
| M2-05 | New `SegmentedControl` component | Tabs and splits restyled in CSS | Same result with no API change |
| M3-07 | Sidebar width transition | Not built | The split container resizes by inline size; animating it would fight the drag handle |
| M5-08 | `NSServices` "Open in GitExt" | Open With, Dock drop, `gitext://`, and an Automator Quick Action guide | A macOS Service needs a native provider object; Electron does not register one, so the entry would show in Finder and fail |
| M6-01 | Universal build verified | Unpacked arm64 build verified, universal configured | A universal build was not run locally |
| M6-02 | Signed and notarized | Workflow and guide only | Needs Apple credentials |
| M6-04 | Green macOS CI | Workflow written | Not run on GitHub yet |
| M6-05 | VoiceOver pass | Script written, toolbar names fixed | A person has to run it |

## Bugs found and fixed on the way

- Modified hotkeys fired inside text fields (⌘↓ in the commit message ran Pull): bindings now opt in (`allowInTextFields`).
- Default keymap collisions on Windows/Linux (Go to current revision vs Cherry pick, File Explorer vs Checkout revision): moved to Ctrl+Shift+H / K.
- Menu label showed `Ctrl+Space` for Commit while the binding was `Ctrl+Enter`: shortcut text now comes from the keymap.
- A closed `Popover` swallowed Escape from every dialog (its effect ran without an anchor).
- A merge/rebase that stops on conflicts showed an error inside the dialog: it now closes and the banner takes over.
- `safeStorage` (a synchronous Keychain read that can raise a system dialog) was touched on every credential prompt: it is now read only when something was saved.
- Semantic system colors came back for the wrong appearance when the app forced Dark/Light: they are read only when following the system.
- `.gitignore` had `build/`, which would have dropped the icon and entitlements from the repository.

## Verification

| Kind | Where | Count (macOS) |
|---|---|---|
| Core unit tests | `packages/core/test` | 482 |
| ui-dom unit/component tests | `packages/ui-dom/test` | 28 |
| Desktop unit tests | `apps/desktop/test` | 10 |
| E2E (classic UI on every OS, native UI on macOS) | `apps/desktop/e2e` | 15 files, 115 tests |
| Screenshot baselines | `pnpm --filter @gitext/desktop test:visual` | 4 |
| Boundaries, render lint, typecheck, lint | `pnpm check`, `pnpm lint:render`, `pnpm boundaries` | clean |

Native chrome that no test can see (traffic lights, vibrancy, menu bar rendering, Dock, real
notifications, real key presses through the native menu) is on the checklist §28 for a person.

## Still to do (needs a human or a credential)

1. Run `ci.yml` on GitHub (macOS 13/14, Linux) and fix what the runners show.
2. Provide Apple Developer ID credentials and do a dry run of `release-mac.yml` (M6-02), then build the universal DMG.
3. Walk through checklist §28 and `docs/review/macos-accessibility-script.md` on macOS 12, 13, 14, 15, Intel and Apple Silicon (M6-05, M6-08).
4. Decide the update feed (`publish:` block or `GITEXT_UPDATE_FEED`) so **Check for Updates…** appears in releases.
5. Optional later work: multi-window and native tabs, Liquid Glass after an Electron upgrade, Finder Sync extension.
