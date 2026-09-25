# Phase 8: Mobile (iOS, Android)

**Goal:** a React Native app with native views that:

- manages **local repositories** (the isogit engine, HTTPS remotes with tokens)
- opens **paired agent repositories** (full capability)

It covers the v1 mobile scope: browse, diff, stage, commit, branch, checkout, stash, fetch/pull/push, and clone. Other features are shown as unavailable, driven by capability data.

**Gate:**
- Maestro smoke flows pass on the iOS simulator + Android emulator for both repo kinds.
- The `git-repository.contract` suite passes for `IsoGitRepository` (per capabilities) on Node **and** on device (a Hermes test app).
- TestFlight and Play internal builds are uploaded.

**Before starting:**
- P8-00 decides the toolchain.
- Write `docs/mobile/convention.md` (convention §19).
- Mobile UI follows convention §8 (render helpers) exactly like the DOM.

**Waves:**
- **A:** P8-00 → P8-01, P8-03
- **B:** P8-02, P8-04
- **C:** P8-05 … P8-10 (parallel screens)
- **D:** P8-11, P8-12

---

### P8-00 · ADR 0014: mobile toolchain + local engine decision
- **Lane:** DOCS · **Size:** S · **Agent fit:** human + any
- **Depends on:** P0-14 (S2)
- **Steps:**
  1. Compare bare RN CLI vs Expo prebuild against the team precedents (markdown_viewer: no Expo; voxclone: Expo modules). Criteria: pnpm hoisted with Metro, native modules needed (MMKV, Keychain, FS, Skia, QR camera), CI builds.
  2. Confirm isomorphic-git vs a native libgit2 module from S2. The default is isogit for v1.
  3. Write ADR 0014 as `Accepted` and `docs/mobile/convention.md`.
- **Acceptance:**
  - [ ] The ADR is merged, and the mobile convention is written.

### P8-01 · Mobile app scaffold
- **Lane:** MOB · **Size:** M · **Agent fit:** local-mac
- **Depends on:** P8-00
- **Creates / modifies:** `apps/mobile/` (RN New Architecture, Hermes, TypeScript), Metro config for pnpm hoisted + workspace packages, `src/{entry.tsx,bootstrap/,navigation/,screens/,components/,adapters/,hooks/}`, iOS/Android projects, app ids `org.gitext.mobile(.staging)`.
- **Acceptance:**
  - [ ] It builds and runs on the iOS sim + Android emulator.
  - [ ] Importing `@gitext/core/domain` works (a Hermes compile check).

### P8-02 · Mobile adapters + on-device contract suites
- **Lane:** MOB · **Size:** M · **Agent fit:** local-mac
- **Depends on:** P8-01, P1-05
- **Creates / modifies:** `apps/mobile/src/adapters/{rn-file-system.ts,mmkv-kv-store.ts,keychain-secure-store.ts,fetch-http-client.ts,iconv-text-codec.ts,rn-notifier.ts,app-state-file-watcher.ts (polling + foreground refresh)}`, and a dev screen that runs the core contract suites on device.
- **Acceptance:**
  - [ ] All adapter contract suites pass on both platforms.

### P8-03 · `IsoGitRepository` engine (core `engines/isogit`)
- **Lane:** CORE-G · **Size:** L · **Agent fit:** any (+ device validation local)
- **Depends on:** P1-25, P1-26, P0-14
- **Read first:** architect §4.5 (the capability table); S2 report; isomorphic-git docs.
- **Creates / modifies:** `packages/core/src/engines/isogit/{iso-git-repository.ts,capabilities.ts,fs-bridge.ts,http-bridge.ts,log.ts,status.ts,diff.ts,index.ts}`, `packages/core/DEPENDENCIES.md` (isomorphic-git), `packages/core/test/integration/isogit-engine.integration.test.ts` + tests.
- **Steps:**
  1. Implement `GitRepository` over isomorphic-git with the core `FileSystem` + `HttpClient` bridges and `onAuth` → `CredentialService`.
  2. `readRevisions` produces the same `GitRevision` batches (map the isogit commit objects). Status via `statusMatrix` mapped to `GitItemStatus`. Diff via a tree walk + a JS diff (jsdiff, approved), producing the same `DiffLine` model.
  3. Capabilities per S2. Everything else throws `UnsupportedByEngineError`.
  4. Run the contract suite against the isogit engine in Node (the capability-aware skips must be explicit).
- **Acceptance:**
  - [ ] The contract suite passes for every feature marked `full`/`partial`.
  - [ ] The capability table is documented in the architect §4.5 update.

### P8-04 · Agent client + pairing on mobile
- **Lane:** MOB · **Size:** M · **Agent fit:** local-mac
- **Depends on:** P7-02, P8-02
- **Creates / modifies:** `apps/mobile/src/agent/{pairing-screen.tsx,qr-scanner.tsx,agent-registry.ts}`; the `@gitext/protocol` WebSocket transport on RN with certificate pinning (via a native TLS pinning module, approved in ADR).
- **Acceptance:**
  - [ ] Scan the desktop QR → repos listed → open one → history streams.

### P8-05 · Navigation + repositories screen
- **Lane:** MOB · **Size:** M · **Agent fit:** any
- **Depends on:** P8-01, P1-41
- **Creates / modifies:** `apps/mobile/src/screens/repositories/*` (local + paired sections, add local via clone, add paired via pairing, remove) + tests.
- **Acceptance:**
  - [ ] Both repo kinds open into the same history screen.

### P8-06 · History screen (FlashList + Skia graph)
- **Lane:** MOB · **Size:** L · **Agent fit:** local-any
- **Depends on:** P8-05, P1-27
- **Creates / modifies:** `apps/mobile/src/screens/history/{history-screen.tsx,revision-row.tsx,graph-cell.tsx (react-native-skia drawing features/graph segments),filters-sheet.tsx}` + tests.
- **Acceptance:**
  - [ ] 60 fps scroll on a mid-range Android with 10k commits.
  - [ ] The graph matches the desktop for the fixture repos (a visual comparison).

### P8-07 · Commit detail + diff screen
- **Lane:** MOB · **Size:** M · **Agent fit:** any
- **Depends on:** P8-06, P1-18
- **Creates / modifies:** `apps/mobile/src/screens/commit/{commit-detail-screen.tsx,file-list.tsx,diff-view.tsx (native Text with the DiffLine model, horizontal scroll, word highlight)}` + tests.

### P8-08 · Changes screen: stage/unstage (file, hunk) + commit
- **Lane:** MOB · **Size:** M · **Agent fit:** any
- **Depends on:** P8-07, P3-01, P3-02
- **Creates / modifies:** `apps/mobile/src/screens/changes/*` + tests. On the isogit engine, hunk staging uses the capability check (partial → file-level only if unsupported).
- **Acceptance:**
  - [ ] Commit on a local repo and on a paired repo.

### P8-09 · Branches, checkout, stash, fetch/pull/push, clone
- **Lane:** MOB · **Size:** L · **Agent fit:** any (split a/b)
- **Depends on:** P8-05, P4-*, P3-*
- **Creates / modifies:** `apps/mobile/src/screens/{branches,stash,remotes,clone}/*` + tests; the credential prompt as a native sheet.
- **Acceptance:**
  - [ ] Clone a public repo over HTTPS; push to a test repo with a token (isogit).
  - [ ] The same flows work on a paired repo (agent).

### P8-10 · Settings subset, themes, i18n
- **Lane:** MOB · **Size:** S · **Agent fit:** any
- **Depends on:** P8-05
- **Creates / modifies:** a mobile settings screen (identity, theme, language, paired devices, isogit CORS/proxy N/A), theme objects from `@gitext/tokens`, i18n catalogs.

### P8-11 · Maestro E2E + store prep
- **Lane:** QA + MOB · **Size:** M · **Agent fit:** local-mac + human
- **Depends on:** P8-05, P8-06, P8-07, P8-08, P8-09
- **Creates / modifies:** `apps/mobile/e2e/*.yaml`, a CI mobile build job, store listings, a privacy manifest (no tracking), and the TestFlight/Play internal uploads (the owner's accounts).

### P8-12 · Phase-8 docs + migration map
- **Lane:** DOCS · **Size:** S · **Agent fit:** any
- **Depends on:** P8-11
- **Creates / modifies:** architect §13 (the mobile column), `docs/plan/01-master-parity/handoffs/PHASE-8-SUMMARY.md`.
