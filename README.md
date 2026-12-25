<p align="center">
  <img src="docs/gitextensions_v2.svg" alt="GitExt icon" width="96" height="96">
</p>

<h1 align="center">GitExt (Rust)</h1>

<p align="center"><b>See your Git history, commit with care, and undo without fear</b></p>

<p align="center">
  <img alt="Version: in development" src="https://img.shields.io/badge/version-in%20development-orange">
  <img alt="Rust 1.97" src="https://img.shields.io/badge/rust-1.97-b7410e">
  <img alt="Platform: macOS" src="https://img.shields.io/badge/platform-macOS-lightgrey">
  <img alt="Git 2.43 or newer" src="https://img.shields.io/badge/git-2.43%2B-f05032">
</p>

<p align="center">
  <a href="#features">Features</a> · <a href="#resource-use">Resource use</a> · <a href="#clone-and-build">Build it</a> · <a href="#first-start">First start</a> · <a href="#status">Status</a>
</p>

<p align="center">
  <img src="docs/images/main-window.png" alt="The main window: branches on the left, the commit graph in the middle, and the changes of the selected commit below" width="900">
</p>

GitExt is a desktop app for Git. It draws your history as a graph, shows what changed, and runs everyday and advanced Git work from one window. It
is modelled on [Git Extensions](https://github.com/gitextensions/gitextensions) and works with the Git that is installed on your computer. This
branch rebuilds the earlier Electron version as one native Rust program of 16.5 MB, without a built-in browser.

> [!IMPORTANT]
> **There is no release yet, and it is tested on macOS only.** You build it yourself. Work on Windows and Linux is on hold.

## Features

### History

| | What it does |
|---|---|
| **Commit graph** | Branches, tags, stashes and uncommitted changes in one list; smooth with 100,000 commits |
| **Commit, Diff, File tree** | Everything about the selected commit, below the graph |
| **Search** | By message, author or file; with match case, whole word, regular expression, or smart search by meaning, computed on your computer |
| **File history and blame** | Who changed a file or a line, and when |
| **Compare** | Any two commits, side by side or unified |
| **Quick Look** | Press Space on a file in the Diff tab to preview it |

### Commit

<p align="center">
  <img src="docs/images/commit.png" alt="The Commit window: changed files on the left, the change with a checkbox per line on the right, and the message below" width="900">
</p>

Stage whole files, single hunks or single lines. Write the message with templates, amend the last commit, or commit and push in one step.

### Branches, remotes and repair

| | Group | Actions |
|---|---|---|
| <img src="assets/icons/git-branch.svg" width="20" height="20" alt=""> | **Branches** | Create, check out, rename, delete, merge, rebase, cherry-pick, revert, tag |
| <img src="assets/icons/arrow-up.svg" width="20" height="20" alt=""> | **Remotes** | Clone, fetch, pull, push, manage remotes |
| <img src="assets/icons/archive.svg" width="20" height="20" alt=""> | **Working files** | Stash, reset, clean, resolve merge conflicts |
| <img src="assets/icons/folder-git-2.svg" width="20" height="20" alt=""> | **Repository** | Worktrees, submodules, notes, archive, bisect, search in files, reflog |

**Your work is protected:** a branch can be force-pushed "with lease", which stops if somebody else has pushed; risky actions ask first; an unfinished merge or
rebase can be aborted. Passwords are kept in the macOS keychain, never in logs.

### Make it yours

Light and dark look, your own keyboard shortcuts, your own scripts in the menus, several repositories open side by side as tabs, and a command log
that shows each Git command the app ran.

<details>
<summary><b>More screenshots</b></summary>
<br>

The real app with made-up sample content. Click a picture to enlarge it.

<table>
  <tr>
    <td width="50%" valign="top"><b>Dark look</b><br><a href="docs/images/dark.png"><img src="docs/images/dark.png" alt="The main window in the dark look"></a></td>
    <td width="50%" valign="top"><b>Settings</b><br><a href="docs/images/settings.png"><img src="docs/images/settings.png" alt="The Settings window with its start checklist"></a></td>
  </tr>
  <tr>
    <td width="50%" valign="top"><b>Dashboard</b><br><a href="docs/images/dashboard.png"><img src="docs/images/dashboard.png" alt="The Dashboard with recent repositories"></a></td>
    <td width="50%"></td>
  </tr>
</table>

</details>

## Resource use

| Start to window | Memory, small repository | CPU while idle | Program size |
|:---:|:---:|:---:|:---:|
| **0.2 s** | **61 to 65 MB** | **0 to 0.05 %** | **16.5 MB** |

<details>
<summary><b>All measurements</b></summary>
<br>

Release build on a Mac mini (M1), macOS 27.3, measured on December 25, 2026:

| What | Measured |
|---|---|
| Memory on the Dashboard | **54 to 57 MB** |
| Memory with a small repository open | **61 to 65 MB** |
| Memory after a long working session | 101 MB |
| Memory after scrolling through 100,000 commits | 160 MB |
| CPU while idle | **0 to 0.05 %** |
| Threads: Dashboard / repository open | 7 / 17 |
| Start to the first frame | 199 to 229 ms |
| First rows of 100,000 commits | 107 to 117 ms |
| Time per frame while scrolling 100,000 commits | 3.7 ms |
| Opening a 5 MB diff | 41 ms |
| First status of a repository with 10,000 files | 212 ms |
| Size of the program | 16.5 MB |

Most values are the middle of 3 runs, some are from one or two, and other work ran on the Mac meanwhile. **Five of our own limits are still missed**, most of all memory after
long use: [where it stands](docs/plan/05-rust-migration/resource/STATUS.md).

</details>

**Measure it yourself:**

```sh
cargo build --release -p gitext
cargo xtask resource --scenario size,start-window --runs 3    # results in target/resource
```

## Requirements

| Needed for | What | How to get it |
|---|---|---|
| Running | macOS (tested on macOS 27.3, Apple silicon only) | |
| Running | Git 2.43 or newer | `brew install git` |
| Building | Xcode command line tools | `xcode-select --install` |
| Building | Rust through rustup; the right version (1.97) is installed by itself | [rustup.rs](https://rustup.rs) |

The build downloads its libraries, so it needs an internet connection the first time and several gigabytes of free disk space.

## Clone and build

```sh
git clone -b rust_migrate https://github.com/sun1211/git_extension.git
cd git_extension
cargo build --release -p gitext
./target/release/gitext
```

There is no `.app` to put into Applications yet; the program runs from the build folder.

| Other ways to start | Command |
|---|---|
| Debug build and run | `cargo run -p gitext` |
| Open a repository | `./target/release/gitext /path/to/repository` |
| Go straight to the Commit window | `./target/release/gitext commit /path/to/repository` |
| Try it without touching your GitExt settings | `GITEXT_CONFIG_DIR=/tmp/gitext-try cargo run -p gitext` |

The other words are `browse`, `push`, `pull`, `fetch`, `clone` and `settings`.

## Test and check

The two you need most:

```sh
cargo test --workspace --exclude gitext --exclude gx-platform --exclude gx-feature-status    # unit and integration tests
cargo xtask e2e --suite diff_tab                                                             # one end-to-end suite, drives the real app
```

Four tests are known to fail at the moment ([which and why](docs/plan/05-rust-migration/resource/STATUS.md)).

The three left out have tests that can hang on a Mac when they run inside the build folder.

<details>
<summary><b>All test, benchmark and check commands</b></summary>
<br>

| What | Command |
|---|---|
| One crate, for example the graph | `cargo test -p gx-graph` |
| One end-to-end suite, several times | `cargo xtask e2e --suite repo_tabs --repeat 3` |
| Format | `cargo fmt --all -- --check` |
| Lint | `cargo clippy --workspace --all-targets --features gitext/e2e -- -D warnings` |
| Which part of the code may use which | `cargo xtask layers` |
| Nothing runs while the app is idle | `cargo xtask idle-audit --enforce` |
| Resource use against the limits, after measuring | `cargo xtask resource --check` |
| What the build server runs (slow, needs `cargo-deny`; can hang on a Mac, see above) | `cargo xtask ci` |

The end-to-end suites are the files `apps/gitext/tests/e2e_*.rs`; the name is the part after `e2e_`. They open windows on your screen. Their results
are in [`E2E-REPORT.md`](apps/gitext/tests/e2e/E2E-REPORT.md).

</details>

## First start

1. The Dashboard opens. Choose **Open Repository**, **Clone Repository** or **Create Repository**, or drop a folder on the window.
2. **Settings** starts with a checklist: Git, your name and e-mail, and your merge tool, diff tool and editor.
3. Change shortcuts under **Settings → Hotkeys**. Settings also opens with <kbd>⌘</kbd> <kbd>,</kbd>; in a narrow window its button is hidden.

Settings are in `~/Library/Application Support/GitExt`, the same folder the Electron version uses. Set `GITEXT_CONFIG_DIR` to use another one.

## Where things are

| Folder | What it holds |
|---|---|
| `apps/gitext` | The Rust app and its end-to-end tests |
| `crates`, `features`, `libs` | Window and system code, the features, and the Git logic they use |
| `xtask` | The project's own check and measuring commands |
| `apps/desktop`, `packages` | The Electron version that this one replaces |
| `apps/vscode` | [GitExt for Visual Studio Code](apps/vscode/README.md) |
| `docs/plan/05-rust-migration` | [The plan](docs/plan/05-rust-migration/stages/README.md), [the design](docs/plan/05-rust-migration/ARCHITECTURE.md) and [the rules](docs/plan/05-rust-migration/RULES.md) of the rebuild |

## Status

**The macOS app works, but is not released**, and has been tested on one Apple silicon Mac.

- **Tested:** 2,668 automatic tests pass and 4 fail; 596 more drive the real app, 595 of which passed in the last full run. The one that failed passes
  since its window size was fixed.
- **Not tested yet:** Intel Macs, VoiceOver, and dragging from the real Finder.
- **Known problems:** memory stays higher after long use; dialogs cannot be resized; file lists select one file at a time.
- **Languages:** English only.
- **Not there yet:** a signed download, automatic updates, Windows and Linux, and the classic Windows-style look.

Details: [progress report](docs/plan/05-rust-migration/PROGRESS-REPORT.md).

## License

No license has been chosen for this repository yet. Licenses of the included fonts and icons: [`ATTRIBUTION.md`](assets/ATTRIBUTION.md).
