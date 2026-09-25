# Phase M6: Packaging, signing, CI, accessibility, docs and beta

**Goal:** ship a signed, notarized, universal DMG that updates itself, with macOS CI, an accessibility
pass, visual regression, documentation, and a sign-off proving Windows/Linux did not regress.

**Gate:**
- `codesign --verify --deep --strict`, `spctl -a -vv`, and `xcrun stapler validate` pass on the DMG and app.
- macOS CI job green (`pnpm check`, all e2e including `native-menu`).
- VoiceOver/keyboard checklist passed on macOS 12–15, Intel and Apple Silicon.
- Windows/Linux e2e and screenshots unchanged.
- Plan definition of done (README §10) ticked.

**Waves:** **A:** M6-04 (can start after M1-07, earlier with a minimal job), M6-01 · **B:** M6-02, M6-03, M6-06 · **C:** M6-05, M6-07 · **D:** M6-08.

---

### M6-01 · electron-builder mac configuration (universal, hardened runtime, DMG)
- **Lane:** DESK · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M5-01 · **Unblocks:** M6-02, M6-03 · **Parallel-safe with:** M6-04
- **Read first:** `apps/desktop/electron-builder.yml`, `package.json` scripts, electron-builder mac docs (universal, entitlements, dmg).
- **Creates / modifies:**
  - `mac: target: [dmg, zip]` with `arch: universal` (zip is required by the updater), `hardenedRuntime: true`, `gatekeeperAssess: false`, `entitlements`/`entitlementsInherit` → `build/entitlements.mac.plist` (JIT, unsigned executable memory, and library validation only as Electron requires; each documented), `category`, `minimumSystemVersion` (Q1).
  - `dmg`: window size, icon positions, background image (human asset), Applications symlink, volume icon.
  - Scripts: `dist:mac` (universal), `dist:mac:dir` (unpacked for dev packaging), `dist:mac:arm64|x64` for CI matrix if universal is too heavy.
  - Ensure `git` is discovered from the user's environment (Xcode CLT, Homebrew) with a clear first-run error if missing (Q: bundling git is out of scope).
- **Acceptance:**
  - [ ] Universal DMG builds on an Apple Silicon runner; launches on Intel and arm64 (manual).
  - [ ] Entitlements minimal and each has a comment.
  - [ ] Unsigned build still works locally (`identity: null`) for contributors.
- **Verify:** `pnpm --filter @gitext/desktop dist:mac:dir` then `lipo -archs`, `codesign -d --entitlements :- GitExt.app`.
- **Out of scope:** signing credentials (M6-02).

### M6-02 · Signing and notarization pipeline
- **Lane:** INFRA + human · **Size:** M · **Agent fit:** human (credentials) + local-mac
- **Depends on:** M6-01, decision Q3 · **Unblocks:** M6-03, M6-08 · **Parallel-safe with:** M6-06
- **Read first:** Apple Developer ID docs, electron-builder `notarize`, GitHub Actions secrets docs; `../01-master-parity/phase-6-parity-release.md` signing cards.
- **Creates / modifies:** `.github/workflows/release-mac.yml` (macOS runner; import certificate into a temporary keychain from base64 secret; env `CSC_LINK`, `CSC_KEY_PASSWORD`, `APPLE_API_KEY`/`APPLE_API_KEY_ID`/`APPLE_API_ISSUER` or `APPLE_ID` + app-specific password + `APPLE_TEAM_ID`; build, sign, notarize, staple, upload artifacts and the update feed), `docs/release/mac-signing.md` (setup, rotating certificates, troubleshooting).
- **Steps:**
  1. Owner provides a Developer ID Application certificate and notarization credentials (human card).
  2. Dry-run with a test certificate/ad-hoc signature on a fork to validate the workflow.
  3. Verification job: `codesign --verify --deep --strict --verbose=2`, `spctl -a -t exec -vv`, `xcrun stapler validate`.
- **Acceptance:**
  - [ ] Notarized, stapled DMG opens on a clean Mac with Gatekeeper on and no warnings beyond the standard first-open prompt.
  - [ ] No secret printed in CI logs (masked; reviewed).
- **Verify:** the verification job + a manual clean-machine test.
- **Out of scope:** Windows signing.
- **Notes:** blocked until credentials exist; M6-01 and everything else proceed unsigned.

### M6-03 · Auto-update (electron-updater)
- **Lane:** DESK + UI · **Size:** M · **Agent fit:** local-mac
- **Depends on:** M6-01, M6-02 · **Unblocks:** M6-08 · **Parallel-safe with:** M6-06
- **Read first:** `../01-master-parity/phase-6-parity-release.md` (P6-22 updates), `renderer/dialogs/misc-dialogs.tsx` (`CheckForUpdatesDialog`), settings `advanced.checkForUpdates`, `advanced.checkForRc`.
- **Creates / modifies:** `main/updater.ts` (`electron-updater` with the GitHub provider, channels `latest` and `rc` from the RC setting, weekly check when the setting is on, manual check from GitExt ▸ Check for Updates…), UI: update sheet (version, release notes, Later/Install & Restart), progress in the sheet, error states; signature verification is done by macOS (signed zip) plus updater checks; disabled in dev/unsigned builds.
- **Acceptance:**
  - [ ] From build N to N+1 on a real Mac: notification → download → restart → new version; a corrupted download is rejected.
  - [ ] Never checks in dev builds; respects the settings.
- **Verify:** integration test against a local update server (static files) with a test-signed build; manual.
- **Out of scope:** delta updates.

### M6-04 · macOS CI
- **Lane:** INFRA + QA · **Size:** M · **Agent fit:** any
- **Depends on:** M1-07 (native-menu e2e) · **Unblocks:** M6-08 · **Parallel-safe with:** M6-01
- **Read first:** `.github/workflows/*`, `apps/desktop/package.json` (`test:e2e`), `../01-master-parity/phase-0-foundations.md` CI cards.
- **Creates / modifies:** workflow job on `macos-14` (arm64) and `macos-13` (Intel) running `pnpm i`, `pnpm check`, desktop build, and the e2e suites (no `xvfb`; GUI session available on hosted macOS runners), uploading `apps/desktop/test-results/*.png` on failure; caches for pnpm and Electron; keep Linux job with `xvfb-run` and add Windows when P0 CI cards land; `pnpm --filter @gitext/desktop test:e2e` script made cross-platform (drop the hard `xvfb-run` on non-Linux).
- **Acceptance:**
  - [ ] All jobs green on the default branch; failures attach screenshots.
  - [ ] Job time under 15 minutes (parallelize e2e files if needed).
- **Verify:** a PR run.
- **Out of scope:** release workflow (M6-02).

### M6-05 · Accessibility pass (VoiceOver, keyboard, contrast)
- **Lane:** QA · **Size:** M · **Agent fit:** local-mac (human tester)
- **Depends on:** M3-02, M4-01, M4-03, M5-06 · **Unblocks:** M6-08 · **Parallel-safe with:** M6-07
- **Read first:** `design-language.md` §11; the checklist; Apple VoiceOver user guide; `packages/ui-dom` roles.
- **Creates / modifies:** `docs/review/macos-accessibility-script.md` (step-by-step VoiceOver and Full Keyboard Access scripts for: open repo, browse history, commit, resolve a conflict, settings), fixes found (ARIA roles/labels, focus order, live regions for progress), contrast script results.
- **Steps:**
  1. Run the script with VoiceOver on: every control reachable, named, and operable; sheets announced; progress announced politely.
  2. Full Keyboard Access on: every toolbar/sidebar/grid/dialog control reachable without a pointer.
  3. Increase contrast, reduce motion, reduce transparency: verify appearance and behavior.
- **Acceptance:**
  - [ ] Script completed with zero blockers; issues either fixed or filed with owners.
  - [ ] Contrast ≥ 4.5:1 for text in both appearances and with Increase Contrast.
- **Verify:** signed-off script.
- **Out of scope:** localization of accessibility strings (master plan P6-09).

### M6-06 · Visual regression harness
- **Lane:** QA · **Size:** M · **Agent fit:** any
- **Depends on:** M3-03 · **Unblocks:** M6-08 · **Parallel-safe with:** M6-02
- **Read first:** `apps/desktop/e2e/support/harness.ts`, Playwright `toHaveScreenshot`.
- **Creates / modifies:** `apps/desktop/e2e/visual/*.test.ts` (macOS only; fixed viewport 1280×800, fixed fixture repo and dates via `GIT_COMMITTER_DATE`, animations disabled through reduced motion, fonts pinned by system), baselines stored per macOS major version in `e2e/visual/__screenshots__/` (or as CI artifacts if size is a concern), `pnpm --filter @gitext/desktop test:visual` and `--update-snapshots` instructions in the desktop README; screens: dashboard, browse (light/dark), diff, commit dialog, settings, rebase editor, a sheet, kitchen-sink page.
- **Acceptance:**
  - [ ] Baselines stable across three consecutive runs on CI (threshold documented).
  - [ ] Failing diff artifacts uploaded.
- **Verify:** CI run; local run.
- **Out of scope:** Windows/Linux visual tests (could reuse the harness later).

### M6-07 · Documentation and checklist updates
- **Lane:** DOCS · **Size:** S · **Agent fit:** any
- **Depends on:** M1-07, M4-03, M5-* · **Unblocks:** M6-08 · **Parallel-safe with:** M6-05
- **Read first:** `../../review/desktop-feature-checklist.md`, `../../architect.md`, `apps/desktop/README.md`.
- **Creates / modifies:**
  - Checklist: new section **macOS** (native menu items and states, accelerators, title bar/traffic lights, full screen, sidebar vibrancy, sheets, native context menus, drag and drop, Dock, Open Recent/open-file, Finder/Terminal, Keychain, notifications, updates, signing) and macOS notes on existing sections; add "Interface style" setting rows.
  - `apps/desktop/README.md`: macOS build/sign/run, the interface-style setting, testing on macOS.
  - `docs/architect.md`: Platform skins section.
  - `docs/release/macos-shortcuts.md`: user-facing shortcut list and the two changed defaults; release notes template.
  - `01-master-parity/PROGRESS.md` and gap analysis: pointer to this plan.
- **Acceptance:**
  - [ ] Every card's acceptance is represented as a checklist row; docs link-check passes.
- **Verify:** link check script (the one used when restructuring the plans) and review.

### M6-08 · Beta, cross-platform regression and sign-off
- **Lane:** QA + human · **Size:** M · **Agent fit:** human
- **Depends on:** M6-02, M6-03, M6-04, M6-05, M6-06, M6-07 · **Unblocks:** release · **Parallel-safe with:** —
- **Read first:** README §10; the checklist.
- **Creates / modifies:** `docs/review/YYYY-MM-DD-macos-review.md` (a filled copy of the checklist), `docs/plan/02-mac-native/handoffs/PHASE-M-SUMMARY.md`.
- **Steps:**
  1. Test matrix: macOS 12, 13, 14, 15 × Intel/Apple Silicon (as available), light/dark, single and dual display, full screen, Mission Control, Stage Manager.
  2. Real-repo pass (checklist §26) including SSH and HTTPS credentials with Keychain, a 100k-commit repo for performance (startup, scroll, sidebar filter, vibrancy cost).
  3. Windows and Linux full e2e and manual smoke to confirm the classic UI is unchanged.
  4. Update path from the previous release; fresh install; uninstall leaves no orphans beyond documented prefs.
  5. Triage findings: fix, or file with owner and target.
- **Acceptance:**
  - [ ] README §10 ticked; sign-off table filled; release candidate tagged.
- **Verify:** the filled review.
- **Out of scope:** post-release monitoring.
