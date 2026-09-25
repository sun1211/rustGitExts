# Phase 0: Foundations

**Goal:** a real, empty-but-working monorepo. Tooling, lint rules (including convention §8), boundaries, and multi-runtime test harnesses are in place; CI runs on ubuntu/macOS/Windows; docs and ADRs are written; the fixture pipeline from the original exists; spikes S1 and S4 are answered.

**Gate:**
- CI green on `main` across 3 OSes.
- `pnpm lint:render` proven to fail on the §8 bad examples.
- ADRs 0001–0016 merged.
- `docs/spikes/S1.md` and `S4.md` merged with pass/fail against their exit criteria.

**Waves:**
- **A:** P0-01, P0-02, P0-03 (start at once; P0-03 can run before P0-01/02 finish, on a local branch)
- **B:** P0-04, P0-05, P0-06, P0-09, P0-10
- **C:** P0-07, P0-08, P0-11
- **D (parallel with B/C, local):** P0-12, P0-13, P0-14 (S2, non-blocking), P0-15, P0-16

---

### P0-01 · Pin the original as a git submodule
- **Lane:** INFRA · **Size:** S · **Agent fit:** human (or local-any with the owner present)
- **Depends on:** — · **Unblocks:** every task that reads `$ORIG` in cloud sessions · **Parallel-safe with:** P0-03
- **Read first:** plan README D5.
- **Creates / modifies:** `.gitmodules`, `docs/researchs/gitextension_origin_windows` (becomes a submodule); **Hot files touched:** none.
- **Steps:**
  1. Confirm the commit exists upstream: `git ls-remote https://github.com/gitextensions/gitextensions | head` and `gh api repos/gitextensions/gitextensions/commits/a4d51838f5 --jq .sha`. If the commit isn't upstream (a local-only commit), stop and choose research option (b) (commit the plain copy). Record the choice in the PR.
  2. Move the current copy aside: `mv docs/researchs/gitextension_origin_windows /tmp/gitext-orig-backup`.
  3. `git submodule add https://github.com/gitextensions/gitextensions.git docs/researchs/gitextension_origin_windows`
  4. `cd docs/researchs/gitextension_origin_windows && git checkout a4d51838f5 && git submodule update --init --recursive` (this fills `externals/ICSharpCode.TextEditor`, `conemu-inside`, `Git.hub`).
  5. Compare with the backup: `diff -rq /tmp/gitext-orig-backup docs/researchs/gitextension_origin_windows -x .git -x .DS_Store`. Expect no differences except the filled externals.
  6. Commit `.gitmodules` + the gitlink. Delete the backup only after the PR merges.
- **Acceptance:**
  - [ ] A fresh clone plus `git submodule update --init --recursive` yields the original at `a4d51838f5`, with externals populated.
  - [ ] `docs/researchs/gitextensions-electron-migration-research.md` §2 sizes still match (`find … -name '*.cs' | wc -l`).
- **Verify:** `git submodule status --recursive`
- **Out of scope:** editing the original.

### P0-02 · GitHub repository, protections, templates
- **Lane:** INFRA · **Size:** S · **Agent fit:** human + local-any
- **Depends on:** — · **Unblocks:** all PR-based work · **Parallel-safe with:** P0-01, P0-03
- **Read first:** AGENT_PROTOCOL §4, §7.
- **Creates / modifies:** GitHub repo `<org>/gitextension` (the owner chooses the org); `.github/pull_request_template.md` (content from AGENT_PROTOCOL §7), `.github/ISSUE_TEMPLATE/{bug.yml,task.yml}`, `.github/CODEOWNERS` (`* @<owner>`), `LICENSE` (the full GPL-3.0 text), `NOTICE` (attribution: "Portions derived from Git Extensions, © Git Extensions contributors, GPL-3.0, https://github.com/gitextensions/gitextensions"); **Hot files touched:** none.
- **Steps:**
  1. Create the repo, push the current `main` (docs only).
  2. Branch protection on `main`: PR required, 1 approval (owner), status checks required (added after P0-08), linear history, and no force push.
  3. Enable "Automatically delete head branches".
  4. Add the templates and legal files listed above.
  5. Create labels: `phase:0`…`phase:9`, `lane:*` (README §3), `fit:*`, `blocked`, `question`.
- **Acceptance:**
  - [ ] Opening a PR shows the template.
  - [ ] Direct pushes to `main` are rejected.
  - [ ] `LICENSE` and `NOTICE` are present.
- **Verify:** `gh repo view --json name,defaultBranchRef`; `gh api repos/:owner/:repo/branches/main/protection`.

### P0-03 · Workspace scaffold (pnpm, turbo, TS base, editor config)
- **Lane:** INFRA · **Size:** M · **Agent fit:** any
- **Depends on:** — · **Unblocks:** P0-04..08 · **Parallel-safe with:** P0-01, P0-02, P0-09
- **Read first:** convention §2, §3, §7; plan README §8.
- **Creates / modifies:**
  - `package.json` (private, `"type": "module"`, `packageManager: pnpm@10.x`, engines `node >=22 <23`)
  - `pnpm-workspace.yaml` (`apps/*`, `packages/*`, `plugins/*`, `tools/*`)
  - `.npmrc` (`node-linker=hoisted`, `strict-peer-dependencies=false`, `auto-install-peers=true`)
  - `.nvmrc` (`22`), `turbo.json`, `tsconfig.base.json`
  - `.editorconfig` (LF, 2 spaces, utf-8), `.gitattributes` (`* text=auto eol=lf`, binary rules for images/fonts)
  - `.gitignore` (node_modules, dist, out, .turbo, coverage, `*.log`, `.DS_Store`, `playwright-report`, `test-results`)
  - `.prettierrc.json`, `.prettierignore` (includes `docs/researchs/gitextension_origin_windows/**`)

  **Hot files touched:** creates them all.
- **Steps:**
  1. `tsconfig.base.json`: `strict`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, `noImplicitOverride`, `noFallthroughCasesInSwitch`, `verbatimModuleSyntax`, `module`/`moduleResolution` `NodeNext`, `target ES2022`, `declaration`, `sourceMap`, `skipLibCheck`.
  2. `turbo.json` tasks: `build` (dependsOn `^build`, outputs `dist/**`), `typecheck`, `lint`, `test`, `test:browser`, `test:hermes`, `test:integration` (no cache), `e2e` (no cache).
  3. Root scripts:
     - `check` = `pnpm boundaries && turbo run typecheck lint test --affected`
     - `boundaries` = `depcruise packages apps --config .dependency-cruiser.cjs`
     - `lint` = `turbo run lint`, `lint:render` = `eslint --rule-set render "**/*.tsx"` (the real command is defined in P0-04)
     - `format` = `prettier -w .`
  4. Exclude `docs/researchs/gitextension_origin_windows/**` from everything: tsc, eslint, prettier, depcruise, turbo inputs, and the VS Code search excludes in `.vscode/settings.json`.
- **Acceptance:**
  - [ ] `pnpm i` succeeds on an empty workspace.
  - [ ] `pnpm check` runs (and passes trivially).
  - [ ] Nothing under `$ORIG` is scanned (time `pnpm lint` < 5 s).
- **Verify:** `pnpm i && pnpm check`

### P0-04 · ESLint + Prettier, including the §8 "no inline conditions" rule
- **Lane:** INFRA · **Size:** M · **Agent fit:** any
- **Depends on:** P0-03 · **Unblocks:** all UI tasks · **Parallel-safe with:** P0-05, P0-06
- **Read first:** convention §7, §8 (full), §9, §18.
- **Creates / modifies:** `eslint.config.js`, `tools/eslint-rules/` (if a custom rule is needed), `tools/eslint-rules/test/fixtures/{bad,good}/*.tsx`, `tools/eslint-rules/test/render-rule.test.ts`; **Hot files touched:** root `package.json` (devDeps, scripts).
- **Steps:**
  1. Flat config: `typescript-eslint` strict-type-checked, `eslint-plugin-react`, `react-hooks`, `import` (`no-default-export`, `extensions: always` for relative imports), `unicorn/no-null`, `no-restricted-syntax` for `TSEnumDeclaration`, and `no-console` (except files matching `**/entry.*`).
  2. For `**/*.tsx`: add the §8 `no-restricted-syntax` selectors exactly as in convention §8.3. Also add a selector for `JSXAttribute > JSXExpressionContainer > ArrowFunctionExpression > ConditionalExpression`, which is covered by the descendant rule; verify that.
  3. Create **bad** fixtures from every ❌ example in convention §8.2, plus: a ternary in a `className`, `&&` inside a `.map`, an IIFE, `??` in props, and a conditional inside an `onClick` arrow. Create **good** fixtures from every ✅ example.
  4. A test runs ESLint programmatically. It asserts each bad fixture reports ≥ 1 §8 error and each good fixture reports 0.
  5. `pnpm lint:render` runs only the §8 rule set over `**/*.tsx`.
  6. Prettier: `printWidth 110`, `singleQuote false`, `trailingComma all`.
- **Acceptance:**
  - [ ] Every bad fixture fails and every good fixture passes.
  - [ ] Error messages cite "convention §8".
  - [ ] `// eslint-disable` for these selectors is itself flagged (`eslint-comments/no-restricted-disable`).
- **Verify:** `pnpm --filter ./tools/eslint-rules test && pnpm lint:render`

### P0-05 · dependency-cruiser boundaries (packages + core layers)
- **Lane:** INFRA · **Size:** S · **Agent fit:** any
- **Depends on:** P0-03 · **Unblocks:** P0-08 · **Parallel-safe with:** P0-04, P0-06
- **Read first:** convention §5.1 (layer table), §6 (package table); plan README §1.1 (new `@gitext/node`, test-only runner).
- **Creates / modifies:** `.dependency-cruiser.cjs`, `tools/boundaries-fixtures/` (tiny violating files used by a test); **Hot files touched:** root `package.json`.
- **Steps:**
  1. Encode the package matrix from convention §6, adding `@gitext/node → core`, `apps/desktop (main only) → node`, and `apps/server → node`.
  2. Encode the core layer matrix from convention §5.1.
  3. Forbid `node:*`, `electron`, `react`, `react-native`, `fs`, `child_process`, `path`, and `os` inside `packages/core/src/**`. Allow `node:*` in `packages/core/test/**`.
  4. Forbid `electron` and `node:*` in `packages/{react,ui-dom}` and `apps/desktop/src/renderer`.
  5. Forbid any `apps/*` importing another app, and any package importing an app.
  6. Add a self-test: run depcruise on `tools/boundaries-fixtures` and expect the listed violations.
- **Acceptance:**
  - [ ] Each rule has a fixture proving it fires.
  - [ ] `pnpm boundaries` is green on the real tree.
- **Verify:** `pnpm boundaries && pnpm --filter ./tools/boundaries-fixtures test`

### P0-06 · Package skeletons with exports, tsconfig, vitest
- **Lane:** INFRA · **Size:** M · **Agent fit:** any
- **Depends on:** P0-03 · **Unblocks:** Phase 1 · **Parallel-safe with:** P0-04, P0-05
- **Read first:** convention §5 (all), §5.8; architect §4.2.
- **Creates / modifies:** `packages/{core,tokens,i18n,protocol,react,ui-dom}/` each with `package.json` (private, `0.0.0`, `"type": "module"`, `exports`, `sideEffects: false` where listed), `tsconfig.json`, `vitest.config.ts`, `src/index.ts` (**only** for tokens/i18n; core uses subpath exports and no root barrel), `test/smoke.test.ts`, and `README.md` (one paragraph: purpose, and what may and may not be imported). For core:
  - `packages/core/tsconfig.json` with `lib: ["ES2022"]`, `types: []`
  - `packages/core/src/ambient.d.ts` (declares `AbortSignal`, `AbortController`, `TextEncoder`, `queueMicrotask`, `setTimeout`/`clearTimeout` with a comment per entry)
  - the folders from architect §4.2, each with a `README.md` stub
  - `packages/core/DEPENDENCIES.md` (a table: package, version, reason, Node ✓, browser ✓, Hermes ✓)

  **Hot files touched:** creates them.
- **Steps:**
  1. Core `exports`: start with `./domain`, `./errors`, `./log`, `./interfaces`, and `./testing`, each pointing to `dist/<x>/index.js` + types. `src/<x>/index.ts` is owned by the module.
  2. Build with `tsc -b` (project references). No bundler for packages.
  3. Add a smoke test per package. Make sure core fails to type-check if code uses `window` or `process` (add `test/type-guards/no-dom.fail.ts`, run by `tsc --noEmit -p test/type-guards` with `expect-error` comments).
- **Acceptance:**
  - [ ] `pnpm -r build` and `pnpm -r test` pass.
  - [ ] The type-guard proves DOM and Node globals are rejected in core.
- **Verify:** `pnpm -r build && pnpm -r test && pnpm --filter @gitext/core typecheck`

### P0-07 · Core multi-runtime test harness (browser + Hermes)
- **Lane:** INFRA · **Size:** M · **Agent fit:** local-any
- **Depends on:** P0-06 · **Unblocks:** Phase 1 gate · **Parallel-safe with:** P0-08, P0-11
- **Read first:** architect §2.2, §11; convention §15.
- **Creates / modifies:** `packages/core/vitest.browser.config.ts` (Vitest browser mode, Playwright chromium, headless), `packages/core/scripts/test-hermes.mjs`, `packages/core/test/hermes/shim.ts`; **Hot files touched:** `packages/core/package.json` scripts.
- **Steps:**
  1. `test:browser`: runs the same `test/**/*.test.ts` in Chromium, excluding `test/integration/**` and `test/support/**`.
  2. `test:hermes`:
     - bundle the core unit tests with esbuild (`platform: neutral`, `format: iife`), using a minimal assertion runner (not Vitest; Vitest can't run in Hermes)
     - write a tiny `describe`/`it`/`expect` shim with the same API subset core tests use
     - run the bundle with the `hermes` CLI from the `hermes-engine-cli` npm package (or `react-native`'s `sdks/hermesc` + `hermes` binary)
     - fail on any thrown assertion
  3. Document in `packages/core/README.md` which assertion APIs are allowed in core unit tests: the Hermes-shim subset `toBe`, `toEqual`, `toStrictEqual`, `toThrow`, `toMatchObject`, `toHaveLength`, `toBeUndefined`, `toContain`.
  4. Add a lint rule restricting core unit tests to that subset (`no-restricted-properties`).
- **Acceptance:**
  - [ ] `pnpm --filter @gitext/core test:browser` and `test:hermes` pass on the smoke tests.
  - [ ] A deliberately failing test fails both.
- **Verify:** `pnpm --filter @gitext/core test:browser && pnpm --filter @gitext/core test:hermes`
- **Notes:** if the Hermes CLI isn't available for the OS, run `test:hermes` only on ubuntu in CI (P0-08).

### P0-08 · CI workflows (GitHub Actions)
- **Lane:** INFRA · **Size:** M · **Agent fit:** any
- **Depends on:** P0-04, P0-05, P0-06, P0-07 · **Unblocks:** branch protection checks · **Parallel-safe with:** P0-11
- **Read first:** architect §12 CI order; convention §15.
- **Creates / modifies:** `.github/workflows/ci.yml`, `.github/workflows/integration.yml`, `.github/actions/setup/action.yml` (checkout with `submodules: false` by default; node 22; pnpm; cache); **Hot files touched:** none.
- **Steps:**
  1. `ci.yml` on PR and push to main. Jobs:
     - `boundaries`
     - `typecheck`
     - `lint` (+ `lint:render`)
     - `test` (node)
     - `test-browser`
     - `test-hermes` (ubuntu)
     - `i18n-check` (stub until P1-33)
  2. `integration.yml` (matrix ubuntu/macos/windows):
     - install git ≥ 2.43: ubuntu via the `git-core` PPA, macOS via `brew install git`, Windows via `choco upgrade git`
     - assert the version with `git --version`
     - run `pnpm --filter @gitext/core test:integration` (the stub passes until P1-26)
  3. Turbo remote cache is optional (skip). Use `--affected` on PRs.
  4. Add the required status checks to branch protection (the owner does this).
- **Acceptance:**
  - [ ] All jobs are green on a PR.
  - [ ] A PR introducing a §8 violation fails `lint`.
  - [ ] A PR importing `node:fs` in core fails `boundaries`.
- **Verify:** open a throwaway PR with both violations and confirm the failures, then close it.

### P0-09 · Docs: index, ADRs 0001–0016, roadmap, CLAUDE.md / AGENTS.md
- **Lane:** DOCS · **Size:** M · **Agent fit:** any
- **Depends on:** — · **Unblocks:** agents' context pack · **Parallel-safe with:** P0-03..06
- **Read first:** architect §14 (ADR list), §16; convention (all); plan README §1, §1.1.
- **Creates / modifies:**
  - `docs/README.md` (index of all docs)
  - `docs/adr/0000-template.md` (Context / Decision / Consequences / Alternatives / Status)
  - `docs/adr/0001-…md` through `0013-…md`, one per architect §14.1 row
  - `docs/adr/0015-node-adapters-package.md` and `docs/adr/0016-per-feature-i18n-catalogs.md` (from plan §1.1)
  - `docs/adr/0014-mobile-toolchain.md` (status `Pending`)
  - `docs/roadmap.md` (phases + gates from plan README §2)
  - `CLAUDE.md` (≤ 120 lines: the repo map, the non-negotiable rules, §7.1 + §8 with a one-line example each, the commands, "read docs/plan/01-master-parity/AGENT_PROTOCOL.md before any task")
  - `AGENTS.md` (the same content, for Copilot and other agents)
  - `.github/copilot-instructions.md` (points to AGENTS.md)
  - edits to `docs/architect.md` (§4.1 add `@gitext/node`; §12 layout; §14 add ADR 0015/0016) and `docs/convention.md` (§3 layout adds `packages/node`; §6 matrix adds `node`; §15 notes the test-only Node runner exception; §16 per-feature catalogs)

  **Hot files touched:** architect/convention (whole-doc edits; do this before Phase 1 cards start editing §13).
- **Acceptance:**
  - [ ] Each ADR links back to its architect section.
  - [ ] `CLAUDE.md` and `AGENTS.md` are identical except for the title.
  - [ ] Architect/convention mention `@gitext/node` consistently.
- **Verify:** `grep -c "@gitext/node" docs/architect.md docs/convention.md` (≥ 2 each); a markdown link check (`npx markdown-link-check docs/**/*.md`).

### P0-10 · Platform README stubs
- **Lane:** DOCS · **Size:** S · **Agent fit:** any
- **Depends on:** — · **Parallel-safe with:** everything
- **Creates / modifies:** `docs/desktop/README.md` (status First; the scope pointer to architect §6.1; a list of what `desktop/convention.md` will add), `docs/web/README.md`, `docs/server/README.md`, `docs/mobile/README.md` (status Future; intent, constraints, open decisions only).
- **Acceptance:**
  - [ ] Each file states its status and links to architect sections. No detailed design.

### P0-11 · Fixture export pipeline from the original + git recorder
- **Lane:** DATA · **Size:** L · **Agent fit:** local-any
- **Depends on:** P0-01, P0-06 · **Unblocks:** P1-12..19, P1-29..33 · **Parallel-safe with:** P0-07, P0-08
- **Read first:** convention §14; `$ORIG/tests/app/UnitTests/GitCommands.Tests/` (the `*.verified.json` files at the root, `Git/`, `Patches/`, `Settings/`); `$ORIG/tests/app/UnitTests/GitCommands.Tests/TestData/{README.blame,RevisionReader}`; `$ORIG/tests/app/UnitTests/GitUI.Tests/Editor/Diff/*.diff`; `$ORIG/tests/CommonTestUtils/ReferenceRepository.cs`, `GitModuleTestHelper.cs`.
- **Creates / modifies:**
  - `tools/fixture-exporters/` (`import-verified.ts`, `record-git.ts`, `scenarios/*.ts`, `README.md`)
  - `packages/core/fixtures/{log,status,diff-files,refs,tree,blame,patches,settings,diff,ansi,stash,worktree,submodule,config,version}/`
  - `packages/core/fixtures/MANIFEST.md` (the source of every fixture)
- **Steps:**
  1. `import-verified.ts`: for each Verify snapshot (`*.verified.json` / `.txt`), copy it to `fixtures/<area>/<test>.<case>.expected.json` and extract the **input** from the matching C# test. Inputs are usually inline string literals in `[TestCase]`, or `TestData` files. Write `…input.txt` as raw bytes, preserving `\0`.
     - Areas to cover: `RevisionReaderTests` (12), `GetAllChangedFilesOutputParserTest` (≈ 23), `PatchProcessorTest` (4) + `Patches/testdata`, `DistributedSettingsTests` (≈ 30), `AppSettingsTests.ISetting_properties_should_have_stable_storage_keys`, `GitRevisionTesterTests` (6), and `GitRevisionSummaryBuilderTests` (2).
     - Where extraction can't be automated, the script prints the test name and the case is hand-copied. Every case is listed in MANIFEST with `auto`/`manual`.
  2. `record-git.ts`: scenario scripts build temp repos with a fixed `GIT_AUTHOR_DATE`, `GIT_COMMITTER_DATE`, author, and `init.defaultBranch=main`. For each scenario, record the raw output of the exact commands core will run:
     - log with the Contract format, `-z`
     - `status --porcelain=2 -z`
     - `for-each-ref`
     - `ls-tree -z`
     - `blame --porcelain`
     - `diff`, `diff --numstat -z`
     - `stash list`, `worktree list --porcelain`, `submodule status`
     - `config --list -z --show-origin`

     Scenarios: linear, merges, octopus, renames with spaces, unicode paths, non-UTF-8 commit encoding (ISO-8859-1), notes, stashes, submodule, worktree, conflicts, detached HEAD, empty repo, sha256 object format. Each fixture stores `git --version` in `meta.json`.
  3. Fixtures are LF-normalized **only** where git output is text. Binary-exact files are marked `-text` in `.gitattributes`.
- **Acceptance:**
  - [ ] MANIFEST lists ≥ 90 imported original cases and ≥ 15 recorded scenarios.
  - [ ] Re-running `record-git` on the same git version yields byte-identical fixtures (deterministic).
- **Verify:** `pnpm --filter ./tools/fixture-exporters run all && git status --porcelain packages/core/fixtures` (empty on the second run).

### P0-12 · Spike S1: grid + graph + Monaco performance in Electron
- **Lane:** QA · **Size:** L · **Agent fit:** local-mac and local-win
- **Depends on:** P0-03 · **Unblocks:** Phase 2 design choices (ADR 0011, and the canvas-vs-DOM decision) · **Parallel-safe with:** everything
- **Read first:** architect §8.5 / §6.5, §14.3 S1; `$ORIG/src/app/GitUI/UserControls/RevisionGrid/Graph/**`, `Graph/Rendering/**`.
- **Creates / modifies:** `spikes/s1-grid/` (a throwaway electron-vite app, **excluded from the workspace build**), `docs/spikes/S1.md`.
- **Steps:**
  1. Generate a 100k-commit synthetic repo (script: many branches + merges; or use a clone of `git/git`).
  2. Stream `git log -z` with a minimal parser. Render with TanStack Virtual rows plus a canvas lane layer, using a naive lane algorithm (good enough to measure).
  3. Measure:
     - time to first 50 rows
     - fps during fling scroll (Chrome performance trace)
     - memory at 100k rows
  4. Diff a 1 MB file in Monaco DiffEditor. Try CodeMirror 6 merge as an alternative. Compare bundle size and time to render.
  5. Write S1.md: numbers per OS, the decision (canvas only vs canvas + DOM labels; Monaco vs CodeMirror), and the risks.
- **Acceptance:**
  - [ ] The report has numbers vs the budgets (first rows < 300 ms, 60 fps, 1 MB diff < 200 ms).
  - [ ] It gives a clear recommendation.
  - [ ] ADR 0011 is updated to `Accepted` or amended.

### P0-13 · Spike S4: askpass bridge on macOS + Windows
- **Lane:** QA · **Size:** M · **Agent fit:** local-mac and local-win
- **Depends on:** P0-03 · **Unblocks:** P4-01 · **Parallel-safe with:** everything
- **Read first:** architect §7.6; `$ORIG/src/native/GitExtSshAskPass/`; `$ORIG/src/app/GitUI/HelperDialogs/FormRemoteProcess.cs`.
- **Creates / modifies:** `spikes/s4-askpass/`, `docs/spikes/S4.md`.
- **Steps:**
  1. A tiny Node askpass script (`#!/usr/bin/env node` + a `.cmd` wrapper on Windows) that connects to a local socket (Unix domain socket / Windows named pipe) using a per-process token, then prints the answer.
  2. Spawn `git push` to (a) an HTTPS remote needing basic auth (a local `git http-backend` behind a small Node server) and (b) an SSH remote with a passphrase-protected key. Use `GIT_ASKPASS`, `SSH_ASKPASS`, `SSH_ASKPASS_REQUIRE=force`, `GIT_TERMINAL_PROMPT=0`, and `DISPLAY=:0` where OpenSSH < 8.4 needs it.
  3. Check the interplay with credential helpers: `osxkeychain`, and Git Credential Manager on Windows.
  4. Record which prompts arrive, how to distinguish username, password, passphrase, and host-key prompts, and the failure modes.
- **Acceptance:**
  - [ ] Both remotes push successfully with prompts answered via the socket on both OSes.
  - [ ] The report lists the prompt patterns and the recommended env set.

### P0-14 · Spike S2: isomorphic-git on Hermes (non-blocking)
- **Lane:** QA · **Size:** M · **Agent fit:** local-any (device/emulator)
- **Depends on:** P0-03 · **Unblocks:** P8-00, P8-03 · **Parallel-safe with:** everything
- **Read first:** architect §4.5, §14.3 S2.
- **Creates / modifies:** `spikes/s2-isogit/` (a minimal RN app), `docs/spikes/S2.md`.
- **Steps:**
  1. On a mid-range Android emulator (and an iOS simulator), use isomorphic-git with an RN FS adapter to: clone a public HTTPS repo (~5k commits), then log, status, commit, and push (to a test repo with a token).
  2. Test `stash`, `merge` (with a conflict), and `blame` availability and speed.
  3. Record timings, memory, and the missing APIs. Draft the capability table.
- **Acceptance:**
  - [ ] S2.md has timings, the capability table, and a libgit2-vs-isogit recommendation.

### P0-15 · Spike S3: agent protocol streaming (non-blocking, before Phase 7)
- **Lane:** QA · **Size:** M · **Agent fit:** any
- **Depends on:** P0-03 · **Unblocks:** P1-40 design notes, P7-02 · **Parallel-safe with:** everything
- **Read first:** architect §6.2, §7.2; ADR 0003, 0007.
- **Creates / modifies:** `spikes/s3-protocol/`, `docs/spikes/S3.md`.
- **Steps:**
  1. Prototype JSON-RPC 2.0 over WebSocket with binary frames for streamed revision batches (MessagePack vs JSON).
  2. Measure throughput for 100k compact revision records.
  3. Prototype an askpass prompt round trip, from server to client and back.
- **Acceptance:**
  - [ ] The report recommends a frame format and batch size.
  - [ ] It confirms the same framing can run over Electron IPC (`MessagePort`).

### P0-16 · Icon and asset import tool
- **Lane:** DATA · **Size:** S · **Agent fit:** any
- **Depends on:** P0-01, P0-06 · **Unblocks:** P2-06 · **Parallel-safe with:** P0-11
- **Read first:** `$ORIG/src/app/GitUI/Resources/Icons/` (~500 files), `$ORIG/setup/assets/Logo/`; NOTICE rule (D1).
- **Creates / modifies:** `tools/import-icons/` (copies PNG/SVG, generates `packages/ui-dom/src/assets/icons/index.ts`, a typed name → URL map, and `ICONS.md` listing the source for each), `packages/ui-dom/src/assets/icons/**`.
- **Steps:**
  1. Copy the icons, keeping names; normalize them to kebab-case ids.
  2. Generate the typed map `IconName` (an `as const` union).
  3. Skip the Windows-only shell-extension assets.
- **Acceptance:**
  - [ ] `IconName` has an entry for every copied icon.
  - [ ] The tool is idempotent.
  - [ ] ICONS.md credits the source.
