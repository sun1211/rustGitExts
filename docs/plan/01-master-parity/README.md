# GitExt: Implementation Plan (master)

> Plan 1 of 2. See [`../README.md`](../README.md) for the plan index. The macOS-native refinement of the desktop UI is [`../02-mac-native/`](../02-mac-native/README.md).

This is the step-by-step plan for rebuilding Git Extensions as **GitExt**: one shared `@gitext/core`, plus separate desktop (Windows, macOS), web, agent, and mobile apps.

The plan is written so that **a human and several AI agents (Claude Code CLI, Claude Code cloud, Copilot CLI) can work in parallel**. Each task card is self-contained. It says what to read, which files to touch, the steps to take, how to verify the result, and what the task depends on.

| File | Purpose |
|---|---|
| `README.md` (this) | Phases, gates, workstreams, dependency graph, card format, shared rules |
| [`AGENT_PROTOCOL.md`](AGENT_PROTOCOL.md) | How any agent or person picks up, executes, and hands off a task. **Read before your first task** |
| [`STATUS.md`](STATUS.md) | The status board: every task with its dependencies and state |
| [`phase-0-foundations.md`](phase-0-foundations.md) | Repo, tooling, CI, docs, ADRs, fixture export, spikes |
| [`phase-1-core-engine.md`](phase-1-core-engine.md) | `@gitext/core` domain, git engine, parsers, services, protocol, hooks |
| [`phase-2-desktop-browse.md`](phase-2-desktop-browse.md) | Electron app and read-only browse window |
| [`phase-3-commit-local-ops.md`](phase-3-commit-local-ops.md) | Commit, staging, branch, checkout, tag, stash, reset, clean, scripts, hotkeys |
| [`phase-4-remote-ops.md`](phase-4-remote-ops.md) | Credentials, fetch, pull, push, clone, remotes |
| [`phase-5-advanced-history.md`](phase-5-advanced-history.md) | Conflicts, merge, rebase, bisect, file history, blame, compare, patches, submodules, worktrees |
| [`phase-6-parity-release.md`](phase-6-parity-release.md) | Settings, import, themes, i18n, plugins, forge, CI, console, OS integration, installers → **v1.0** |
| [`phase-7-agent-web.md`](phase-7-agent-web.md) | GitExt Agent (`apps/server`) and web in agent mode |
| [`phase-8-mobile.md`](phase-8-mobile.md) | Mobile: isogit local repos and paired agent repos |
| [`phase-9-web-browser-mode.md`](phase-9-web-browser-mode.md) | Web browser mode (isogit + OPFS), CORS proxy |

**Governing docs:** [`../architect.md`](../../architect.md) (design), [`../convention.md`](../../convention.md) (rules), [`../researchs/gitextensions-electron-migration-research.md`](../../researchs/gitextensions-electron-migration-research.md) (what the original does).

**Original source:** `docs/researchs/gitextension_origin_windows/` (upstream HEAD `a4d51838f5`). Task cards abbreviate it as **`$ORIG`**. Examples:

- `$ORIG/src/app/GitCommands/RevisionReader.cs`
- `$ORIG/tests/app/UnitTests/GitCommands.Tests/…`
- `$ORIG/.github/copilot-docs/L3-flows/commit-flow.md`

---

## 1. Decisions this plan is built on

| # | Decision | Source |
|---|---|---|
| D1 | License **GPL-3.0**; porting code, tests, icons, themes, and translations from the original is allowed (with attribution in `NOTICE`) | user decision 2026-09-24 |
| D2 | Order: **desktop to full parity → agent + web → mobile → web browser mode** | architect §16, user decision |
| D3 | Every phase has step-level task cards | user decision |
| D4 | Implementers: one human (owner, reviewer, merger) + AI agents in parallel; markdown in the repo is the single source of truth | user decision |
| D5 | The original is a **git submodule** pinned to `a4d51838f5` at `docs/researchs/gitextension_origin_windows` (P0-01) | defaults accepted |
| D6 | Hosted on **GitHub**, CI on GitHub Actions | default |
| D7 | Product "GitExt", scope `@gitext/*`; Windows 10+ (x64, arm64), macOS 12+ (arm64, x64); Linux built in CI but not an official target | default |
| D8 | No signing certificates yet; signing and notarization are human tasks in Phase 6 (P6-23) | default |
| D9 | Out of scope or reduced: Visual Studio integration (out); PuTTY (Windows-only option); AutoCompileSubmodules and Gource (lowest priority); telemetry (none); crash reporting (a "Report issue" link); updates from GitHub Releases | default |
| D10 | Importing existing Git Extensions settings, scripts, hotkeys, themes, and recent repos is **required** | default |
| D11 | Mobile toolchain (bare RN vs Expo) is decided at the start of Phase 8 (P8-00) | default |
| D12 | Node **22 LTS**, pnpm **10**, git **≥ 2.43** on every machine and CI runner | default |

### 1.1 Changes this plan makes to `architect.md` / `convention.md`

P0-09 applies these, and each gets an ADR:

1. **New package `@gitext/node`** (`packages/node`): Node adapters (`NodeGitRunner`, git discovery, `IconvTextCodec`, `NodeFileSystem`, `ParcelFileWatcher`, `NodePtyProvider`, `NodeProcessLauncher`, file log sink). **Why:** desktop main *and* the agent need the same adapters, and apps may not import each other (convention §6). Created in P2-02. It may import `core`; it is imported by `apps/desktop` (main only) and `apps/server`. **ADR 0015.**
2. **Split i18n catalogs per feature:** `packages/i18n/catalogs/<lang>/<feature>.json`, merged at build time. **Why:** so many parallel UI tasks don't all edit one `en.json` (a merge-conflict hotspot). **ADR 0016.**
3. **Test-only Node runner in core:** `packages/core/test/support/node-git-runner.ts` is allowed to use `node:child_process`. It is dev-only and excluded from the build. **Why:** core integration tests (P1-26) need real git before `@gitext/node` exists. Recorded in the convention §15 exceptions.

---

## 2. Phases and gates

| Phase | Goal | Gate (exit criteria, all required) | Est. tasks |
|---|---|---|---|
| **0** Foundations | Repo, tooling, CI, docs, fixture pipeline, spikes | CI green on an empty-but-real workspace across ubuntu/macOS/Windows; lint §8 rule proven; ADRs 0001–0016 merged; S1 + S4 spike reports merged | 16 |
| **1** Core engine | All non-UI git functionality needed for Phases 2–4 in `@gitext/core`, plus protocol and hooks | Core tests pass on Node, browser, and Hermes; `git-repository.contract` passes on real git on 3 OSes; all ported original fixtures pass; coverage ≥ 85% for `domain`, `git`, `features` | 42 |
| **2** Desktop browse | Electron app that opens repos and browses history, refs, commit info, diffs, and file tree (read-only) | E2E "open → browse → diff" green on macOS + Windows; the perf job meets S1 budgets on a 100k-commit repo | 21 |
| **3** Commit & local ops | Daily local workflow | E2E for commit (incl. line staging), branch, checkout with local changes, tag, stash, reset, cherry-pick, revert; every §11.4 safety policy tested | 18 |
| **4** Remote ops | Fetch, pull, push, clone, remotes, credentials | E2E against a local bare remote plus an authenticated HTTP remote; askpass prompts work on macOS + Windows | 11 |
| **5** Advanced | Conflicts, merge, rebase (+interactive), bisect, reflog, file history, blame, compare, patches, archive, submodules, worktrees, sparse, maintenance | Every original L3 flow has a service test + E2E scenario | 20 |
| **6** Parity release | Settings, import, scripts/hotkeys/themes/i18n UIs, plugins, forge, CI status, console, tools, OS integration, installers, updates | Parity audit (P6-25) signs off every research §6 item as done / out-of-scope-by-decision; signed installers built; **v1.0.0 tagged** | 25 |
| **7** Agent + web | Headless agent + web app (agent mode) + desktop embedded agent | Web E2E against an agent passes the browse + commit + push scenarios; security review done | 10 |
| **8** Mobile | RN app: isogit local repos + paired agent repos | Maestro smoke on iOS + Android; the capability table is honoured in the UI; TestFlight/Play internal builds | 13 |
| **9** Web browser mode | isogit in browser + OPFS + CORS proxy | Browser-mode E2E: clone (via proxy) → commit → push over HTTPS | 6 |

Phases start in order, but **tasks inside a phase run in parallel waves** (each phase file lists its waves). The next phase can start on tasks whose dependencies are already met, even before the previous gate. The **gate** only blocks the phase's release milestone.

---

## 3. Workstreams (lanes)

Every task belongs to one lane. Parallel agents should work in **different lanes, or on different modules within a lane**, to avoid touching the same files.

| Lane | Code | Owns (paths) |
|---|---|---|
| Infrastructure | `INFRA` | root configs, `.github/`, `tools/` (except data importers), CI |
| Docs | `DOCS` | `docs/**` (except `docs/plan/01-master-parity/STATUS.md` updates, which every task makes) |
| Core domain | `CORE-D` | `packages/core/src/{domain,errors,log,interfaces}` |
| Core git | `CORE-G` | `packages/core/src/git/**`, `packages/core/src/engines/**` |
| Core features | `CORE-F` | `packages/core/src/features/**` |
| Core services | `CORE-S` | `packages/core/src/{services,stores,wiring}` |
| Data | `DATA` | `packages/{tokens,i18n}`, `tools/import-*`, `packages/core/fixtures/**` |
| Protocol & hooks | `PROTO` | `packages/{protocol,react}` |
| Node adapters | `NODE` | `packages/node` |
| Desktop shell | `DESK` | `apps/desktop/src/{main,preload}`, `apps/desktop/build` |
| UI | `UI` | `packages/ui-dom/**`, `apps/desktop/src/renderer` |
| Plugins | `PLUG` | `packages/plugin-api`, `plugins/**` |
| QA | `QA` | `apps/*/e2e`, `packages/core/test/integration`, perf jobs |
| Agent | `AGENT` | `apps/server` |
| Web | `WEB` | `apps/web` |
| Mobile | `MOB` | `apps/mobile` |

---

## 4. Critical path (dependency overview)

```mermaid
flowchart LR
  subgraph P0[Phase 0]
    P0_03[P0-03 workspace] --> P0_06[P0-06 package skeletons] --> P0_08[P0-08 CI]
    P0_11[P0-11 fixtures export]
  end
  subgraph P1[Phase 1]
    D[P1-01..05 domain + interfaces] --> A[P1-06..11 args + commands]
    D --> PR[P1-12..19 parsers]
    A & PR --> EX[P1-20 exec] --> GM[P1-21..24 GitModule] --> ENG[P1-25 cli engine] --> CT[P1-26 contract + real git]
    ENG --> SVC[P1-36..39 base services] --> PROTO[P1-40 protocol] --> HOOKS[P1-41 hooks]
    D --> GR[P1-27 graph]
    D --> SET[P1-29..31 settings + history]
  end
  subgraph P2[Phase 2]
    NODE[P2-02 @gitext/node] --> ROOT[P2-03 composition + IPC] --> SHELL[P2-04 renderer shell] --> GRID[P2-08..11 grid]
    SHELL --> LEFT[P2-12 left panel] & INFO[P2-13 commit info] & DIFF[P2-14 diff]
  end
  P0_06 --> D
  P0_11 --> PR
  HOOKS --> SHELL
  GR --> GRID
  P2 --> P3[Phase 3] --> P4[Phase 4] --> P5[Phase 5] --> P6[Phase 6 → v1.0] --> P7[Phase 7] --> P8[Phase 8] --> P9[Phase 9]
```

Maximum parallelism by phase (roughly how many agents can work at once without file overlap): P0 ≈ 4 · P1 ≈ 8 · P2 ≈ 6 · P3 ≈ 6 · P4 ≈ 4 · P5 ≈ 7 · P6 ≈ 8 · P7 ≈ 4 · P8 ≈ 5 · P9 ≈ 3.

---

## 5. Task card format

Every card in the phase files uses exactly this shape:

```md
### P<phase>-<nn> · <Title>
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any | local-mac | local-win | local-any | human
- **Depends on:** P1-05, P1-06 · **Unblocks:** P1-20 · **Parallel-safe with:** P1-13, P1-14
- **Read first:** <original files, docs sections> (in addition to the standard context pack, AGENT_PROTOCOL §3)
- **Creates / modifies:** <exact paths>; **Hot files touched:** <from §6, or "none">
- **Steps:**
  1. …
- **Acceptance:**
  - [ ] … (observable, testable)
- **Verify:** `pnpm --filter @gitext/core test -- log` (exact commands)
- **Out of scope:** …
- **Notes:** …
```

**Size:** **S** ≤ 300 changed lines (≈ ½ agent-session). **M** ≤ 800 lines (1 session). **L** ≤ 1,500 lines (2–3 sessions; split into sub-PRs `P1-27a/b` if possible). A task that grows beyond L is **split** before continuing: the agent adds the new cards to the phase file in its PR.

**Agent fit:**

- **any**: pure TypeScript with tests. Good for Claude cloud or Copilot CLI.
- **local-mac / local-win / local-any**: needs a real OS, Electron window, signing, or device.
- **human**: needs accounts, certificates, or a product decision.

---

## 6. Hot files (shared files many tasks touch)

These rules keep parallel PRs from conflicting:

| Hot file | Rule |
|---|---|
| `pnpm-lock.yaml` | Never hand-merge. After a rebase, run `pnpm install` and commit the regenerated lockfile |
| root `package.json`, `turbo.json` | Append-only; keep keys sorted; one concern per PR |
| `packages/*/package.json` → `exports` | Append one subpath per module, sorted alphabetically |
| `packages/core/DEPENDENCIES.md` | Append one row per new dependency (with reason + runtime compatibility) |
| `packages/protocol/src/registry.ts` | Append one `register<Service>()` line, sorted |
| `apps/desktop/src/main/bootstrap/create-services.ts` | Append a constructor block in a marked section per service; don't reorder existing blocks |
| `packages/ui-dom/src/routes.ts`, `packages/ui-dom/src/dialogs/registry.ts` | Append one entry, sorted |
| `packages/core/src/features/hotkeys/defaults.ts` | Edit only your scope's section (`// === scope: commit ===`) |
| `packages/i18n/catalogs/en/<feature>.json` | One file per feature (ADR 0016), so it's normally not shared |
| `docs/plan/01-master-parity/STATUS.md` | Change **only your task's row** (AGENT_PROTOCOL §6) |
| `docs/architect.md` §13 migration map | Change only the rows for your feature |

---

## 7. Shared engineering rules (summary; the full rules are in convention.md)

- Core never imports platform APIs. Git runs only via `commands` + `GitRunner`. argv comes only from `ArgumentBuilder` (convention §0, §11).
- **No inline conditions in JSX**: use `render*/get*/is*` helpers (§8). **Inline step comments** on non-trivial logic (§7.1).
- `undefined`, never `null`. No `enum`. No default exports. Explicit `.js` in relative imports.
- Port tests together with code: every ported C# test class maps to a TS test file. The card lists the mapping.
- Each PR ports **one** card. If you find a missing piece, add a new card (don't widen scope).

---

## 8. Verification commands (defined in P0-03/P0-08)

| Command | Does |
|---|---|
| `pnpm i` | Install (hoisted) |
| `pnpm check` | `boundaries + typecheck + lint + test` for everything touched (turbo, affected only) |
| `pnpm --filter <pkg> test` | Unit tests of one package |
| `pnpm --filter @gitext/core test:browser` / `test:hermes` | Core in Chromium / Hermes |
| `pnpm --filter @gitext/core test:integration` | Core against real git (temp repos) |
| `pnpm --filter @gitext/desktop dev` | Run desktop in dev |
| `pnpm --filter @gitext/desktop e2e` | Playwright-Electron E2E |
| `pnpm boundaries` | dependency-cruiser only |
| `pnpm lint:render` | Only the §8 rendering rule (quick check for UI tasks) |
