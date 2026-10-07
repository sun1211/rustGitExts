# ADR 0018: VS Code extension shell and isolation contract

**Status:** Proposed (owner flips to `accepted`). **Plan:** [`docs/plan/03-vscode`](../plan/03-vscode/README.md).

## Context

GitExt keeps all non-UI functionality in `@gitext/core`; each platform is a shell around it. Many users live
inside Visual Studio Code and want the revision graph, commit details and safe fetch/pull/push there. The VS
Code extension host is a Node process, so it can run `@gitext/core` with `@gitext/node` exactly like Electron
main does, and a webview is a sandboxed browser page that can talk to the host over `@gitext/protocol`.

The design lives in `docs/design/design-system.html` ("Screen — VS Code extension"): a single view with no
sidebar, a full-width revision grid, and a bottom split of commit message (left) and changed files (right,
List or Tree). Clicking a file opens VS Code's own editor; the pane never renders a diff itself.

## Decision

- **D1 Native first, webview where VS Code has no equivalent.** The revision grid and graph are a webview;
  diffs, quick picks, input boxes, notifications, progress, output, status bar and trees are VS Code's own.
- **D2 Coexist with the built-in Git extension.** GitExt adds its own view container, commands and status
  item; it never disables `vscode.git`.
- **D3 Settings.** Extension-host behaviour lives in `contributes.configuration`; GitExt's own ~316 settings
  stay in core's `SettingsService` (not surfaced in this first version).
- **D4 Port, do not share, desktop renderer code** (rule I5): ported files carry a header naming the source
  and commit. Consolidation into `@gitext/ui-dom` is master-plan work.
- The webview uses the design system's own CSS (`src/webview/design.css`, generated from the design page by
  `scripts/sync-design-css.mjs`), so classes and tokens match the design exactly; light/dark follows VS Code's
  theme kind.
- **R1 askpass without Node on PATH.** `AskpassSafeGitRunner` wraps the runner and starts its own askpass
  helper using VS Code's Node (`ELECTRON_RUN_AS_NODE=1`), without editing `@gitext/node` (rule I6).

## Isolation contract

I1 new code only in `apps/vscode/**` plus the listed docs/workflows and appended rows; I2 never edit
`apps/desktop/**`, `packages/*/src/**`, `packages/*/package.json` or existing tests; I3 shared infra is
append-only (root `package.json` scripts, `.dependency-cruiser.cjs` rules); I4 a missing core capability is a
master-plan card, not an app workaround; I5 ported desktop helpers carry a source header; I6 platform
adapters with different needs are wrapped, not changed; I7 `apps/vscode/scripts/check-isolation.mjs` fails a
change that breaks the above (CI: `.github/workflows/vscode.yml`).

## Known core gaps (`GAP→master`)

- Case-insensitive text filtering: `RevisionFilter` exposes `--grep` but not `--regexp-ignore-case`, so the
  Browse filter field is case-sensitive for message text.
- `GitExtensions.settings` (XML) import, forge/CI integration and the plugin API do not exist in core yet.
- `GitRepository` has no "blame against unsaved editor contents" (`--contents`), needed by V3-08.

## Consequences

Renderer code is duplicated between desktop and the extension (drift risk R2, mitigated by port headers and a
future drift-sweep card). The extension needs `git` ≥ 2.43 on the machine where the extension host runs
(`extensionKind: ["workspace"]`, so Remote-SSH, WSL and Dev Containers use that machine's git).

Open questions Q1–Q6 stay in the plan README (minimum VS Code version `^1.101.0`, extension id/publisher,
license, default keybindings, telemetry (none), webview E2E tool).
