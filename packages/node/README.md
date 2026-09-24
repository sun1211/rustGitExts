# `@gitext/node`

Node adapters shared by desktop main and the agent (ADR 0015): `NodeGitRunner`, git discovery
(`discoverGit`), `iconvTextCodec`, `nodeFileSystem`, `NodeKeyValueStore`, `nodeProcessLauncher`,
`nodeClock`, `FileLogSink`/`consoleLogSink`, and `PollingFileWatcher`. May import `@gitext/core`;
imported only by `apps/desktop` (main process) and `apps/server`.

**Deferred (not yet implemented):** `@parcel/watcher`-based real file events (`PollingFileWatcher`
is used instead — correct but coarser-grained), `NodePtyProvider` (needs the native `node-pty`
module for the embedded console, Phase 6), and `SecureStore`/`CredentialPrompter` adapters (the
askpass bridge, Phase 4).
