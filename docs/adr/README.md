# Architecture decision records

| # | Decision |
|---|---|
| [0017](0017-platform-skins-and-native-menu.md) | Platform skins and the native macOS menu: one menu definition, two renderers; skin selected by `data-skin`; OS-provided colors |
| [0018](0018-vscode-extension.md) | VS Code extension shell: native first, webview for the grid, isolation contract I1–I7 |
| [0019](0019-hybrid-commit-search.md) | Hybrid commit search: exact + keyword (BM25) + semantic signals fused by rank; offline built-in semantic provider, pluggable `EmbeddingProvider`; one shared repository scanner |
| [0020](0020-core-utility-process.md) | Core in an Electron utility process: proposed, recommendation is not to start (main-thread time left is within R6's gate except one deep-history load) |

Earlier decisions (0001-0016) are listed in the master plan (`docs/plan/01-master-parity/README.md` §1)
and `docs/architect.md`; they have not been written up as separate files yet.
