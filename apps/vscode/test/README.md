# Tests of the VS Code extension

Four layers, from cheap to costly. Write a test in the lowest layer that can show the behaviour.

| Layer | Folder | Runs in | Reaches the extension through | Use it to check |
|---|---|---|---|---|
| Unit | `unit/` | Node (vitest), a fake `vscode` (`support/vscode-fake.ts`) | direct calls | host logic, commands against real git with a scripted UI, pure helpers |
| Webview | `webview/` | jsdom (vitest, Testing Library) | a fake transport | every screen state of the Browse panel |
| Integration | `integration/` | **VS Code's own extension host** (`@vscode/test-cli`, Mocha) | `vscode.commands.executeCommand` and the extension's test API | the host against the real VS Code API: activation, commands, context keys, settings, status bar, `gitext:` documents, diffs, Source Control |
| End to end | `e2e/` | a **separate Node process** that drives the VS Code window (Playwright `_electron`) | the real UI (clicks, keys, quick picks, dialogs, the webview's `data-testid`s) plus a file-based control channel | what a person sees and does: prompts, confirmations, key bindings, themes, the panel's screens, reload |

Integration tests cannot see the webview; end-to-end tests can, but cost tens of seconds each and are the likeliest to flake.
If the question is "does the extension host do the right thing", write an integration test. If it is "does the person see and get the right
thing in the webview, with the real keyboard and mouse", write an end-to-end test.

## Running

```
pnpm --filter ./apps/vscode test                    # unit + webview (vitest)
pnpm --filter ./apps/vscode test:integration        # builds, then runs in a real VS Code (~1 min)
pnpm --filter ./apps/vscode test:e2e                # builds, then drives a real VS Code (~3 min)
```

(The package is named `gitext`; the plan's `@gitext/vscode` does not exist, so select it by folder.)

Both suites need a VS Code on the machine: the one in the usual install folder is found, or set `GITEXT_VSCODE_PATH` to its executable
(1.101 or newer). They open real windows and take the keyboard focus while they run. Neither runs in CI yet (a display is needed: `xvfb-run` on Linux).

Options (`node scripts/run-integration.mjs`, `node scripts/run-e2e.mjs`):

| Flag | Suite | Meaning |
|---|---|---|
| `--no-build` | both | use the `dist/` that is there (a stale build proves nothing: leave it out after changing `src/`) |
| `--grep=<text>` | both | only tests whose name contains the text (`a\|b` for several in E2E) |
| `--files=<a,b>` | integration | only these files, in one window |
| `--spec=<name>` | E2E | only the spec file whose name contains the text |
| `--visual` | E2E | include the pixel comparisons (`07-visual`), off by default: they depend on the machine's fonts |
| `--update-baselines` | E2E | write the visual baselines (look at the images before committing them) |
| `--vsix` | E2E | include `06-vsix`: packages the extension and runs the installed VSIX in a clean profile |

`GITEXT_E2E_KEEP=1` keeps the E2E work folder (workspace, remote, profiles) for a look. Failure screenshots are written to `e2e/screenshots/`.

## What the tests run against

`support/repos.mjs` builds a workspace in a temp folder (both suites use it): `demo-repo` (the unit tests' fixture history, with a tracked bare
`origin.git` outside the workspace), `tools/scripts-repo` (nested, no remote), and a plain file. Scenarios change repositories the way a
terminal does (`git` through `execFileSync`: test setup only; the code under test reaches git only through `@gitext/core`) and put them back with
`createRestorer`. Commits have fixed dates, so hashes are the same on every run.

## The test hooks in the extension

Designed in, inert in a user's window (`src/host/testing/`):

- `GITEXT_E2E=1`: `activate` returns a read-only **test API** (`GitExtTestApi`: repositories, active repository, the model behind the views, status bar texts,
  context keys, the output channel's lines, URLs the webview asked to open); links are recorded and not opened; the output channel is recorded.
- `GITEXT_E2E_CONTROL=<folder>`: a **control channel** (`in.json` / `out.json`) for what Playwright cannot do from outside the extension host:
  `state`, `command` (any command id; `wait: false` returns at once, for commands that ask the person something) and `setting` (changes a user setting
  through the configuration API, which is reliable; editing `settings.json` from outside depends on VS Code's file watcher, which now and then misses it).

## End-to-end harness: things learned the hard way

- **Open the palette by command**, not F1 (`paletteCommand`): a key pressed while the focus is inside the webview frame sometimes never reaches VS Code.
  The key bindings themselves are tested in `05-workbench`. The palette rows are read once their list has settled, and the exact row is reached with the arrow keys
  (the palette ranks `Amend Last Commit…` above `Commit…`).
- **A quick input that closed keeps its title in the page**, hidden: `quickInputTitle` reports only a visible one.
- **A panel that just opened or was revealed moves the keyboard focus a moment later**, and a quick input opened before that is closed by it: wait with
  `untilFocusSettled()` after opening Browse by a click on a tree row.
- **Webview clicks** need the pointer to arrive and rest before it presses (`click()`); Playwright's own `click()` is too fast for a VS Code webview.
- **Native menus and dialogs cannot be driven.** The harness sets `window.dialogStyle: custom` and `files.simpleDialog.enable`, so confirmations and the folder picker
  are VS Code's own HTML. A webview's context menu is native on macOS: the data that selects it (`data-vscode-context`) is checked, and the menu's commands are
  run with the arguments the menu would pass.
- The editors draw text with **non-breaking spaces**; normalise ` ` before comparing.
- **Time zone and dates in baselines:** the visual suite runs VS Code with `TZ=UTC` and hides the Date column ("10 months ago" changes with the calendar).
- **Restricted Mode** cannot be entered from the command line in a fresh profile (VS Code trusts the folder), so it stays on the manual checklist;
  the pause-and-resume logic is unit-tested (`unit/extension.test.ts`).
