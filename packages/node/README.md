# `@gitext/node`

Node adapters shared by desktop main and the agent (ADR 0015): `NodeGitRunner`, git discovery,
`IconvTextCodec`, `NodeFileSystem`, a file watcher, `NodePtyProvider`, `NodeProcessLauncher`, and a
file log sink. May import `@gitext/core`; imported only by `apps/desktop` (main process) and
`apps/server`.
