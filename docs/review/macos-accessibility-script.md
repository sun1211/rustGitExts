# macOS accessibility script (VoiceOver, keyboard, display settings)

A written pass for card M6-05 of the [mac-native plan](../plan/02-mac-native/README.md). Do it on a
packaged build, once in light and once in dark, and record blockers in the sign-off table of the
review copy of the [checklist](desktop-feature-checklist.md).

**Setup:** System Settings ▸ Accessibility ▸ VoiceOver on (⌘F5). Open a repository with at least
three commits, a branch, a stash and a changed file.

## A. VoiceOver

| # | Do | Expect |
|---|---|---|
| 1 | ⌃F2 (menu bar), arrow through GitExt ▸ File ▸ … ▸ Help | Every menu and item is read with its shortcut; disabled items are announced as dimmed |
| 2 | VO+U (rotor) ▸ Windows | The window is named `<repo> — <branch>` |
| 3 | Tab / VO+→ across the toolbar | Every button has a name (Refresh, Pull, Push, Commit, Stash, Show in Finder, Open in Terminal); counts on Push/Commit are read |
| 4 | Open the branch popover (VO+Space on the branch button) | It is announced as a dialog “Branches”; the filter field is focused; each branch is an option, the current one selected |
| 5 | Move into the sidebar | Announced as a tree; sections and branches read with their expanded/collapsed state; VO+Shift+↓ enters a group |
| 6 | Move into the revision grid | Rows read message, author, date and id; selection changes are announced |
| 7 | Right-click equivalent (VO+Shift+M) on a commit | A native menu opens and is fully navigable |
| 8 | Commit: ⌥⌘C, type a message, Tab to the buttons | Sheet/panel announced; fields named; **Commit** is the default button; result announced |
| 9 | Trigger a destructive confirmation (Changes ▸ Undo Last Commit…) | The native sheet is read with its message; Cancel is the default |
| 10 | Start a fetch (⇧⌘F) | Progress and completion are announced (process window / notification) |
| 11 | Resolve a merge conflict through Branch ▸ In Progress | Banner text is read; buttons named |
| 12 | Settings (⌘,), move through the page list and a page | Pages are listed; controls have labels; changes are announced |

## B. Full Keyboard Access (System Settings ▸ Keyboard ▸ Keyboard navigation on)

- [ ] Tab order: toolbar → filter bar → sidebar → grid → details pane; Shift+Tab reverses
- [ ] Every toolbar button, popover item, tree row, tab and dialog control is reachable and operable with the keyboard only
- [ ] Focus is always visible (system focus ring, 3 px accent) and returns to the invoking control when a sheet closes
- [ ] Esc and ⌘. dismiss sheets, panels and popovers; ⏎ triggers the default button; ⌘⏎ commits from the message field

## C. Display settings

| Setting | Expect |
|---|---|
| Reduce motion | Sheets appear without sliding; no other animation |
| Reduce transparency | Sidebar becomes solid; menus stay legible |
| Increase contrast | Separators and borders stronger; no text below 4.5:1 |
| Dark / light switch while the app runs | Whole window follows immediately, including the accent color |
| Display scaling / zoom (⌘+ ⌘-) | Layout holds; nothing clipped at 200 % |

## D. Contrast check

Compute contrast for text/background pairs in the light and dark token tables (`packages/ui-dom/src/skins/mac.css`,
`apps/desktop/src/renderer/mac.css`): label on content, secondary label on window, selection text on
selection, link on content, diff added/removed foregrounds on their backgrounds, ref-label text on its
pill. Each must be ≥ 4.5:1 (3:1 for large text and icons). Record failures as bugs.

## Known limits

- Native chrome (menu bar, traffic lights, vibrancy, Dock) cannot be captured by the automated tests;
  this script and the checklist are how it is verified.
- Automated coverage: icon-only toolbar buttons have accessible names (`packages/ui-dom/test/tool-strip.test.tsx`);
  dialogs are `role="dialog"` with labels; the toolbar is a labelled `toolbar`.
