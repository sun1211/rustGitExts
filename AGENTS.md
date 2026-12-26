# GitExt: quick reference for AI agents

<!-- AGENTS.md is a byte-for-byte copy of this file: edit CLAUDE.md, then `cp CLAUDE.md AGENTS.md`. -->

GitExt is a Rust program (Cargo workspace). Read `docs/plan/05-rust-migration/RULES.md` (rules) and `docs/plan/05-rust-migration/ARCHITECTURE.md`
(design) before changing code; the status board is `docs/plan/05-rust-migration/stages/README.md` §5.

## Core rules

1. Non-UI logic lives below the UI layer; git runs only through `libs/git-commands` + the `GitRunner` trait, with argv and never a shell (RULES §2.1).
2. Never lose user work: auto-stash, force-with-lease, confirmations and abort paths live in the core features, not UI.
3. No credentials or repository content in logs, crash reports or telemetry.
4. **No inline decisions in egui drawing code**: `render_*` functions only draw a view model.
5. **Comment every step as you write it**: guards, branches, argv, parser rules, regex, workarounds.
6. Commits: Conventional Commits, **no `Co-Authored-By:` or AI trailer**.
7. **Keep the E2E report in sync:** when you add, change, remove or re-run an E2E, visual or perf test case, update its entry in
   `apps/gitext/tests/e2e/E2E-REPORT.md` and record the latest result (pass/fail, date).

## Traps

- Original source `$ORIG` = `docs/researchs/gitextension_origin_windows/` at HEAD `a4d51838f5`: read-only, cite by
  type/member.
- The old Electron app `$SRC` is not in this repository: `sun1211/git_extension`, `main` @ `89f2a32`, read-only.

## How to answer

Address the specific point directly; skip unrelated or long background explanations. Lead with **what can go wrong
and what should be done about it**, with just enough context that someone new to the code can follow.

## Before finishing

`cargo xtask ci` (includes tests).
