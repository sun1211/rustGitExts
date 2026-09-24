# `@gitext/protocol`

Typed RPC for the service API: zod schemas per service method/event/stream frame,
`createRemoteServices(transport)` (client proxy), `serveServices(services, transport)` (host), and the
`Transport` interface (Electron IPC now, WebSocket later). No business logic. Never exposes raw argv,
shell, or arbitrary file access (architect ADR 0007).
