# Phase 7: GitExt Agent (`apps/server`) + web (agent mode)

**Goal:**

- A headless agent runs the same core services as desktop main and serves `@gitext/protocol` over WebSocket.
- A web app uses `@gitext/ui-dom` against it.
- The desktop app can embed the agent for device pairing.

**Gate:**
- Web E2E against a spawned agent passes the browse, commit (with line staging), and push (with a credential prompt) scenarios.
- A security review (P7-04) is done, with its findings fixed.
- Protocol N/N-1 compatibility tests pass.

**Before starting:** write `docs/server/convention.md` and `docs/web/convention.md` (convention §19, "Start a future app"), and review S3 (P0-15).

**Waves:**
- **A:** P7-01, P7-02, P7-05
- **B:** P7-03, P7-06
- **C:** P7-04, P7-07, P7-08
- **D:** P7-09, P7-10

---

### P7-01 · Agent scaffold + composition (reuse `@gitext/node`)
- **Lane:** AGENT · **Size:** M · **Agent fit:** any
- **Depends on:** P2-02, P2-03 (the reference composition)
- **Read first:** architect §6.2; `apps/desktop/src/main/bootstrap/create-services.ts`.
- **Creates / modifies:** `apps/server/{package.json,tsconfig.json,src/entry.ts,src/cli.ts,src/config.ts,src/bootstrap/create-services.ts,src/adapters/{json-kv-store.ts,keychain-secure-store.ts}}`, `docs/server/convention.md`.
- **Steps:**
  1. `gitext serve [--local|--lan|--server] [--port] [--root <dir>]... [--config file]`. The config has roots, allowed features (scripts/tools **off** by default), and auth.
  2. The composition matches desktop main, minus the OS integration. Capabilities report `external-tools: none` and `console: full` only if enabled.
- **Acceptance:**
  - [ ] `gitext serve --local --root ~/src` starts and logs a one-time URL with a token.

### P7-02 · WebSocket transport, auth, TLS, handshake
- **Lane:** AGENT + PROTO · **Size:** L · **Agent fit:** any
- **Depends on:** P1-40, P0-15
- **Read first:** S3 report; architect §10.1 (client ↔ agent).
- **Creates / modifies:** `packages/protocol/src/transports/websocket.ts` (a client usable in browser and RN), `apps/server/src/net/{ws-server.ts,auth.ts,tls.ts,rate-limit.ts,pairing.ts}` + tests.
- **Steps:**
  1. Frames per S3 (JSON control + binary batches). A handshake with `protocolVersion` + a token.
  2. `--local` binds 127.0.0.1 with a random port, uses a one-time token exchanged for a session cookie, and checks the `Origin` allow-list.
  3. `--lan` uses TLS with a self-signed certificate, pairing codes (the QR payload `{ host, port, certSha256, pairingToken }`), and per-device tokens stored hashed.
  4. `--server` sits behind a reverse proxy, with static tokens or OIDC (ADR pending; implement the token auth now).
  5. Rate limits per connection. Payload size caps.
- **Acceptance:**
  - [ ] Unauthenticated requests are rejected.
  - [ ] A pinned-cert mismatch is rejected.
  - [ ] The N-1 client works.

### P7-03 · Agent-side forwarding: prompts, watcher events, PTY, operations
- **Lane:** AGENT · **Size:** M · **Agent fit:** any
- **Depends on:** P7-02, P4-01, P6-18
- **Creates / modifies:** `apps/server/src/forwarding/{credential-forwarder.ts,pty-forwarder.ts,store-deltas.ts}` + tests.
- **Steps:**
  1. `CredentialPrompter` for the agent sends the prompt to the client that owns the operation, with a timeout that cancels it.
  2. Store deltas and watcher events go out per connection, scoped to the repos that client opened.
  3. PTY streaming, only if enabled.
- **Acceptance:**
  - [ ] An askpass round trip over WebSocket works in an integration test.

### P7-04 · Security hardening + review
- **Lane:** AGENT + QA · **Size:** M · **Agent fit:** any + human review
- **Depends on:** P7-02, P7-03
- **Steps:**
  1. Path sandbox: every repo path is resolved with realpath and must stay inside the roots (symlink escape tests).
  2. No raw argv or shell in the protocol. Verify that the protocol registry has no such method (an automated test that scans the method schemas).
  3. Scripts, external tools, PTY, and plugins are disabled unless configured. An audit log records which device ran which operation.
  4. Run `/security-review` (or an equivalent agent review) and fix the findings. Record them in `docs/server/SECURITY.md`.
- **Acceptance:**
  - [ ] The sandbox escape tests fail safely.
  - [ ] The review findings are resolved or accepted by the owner.

### P7-05 · Web app scaffold (Vite, PWA, routing, connect screen)
- **Lane:** WEB · **Size:** M · **Agent fit:** any
- **Depends on:** P2-04
- **Creates / modifies:** `apps/web/{package.json,vite.config.ts,index.html,src/entry.tsx,src/shell/{connect-screen.tsx,agent-connection.ts,routes.tsx},public/manifest.webmanifest,src/sw.ts}`, `docs/web/convention.md`.
- **Steps:**
  1. The connect screen accepts an agent URL + token (or auto-detects `localhost` agents via a well-known port range handshake) and remembers agents (the token goes in the Web Crypto-backed SecureStore; see P9-04 for the full version, a simple version here).
  2. Routes `/repo/:repoId/...` map onto the ui-dom screens. Deep links come from `intentToDeepLink`.
- **Acceptance:**
  - [ ] Connect to a local agent and see the dashboard.

### P7-06 · Web shell integrates `@gitext/ui-dom` with capability-driven features
- **Lane:** WEB + UI · **Size:** M · **Agent fit:** any
- **Depends on:** P7-05, P7-02
- **Steps:**
  1. Provide platform services for the ui-dom seams:
     - folder picker: server-side browse of the allowed roots
     - clipboard: the Clipboard API
     - open external: `window.open`
     - windows: tabs/routes instead of BrowserWindows
  2. Hide the desktop-only features via capabilities (external tools, OS integration, installer settings).
  3. Keyboard: avoid browser-reserved shortcuts (document the changes in the web keymap overrides).
- **Acceptance:**
  - [ ] Every ui-dom screen works in Chrome, Firefox, and Safari (a smoke test per screen).

### P7-07 · Desktop embedded agent + device pairing UI
- **Lane:** DESK + UI · **Size:** M · **Agent fit:** local-any
- **Depends on:** P7-02
- **Creates / modifies:** `apps/desktop/src/main/agent/embedded-agent.ts` (starts `--lan` mode in-process with the desktop's services), `packages/ui-dom/src/settings/pages/devices.tsx` (enable, show the QR code, list and revoke devices).
- **Acceptance:**
  - [ ] Pairing from the web app (on another machine) via the pairing code works, and revoking cuts the connection.

### P7-08 · Web E2E against agent
- **Lane:** QA · **Size:** M · **Agent fit:** any
- **Depends on:** P7-06
- **Creates / modifies:** `apps/web/e2e/{browse.spec.ts,commit.spec.ts,push-credentials.spec.ts}`, and a CI job that spawns the agent with fixture repos.
- **Acceptance:**
  - [ ] The gate scenarios are green in Chromium + WebKit.

### P7-09 · Agent packaging
- **Lane:** AGENT + INFRA · **Size:** S · **Agent fit:** any
- **Depends on:** P7-01, P7-02
- **Creates / modifies:** the npm package `@gitext/agent` (bin `gitext`), single-file binaries via Node SEA for mac/win/linux in the release workflow, and `docs/server/README.md` (install, config, security notes).
- **Acceptance:**
  - [ ] `npx @gitext/agent serve --local` works on a clean machine with git installed.

### P7-10 · Phase-7 docs + migration map
- **Lane:** DOCS · **Size:** S · **Agent fit:** any
- **Depends on:** P7-08
- **Creates / modifies:** architect §13 (the web column), `docs/plan/01-master-parity/handoffs/PHASE-7-SUMMARY.md`.
