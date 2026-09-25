# Phase 9: Web browser mode (no agent)

**Goal:** the web app can work **without an agent**:

- repositories live in the browser (OPFS)
- the isogit engine runs in a Web Worker
- HTTPS remotes go through a CORS proxy (self-hosted `gitext serve --cors-proxy`, or the forge's CORS support)
- SSH is not possible

Capabilities follow architect §4.5.

**Gate:**
- Browser-mode E2E passes: clone (through the proxy) → browse → commit → push over HTTPS with a token, in Chromium + WebKit.
- Storage persists across reloads.

**Waves:** A: P9-01, P9-02 · B: P9-03, P9-04 · C: P9-05, P9-06

---

### P9-01 · isogit in a Web Worker + OPFS FileSystem adapter
- **Lane:** WEB · **Size:** L · **Agent fit:** any
- **Depends on:** P8-03
- **Creates / modifies:** `apps/web/src/browser-mode/{worker.ts (runs core services with IsoGitRepository),opfs-file-system.ts,idb-file-system.ts (fallback via lightning-fs),worker-transport.ts (InProcess-like over postMessage)}` + the FileSystem contract suite run in the browser.
- **Acceptance:**
  - [ ] The contract suite passes in Chromium and WebKit.
  - [ ] A 5k-commit clone completes and survives a reload.

### P9-02 · CORS proxy mode in the agent
- **Lane:** AGENT · **Size:** S · **Agent fit:** any
- **Depends on:** P7-01
- **Creates / modifies:** `apps/server/src/cors-proxy/{proxy.ts,allow-list.ts}` (only git smart-HTTP paths `info/refs`, `git-upload-pack`, `git-receive-pack`; a host allow-list; no credential logging) + tests.
- **Acceptance:**
  - [ ] Non-git paths are rejected.
  - [ ] The allow-list is enforced.
  - [ ] The auth header is passed through but never logged.

### P9-03 · Browser-mode repo management + capability UI
- **Lane:** WEB + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P9-01, P9-02
- **Creates / modifies:** a mode switcher on the connect screen (Agent / In-browser), a browser repo list (clone, delete, storage usage, export as a zip bundle), and "Needs GitExt Agent" hints from the capability data (convention §8 helpers).
- **Acceptance:**
  - [ ] Unsupported features are hidden or disabled with an explanation. None crash.

### P9-04 · Web SecureStore + credential prompts
- **Lane:** WEB · **Size:** S · **Agent fit:** any
- **Depends on:** P9-01
- **Creates / modifies:** `apps/web/src/adapters/web-crypto-secure-store.ts` (a non-extractable AES-GCM key in IndexedDB, secrets encrypted at rest), the credential prompt wiring for `onAuth`, and the contract suite.
- **Acceptance:**
  - [ ] Tokens survive a reload.
  - [ ] Clearing site data removes them.
  - [ ] The contract suite passes.

### P9-05 · Browser-mode E2E
- **Lane:** QA · **Size:** M · **Agent fit:** any
- **Depends on:** P9-03, P9-04
- **Creates / modifies:** `apps/web/e2e/browser-mode.spec.ts` (with the proxy + a test HTTP git server).
- **Acceptance:**
  - [ ] The gate scenario is green.

### P9-06 · Forge browse mode (decision only)
- **Lane:** DOCS · **Size:** S · **Agent fit:** human + any
- **Steps:**
  1. Write an ADR on whether to offer read-only repository browsing over forge REST APIs (no clone).
  2. If accepted, add cards for it.
