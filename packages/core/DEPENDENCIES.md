# `@gitext/core` dependencies

Append one row per new dependency (hot file, convention/plan README §6). Every dependency must be
pure JS/TS, ESM-compatible, and runnable on Node, in a browser/Web Worker, and on Hermes.

| Package | Version | Reason | Node | Browser | Hermes |
|---|---|---|---|---|---|
| `zod` | ^3.23.8 | Runtime validation at trust boundaries (settings import, protocol payloads) | ✓ | ✓ | ✓ |
