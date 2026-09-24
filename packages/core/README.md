# `@gitext/core`

All non-UI functionality of GitExt: domain models, git argument building, the command catalog,
output parsers, the `GitModule`/`GitRepository` engine, graph layout, patch building, settings,
scripts, hotkeys, themes, forge/CI adapters, services, and stores.

**May depend on:** small pure-JS ESM libraries listed in `DEPENDENCIES.md`.

**Must not import:** React, React Native, DOM globals, Node built-ins, Electron, native modules,
global `fetch`/`WebSocket`, or `TextDecoder` for non-UTF-8 text (use the injected `TextCodec`).

**Runs on:** Node (Electron main, agent, tests), browsers/Web Workers, Hermes (React Native).

See `docs/architect.md` §4.2–§4.6 and `docs/convention.md` §5.1 for the full design.
