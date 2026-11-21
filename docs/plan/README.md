# Plans

GitExt has five plans. They are separate folders with their own cards and status boards, and one
shared working protocol.

| Folder | Plan | State |
|---|---|---|
| [`01-master-parity/`](01-master-parity/README.md) | **Master plan.** Rebuild Git Extensions as GitExt: shared `@gitext/core`, desktop (Electron) at full parity, then agent + web, mobile, browser mode. Phases 0–9, 182 cards. Includes the reference of the original UI layout and the UI gap analysis. | Desktop parity implemented (see its [`PROGRESS.md`](01-master-parity/PROGRESS.md) and [gap analysis](01-master-parity/phase-6-ui-migration-gap-analysis.md)); web, mobile and agent not started |
| [`02-mac-native/`](02-mac-native/README.md) | **macOS-native refinement.** Make the desktop app look and behave like a real Mac application (native menu bar, unified title bar and sidebar, system colors, native context menus and sheets, Dock/Finder/Keychain integration, signed and notarized universal build) while Windows and Linux keep the current classic UI. Phases M0–M6, 48 cards. | Implemented (44 done, 2 in review, 2 waiting on a human): see [`IMPLEMENTATION.md`](02-mac-native/IMPLEMENTATION.md) |
| [`03-vscode/`](03-vscode/README.md) | **VS Code extension.** `apps/vscode`: GitExt inside Visual Studio Code. Native VS Code surfaces (SCM, trees, diff/merge editors, quick picks) plus webviews (revision graph, dialogs, settings), all on `@gitext/core`. Strict isolation: no change to other apps or shared package logic. Phases V0–V6, 64 cards. | Planned, not started: see [`STATUS.md`](03-vscode/STATUS.md) |
| [`04-performance/`](04-performance/README.md) | **Whole-app performance.** Removes unneeded work found by the [2026-11-12 review](../review/2026-11-12-whole-app-performance-review.md): cold start, idle, focus, editor saves, deep history, background tabs, long sessions, and the VS Code extension. Every card is measured before and after with the R0 harness. Phases R0–R6 (R6 optional), 39 cards. | Implemented through R5 (R6 awaits the owner's decision D7, ADR 0020): see [`STATUS.md`](04-performance/STATUS.md) and the [results](../review/2026-11-12-performance-plan-results.md) |
| [`05-rust-migration/`](05-rust-migration/README.md) | **Rust migration.** Port the Electron desktop app (`main` @ 89f2a32, v1.2.0) to a pure-Rust core and an egui UI on branch `migrate_rust`, for Windows, macOS and Linux, with the same behaviour, look and user data, and the `$SRC` unit, integration, E2E and visual tests ported. Stages RM0–RM13, 122 steps. Own rules, prompts and checker (`tools/check_plan.py`); the VS Code extension stays TypeScript. | Planned; waiting on the owner's blocking decisions (RD-01…RD-14, see [`00-discovery.md`](05-rust-migration/00-discovery.md) §8): see [`PLAN.md`](05-rust-migration/PLAN.md) |

## How to work with the plans

- **Protocol:** [`01-master-parity/AGENT_PROTOCOL.md`](01-master-parity/AGENT_PROTOCOL.md) applies to both plans
  (claim a card, one card per PR, handoff notes, review checklist). Card format and hot-file rules are in
  [`01-master-parity/README.md`](01-master-parity/README.md) §5–§6.
- **Ids:** master plan cards are `P<phase>-<nn>`; mac-native cards are `M<phase>-<nn>`; VS Code cards are `V<phase>-<nn>`; performance cards are `R<phase>-<nn>`; Rust-migration steps are `RM<stage>-<nn>` (its decisions `RD-nn`).
- **Status boards:** each plan has its own `STATUS.md`. Regenerate one with
  `python3 docs/plan/01-master-parity/tools/gen_status.py [plan-folder]` (default: the master plan).
  The script keeps Status/Owner/PR/Notes of existing rows.
- **Governing docs (both plans):** [`../architect.md`](../architect.md), [`../convention.md`](../convention.md),
  [`../../CLAUDE.md`](../../CLAUDE.md) rules. The mac plan changes none of those rules; it adds a
  platform-skin layer on top (see its ADR card M0-01).
- **Verification checklist:** [`../review/desktop-feature-checklist.md`](../review/desktop-feature-checklist.md)
  is the tick-box list for every feature; the mac plan adds a macOS section to it (card M6-07).

## Where a new piece of work goes

| Kind of work | Plan |
|---|---|
| A git feature, service, dialog, settings page, plugin, web/mobile/agent work | `01-master-parity` |
| Anything that only changes how the app looks or feels on macOS, or integrates with macOS | `02-mac-native` |
| Anything that lives only in the VS Code extension (`apps/vscode`) | `03-vscode` (a missing core capability still goes to `01-master-parity`, isolation rule I4) |
| Making existing behavior faster or lighter (git processes, re-renders, memory, start-up), desktop or VS Code | `04-performance` |
| Porting the desktop app to Rust/egui (anything on branch `migrate_rust`) | `05-rust-migration` (it has its own [`RULES.md`](05-rust-migration/RULES.md); the shared protocol does not apply there) |
| A bug in existing desktop behavior | Fix it, add a test, tick the checklist; no card needed unless it is large |
