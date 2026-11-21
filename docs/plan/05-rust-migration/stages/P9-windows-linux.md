# P9 · Windows and Linux

**Goal:** the same app, with the same tests, runs on Windows 10+ (x64) and Linux (x64, X11; Wayland best-effort). The
classic skin is the only skin on these OSes, as in `$SRC`. Every E2E suite that `$SRC` runs on these OSes is green.

**Read first:** `../ARCHITECTURE.md` §7.4 (platform traits), §18 (build variants); README D7, D10. The owner names
`win-ref` and `linux-ref` (OS version, display, git version) before P9-03.

**How a backend is added:**

1. Replace the `Unsupported` result of P2-10 with the native implementation in
   `crates/platform/src/native/{windows,linux}/`.
2. The contract suite of the trait must pass on that OS, with no changes to the suite. A case may differ per OS only
   when `$SRC` differs there. The case then has a `cfg` with a `// $SRC:` line that cites where `$SRC` branches.

## Steps

| Step | Do | Port from (`$SRC`) | Tests | Done when |
|---|---|---|---|---|
| P9-01 | Windows backends: `StdGitRunner` with Job Object kill tree and `CREATE_NO_WINDOW`, git discovery (Git for Windows paths, `where git`), paths with `\` and long paths, `notify` (ReadDirectoryChangesW) + polling fallback for network drives, askpass via named pipe, Credential Manager via `keyring`, `rfd` dialogs, launcher (`explorer /select,`, default terminal), single instance (named mutex + pipe), file associations / jump list data, system colours (accent), CRLF and `core.autocrlf` cases | `packages/node/src/{node-git-runner,git-discovery,polling-file-watcher,askpass-bridge}.ts`, `apps/desktop/src/main/{platform-service,os-integration,system-colors}.ts` (Windows branches) | every platform contract suite on Windows; spike E Windows result; P3 feature tests on Windows CI | `cargo nextest run --workspace` on `win-ref` → all pass, 0 skipped except `cfg(target_os = "macos")` native-skin cases; cancel leaves no `git.exe` (`tasklist` check) |
| P9-02 | Linux backends: `StdGitRunner` with process group kill, git discovery (`PATH`), `notify` (inotify; watch-limit error → polling + banner as `$SRC`), askpass via Unix socket, Secret Service via `keyring` (fallback when no daemon: ask each time, as `$SRC`), `rfd` (portal / GTK), launcher (`xdg-open`, terminal from settings), single instance (Unix socket), `.desktop` file data, WSL detection (60 s status interval) | same files, Linux branches; `features/status-monitor` WSL timing | every platform contract suite on Linux; P3 feature tests on Linux CI | `cargo nextest run --workspace` on `linux-ref` → all pass; inotify limit case red-checked with a lowered `max_user_watches` in a container |
| P9-03 | Every classic E2E suite on Windows: run the full `cargo xtask e2e` on `win-ref`; fix OS issues in the platform crate or behind `Platform`, never with `cfg` in features or UI; Windows hotkey defaults (`DEFAULT_HOTKEYS`); menu strip in the window | E2E suites of P4–P7 (all except the 8 native/mac suites); `hotkeys-defaults` other-OS cases | full E2E run, `--repeat 3` | E2E-REPORT has a Windows column; every classic suite green 3× on `win-ref`; the run record (machine, OS build, display scale, git version) is in the Result note |
| P9-04 | Same on Linux (`linux-ref`, X11; one Wayland run recorded, failures listed as known) | as P9-03 | full E2E run, `--repeat 3` | E2E-REPORT Linux column green 3×; Wayland result recorded |
| P9-05 | Classic-skin visual check on Windows and Linux: capture the classic states from `$SRC` on each OS (as P8-01), compare (D8 bar); fonts: Segoe UI / system sans or the bundled fallback; HiDPI 100 %, 150 %, 200 % on Windows | P8-01 capture script; `$SRC` per-OS font stacks in `packages/tokens` | `cargo xtask visual --skin classic` on each OS | every classic state ≤ 3 % on both OSes, or listed for the owner in README §6 |

## Phase done result

- [ ] CI runs `cargo xtask ci` on 3 OSes. `win-ref` and `linux-ref` each have a full E2E run green 3×.
- [ ] No feature or UI crate has a `cfg(target_os)`. `cargo xtask layers` checks this.
- [ ] Classic visual bar met on Windows and Linux.
