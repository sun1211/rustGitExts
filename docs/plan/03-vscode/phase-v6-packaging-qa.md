# Phase V6: Packaging, QA and release

**Goal:** a VSIX that installs in a clean VS Code with no Node on PATH. It has CI on three OSes,
webview E2E smoke tests, measured performance, an accessibility and remote-development pass, a parity
checklist, docs, and a Marketplace / Open VSX pre-release.

**Gate:** the plan-wide Definition of Done (README §10).

**Waves:** **A (early, after V0):** V6-02 · **B:** V6-01, V6-03, V6-04 · **C:** V6-05, V6-06, V6-07 · **D:** V6-08.

---

### V6-01 · VSIX packaging
- **Lane:** INFRA · **Size:** M · **Agent fit:** local-any
- **Depends on:** V0-04 · **Unblocks:** V6-06, V6-08 · **Parallel-safe with:** V6-03, V6-04
- **Read first:** `@vscode/vsce` docs; `apps/vscode/.vscodeignore`; repo `LICENSE`/`NOTICE` rules (architect §2.2 GPL-3.0).
- **Creates / modifies:** `apps/vscode/package.json` (`vscode:prepublish`, `package` scripts, `icon`, `galleryBanner`, `repository`, `license`, `categories: ["SCM Providers"]`, `keywords`); `apps/vscode/media/icon.png`; `apps/vscode/NOTICE`; `apps/vscode/scripts/check-vsix.mjs`; tests.
- **Steps:**
  1. `vsce package --no-dependencies` (everything bundled) → `gitext-<version>.vsix`.
  2. `check-vsix.mjs`: lists the VSIX contents, fails on `src/`, `test/`, source maps (release), `node_modules`, files > 5 MB, or total > 10 MB; verifies `askpass-main.cjs` and the webview assets are present.
  3. Install test: `code --install-extension` into a temporary `--extensions-dir`/`--user-data-dir`, run the integration smoke against it with `PATH` lacking `node`.
- **Acceptance:**
  - [ ] VSIX builds in CI; `check-vsix` green; clean-install smoke passes on the three OSes.
- **Verify:** `pnpm --filter @gitext/vscode package && node apps/vscode/scripts/check-vsix.mjs`.

### V6-02 · CI workflow for the extension
- **Lane:** INFRA · **Size:** M · **Agent fit:** any
- **Depends on:** V0-03, V0-06 · **Unblocks:** all later gates · **Parallel-safe with:** everything
- **Read first:** `.github/workflows/ci.yml` (do **not** edit it); `@vscode/test-cli` CI docs.
- **Creates / modifies:** `.github/workflows/vscode.yml` (new file, triggered on paths `apps/vscode/**`, `packages/**`, `pnpm-lock.yaml`). **Hot files touched:** none (new file; I1/I3 allow it).
- **Steps:**
  1. Matrix ubuntu/macos/windows × VS Code `stable` and the minimum version of Q1. Jobs: install, `turbo run build --filter=@gitext/vscode...`, typecheck, lint, unit, webview, integration (xvfb on Linux), package + `check-vsix`.
  2. Isolation job: `check-isolation.mjs` on PRs from `task/V*` branches.
  3. A **desktop regression job** that runs the existing desktop unit tests (unchanged command) when `packages/**` changes, so I4 additive core cards are covered.
  4. Upload the VSIX as an artifact.
- **Acceptance:**
  - [ ] Workflow green on a PR that only touches `apps/vscode`; red when the isolation guard is violated (demo PR, then closed).
  - [ ] `ci.yml` unchanged (`git diff` empty).
- **Verify:** GitHub Actions run links in the PR.

### V6-03 · Webview E2E smoke suite
- **Lane:** QA · **Size:** L · **Agent fit:** local-any
- **Depends on:** V3-02, V4-01, V6-01 · **Unblocks:** V6-07 · **Parallel-safe with:** V6-04
- **Read first:** `wdio-vscode-service` docs (webview frames, workbench page objects); `apps/desktop/e2e/` (scenarios to mirror); Q6.
- **Creates / modifies:** `apps/vscode/test/e2e/{wdio.conf.ts,specs/*.e2e.ts}`; script `test:e2e`; tests.
- **Steps:**
  1. Specs (each against a fresh fixture repo): browse + select commit + open diff; commit dialog with line staging and amend; pull with credential prompt; interactive rebase drop; resolve a merge conflict with theirs; settings page edit + persist; reload restores Browse.
  2. Screenshots on failure; traces uploaded in CI (Linux job only to keep CI time bounded; mac/win nightly).
- **Acceptance:**
  - [ ] 7 specs green on Linux CI; nightly job green on macOS and Windows.
- **Verify:** `pnpm --filter @gitext/vscode test:e2e`.

### V6-04 · Performance budgets
- **Lane:** QA · **Size:** M · **Agent fit:** local-any
- **Depends on:** V3-03, V3-08 · **Unblocks:** V6-08 · **Parallel-safe with:** V6-03
- **Read first:** R4; `docs/testing/` (desktop perf notes, if any); V3-03 measurements.
- **Creates / modifies:** `apps/vscode/test/perf/{generate-large-repo,perf.spec}.ts`; `docs/plan/03-vscode/perf-results.md`.
- **Steps:**
  1. Fixtures: 100k commits / 2k branches / 50k files working tree; Linux kernel-sized history optional (manual).
  2. Measure: activation (< 150 ms before discovery), discovery of 10 repos (< 1 s), SCM status refresh on 50k files (< 1.5 s), Browse first rows (< 2 s), scroll frame time p95 (< 16 ms), blame 5k lines (< 1 s), extension-host memory (< 300 MB) and webview memory (< 150 MB).
  3. Budgets enforced as soft CI warnings (nightly), hard numbers recorded per release.
- **Acceptance:**
  - [ ] `perf-results.md` table with numbers on the reference machine; any miss has a follow-up card.
- **Verify:** `pnpm --filter @gitext/vscode test:perf`.

### V6-05 · Accessibility and keyboard
- **Lane:** QA + UI · **Size:** M · **Agent fit:** local-any
- **Depends on:** V3-*, V4-* · **Unblocks:** V6-08 · **Parallel-safe with:** V6-06, V6-07
- **Read first:** VS Code accessibility guidelines for extensions (ARIA in webviews, `accessibilityInformation` on tree items/status bar); desktop a11y notes (`docs/plan/02-mac-native/phase-m6-packaging-qa.md` a11y card).
- **Creates / modifies:** fixes across `apps/vscode/src/**`; `apps/vscode/test/webview/a11y.test.tsx` (axe-core on each screen); checklist section.
- **Steps:**
  1. axe-core run on every webview route (no serious/critical violations).
  2. Grid: `role="grid"`, row/cell semantics, focus management, screen-reader announcement of commit summary.
  3. Tree items, status bar items: `accessibilityInformation` labels.
  4. High Contrast Dark/Light themes: visible focus, graph legible.
  5. Full keyboard pass: every dialog operable without a mouse.
- **Acceptance:**
  - [ ] axe test green; manual NVDA (Windows) or VoiceOver (macOS) pass recorded in the checklist.
- **Verify:** `pnpm --filter @gitext/vscode test:webview -- a11y`.

### V6-06 · Remote development pass
- **Lane:** QA · **Size:** M · **Agent fit:** local-any
- **Depends on:** V6-01 · **Unblocks:** V6-08 · **Parallel-safe with:** V6-05, V6-07
- **Read first:** VS Code Remote Development docs (extension kinds, `asWebviewUri` remote); G6; R7.
- **Creates / modifies:** `apps/vscode/test/remote/devcontainer/{devcontainer.json,Dockerfile}`; CI job (in `vscode.yml`) that runs the integration smoke inside a Dev Container via `@vscode/test-electron` + `--remote`; checklist section.
- **Steps:**
  1. Manual pass in Remote-SSH (Linux host), WSL (Windows), Dev Container: open repo, browse, commit, push with credentials, interactive rebase.
  2. Verify askpass works remotely (helper runs on the remote with the remote's server Node via `process.execPath`).
  3. Paths with spaces and non-ASCII, CRLF repos on Windows/WSL.
- **Acceptance:**
  - [ ] Manual results recorded per environment; Dev Container CI smoke green.
- **Verify:** CI job link; checklist ticks.

### V6-07 · Parity checklist and drift sweep
- **Lane:** QA + DOCS · **Size:** M · **Agent fit:** any
- **Depends on:** V4-*, V5-*, V6-03 · **Unblocks:** V6-08 · **Parallel-safe with:** V6-05, V6-06
- **Read first:** `docs/review/desktop-feature-checklist.md`; `feature-map.md`; every I5 port header.
- **Creates / modifies:** `docs/review/vscode-feature-checklist.md` (new); `feature-map.md` statuses; `apps/vscode/scripts/list-ports.mjs` (lists ported files with their source path + commit and whether the source changed since).
- **Steps:**
  1. Write the checklist by the same structure as the desktop one (sections A–H of the feature map, each with `UNIT` / `INT` / `E2E` markers).
  2. Run it on Windows, macOS, Linux and one Remote session; tick with evidence.
  3. Drift sweep: `list-ports.mjs` reports ported files whose desktop source changed after the recorded commit; each gets a follow-up card or a "no behavioural change" note.
- **Acceptance:**
  - [ ] Checklist complete; every feature-map row ✅ or justified n/a / `GAP→master`.
  - [ ] Drift report attached to the PR with zero unexplained entries.
- **Verify:** `node apps/vscode/scripts/list-ports.mjs`.

### V6-08 · Docs and release
- **Lane:** DOCS + human · **Size:** M · **Agent fit:** human
- **Depends on:** V6-01, V6-04, V6-05, V6-06, V6-07 · **Unblocks:** — · **Parallel-safe with:** —
- **Read first:** Marketplace publishing docs (`vsce publish`, pre-release); Open VSX publishing; Q2, Q3.
- **Creates / modifies:** `apps/vscode/{README.md,CHANGELOG.md}` (Marketplace page: features, screenshots, requirements, settings, keybindings, known limitations, privacy note); `docs/architect.md` §1 platform table (append one row: VS Code extension); `docs/plan/README.md` state column; release workflow `.github/workflows/vscode-release.yml` (new file; manual dispatch; secrets `VSCE_PAT`, `OVSX_PAT`).
- **Steps:**
  1. Owner creates the publisher (Marketplace) and namespace (Open VSX) and stores tokens as secrets.
  2. Pre-release `0.1.0` via the release workflow; smoke-install from the Marketplace.
  3. Update docs; tag `vscode-v0.1.0`.
- **Acceptance:**
  - [ ] Pre-release visible on Marketplace and Open VSX; installing it from the store passes the clean-install smoke.
  - [ ] Docs updated; plan README row shows the state.
- **Verify:** Marketplace URL + Open VSX URL in the PR.
- **Notes:** stable `1.0.0` only after one pre-release cycle with no data-loss bug reports.
