# Handoff: integration and end-to-end suites of the VS Code extension

**Agent:** claude-cli · **Cards:** V0-06 (integration runner), V6-03 (webview E2E) · **Reference:** the ViewDocs extension's `apps/vscode/test/{integration,e2e}`

## What exists now

- **Integration** (`apps/vscode/test/integration`, `.vscode-test.mjs`, `scripts/run-integration.mjs`): Mocha inside VS Code's extension host through `@vscode/test-cli`. 36 tests in
  three windows: activation (a window nobody has used), the main suite (repositories and Browse, commands against real git, refresh on external changes, safety and log privacy,
  `gitext:` documents and diffs), and Source Control (its own window: built-in Git keeps a repository open once it has opened it).
- **End to end** (`apps/vscode/test/e2e`, `scripts/run-e2e.mjs`): Playwright `_electron` drives the real VS Code window. 76 tests in 8 specs: smoke, repositories, browse, operations
  (through the real quick picks, input boxes and modal confirmations), lifecycle (external changes, background tab, reload window, open on startup), workbench (palette, Source Control
  button, key chords, webview-scoped keys, themes, Output), installed VSIX (`--vsix`), visual baselines (`--visual`).
- **Test hooks in the extension** (`src/host/testing/`, inert unless `GITEXT_E2E=1`): `GitExtTestApi` returned from `activate`, a file-based control channel (`state`, `command`, `setting`),
  and an output-channel recorder. `ExtensionHost` takes `{ e2e }`, records context keys and opened URLs, and does not open links in a test run.
- Shared fixtures: `test/support/repos.mjs` (workspace builder, git helpers, `createRestorer`). Layout, flags and the harness's hard-won rules: `apps/vscode/test/README.md`.

## Decision to confirm

Q6 named `wdio-vscode-service`. The suite uses Playwright `_electron` because the task pointed at the ViewDocs extension's suite, which does. README Q6 is updated.

## Defects the real VS Code found (fixed, with regression tests)

1. **`gitext.repositoryScanMaxDepth` and `gitext.repositoryScanIgnoredFolders` did not apply until the next discovery.** The host asked
   `affectsConfiguration("gitext.repositoryScan")`; VS Code matches a section by whole dotted segments, so that name matches neither key. Now each setting is named
   (`REPOSITORY_LIST_SETTINGS`, `test/unit/settings-events.test.ts`). The unit fake could not show this: nothing fired a configuration change.
2. **"Webview is disposed" thrown as an unhandled rejection** when a reply or event was posted after the Browse tab was closed. Reading `panel.webview` on a disposed panel throws
   synchronously, inside the request handler. `BrowsePanelManager` now tracks disposal and drops the post (`unit/extension.test.ts`). The unit fake now throws like VS Code does
   (my first fix assumed `postMessage` rejected; the integration run's stack trace showed otherwise).

## Findings left for the owner (not changed)

- **Find bar does not take the keyboard when opened from VS Code** (Cmd/Ctrl+F or `gitext.findInList`): the input appears but `document.activeElement` stays the page body, so typing right
  after the key does nothing; clicking the field works. `02-browse` clicks the field first and says why.
- **After a window reload the grid selects HEAD, not the commit that was selected.** The HEAD jump (`BrowsePanel.tsx`, "when the repository opens") replaces the restored selection. V3-10's note says
  the selection is persisted. The panel, active repository and filter text do come back (`04-lifecycle` asserts those and prints what the grid selected).
- `gitext.showAllRepositoriesInSourceControl` takes effect at the next discovery, not when it is toggled (the integration test triggers one with a scan setting).
- The content provider reads any repository named in a `gitext:` URI (`probe(parts.repo)`), and a missing file is an empty document plus a log line, by design. Only code in the extension
  host can open such a URI, so this is an observation, not a hole.
- The plan's `pnpm --filter @gitext/vscode …` does not match: the package is `gitext`. Use `--filter ./apps/vscode`.

## Not covered

Restricted Mode (VS Code trusts a folder opened from the command line in a fresh profile; the pause-and-resume logic is unit-tested), a pull with a credential prompt, interactive rebase,
resolving a conflict (aborting is covered), a settings page (none yet), line staging (not built). Neither suite runs in CI: both open windows and need a display (`xvfb-run` on Linux).
Visual baselines are for macOS only (`test/e2e/visual/darwin`); they depend on the machine's fonts, hence opt-in.

## Verify

`pnpm --filter ./apps/vscode test` (494 unit/webview tests) · `… test:integration` (36) · `… test:e2e --vsix --visual` (76).
