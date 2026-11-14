# GitExt: Repository Convention

This is the repo-wide rulebook for the GitExt monorepo, the cross-platform rebuild of Git Extensions. It defines what is true for **every** package and app:

- repository layout
- package boundaries and dependency direction
- git-execution rules
- TypeScript, naming, and **rendering rules**
- errors, logging, data-format compatibility
- testing and workflow

Platform-specific rules live in per-platform conventions:

| Platform | Convention | Status |
|---|---|---|
| Desktop (`apps/desktop`, Electron: Windows, macOS) | [`desktop/convention.md`](desktop/convention.md), written when Phase 2 starts | **First** |
| Web (`apps/web`) | [`web/README.md`](web/README.md), convention written when Phase 7 starts | Future |
| Agent (`apps/server`) | [`server/README.md`](server/README.md), convention written when Phase 7 starts | Future |
| Mobile (`apps/mobile`, React Native) | [`mobile/README.md`](mobile/README.md), convention written when Phase 8 starts | Future |

**Precedence:** this file → platform convention (which may add rules but may not relax these) → code.

- On system design, [`architect.md`](architect.md) wins.
- On scope and sequencing, [`roadmap.md`](roadmap.md) wins.
- On *what the original app does*, [`researchs/gitextensions-electron-migration-research.md`](researchs/gitextensions-electron-migration-research.md) and the original's `.github/copilot-docs/L3-flows/*.md` are the reference.

Deviations require an ADR in [`adr/`](adr/README.md).

**Placeholder names:** `@gitext/*` is the working package scope. If the product name changes, rename it once, everywhere.

**Original references** always cite `docs/researchs/gitextension_origin_windows/` at HEAD **`a4d51838f5`**, by type or member name (line numbers drift).

---

## 0. Non-negotiable rules (all packages, all apps)

1. **All non-UI functionality lives in `@gitext/core`.** Git logic, parsing, repository rules, settings, scripts, hotkeys, themes, forge/CI adapters, and orchestration services are never re-implemented in an app. Apps compose core and render it (§5.1, architect §4).
2. **Git runs only through core.** Every git invocation is a `GitCommand` built by `core/git/commands` with `ArgumentBuilder`, executed by a `GitRunner` (or an engine) that core owns. No app, UI, plugin, or adapter spawns `git` or builds argv itself (§11).
3. **Never lose user work.** Uncommitted changes, stashes, and in-progress merge/rebase/bisect state are protected by core policies: auto-stash, force-with-lease, confirmation rules, abort paths. UI code cannot bypass them (§11.4).
4. **Dependencies point one way:** `core ← protocol / react ← ui-dom ← apps/*` (§6). Shared packages never import from apps. `core` never imports React, DOM, Node built-ins, Electron, or native modules.
5. **No inline conditions in rendering.** A render expression never contains a ternary, `&&`, `||`, `??`, or IIFE that decides *what* to render. The decision moves into a named function that checks the condition and returns the result (§8). This applies to **every** React surface: `@gitext/ui-dom`, `@gitext/react`, desktop renderer, web, and mobile.
6. **Credentials and repository content never appear in logs, crash reports, or telemetry.** They leave the device only through the user's git remotes or an explicit forge/CI action (§13).
7. **Explain the logic inline, not only in the header.** Every non-trivial step, guard, git argv choice, parser rule, and workaround gets a short comment where it happens, so the code can be followed and traced later (§7.1).
8. **Platform constraints stay in their platform.** For example, "the renderer never touches Node" is a desktop rule. It lives in `desktop/convention.md`, not in core.

---

## 1. Platforms & status

| Target | Folder | Status |
|---|---|---|
| **Desktop** (Windows, macOS) | `apps/desktop` | **First**: full parity with the original (Phases 2–6) |
| Agent (headless full engine) | `apps/server` | Future (Phase 7) |
| Web | `apps/web` | Future (Phase 7 agent mode, Phase 9 browser mode) |
| Mobile (iOS, Android) | `apps/mobile` | Future (Phase 8) |

Until an app's phase starts, **its folder is not created** and no code is written for it. Shared packages are still designed so that every future app adopts them without restructuring: core CI runs on Node, Hermes, and a browser from day one (§15).

---

## 2. Tooling

| Concern | Choice | Why |
|---|---|---|
| Package manager | **pnpm** 10 workspaces (`apps/*`, `packages/*`, `plugins/*`), `node-linker=hoisted` in `.npmrc`, Node from `.nvmrc`, lockfile committed | Hoisted layout keeps Metro (RN) and electron-builder working |
| Task runner | **Turborepo** (`turbo.json`) | Four apps + seven packages; cached typecheck/test/build |
| Language | TypeScript `strict`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, `verbatimModuleSyntax`, via `tsconfig.base.json` | |
| Module format | ES modules everywhere (`"type": "module"`) | Core must load in Node, browsers/Workers, and Hermes |
| Unit tests | **Vitest** (Node; browser mode for DOM packages and core's browser run) | One runner everywhere |
| E2E | Playwright for Electron (desktop), Playwright (web), Maestro (mobile) | |
| Boundaries | **dependency-cruiser** in CI | Enforces §6 and core's internal layers mechanically |
| Lint / format | ESLint (flat config, shared at root, **includes the §8 rendering rule**) + Prettier | |
| Runtime validation | `zod` at trust boundaries (IPC, agent protocol, settings import, forge/CI responses) | |
| Commits | Conventional Commits (§17) | Same style as the original repo |
| Line endings | **LF** in this repo (`.gitattributes` `* text=auto eol=lf`) | The original used CRLF; GitExt is cross-platform |

---

## 3. Repository layout

`[now]` = created and used from Phase 0/1. `[future]` = reserved; do not create it until its roadmap phase starts.

```
gitextension/
├── CLAUDE.md                        [now]    quick reference for Claude Code
├── package.json  pnpm-workspace.yaml  turbo.json  tsconfig.base.json  [now]
├── .nvmrc  .npmrc  .editorconfig  .gitattributes  eslint.config.js  .dependency-cruiser.cjs  [now]
├── docs/
│   ├── README.md                    [now]    documentation index
│   ├── architect.md                 [now]    system architecture (all platforms)
│   ├── convention.md                [now]    this file
│   ├── roadmap.md                   [now]    phases and gates
│   ├── adr/                         [now]    architecture decision records
│   ├── researchs/                   [now]    original-app research and inventory
│   ├── desktop/                     [now]    desktop convention (Phase 2)
│   ├── web/  server/  mobile/       [now]    README with future intent only
├── packages/
│   ├── core/                        [now]    @gitext/core: all non-UI functionality (layered, §5.1)
│   ├── tokens/                      [now]    @gitext/tokens: AppColor tokens + themes as data
│   ├── i18n/                        [now]    @gitext/i18n: catalogs converted from the original .xlf
│   ├── protocol/                    [now]    @gitext/protocol: service RPC (desktop IPC first)
│   ├── react/                       [now]    @gitext/react: hooks over core (desktop first)
│   ├── ui-dom/                      [now]    @gitext/ui-dom: DOM screens (desktop first, web later)
│   └── plugin-api/                  [future] @gitext/plugin-api (Phase 6)
├── plugins/                         [future] built-in plugins (Phase 6)
├── tools/                           [now]    import-xlf, import-themes, gen-settings-schema, fixture exporters
└── apps/
    ├── desktop/                     [now]    Electron (Phase 2)
    ├── server/                      [future] GitExt Agent (Phase 7)
    ├── web/                         [future] React DOM SPA/PWA (Phase 7)
    └── mobile/                      [future] React Native (Phase 8)
```

**Each file has one home.** If a file doesn't clearly belong in one of these places, either the design is wrong or it needs an ADR. Don't invent a top-level folder.

---

## 4. Documentation layout rules

- Repo-wide documents sit directly in `docs/`. Platform documents sit in `docs/<platform>/`.
- A platform folder always has a `README.md` or `convention.md` stating its status (`First` / `Active` / `Future`).
- Future-platform documents describe **intent, constraints, and open decisions only**. No detailed designs that would go stale before work starts.
- Every ADR is one file, `docs/adr/NNNN-kebab-title.md`, based on `docs/adr/0000-template.md`. The ADR numbers in `architect.md` §14 are reserved.
- Every service in core names the **original flow doc it implements** (e.g. `// Spec: copilot-docs/L3-flows/push-flow.md`) in its file header JSDoc.
- `docs/researchs/gitextension_origin_windows/` (`$ORIG`) is a **read-only reference copy** of the original app. Never edit it. The port lives in `packages/*` and cites the original by type or member name. Moving to another original revision is a deliberate change of its own (§17, ADRs).

---

## 5. Packages

### 5.1 `@gitext/core`: all functionality

| | |
|---|---|
| **Contains** | Everything in `architect.md` §4.3: `domain/` (models, rules), `git/` (args, commands, parsers, `GitModule`), `engines/` (cli, isogit), `features/` (graph, revision-filter, patches, diff, commit-message, conflicts, rebase-todo, settings, checklist, tools, scripts, hotkeys, themes, repo-history, external-links, avatars, forge, ci, analysis, cli-verbs), `services/`, `stores/` (+ `wiring/`), `interfaces/`, `errors/`, `log/`, `testing/` |
| **May depend on** | Small, pure-JS, ESM-compatible libraries approved in `packages/core/DEPENDENCIES.md` (e.g. `zustand/vanilla`, `zod`, `fast-xml-parser`, `isomorphic-git` for `engines/isogit` only) |
| **Must not** | Import React, React Native, DOM (`window`, `document`), Node built-ins (`fs`, `child_process`, `path`, `os`, `process`), Electron, native modules, global `fetch`/`WebSocket`, or `TextDecoder` for non-UTF-8 (use the injected `TextCodec`); hold mutable module-level state; read `process.platform` (the platform is data passed in) |
| **Runs on** | Node (Electron main, agent, tests), browsers and Web Workers (web, renderer graph worker), Hermes (mobile) |
| **Compile-time guard** | `packages/core/tsconfig.json` uses `"lib": ["ES2022"]` and `"types": []`, so DOM and Node globals fail type-check. The globals core needs (`AbortSignal`, `TextEncoder`, `queueMicrotask`) are declared in one ambient file, with a comment per entry |

**Internal layers** (enforced by dependency-cruiser exactly like packages):

```
stores/ (+ wiring/)  →  services/  →  features/ , engines/  →  git/  →  domain/
                     interfaces/, errors/, log/  ← importable from every layer
                     testing/                     ← importable only from tests
```

| From ↓ may import → | domain | git | features / engines | services | stores |
|---|---|---|---|---|---|
| `domain` | ✅ own | ❌ | ❌ | ❌ | ❌ |
| `git` | ✅ | ✅ own | ❌ | ❌ | ❌ |
| `features`, `engines` | ✅ | ✅ | ✅ own (features may use other features; engines never import features) | ❌ | ❌ |
| `services` | ✅ | ✅ | ✅ | ✅ own | ❌ |
| `stores`, `wiring` | ✅ (types) | ❌ | ❌ | ✅ (types + events) | ✅ own |

`domain/`, `git/`, and `features/` are **pure**: no I/O and no calls into interfaces. They take data and return data. `services/` is the only layer that calls interfaces (`GitRunner`, `FileSystem`, `HttpClient`, …).

### 5.2 `@gitext/protocol`: service RPC

This package holds:

- zod schemas for every service method, event, and stream frame
- `createRemoteServices(transport)` (the client proxy)
- `serveServices(services, transport)` (the host)
- the `Transport` interface: Electron IPC now; WebSocket later

It may depend on `@gitext/core` (types and service interfaces) and `zod`. It must not contain business logic. A method either exists in core's service API or it does not exist in the protocol. **It never exposes raw argv, shell, or arbitrary file access** (architect ADR 0007).

### 5.3 `@gitext/react`: hooks

This package holds hooks over core stores and the service API: `useRepo`, `useRevisions`, `useStatus`, `useOperation`, `useSettings`, `useCapabilities`. They're written against `@gitext/protocol`'s client interface, so they work over IPC, WebSocket, or in-process services (mobile isogit).

It has no DOM or React Native imports. Web, desktop, and mobile must use the **same React major version**.

### 5.4 `@gitext/ui-dom`: DOM screens

Screens and components shared by the desktop renderer and web: browse window, revision grid (canvas), left panel, diff/blame (Monaco), commit dialog, all dialogs, settings pages, terminal view.

- It depends only on `@gitext/react`, `@gitext/tokens`, `@gitext/i18n`, and approved UI libraries.
- It never imports Electron, `window.gitext`, or a transport. The app shell injects services through a provider.
- **Painters draw what core decided.** The revision grid and graph painters (canvas) only draw the rows, lanes, and visible ranges that core's pure layers (`features/graph`) computed. A painter holds no layout, ordering, or filtering logic of its own, so every UI draws the same graph for the same state.

### 5.5 `@gitext/tokens`: design data

Plain `as const` data: the 56 `AppColor` tokens, built-in themes (`invariant`, `light+`, `dark`, `dark+`), colorblind variants, graph-lane palette, spacing, radius, type scale, elevation, and layer order.

- Values are generated from the original `GitUI/Themes/*.css` by `tools/import-themes`.
- Apps convert tokens to CSS variables (DOM) or theme objects (RN).

### 5.6 `@gitext/i18n`: translations

- Catalogs are converted from the original `GitUI/Translation/*.xlf` and `*.Plugins.xlf` by `tools/import-xlf`. Keys are stable ids; English is the source.
- The package also holds pure helpers for language detection and fallback.
- Apps own i18next initialization.

### 5.7 `@gitext/plugin-api`: future (Phase 6)

The public plugin SDK: types and contribution-point schemas only. Plugins depend on it and nothing else.

### 5.8 Package manifest rules

- Internal packages are `"private": true`, versioned `0.0.0`, and referenced by workspace (`"@gitext/core": "workspace:*"`).
- Each package has an `exports` map with explicit subpaths (`"./git"`, `"./services"`, `"./engines/isogit"`, `"./testing"`). No deep imports outside the map.
- `"sideEffects": false` for `core`, `protocol`, `react`, `tokens`, `i18n`, and `plugin-api`.
- Heavy optional features are separate subpaths (`@gitext/core/engines/isogit`, `@gitext/core/features/forge`), so desktop and the agent never bundle isogit, and mobile never bundles what it can't use.

---

## 6. Dependency direction & enforcement

```
@gitext/tokens   @gitext/i18n                 (standalone, no internal deps)
@gitext/core                                  (no internal deps)
@gitext/protocol    → core
@gitext/plugin-api  → core (types only)
@gitext/react       → protocol, core
@gitext/ui-dom      → react, protocol (types), core (types), tokens, i18n
plugins/*           → plugin-api only
apps/*              → any package above; never another app
```

| From ↓ may import → | core | protocol | react | ui-dom | tokens | i18n | plugin-api | apps |
|---|---|---|---|---|---|---|---|---|
| `core` | ✅ own | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| `protocol` | ✅ | ✅ own | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| `react` | ✅ | ✅ | ✅ own | ❌ | ❌ | ❌ | ❌ | ❌ |
| `ui-dom` | ✅ types | ✅ types | ✅ | ✅ own | ✅ | ✅ | ❌ | ❌ |
| `tokens`, `i18n` | ❌ | ❌ | ❌ | ❌ | ✅ own | ✅ own | ❌ | ❌ |
| `plugin-api` | ✅ types | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ own | ❌ |
| `plugins/*` | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ |
| `apps/*` | ✅ | ✅ | ✅ | ✅ (not mobile) | ✅ | ✅ | ✅ | ❌ other apps |

- Import across packages **by package name and exported subpath** (`@gitext/core/git`), never by relative path.
- CI fails on any boundary violation, on a platform global in `core`, or on an Electron/Node import in `ui-dom`/`react`.
- **Where does new code go?** Ask in this order:
  1. Does it need a platform API, window chrome, or a transport? → the app.
  2. Is it a visual component or screen? → `ui-dom` (DOM) or the mobile app.
  3. Is it a React binding to state? → `react`.
  4. Is it orchestration, state, or policy? → `core/services` / `core/stores`.
  5. Is it a pure rule, format, parser, or model? → `core/domain`, `core/git`, or `core/features`.

---

## 7. TypeScript & module rules

- **No `any`.** Use `unknown` and narrow. Use `as` only at a platform/SDK boundary, with a comment.
- **Relative imports carry an explicit `.js` extension** (`"./log-parser.js"`). No path aliases.
- **Named exports only.** The allowed default exports (Electron/Vite/RN entry files, lazy route modules) are listed in each platform convention.
- **Explicit return types on exported functions.**
- **Interfaces for object shapes, type aliases for unions.** Finite states are string-literal unions or discriminated unions, not boolean combinations (`RepoState = { kind: "rebasing"; step: number; total: number } | …`).
- **Absent values are `undefined`, never `null`**, in return types, state, and props. `null` exists only at JSON/storage/SDK boundaries and is converted there.
- **No TS `enum`.** Use `as const` objects plus derived union types (e.g. `AppColor`, `ScriptEvent`, `EngineFeature`).
- **Data is `readonly`**: `readonly` properties, `ReadonlyArray`, `ReadonlyMap`. Models from parsers are immutable.
- **Every exported symbol has a one-line JSDoc** saying what it is for. Inside function bodies, comments follow §7.1.
- **No mutable module-level state** in shared packages. Create instances (`createGitModule(deps)`, `new CommitService(deps)`) and pass them in.
- **Exhaustive switches** on unions end with `assertNever(x)` from `core/domain`.
- **Async APIs that read or run git accept an `AbortSignal`** as their last parameter.
- **Bytes stay bytes** until a parser decodes them with the `TextCodec` and the repo's encoding. Never decode git output early with a hard-coded UTF-8.
- **Coordinates and units say their space.** A number that is not dimensionless carries its unit or space in its name: `…Px` (device pixels), `…Css` (CSS pixels), `…Row` / `…Lane` / `…Index` (grid positions), `…Ms` (milliseconds), `…Bytes`. Conversions between spaces live in one named function in core (next to `features/graph`), never inline.
- **Indices are validated at the boundary.** An index, offset, line number, or count that arrives from outside a pure layer (UI, protocol, user input, parser output) is checked against the real bounds before use. Out of range is `undefined` or a `ValidationError`, never an exception from an array access.

### 7.1 Inline comments: explain the code where it happens (all code)

A header JSDoc says what a symbol is for. That alone is not enough to follow, trace, or debug the logic later. **Inside functions, add short comments that say what each logical step does and, when it isn't obvious, why.** This applies to every `.ts`/`.tsx` file: core, protocol, hooks, UI, adapters, apps, plugins, tools (including `.mjs` scripts), and tests.

**Comment these, every time:**

| What | Example comment |
|---|---|
| Each step of a multi-step flow (services, state machines, boot) | `// 1. Guard: refuse to commit while conflicts are unresolved` |
| Every guard / early return | `// Nothing staged and not amending → nothing to commit` |
| Non-obvious conditions and branches | `// Detached HEAD during rebase is expected; only prompt outside a rebase` |
| Git argv choices (flags, order, `--`) | `// --no-optional-locks: background read must not take index.lock` |
| Parser field order, delimiters, offsets | `// Record = header lines (ASCII) then raw body; notes follow the Νоtеʂ: marker` |
| Regexes | `// Matches "Receiving objects:  42% (21/50)" → percent + counts` |
| Limits and budgets | `// 500 commits per page: keeps one IPC frame small and the first paint fast` |
| Geometry and unit conversions | `// Lane index → x in CSS px: lane × laneWidth, then centre in the lane` |
| Cache and eviction rules | `// Evict least-recently-used pages until the cache is under its row budget` |
| Safety policies (§11.4) | `// Force-with-lease so we never overwrite commits we haven't seen` |
| State transitions, events, and cache invalidation | `// changesRepoState → invalidate CommandCache before notifying views` |
| Concurrency: cancellation, debounce, "latest request wins", ordering | `// Abort the previous log read; only the newest filter may render` |
| Workarounds, quirks, platform differences | `// WORKAROUND: Windows git returns CRLF in stderr; normalize before matching` |
| Behaviour ported from the original app | `// Original: FormCommit.DoCommit — persist message before running scripts` |
| Render helpers in UI (§8) | `// Show ahead/behind only when the branch tracks a remote` |

**How to write them:**

- **Short: one line, about 100 characters at most.** Put it on the line **above** the step it explains. Use a trailing comment only for a very short note on the same line.
- **Say what the step achieves, not a restatement of the syntax.** `// Stash local changes so checkout can't fail on them` is useful. `// call stashSave` is noise. Add *why* whenever the reason isn't obvious.
- **Number the steps** in orchestration methods (`// 1.`, `// 2.`, …) so logs, reviews, and the flow docs can refer to them.
- **Use tags so comments can be searched and traced:**
  - `// Why:` for a design reason
  - `// Original: <Type.Member>` for the source in the original app
  - `// Spec: <flow doc>` for the L3 flow a block implements
  - `// WORKAROUND:` for a platform or git bug, with a link
  - `// TODO(#issue):` for known gaps; a TODO needs an issue number
- **Keep comments true.** Change the comment in the same commit as the code. A stale comment is treated as a bug in review.
- **Don't comment the trivial.** Skip simple assignments, obvious getters, and one-line pass-throughs. A block that needs a long explanation should be split into well-named functions, each with its own short comment.
- **English only. Never include secrets, tokens, real user paths, emails, or repository content** in comments (§13).
- **Tests:** comment the scenario setup and the reason for any non-obvious expectation. A regression test starts with a comment naming the bug (§15).

**Example (service method):**

```ts
/** Commits the staged changes with the given options; the counterpart of FormCommit.DoCommit. */
async commit(options: CommitOptions, signal?: AbortSignal): Promise<CommitResult> {
  // Spec: copilot-docs/L3-flows/commit-flow.md
  const state = await this.repo.getState();

  // 1. Guard: git refuses to commit during an unresolved merge; stop early with a clear error
  if (state.kind === "merging" && state.hasConflicts) {
    throw new ConflictError("unresolved merge conflicts");
  }

  // 2. Guard: empty messages are rejected unless the user explicitly allows them
  if (!isCommitMessageValid(options.message, options.allowEmptyMessage)) {
    throw new ValidationError("commit message is empty");
  }

  // 3. Persist the message first so it survives a failed commit or a crash (Original: CommitMessageManager)
  await this.messages.write(options.message);

  // 4. BeforeCommit scripts may cancel the whole operation
  if (!(await this.scripts.runEvent("BeforeCommit", signal))) {
    return { kind: "cancelled" };
  }

  // 5. Build and run `git commit`; OperationService fires repoChanged because changesRepoState = true
  const result = await this.operations.execute(commands.commit(toCommitArgs(options)), signal);

  // 6. AfterCommit scripts run only when the commit actually succeeded
  if (result.kind === "succeeded") {
    await this.scripts.runEvent("AfterCommit", signal);
  }
  return result;
}
```

**Enforcement (not optional).** It is machine-checked by `pnpm check:comments` (`tools/check-comments.mjs`, the same checker as ShareX) at four points:

1. **Claude Code:** a PostToolUse hook (`.claude/settings.json`) checks each edited file and feeds violations back.
2. **Commit:** `.githooks/pre-commit` (installed by `pnpm i` via `prepare`) checks the staged files.
3. **`pnpm check`:** includes `check:comments` across the whole repo.
4. **CI:** `.github/workflows/ci.yml` runs `pnpm check`. PR review (§17) still sends back uncommented logic the checker can't see.

**What the checker enforces** (the single source of truth for the threshold):

- Inside a function of 3+ statements, every control-flow statement (`if`, `for`, `for…of/in`, `while`, `do`, `switch`, `try`, `throw`) has a comment on the line above or at the end of its line. A run of one-line statements of the same kind directly after a commented one counts as one step.
- Every regex literal inside a function has a comment within the four lines above it, at the end of its line, or above the statement that holds it.
- **Density:** a function of 5+ statements has at least `ceil(statements / 12)` `//` comment lines in its body. A header JSDoc does not count.
- Tests are checked like any other file. Generated files, `.d.ts`, fixtures and lint fixtures are exempt.

**Baseline:** existing code with too few comments is listed in `tools/comment-baseline.json` (file → allowed violation count, 3,898 in 479 files when the checker landed on 2026-11-14). That file may only shrink: new files and new code have no allowance, and a file you touch should be brought to zero and removed with `node tools/check-comments.mjs --update-baseline`.

The checker is a floor. Guards, argv choices, parser rules and workarounds that are not control-flow statements still need their comment by the table above. `CLAUDE.md` and `AGENTS.md` repeat this rule so AI-generated code follows it too.

---

## 8. Rendering rule: no inline conditions (all React code)

This applies to every `.tsx` file in the repo: `@gitext/ui-dom`, `@gitext/react`, `apps/desktop/src/renderer`, `apps/web`, `apps/mobile`, and any plugin UI.

### 8.1 The rule

**A JSX expression container (`{ … }`) never holds the decision about what to render or which value to pass.** That rules out:

- ternaries `a ? <X/> : <Y/>` or `a ? <X/> : ""`
- logical rendering `a && <X/>`, `a || <Fallback/>`, `a ?? <Fallback/>`
- conditional values in props, `className={a ? "x" : "y"}`, `disabled={!a || b}`
- IIFEs `{(() => { if (…) … })()}`
- conditional `.map` bodies such as `items.map(i => i.ok ? <A/> : <B/>)`

Instead, **define a named function that checks the condition and returns the result.** The function holds the whole decision, using `if`/`switch` with early returns, and JSX only *calls* it.

### 8.2 Examples

❌ **Not allowed**

```tsx
export function CommitButton({ isEnabled, changeCount, isAmend }: CommitButtonProps): ReactElement {
  return (
    <div>
      {isEnabled ? <h1>true</h1> : ""}
      {changeCount > 0 && <Badge count={changeCount} />}
      <Button variant={isAmend ? "warning" : "primary"} disabled={!isEnabled || changeCount === 0}>
        {isAmend ? t("Amend commit") : t("Commit")}
      </Button>
    </div>
  );
}
```

✅ **Required**

```tsx
export function CommitButton({ isEnabled, changeCount, isAmend }: CommitButtonProps): ReactElement {
  return (
    <div>
      {renderEnabledTitle(isEnabled)}
      {renderChangeBadge(changeCount)}
      <Button variant={getCommitVariant(isAmend)} disabled={isCommitDisabled(isEnabled, changeCount)}>
        {getCommitLabel(isAmend)}
      </Button>
    </div>
  );
}

function renderEnabledTitle(isEnabled: boolean): ReactElement | undefined {
  if (!isEnabled) {
    return undefined;
  }
  return <h1>true</h1>;
}

function renderChangeBadge(changeCount: number): ReactElement | undefined {
  if (changeCount === 0) {
    return undefined;
  }
  return <Badge count={changeCount} />;
}

function getCommitVariant(isAmend: boolean): ButtonVariant {
  if (isAmend) {
    return "warning";
  }
  return "primary";
}

function isCommitDisabled(isEnabled: boolean, changeCount: number): boolean {
  if (!isEnabled) {
    return true;
  }
  return changeCount === 0;
}

function getCommitLabel(isAmend: boolean): string {
  if (isAmend) {
    return t("Amend commit");
  }
  return t("Commit");
}
```

✅ **Multi-state: one function, exhaustive `switch`**

```tsx
function renderRepoStateBanner(state: RepoState): ReactElement | undefined {
  switch (state.kind) {
    case "clean":
      return undefined;
    case "merging":
      return <MergeBanner />;
    case "rebasing":
      return <RebaseBanner step={state.step} total={state.total} />;
    case "bisecting":
      return <BisectBanner />;
    default:
      return assertNever(state);
  }
}
```

✅ **Lists: filter or choose outside the JSX**

```tsx
function renderFileRows(files: readonly GitItemStatus[]): readonly ReactElement[] {
  return files.map(renderFileRow);
}

function renderFileRow(file: GitItemStatus): ReactElement {
  if (file.isConflicted) {
    return <ConflictRow key={file.path} file={file} />;
  }
  return <FileRow key={file.path} file={file} />;
}
```

✅ **Whole-component early return**: allowed, because the decision lives in the component function body, not in JSX.

```tsx
export function DiffPanel({ diff }: DiffPanelProps): ReactElement {
  if (diff === undefined) {
    return <EmptyState message={t("Select a file to see its diff")} />;
  }
  return <DiffView diff={diff} />;
}
```

### 8.3 Details

- **Names:**
  - `render<Thing>()` returns `ReactElement | undefined` (or `readonly ReactElement[]`)
  - `get<Thing>()` returns a value (label, variant, class name, icon, style)
  - `is<Thing>()` / `has<Thing>()` / `can<Thing>()` return a boolean
- **Placement:**
  - Helpers that need no hooks go at module scope **below** the component, in the order they are used.
  - Helpers that need component state or hooks results take them as **parameters**. Don't define closures inside the component body just to capture state.
  - A helper that grows beyond ~30 lines or is reused becomes its own component or moves to a `*.view-logic.ts` file next to the component.
- **Domain decisions are not UI helpers.** "Can this branch be deleted?", "is the commit button enabled?", "which actions does this ref offer?" come from core (`core/domain/rules`, service capability data). The UI helper only maps that answer to elements.
- **Event handlers with logic are named functions too.** `onClick={() => isAmend ? amend() : commit()}` is not allowed. Use `onClick={handleCommitClick}`, where the handler holds the `if`. A plain call such as `onClick={() => open(file)}` is fine.
- **Return `undefined`, never `null`**, from render helpers (§7). React renders `undefined` children as nothing.
- **Not covered by this rule:** plain non-JSX code (services, parsers, geometry, **canvas painters**) may use ternaries when a single expression is the clearest form. Painters are imperative drawing code, not JSX. The rule is about **rendering decisions**, including values computed for JSX props.
- **Enforcement:** ESLint `no-restricted-syntax` in the root config. It fails CI and cannot be disabled per line without an ADR:

```js
// eslint.config.js (excerpt; applies to **/*.tsx)
"no-restricted-syntax": ["error",
  { selector: "JSXExpressionContainer ConditionalExpression",
    message: "No conditional expression inside JSX (including props and map callbacks). Use a named function (convention §8)." },
  { selector: "JSXExpressionContainer LogicalExpression",
    message: "No logical expression inside JSX (including props and map callbacks). Use a named function (convention §8)." },
  { selector: "JSXExpressionContainer > CallExpression > ArrowFunctionExpression.callee",
    message: "No IIFE in JSX. Use a named render function (convention §8)." },
],
```

---

## 9. Naming (shared)

| Thing | Convention | Example |
|---|---|---|
| Files in shared packages | kebab-case `.ts` / `.tsx` | `revision-reader.ts`, `commit-service.ts`, `revision-grid.tsx` |
| Core module folder | kebab-case noun | `core/src/features/rebase-todo/` |
| Capability interface | noun, no `I` prefix | `GitRunner`, `FileWatcher`, `SecureStore` |
| Engine | `<Kind>GitRepository` | `CliGitRepository`, `IsoGitRepository` |
| Service | `<Domain>Service` | `RemoteService`, `StashService` |
| Command factory | camelCase verb, no `Command` suffix | `commands.checkoutBranch(...)`, `commands.pushMultiple(...)` |
| Parser | `parse<Thing>` | `parseStatusPorcelainV2`, `parseLogRecord` |
| Codec (settings, themes, xlf, repo history) | `encode<Thing>` / `decode<Thing>` / `validate<Thing>` | `decodeGitExtensionsSettings` |
| Vanilla store factory | `create<Domain>Store` | `createRefsStore` |
| Selector | `select<Thing>`, next to its store | `selectCurrentBranch` |
| React hook | `use<Thing>` | `useRevisions` |
| Component | PascalCase, file kebab-case | `CommitDialog` in `commit-dialog.tsx` |
| Render helpers | `render<Thing>` / `get<Thing>` / `is<Thing>` (§8) | `renderAheadBehind`, `getLaneColor` |
| Typed error | `<Kind>Error` | `GitError`, `UnsupportedByEngineError` |
| Constants | `SCREAMING_SNAKE_CASE` | `STATUS_MIN_UPDATE_INTERVAL_MS` |
| Booleans | `is/has/should/can` prefix | `isDetachedHead`, `canPush` |
| Settings keys | the **original `AppSettings` names** (Contract), camelCased in code | `showGitStatusInBrowseToolbar` ↔ `ShowGitStatusInBrowseToolbar` |
| Tests | `test/<mirror path>.test.ts` in packages; colocated `*.test.ts(x)` in apps | `core/test/git/parsers/log.test.ts` |
| Contract suite | `<capability>.contract.ts` | `git-runner.contract.ts`, `git-repository.contract.ts` |
| Test ids | `data-testid` in kebab-case, `<area>-<thing>` | `clone-subdirectory`, `init-directory` |

The original's WinForms control prefixes (`btn`, `lbl`, `txt`…) are **not** used. Platform conventions define component names.

---

## 10. Errors

- Typed errors live in `@gitext/core/errors`:
  - `GitError` (argv summary, exit code, stderr, with secrets redacted)
  - `NotARepoError`, `ConflictError`, `AuthError`, `RemoteError`, `IndexLockedError`, `UnsupportedGitVersionError`
  - `UnsupportedByEngineError` (feature + engine)
  - `ValidationError`, `StorageError`, `NetworkError`, `OfflineError`, `HttpError`, `CancelledError`, `PluginError`
- Always attach the underlying failure: `new StorageError("could not write settings", { cause: err })`.
- **Not found → `undefined`; failure → a typed error.** A non-zero git exit is a `GitError` unless the command catalog marks that exit code as a valid result (e.g. `git diff --exit-code`).
- No silent catches. A deliberate swallow has a comment explaining why.
- User-facing text comes from `describeError(err) → { key, params }`, which the app translates. Raw stderr is shown only in the operation output panel, never as the error message.
- Cancellation always surfaces as `CancelledError`, and the UI treats it as "no error".

---

## 11. Git execution rules

### 11.1 Building commands

- Every invocation is a `GitCommand` from `core/git/commands`: `{ argv, accessesRemote, changesRepoState, kind }`. Both flags are **required and accurate**. `OperationService` uses them to pick the process UI, the credential flow, and repo-changed notification.
- argv is built only with `ArgumentBuilder` (conditional items, one-of). No string concatenation or template-literal argv, and no `split(" ")`.
- Put `--` before any path list. Values that come from users or repositories (branch names, remotes, URLs, paths) are validated by `core/domain/rules`. Values that look like options (`-…`) are rejected where a ref, remote, or URL is expected.
- Global options are the catalog's job (`-c core.quotepath=false`, `--no-optional-locks` for background reads, `-c color.ui=never`). Callers never add ad-hoc `-c`.

### 11.2 Parsing output

- Parse only machine-readable output: `-z`, `--porcelain=2`, `--format`/`--pretty=format:` with fixed fields, `--porcelain` blame, `for-each-ref --format`. Never parse human output, localized messages (the runner sets `LC_ALL=C` and `LANGUAGE=` for reads), or colored output.
- Parsers are pure functions over bytes or decoded text, in `core/git/parsers`. **Models never parse** and services never regex stdout.
- The Contract formats in `architect.md` §9 (log format string, notes marker `Νоtеʂ:`, status v2) change only with an ADR and new fixtures.

### 11.3 Execution

- Only `GitRunner` implementations spawn git, and they live in apps (`apps/desktop/src/main/adapters/node-git-runner.ts`, later `apps/server`). They pass argv as an **array** (never `shell: true`), set `cwd` to the repo working dir, and kill the process tree on abort.
- **One repository session = one `GitModule` instance** (a submodule gets its own). Never share a module across working directories.
- Read-only commands may use `CommandCache`. Commands with `changesRepoState` always invalidate it.
- Every read API accepts an `AbortSignal`. Views use "latest request wins": starting a new log, blame, or diff aborts the previous one.
- Minimum git version is **2.43.0** (Contract). Features that need a newer git check `GitVersion` in core, not in the UI.

### 11.4 Safety policies (in core, never bypassed by UI)

| Situation | Policy |
|---|---|
| Push that rewrites remote history | `--force-with-lease` by default; plain `--force` only with explicit confirmation |
| Checkout / pull / rebase with local changes | The user-chosen `LocalChangesAction` (merge, reset, stash, don't change); auto-stash is always followed by pop with conflict surfacing |
| Delete branch | Refuse the current branch or a branch checked out in a worktree; unmerged needs force + confirmation |
| Reset hard, clean, drop stash, discard changes | Confirmation (per the `Confirmations` settings) + a dry-run preview for `clean` |
| Merge / rebase / cherry-pick / revert in progress | `RepoState` gates other operations; **abort is always offered** |
| Hooks | Run by default; `--no-verify` only by explicit user choice |
| Line staging | `git apply --check` before `git apply --cached`; on failure, nothing is changed |
| Writing settings, recent repositories, scripts, or any other user data file | Atomic: write a temp file in the same folder, then rename it over the target, so a crash never leaves a half-written file. Validate against the schema first; unknown keys are preserved (§14.2) |

### 11.5 Engines

- Features call `GitRepository` methods. They never check which engine they're on.
- An engine that can't do something throws `UnsupportedByEngineError` and reports it in `capabilities` (architect §4.5). The UI reads `capabilities` to hide or disable features (with §8 helpers, e.g. `renderRebaseAction(capabilities)`).

### 11.6 Bounded data

Repositories are unbounded input (a history can have millions of commits, a diff or blob can be gigabytes), so core never assumes "everything fits".

- **Windows of data, never everything.** Lists that can be huge (history, file lists, tree listings, diffs, blobs) are paged or streamed with a named limit in core (page size, max diff bytes, max results). The UI asks for a window and never for the whole list.
- **Check before allocating.** A size or count that comes from git output or the user is validated against its limit before memory is allocated for it. Over the limit, return a typed result (truncated, or too large to show), never an out-of-memory crash.
- **The UI thread never does a whole repository's work.** Work proportional to repository size (graph layout, filtering, searching) is incremental per page, so a large repository costs `O(page)` per paint.
- Every limit has a name (`SCREAMING_SNAKE_CASE`, §9), a documented default, and a test. See the `// Limits and budgets` rows in §7.1.

---

## 12. Interfaces, adapters & contract tests

- Platform capabilities are **interfaces in `@gitext/core/interfaces`** (`GitRunner`, `TextCodec`, `FileSystem`, `FileWatcher`, `KeyValueStore`, `SecureStore`, `HttpClient`, `ProcessLauncher`, `PtyProvider`, `CredentialPrompter`, `Notifier`, `Clock`, `LogSink`, `PluginSandbox`). Implementations (**adapters**) live in the app that needs them: `apps/<app>/src/**/adapters/`.
- Adapters **translate** a platform API into the interface. Validation and decisions are core functions that adapters call.
- Every interface has a **contract suite** in `@gitext/core/testing`, and every adapter runs it. `git-repository.contract.ts` runs against **both engines**, and each test is skipped or asserted according to the engine's `capabilities`.
- Only true platform boundaries get an interface. Pure JS libraries are used directly inside core (behind a module, so they can be replaced).
- Every interface has a **fake** in `@gitext/core/testing` (`FakeGitRunner`, `FakeClock`, `FakeKeyValueStore`, …) so services are tested without a platform, git, or a real clock.
- Platform and engine differences are **data**: `EngineCapabilities`, `ProcessLauncher.supports`, per-OS tool presets and keymaps. Shared code has no `if (platform === …)` branches.

---

## 13. Logging & privacy

- Use `log.debug/info/warn/error(message, context)` from `@gitext/core/log`. Apps register sinks (dev console, rotating file on desktop/agent, crash breadcrumbs). **No `console.*`** in shared packages or app code. The exception is entry files that run before the log facade is ready.
- `context` is a flat object of **allow-listed** fields: `repoId` (a hash, not the path), command `kind`, exit code, durations, counts, sizes, error kinds, engine, platform, and git version.
- **Never log:** credentials, tokens (forge, CI, agent, askpass), SSH passphrases, remote URLs containing userinfo, file contents, diffs, commit messages, author emails, full repository paths, clipboard contents, or script arguments with `{UserInput}` values.
- The Git Command Log view (architect §11) shows argv with URLs and secrets **redacted** by `core/log/redact`, and the same redactor runs before every sink.
- Telemetry is opt-in and **off by default**.

---

## 14. Data formats & compatibility

### 14.1 Contracts

| Contract | Owner module | Version | Fixtures |
|---|---|---|---|
| Minimum git version | `core/git/parsers/version` | 2.43.0 (recommended 2.53.0) | unit tests |
| Log record format + notes marker | `core/git/parsers/log` | original `RevisionReader._fullFormat` | `core/fixtures/log/` |
| Status porcelain v2 | `core/git/parsers/status` | `--porcelain=2 -z` | `core/fixtures/status/` |
| `GitExtensions.settings` (keys, `SettingsPath` tree) | `core/features/settings` | original HEAD `a4d51838f5` | `core/fixtures/settings/` |
| Scripts (ScriptInfo XML, events, tokens) | `core/features/scripts` | original | `core/fixtures/scripts/` |
| Hotkeys (`HotkeyCommand` names) | `core/features/hotkeys` | original | `core/fixtures/hotkeys/` |
| Theme CSS (`AppColor` classes, `.colorblind`) | `core/features/themes`, `@gitext/tokens` | original `GitUI/Themes` | `core/fixtures/themes/` |
| Translations (XLIFF 1.2) | `@gitext/i18n` tools | original `GitUI/Translation` | import tests |
| Recent/favorite repositories XML | `core/features/repo-history` | original serializer | `core/fixtures/repo-history/` |
| CLI verbs + flags | `core/features/cli-verbs` | original `GitUICommands.RunCommand` | unit tests |
| Revision link definitions | `core/features/external-links` | original | `core/fixtures/links/` |
| Service protocol | `@gitext/protocol` | `protocolVersion` integer | protocol tests (client N ↔ host N and N-1) |

### 14.2 Rules

- **Fixtures come from the original app** (its `tests/app/UnitTests/GitCommands.Tests` data, plus files produced by running the original) and from **real git runs** recorded by `tools/fixture-exporters`. They are committed.
- Readers accept every known version; writers emit the current version.
- Unknown settings keys and unknown fields are **preserved** on round-trip. Windows-only settings are kept on macOS but inert.
- Changing a contract needs an ADR plus fixtures for old and new. CI fails when a contract module changes without a fixture change.
- Protocol changes are additive within a `protocolVersion`. Breaking changes bump it, and the host keeps serving N-1 for one release.

---

## 15. Testing

| Target | Runner | Location | Required |
|---|---|---|---|
| `core` pure layers (`domain`, `git`, `features`) | Vitest on **Node**, **Hermes** (compat job), and **browser** mode | `packages/core/test/` | Every exported function: happy path plus edge/error cases |
| Parsers & contracts | Vitest + fixtures | `packages/core/test/fixtures/` | Every contract in §14; ported cases from the original's `GitCommands.Tests` |
| `core` services | Vitest with fake interfaces (`FakeGitRunner` replaying recorded output) | `packages/core/test/services/` | Every method, state transition, and §11.4 safety policy |
| Engines vs real git | Vitest integration, temp repos, on **ubuntu, macOS, Windows** runners | `packages/core/test/integration/` | `git-repository.contract.ts` against `CliGitRepository`; `IsoGitRepository` per capabilities |
| Adapter contracts | Vitest (+ device runs where native) | each app | Every adapter runs its suite |
| `react`, `ui-dom` | Vitest browser mode + Testing Library | colocated | Components render every state (the §8 render helpers are unit-testable) |
| Desktop E2E | Playwright for Electron on macOS + Windows | `apps/desktop/e2e/` | The original's L3 flows as scenarios |

- Test names are behaviour sentences (`"push rejects plain force without confirmation"`). A regression test starts with a comment naming the bug.
- Bug fixes add a regression test in the lowest layer where the bug lives.
- Unit tests make no network calls and run no git. Real git runs only in `test/integration/`, each in its own temp dir, with `HOME`/`GIT_CONFIG_GLOBAL` isolated.
- Every L3 flow of the original (`copilot-docs/L3-flows/*.md`) has at least one service test and one E2E scenario before its phase is marked done.
- **Test hooks are designed in, not bolted on:** env switches and fakes that E2E needs (fixture repositories, a fake
  `GitRunner`, a data dir) are read only in each app's composition root and are inert in packaged builds unless the
  app is started for E2E.

---

## 16. Shared design tokens & i18n usage

- Colours, spacing, radius, type scale, elevation, and graph-lane colours come only from `@gitext/tokens` (CSS variables on DOM, theme object on RN). Apps may not hard-code them. A new semantic colour is added as a token (the counterpart of adding an `AppColor`) for every theme.
- Colour names are semantic (`graphBranch3`, `remoteBranch`, `diffSection`), never literal.
- Every user-visible string goes through the app's `t()` with keys from `@gitext/i18n`. New strings go into the English catalog first. CI blocks a release when catalogs are missing keys: they fall back to English, and the missing count is reported.
- Never concatenate translated fragments. Use one sentence with placeholders and ICU plurals.
- Git output and stderr are **not** translated, and they're shown verbatim in the operation panel.
- **Assets and fonts:** a bundled icon, font, image, or sound is either open-licensed (OFL, Apache-2.0, MIT, CC0/public domain, CC-BY with attribution) or taken from the original app. Never bundle a proprietary font or asset (Microsoft or Adobe fonts and icons, Apple's San Francisco fonts or SF Symbols): use the OS's own fonts through the CSS font stack instead. Each bundled asset set records author, source, and licence in an `ATTRIBUTION.md` next to it.

---

## 17. Workflow

- **Commits:** Conventional Commits, `type(scope): summary`.
  - Scopes: `core`, `git`, `parsers`, `engine`, `graph`, `services`, `settings`, `scripts`, `hotkeys`, `themes`, `forge`, `ci-status`, `protocol`, `react`, `ui`, `tokens`, `i18n`, `desktop`, `web`, `server`, `mobile`, `plugins`, `ci`, `docs`.
  - Changes to `@gitext/plugin-api` or `@gitext/protocol` state it in the commit body (`Plugin-API: changed` / `Protocol: vN`). This mirrors the original's plugin-interface versioning rule.
- **Branches:** `task/<ID>-<kebab-title>` for plan task cards (`docs/plan/*/AGENT_PROTOCOL.md` §4.2); `feat/<scope>-<topic>`, `fix/<scope>-<topic>`, `docs/<topic>` otherwise.
- **ADRs** are required for:
  - a new top-level folder
  - a new shared-package dependency
  - a contract change
  - a boundary exception
  - disabling a lint rule (including §8)
  - a new capability interface
  - moving to a new reference revision of the original app (HEAD `a4d51838f5`)
  - any deviation from a convention
- **Pull requests** state:
  - what changed, and which packages/apps
  - which original feature or flow it ports (with the original type/file name)
  - which contracts were touched, with fixture updates
  - the capability impact (desktop/web/mobile)
  - how it was verified
- **Definition of done:** typecheck, lint (including §8), boundary check, and the relevant unit, integration, and E2E tests all pass; new or changed logic has inline step comments (§7.1); docs are updated when structure or decisions changed; the migration map in `architect.md` §13 is updated when a feature lands; when working a plan card, its `STATUS.md` row and handoff note are updated (AGENT_PROTOCOL §4.5).

### 17.1 Commit messages (Conventional Commits)

Every commit follows the [Conventional Commits](https://www.conventionalcommits.org/) specification.

```text
<type>(<scope>): <description>

[optional body: why the change was made]

[optional footer: BREAKING CHANGE: …, Refs: P1-12, Protocol: vN]
```

- **Type** (required): `feat`, `fix`, `refactor`, `perf`, `test`, `docs`, `style`, `build`, `ci`, `chore`, `revert`, with the usual meanings.
- **Scope** (strongly recommended): one of the scopes listed above.
- **Description** (required): imperative, present tense, lower-case first word, no trailing period, at most 72 characters for the whole subject line.
- **Body** (optional, recommended for core changes): after one blank line, explain **why**, wrapped at 100 characters.
- **Breaking changes** are marked with `!` or a `BREAKING CHANGE:` footer. Here, a breaking change is anything that changes a Contract (§14), a public package export, or `protocolVersion`.
- **Footers:** `Refs: <task id>` for plan cards; `Protocol: vN` when the protocol changes; `Plugin-API: changed` when the plugin API changes.
- **No co-author or AI trailers.** Commit messages contain **no** `Co-Authored-By:` lines, no "Generated with …"
  lines, and no other trailer or text that attributes the commit to an AI tool or agent. This applies to every
  author, human or agent. The agent id belongs in `STATUS.md`, handoff notes, and PR descriptions, not in commits.

---

## 18. What NOT to do (repo-wide)

- **Do not** render with inline conditions: no ternary, `&&`, `||`, `??`, or IIFE inside JSX, including props and `.map` callbacks. Use a named `render`/`get`/`is` function (§8).
- **Do not** spawn `git` or build argv outside `core/git/commands` + a `GitRunner` adapter, and never with `shell: true`.
- **Do not** parse human-readable or colored git output, or decode git bytes before the parser.
- **Do not** put git logic, repository rules, or safety policies in an app, adapter, component, or plugin.
- **Do not** expose raw argv, shell, or arbitrary file access over `@gitext/protocol`.
- **Do not** import platform APIs (Node, Electron, DOM, RN) in `core`, or Electron/Node in `react`/`ui-dom`.
- **Do not** import one app from another, or an app from a package.
- **Do not** branch shared code on the platform. Use capability data.
- **Do not** create `apps/web`, `apps/server`, `apps/mobile`, `packages/plugin-api`, or `plugins/` before their roadmap phase.
- **Do not** add a dependency to `core` without listing it in `packages/core/DEPENDENCIES.md`, with the reason and runtime compatibility (Node, browser, Hermes).
- **Do not** keep mutable module-level state.
- **Do not** load an unbounded list, diff, or blob into memory, or skip a limit check on a size that came from git or the user (§11.6).
- **Do not** write a settings or user data file in place: write a temp file and rename it (§11.4).
- **Do not** bundle a proprietary font or asset, or an asset without an `ATTRIBUTION.md` row (§16).
- **Do not** use `console.*`, or log anything on §13's never-log list.
- **Do not** return or store `null`; use `undefined`.
- **Do not** change a contract (§14) without an ADR and fixtures.
- **Do not** use path aliases, default exports (outside allowed entry files), or TS `enum`.
- **Do not** leave non-trivial logic explained only by a header JSDoc, or leave a comment out of date with its code (§7.1).

---

## 19. Recipes (repo-wide)

**Port a feature from the original**
1. Find it in the research inventory and the original source (type or member name). Read its L3 flow doc if one exists.
2. Put the pure parts (models, parsers, rules, commands) in `core/domain`, `core/git`, or `core/features`, with fixtures ported from the original tests.
3. Put the orchestration in a `core/services/<domain>-service.ts`, with `// Spec:` pointing at the flow doc and the safety policies in §11.4.
4. Expose it in `@gitext/protocol`, then add a hook in `@gitext/react`.
5. Build the UI in `@gitext/ui-dom` following §8, with capability-driven visibility.
6. Update the migration map in `architect.md` §13.

**Add a git command**
1. Add a `commands.<verb>(...)` in `core/git/commands` using `ArgumentBuilder`, and set `accessesRemote` and `changesRepoState`.
2. Add a unit test asserting the exact argv for each option combination.
3. If it produces output, add a parser plus a fixture in `core/git/parsers`.
4. Call it from a service through `OperationService` (mutating) or `GitRepository` (read).

**Add or extend a service**
1. Create `packages/core/src/services/<domain>-service.ts`. Its dependencies are core interfaces and other services, passed to the constructor.
2. Expose intention-named methods and `on<Event>(listener): Unsubscribe`.
3. For shared state, add a vanilla store in `core/src/stores/`, connected in `core/src/wiring/`.
4. Write tests with fakes (`FakeGitRunner`, `FakeFileSystem`).
5. Add it to the protocol schema, and construct it in each active app's composition root.

**Add a platform capability**
1. Write an ADR (a new capability interface needs one, §17).
2. Add the interface in `packages/core/src/interfaces/<capability>.ts` (plus typed errors if needed).
3. Add a fake and a contract suite in `packages/core/src/testing/` (`<capability>.contract.ts`).
4. Add an adapter in each active app that runs the contract suite.

**Add a screen or component**
1. Put it in `@gitext/ui-dom/src/<feature>/` (or `apps/mobile/src/screens/`), with a kebab-case file and a PascalCase component.
2. Take data from `@gitext/react` hooks only. Put decisions in `render`/`get`/`is` helpers below the component (§8) and domain answers in core.
3. Use strings through `t()` and colours from tokens. Add tests for every state.

**Change a data format or the protocol**
1. Write an ADR with the migration and compatibility plan.
2. Update the codec, the readers for all versions, and the fixtures (§14). For the protocol, bump `protocolVersion` and keep N-1.

**Start a future app** (server, web, mobile)
1. Confirm its roadmap phase gate has been reached (`roadmap.md`).
2. Write `docs/<platform>/convention.md` from the platform README's intent and this file.
3. Write ADRs for the platform's open decisions, then create the folder.
