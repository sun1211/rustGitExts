# Windows and Linux: open issues (list only, nothing was changed or run there)

Read from the code, the status board (`docs/plan/05-rust-migration/stages/README.md`), `E2E-REPORT.md` and `resource/STATUS.md` on 2026-12-26.

## Windows: not started (P9-01, P9-03, P9-05)

| # | Issue | Source |
|---|---|---|
| W1 | The program does not compile. The CI job for Windows runs all the same, so it is red on each push | README "Test and check"; `.github/workflows/rust.yml` |
| W2 | Opening a terminal, a folder or a file is not built | README "System" table |
| W3 | No Windows machine, so no test was ever run there | board, P9-01 |
| W4 | The classic look that Windows should have is on hold | board, P8-03 |

## Linux: works, open points

| # | Issue | Source |
|---|---|---|
| L1 | The locked `quick-xml` 0.30.0 has two known security problems (RUSTSEC-2026-0194, -0195). It comes in through `zbus_xml`, used while building; it is **not in the Mac program** | `cargo tree --target x86_64-unknown-linux-gnu` |
| L2 | Threads: 12 to 14 on the Dashboard (limit 8), 19 to 23 with a repository (limit 12); at least 9 are software drawing | `resource/STATUS.md` |
| L3 | Program size 25.5 MB; the limit of 16.6 MB is the Mac's | `resource/STATUS.md` |
| L4 | Scrolling 100,000 commits takes 16.1 ms a frame, limit 16.7: almost nothing left | `resource/STATUS.md` |
| L5 | Two picture tests stay red (`ui_s6_05`, `ui_s14_02`), accepted by the owner | `E2E-REPORT.md` |
| L6 | Wayland: the window does not come back to its place (`restore_03`, `restore_06`) | `E2E-REPORT.md` |
| L7 | The password helper and the single instance use a loopback port with a token, not a Unix socket as planned | board, P9-02 |
| L8 | Not tried: a real desktop computer, a graphics card, a desktop portal, WSL | board, P9-02 |

## Both

| # | Issue | Source |
|---|---|---|
| B1 | P9 wants no `cfg(target_os)` in feature or UI crates. There are some in `crates/screens` (`diff_file_menu.rs`, `diff_tab.rs`, `commit_keys.rs`) and `features/domain/external/src/quick_look.rs`; they are written `cfg!(…)`, and `cargo xtask layers` searches for `cfg(target_os` only | search in the code; `xtask/src/layers.rs:114` |
| B2 | No installer, no signing (P10-06) | board |
