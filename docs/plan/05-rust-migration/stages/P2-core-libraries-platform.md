# P2 · Core: other libraries and the platform layer (headless)

**Goal:** every pure feature of `$SRC` `packages/core/src/features` exists as a library (373 cases), and every OS
adapter of `$SRC` `packages/node` + Electron main exists behind a platform trait with a fake and a contract suite
(120 cases). v2 reads the real v1.2 data files.

**Read first:** `../ARCHITECTURE.md` §5.3, §7.4 (platform traits), §13 (data files); `../RULES.md` §2, §3.6.
`$SRC` paths are under `packages/core/` unless they start with `packages/node` or `apps/`.

```
 libraries (pure, any order once P1 is done)          platform (crates/platform)
 P2-01 graph                                           P2-07 traits + fakes, StdGitRunner, discovery, codec
 P2-02 revision-filter + diff-model                     ├─► P2-08 fs, atomic KV, data folder, v1.2 files
 P2-03 settings-model (+ GitExtensions.settings)        ├─► P2-09 repo watcher, ignored folders, scanner
 P2-04 hotkeys-model, scripts-model, menu-model         └─► P2-10 askpass, keychain, launcher, dialogs, HTTP,
 P2-05 search                                                    single instance, paths, OS integration
 P2-06 repo-model, links, desktop-model
```

**Rule for platform steps:** every trait gets
1. a fake in `crates/platform/src/fake/` that records calls; and
2. a contract suite in `crates/platform/tests/contract/<trait>.rs`, run against the fake **and** the native
   implementation.

The ported `$SRC` adapter tests become those contract suites.

## Steps

| Step | Do | Port from (`$SRC`) | Rust target | Tests (port → write) | Done when |
|---|---|---|---|---|---|
| P2-01 | Graph layout: lanes, spans, relatives, branch family, incremental layout per page; lane colours as data | `src/features/graph/*` (1,346 lines); pure part of `src/services/commit-graph.ts` | `libs/graph` | `test/features/graph/`: layout 28, relatives 12, spans 7, incremental 4, branch-family 2 = **53**; + edge: empty history, 1 commit, octopus merge, page boundary inside a merge | `cargo nextest run -p gx-graph` → pass; output for the 3 P0-03 histories equals `$SRC` rows (exported JSON) |
| P2-02 | Revision filter (filter, grid filter, text pattern); diff line model; patch builder for line/hunk staging | `src/features/revision-filter/*`, `src/features/diff/*`, `src/features/patches/*` | `libs/revision-filter`, `libs/diff-model` | filter 7, grid-filter 3, text-pattern 9, diff-line-model 9, patch-builder 7 = **35**; + edge: patch for first/last line, no-newline-at-EOF, CRLF file | `cargo nextest run -p gx-revision-filter -p gx-diff-model` → pass; patches apply with `git apply --check` on a `TempRepo` |
| P2-03 | Settings schema + registry (14 pages: gitext, general, appearance, colors, links, scripts, hotkeys, shell, advanced, confirmations, browse, git, gitconfig, gitadvanced; `enabledBy`; per-OS pages); import of `$ORIG` `GitExtensions.settings` (XML, `quick-xml`) | `src/features/settings/*` (429 lines) | `libs/settings-model` | registry 5, schema 4 = **9**; + import tests with `fixtures/data/orig/GitExtensions.settings`; + round trip of `fixtures/data/v1.2/settings.json` keeps unknown keys | `cargo nextest run -p gx-settings-model` → pass; 14 pages in the registry test |
| P2-04 | Keymaps (35 commands, 4 scopes, `DEFAULT_HOTKEYS`, `DEFAULT_HOTKEYS_MAC`, conflicts); script tokens + execution plan (events `Before*`/`After*`); app menu model (menus, items, enabled rules, per-OS data) | `src/features/hotkeys/*`, `src/features/scripts/*`, `src/features/app-menu/*`, `apps/desktop/src/renderer/menu-model.ts` | `libs/hotkeys-model`, `libs/scripts-model`, `libs/menu-model` | keymap 9, platform-keymaps 10, scripts/execution 4, tokens 8, app-menu/model 29 = **60**; + edge: duplicate chord, unknown command id in `hotkeys.json`, token with unicode path | `cargo nextest run -p gx-hotkeys-model -p gx-scripts-model -p gx-menu-model` → pass |
| P2-05 | Smart search: tokenizer, stop words, BM25, hash embedding, vector, fusion, literal match, query parser, relevance, request, search doc | `src/features/search/*` (1,230 lines), `test/fixtures/search/commits.ts` | `libs/search` | bm25 16, fusion 10, hash-embedding 13, literal-match 18, query-parser 16, relevance 5, request 7, search-doc 9, stop-words 4, tokenizer 12, vector 9 = **119** | `cargo nextest run -p gx-search` → 119 + edge pass; ranking of the fixture commits equals `$SRC` order |
| P2-06 | `repo-model`: repo history (recent, favourites, categories), repo id, repository target, repo-changed reasons, same-data, rebase todo. `links`: external links, avatar sources + md5. `desktop-model`: CLI verbs, external-tools presets, OS integration data, updates (version compare, feed), native dialogs data, window chrome (sizes, min sizes per OS/skin) | `src/features/{repo-history,repo-changed,data,rebase-todo,external-links,avatars,cli-verbs,external-tools}/*`, `src/features/{repo-id,repository-target,os-integration,updates,native-dialogs,window-chrome}.ts` | `libs/repo-model`, `libs/links`, `libs/desktop-model` | repo-history 8, repo-id 5, repository-target 19, repo-changed-reasons 3, same-data 4, todo 2, links 3, avatar-sources 10, md5 3, cli-verbs/parse 6, external-tools 4, os-integration 8, updates 6, native-dialogs 6, window-chrome 10 = **97** | `cargo nextest run -p gx-repo-model -p gx-links -p gx-desktop-model` → pass |
| P2-07 | Platform crate: one module per trait (ARCHITECTURE §7.4), `Platform` bundle, `fake/`. `StdGitRunner` (argv, env, stream bytes, process group / Job Object kill on cancel), `GitDiscovery` (per-OS order), `TextCodec` (`encoding_rs`) | `packages/node/src/{node-git-runner,git-discovery,iconv-text-codec}.ts` | `crates/platform` | `packages/node/test`: node-git-runner 5, git-discovery 10, iconv-text-codec 8 = **23** → contract suites; + edge: cancel kills child **and** grandchild, git missing, non-UTF-8 stderr | `cargo nextest run -p gx-platform` → pass on CI 3 OSes; `ps` shows no git left after the cancel test |
| P2-08 | `FileSystem`, `KeyValueStore` (JSON, atomic temp + rename, `preserve_order`, unknown keys kept), `Paths` (data folder = `dirs::config_dir()/GitExt`), read the real v1.2 files | `packages/node/src/{node-file-system,node-key-value-store,node-clock-and-log}.ts`; `apps/desktop/src/main/{create-services.ts:54-57,window-state.ts}` | `crates/platform` | node-key-value-store **3**; + round trip of every `fixtures/data/v1.2/*.json` byte-equal after read → write with no change; + crash during write leaves the old file | `cargo nextest run -p gx-platform -E 'test(kv) \| test(v1_2)'` → pass |
| P2-09 | `RepoWatcher`: `notify` + debounce, `.git` path → reason (`classifyGitPath`, `strongestReason`), worktree vs git-dir, ignored folders, polling fallback; `RepoScanner` (depth, ignore rules) | `packages/node/src/{git-dir-watcher,native-file-watcher,polling-file-watcher,ignored-folders,repository-scanner}.ts`; `apps/desktop/src/main/repo-watcher.ts` | `crates/platform` | git-dir-watcher 24, native-file-watcher 6, polling-file-watcher 2, ignored-folders 15, repository-scanner 29 = **76**; `apps/desktop/test/repo-watcher.test.ts` **19** and `scan-repositories.test.ts` **7** → feature tests in P3-03 | `cargo nextest run -p gx-platform -E 'test(watch) \| test(scan)'` → pass on 3 OSes; no watcher thread left after closing 20 repos |
| P2-10 | `AskpassServer` (from spike E), `SecureStore` (`keyring`, test namespace), `Launcher`, `Dialogs` (`rfd`), `HttpClient` (`ureq`, size cap, timeout), `SingleInstance`, `OsIntegration`, `NativeMenu` (`muda`), `SystemColors` — macOS native; Windows/Linux return `Unsupported` until P9 | `packages/node/src/{askpass-bridge,node-process-launcher}.ts`; `apps/desktop/src/main/{credential-bridge,electron-secure-store,platform-service,os-integration,native-menu,system-colors}.ts` | `crates/platform/src/native/macos/` | no `$SRC` unit file for askpass (its behaviour is in E2E `credentials`, `credential-helper`): write contract tests: token mismatch refused, prompt round trip, cancel; keyring set/get/delete in a test service name; HTTP cap and timeout against a local server | `cargo nextest run -p gx-platform` → pass on `mac-primary`; Windows/Linux CI still green (`Unsupported` contract cases) |

## Phase done result

- [ ] Libraries: **373** `packages/core/test/features` cases ported and passing (53 + 35 + 9 + 60 + 119 + 97).
- [ ] Platform: **120** `packages/node/test` cases. 102 are ported here as contract suites (23 + 3 + 76). `search-integration`
  (10) and `text-filter-integration` (8) need the search feature and move to P3-05.
- [ ] Every trait has a fake and a contract suite that runs against both the fake and the native implementation.
- [ ] Real v1.2 data files round-trip unchanged.
