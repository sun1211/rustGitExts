# GitExt: quick reference for AI agents

<!-- AGENTS.md is a byte-for-byte copy of this file: edit CLAUDE.md, then `cp CLAUDE.md AGENTS.md`. -->

Read `docs/convention.md` (rules), `docs/architect.md` (design) and `docs/plan/01-master-parity/AGENT_PROTOCOL.md`
(applies to every plan) before changing code.

## Core rules

1. Non-UI logic lives in `@gitext/core`; git runs only through `core/git/commands` + a core `GitRunner`, never `shell: true` (§0, §11).
2. Never lose user work: auto-stash, force-with-lease, confirmations and abort paths live in core, not UI (§11.4).
3. No credentials or repository content in logs, crash reports or telemetry (§13).
4. **No inline conditions in JSX**: `{a ? <X/> : ""}` → `{renderX(a)}` (§8).
5. **Comment every step as you write it**: guards, branches, argv, parser rules, regex, workarounds (§7.1).
   A hook checks each edit (`pnpm check:comments`); `tools/comment-baseline.json` may only shrink.
6. Commits: Conventional Commits, **no `Co-Authored-By:` or AI trailer** (§17.1).
7. **Keep E2E reports in sync:** when you add, change, remove or re-run an E2E, integration, visual or perf test case, update its
   entry in the matching report (`apps/desktop/e2e/E2E-REPORT.md`, `apps/vscode/test/e2e/E2E-REPORT.md`,
   `apps/vscode/test/integration/INTEGRATION-REPORT.md`) and record the latest result (pass/fail, date).

## Traps

- Original source `$ORIG` = `docs/researchs/gitextension_origin_windows/` at HEAD `a4d51838f5`: read-only, cite by
  type/member.

## How to answer

Address the specific point directly; skip unrelated or long background explanations. Lead with **what can go wrong
and what should be done about it**, with just enough context that someone new to the code can follow.

## Before finishing

`pnpm check` (includes tests).

Rust rebuild (branch `rust_migrate`): read `docs/plan/05-rust-migration/RULES.md` first; status board is `docs/plan/05-rust-migration/stages/README.md` §5.
