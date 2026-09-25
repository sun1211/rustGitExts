# GitExt: quick reference for Claude Code

Rebuilding Git Extensions (WinForms/.NET, Windows-only) as **GitExt**: one shared `@gitext/core`
plus separate desktop (Electron), web, agent, and mobile apps. Full design: `docs/architect.md`.
Rules: `docs/convention.md`. Plans and task cards: `docs/plan/` (`01-master-parity/` = the main plan, `02-mac-native/` = the macOS-native refinement).

## Non-negotiable rules

1. All non-UI functionality lives in `@gitext/core`. Apps compose core; they never reimplement git
   logic (convention §0.1).
2. Git runs only through `core/git/commands` (`ArgumentBuilder`) + a `GitRunner`/engine that core
   owns. No app or UI spawns `git` or builds argv itself (§0.2, §11).
3. Never lose user work: auto-stash, force-with-lease, confirmation rules, abort paths live in core
   and cannot be bypassed by UI (§0.3, §11.4).
4. Dependencies point one way: `core ← protocol/react ← ui-dom ← apps/*` (§0.4, §6). `core` never
   imports React, DOM, Node built-ins, Electron, or native modules.
5. **No inline conditions in JSX** — no ternary, `&&`, `||`, `??`, or IIFE deciding what renders.
   Use a named `render*/get*/is*` helper instead (§8). Example:
   ```tsx
   // ❌ {isEnabled ? <Badge/> : ""}
   // ✅ {renderBadge(isEnabled)}
   ```
6. Explain non-trivial logic inline, not only in the header JSDoc: every guard, argv choice, parser
   rule, and workaround gets a short comment where it happens (§7.1). Example:
   ```ts
   // Nothing staged and not amending → nothing to commit
   if (!hasStagedChanges && !options.amend) return { kind: "no-changes" };
   ```
7. Credentials and repository content never appear in logs, crash reports, or telemetry (§13).
8. `undefined`, never `null`, in app code. No TS `enum`. No default exports (except allowed entry
   files). Explicit `.js` extension on relative imports.

## Commands

- `pnpm i` — install
- `pnpm check` — boundaries + typecheck + lint + test
- `pnpm --filter <pkg> test` — unit tests of one package
- `pnpm --filter @gitext/core test:browser` — core in Chromium
- `pnpm boundaries` — dependency-cruiser only
- `pnpm lint:render` — only the §8 rendering rule

## Before any task

Read `docs/plan/01-master-parity/AGENT_PROTOCOL.md` (it applies to both plans). Original app reference: `docs/researchs/gitextension_origin_windows/`
(cited as `$ORIG`), HEAD `a4d51838f5`, and `docs/researchs/gitextensions-electron-migration-research.md`.
