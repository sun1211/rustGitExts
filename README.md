<p align="center">
  <img src="docs/images/hero.png" alt="GitExt: See history. Commit with care. Undo without fear. The main window in the dark look, with branches on the left and the commit graph on the right." width="900">
</p>

<h1 align="center">GitExt (Rust)</h1>

<p align="center"><b>See your Git history, commit with care, and undo without fear</b></p>

<p align="center">
  <img alt="Version: in development" src="https://img.shields.io/badge/version-in%20development-orange">
  <img alt="Rust 1.97" src="https://img.shields.io/badge/rust-1.97-b7410e">
  <img alt="Platform: macOS and Linux" src="https://img.shields.io/badge/platform-macOS%20%7C%20Linux-lightgrey">
  <img alt="Git 2.43 or newer" src="https://img.shields.io/badge/git-2.43%2B-f05032">
</p>

<p align="center">
  <a href="#features">Features</a> · <a href="#resource-use">Resource use</a> · <a href="#clone-and-build">Build it</a> · <a href="#first-start">First start</a> · <a href="#status">Status</a>
</p>

GitExt is a desktop app for Git. It draws your history as a graph, shows what changed, and runs everyday and advanced Git work from one window. It
is modelled on [Git Extensions](https://github.com/gitextensions/gitextensions) and works with the Git that is installed on your computer. It
rebuilds the [earlier Electron version](https://github.com/sun1211/git_extension) as one native Rust program of 16.5 MB, without a built-in browser.

> [!IMPORTANT]
> **There is no release yet.** You build it yourself. The app adapts to the system it is built on:
>
> | System | State |
> |---|---|
> | macOS | Works; tested on one Apple silicon Mac |
> | Linux | Works; tested on Ubuntu 24.04 with X11 and Wayland on virtual displays, not yet on a real desktop computer. On Wayland the window does not come back to its last place |
> | Windows | Not started: opening a terminal, a folder or a file is missing there |

<p align="center">
  <img src="docs/images/flow.png" alt="1. Open a repository. 2. Read the graph. 3. Pick the lines. 4. Commit and push." width="900">
</p>

## Features

### History

<p align="center">
  <img src="docs/images/history.png" alt="The commit graph: branches, merges, tags, stashes and uncommitted changes in one list" width="900">
</p>

| | View | What it does |
|---|---|---|
| <img src="docs/images/icons/git-branch.svg" width="20" height="20" alt=""> | **Commit graph** | Branches, tags, stashes and uncommitted changes in one list; smooth with 100,000 commits |
| <img src="docs/images/icons/diff.svg" width="20" height="20" alt=""> | **Commit, Diff, File tree** | Everything about the selected commit, below the graph |
| <img src="docs/images/icons/text-search.svg" width="20" height="20" alt=""> | **Search** | By message, author or file; with match case, whole word, regular expression, or smart search by meaning, computed on your computer |
| <img src="docs/images/icons/file-history.svg" width="20" height="20" alt=""> | **File history and blame** | Who changed a file or a line, and when |
| <img src="docs/images/icons/split.svg" width="20" height="20" alt=""> | **Compare** | Any two commits, side by side or unified |
| <img src="docs/images/icons/eye.svg" width="20" height="20" alt=""> | **Quick Look** | Press Space on a file in the Diff tab to preview it |

### Commit

<p align="center">
  <img src="docs/images/commit-window.png" alt="The Commit window: changed files on the left, the change with a checkbox per line on the right, and the message below" width="900">
</p>

Stage whole files, single hunks or single lines. Write the message with templates, amend the last commit, or commit and push in one step.

### Branches, remotes and repair

| | Group | Actions |
|---|---|---|
| <img src="docs/images/icons/git-branch.svg" width="20" height="20" alt=""> | **Branches** | Create, check out, rename, delete, merge, rebase, cherry-pick, revert, tag |
| <img src="docs/images/icons/arrow-up.svg" width="20" height="20" alt=""> | **Remotes** | Clone, fetch, pull, push, manage remotes |
| <img src="docs/images/icons/archive.svg" width="20" height="20" alt=""> | **Working files** | Stash, reset, clean, resolve merge conflicts |
| <img src="docs/images/icons/folder-git-2.svg" width="20" height="20" alt=""> | **Repository** | Worktrees, submodules, notes, archive, bisect, search in files, reflog |

<p align="center">
  <img src="docs/images/safety.png" alt="Push with lease, asks first, a way back from an unfinished merge or rebase, and safe passwords" width="900">
</p>

**Your work is protected:** a branch can be force-pushed "with lease", which stops if somebody else has pushed; risky actions ask first; an unfinished merge or
rebase can be aborted. Passwords are kept in the system's own store (the keychain on macOS,
the Secret Service on Linux; without one you are asked each time), never in logs.

### Make it yours

<p align="center">
  <img src="docs/images/themes.png" alt="The main window, half in the light look and half in the dark look" width="900">
</p>

Light and dark look, your own keyboard shortcuts, your own scripts in the menus, several repositories open side by side as tabs, and a command log
that shows each Git command the app ran.

<details>
<summary><b>More screenshots</b></summary>
<br>

The real app with made-up sample content. Click a picture to enlarge it.

<table>
  <tr>
    <td width="50%" valign="top"><b>Light look</b><br><a href="docs/images/main-window.png"><img src="docs/images/main-window.png" alt="Light look"></a></td>
    <td width="50%" valign="top"><b>Dark look</b><br><a href="docs/images/dark.png"><img src="docs/images/dark.png" alt="Dark look"></a></td>
  </tr>
  <tr>
    <td width="50%" valign="top"><b>Settings with the start checklist</b><br><a href="docs/images/settings.png"><img src="docs/images/settings.png" alt="Settings with the start checklist"></a></td>
    <td width="50%" valign="top"><b>Dashboard with recent repositories</b><br><a href="docs/images/dashboard.png"><img src="docs/images/dashboard.png" alt="Dashboard with recent repositories"></a></td>
  </tr>
</table>

</details>

<sub>The four steps are drawings; all other pictures show the real app with made-up sample content.</sub>

## Resource use

<p align="center">
  <img src="docs/images/stats.png" alt="0.2 s from start to window, 61 to 65 MB of memory with a small repository, 0 to 0.05 % CPU while idle, 16.5 MB program size" width="900">
</p>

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

On Linux (release build in a cloud container without a graphics card, so drawing is done by the processor; 2026-12-26, start, first rows and small memory values 2026-12-25):

| What | Measured |
|---|---|
| Memory: Dashboard / small repository open | 39 MB / 47 MB (129 and 137 MB with shared libraries, as most Linux tools count) |
| Memory after a long working session | 51 MB |
| CPU while idle: Dashboard / repository open | 0 % / 0 % |
| Threads: Dashboard / repository open | 12 to 14 / 19 to 23, at least 9 of them for drawing |
| Start to the first frame | 73 ms |
| First rows of 100,000 commits | 137 ms |
| Time per frame while scrolling 100,000 commits | 16 ms |
| Opening a 5 MB diff | 142 ms |
| Size of the program | 25.5 MB |

Most values are the middle of 3 runs, some are from one or two, and other work ran on the Mac meanwhile. **Five of our own limits are still missed on the Mac**, most of all memory after
long use, **and three on Linux** (threads twice, size of the program): [where it stands](docs/plan/05-rust-migration/resource/STATUS.md).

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
| Running | or Linux with X11 or Wayland and OpenGL (tested on Ubuntu 24.04) | `sudo apt install libxkbcommon-x11-0` |
| Running on Linux, optional | File dialogs: a desktop portal or `zenity`. Remembered passwords: GNOME Keyring or KWallet. "Open in Terminal": `x-terminal-emulator`, or name yours in Settings | `sudo apt install zenity gnome-keyring` |
| Running | Git 2.43 or newer | `brew install git` or `sudo apt install git` |
| Building | macOS: Xcode command line tools. Linux: a C compiler | `xcode-select --install` or `sudo apt install build-essential` |
| Building | Rust through rustup; the right version (1.97) is installed by itself | [rustup.rs](https://rustup.rs) |

The build downloads its libraries, so it needs an internet connection the first time and several gigabytes of free disk space.

## Clone and build

```sh
git clone https://github.com/sun1211/rustGitExts.git
cd rustGitExts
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

GitHub runs all of them on Linux and macOS for every pull request; all pass. On Windows the program does not compile yet.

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
| What the build server runs (slow; can hang on a Mac, see above) | `cargo xtask ci` |

The end-to-end suites are the files `apps/gitext/tests/e2e_*.rs`; the name is the part after `e2e_`. They open windows on your screen. Their results
are in [`E2E-REPORT.md`](apps/gitext/tests/e2e/E2E-REPORT.md).

</details>

### Cargo commands

Run these in the root of the repository. `cargo xtask` is the project's own tool (folder `xtask`); the rest is standard Cargo.

<details>
<summary><b>Build and run</b></summary>
<br>

| What | Command |
|---|---|
| Check that everything compiles, without building the program | `cargo check --workspace --all-targets` |
| Debug build | `cargo build -p gitext` |
| Release build, in `target/release/gitext` | `cargo build --release -p gitext` |
| Release build that keeps its symbols, for a profiler | `CARGO_PROFILE_RELEASE_STRIP=false cargo build --release -p gitext` |
| Run, and open a repository | `cargo run -p gitext -- /path/to/repository` |
| Start and close again after the first frame | `cargo run -p gitext -- --smoke-exit` |
| API documentation of the project's own crates | `cargo doc --workspace --no-deps --open` |
| Delete all build output, **also the measurements in `target/resource`** | `cargo clean` |

| Feature of `gitext` | What it adds; never in a shipped program |
|---|---|
| `--features e2e` | The control channel that the end-to-end suites use |
| `--features alloc-trace` | macOS: writes who asks for each memory block of 1 MiB or more to the file named in `GITEXT_ALLOC_TRACE_FILE` |

</details>

<details>
<summary><b>Test, format and lint</b></summary>
<br>

| What | Command |
|---|---|
| One crate | `cargo test -p gx-graph` |
| Tests whose name contains a word | `cargo test -p gx-graph <word>` |
| Show what the tests print | `cargo test -p gx-graph -- --nocapture` |
| All tests, also after a failure (can hang on a Mac, see above) | `cargo test --workspace --no-fail-fast` |
| Format the code | `cargo fmt --all` |
| Only check the format | `cargo fmt --all -- --check` |
| Lint, with the end-to-end code | `cargo clippy --workspace --all-targets --features gitext/e2e -- -D warnings` |

There are no `cargo bench` benchmarks; speed and memory are measured with `cargo xtask resource`.

</details>

<details>
<summary><b>Project tasks: <code>cargo xtask</code></b></summary>
<br>

| Command | What it does | Options |
|---|---|---|
| `cargo xtask ci` | Format, lint, the three source checks below, all tests, and that the shipped program has no control channel; stops at the first failure | |
| `cargo xtask layers` | Checks which crate may use which | |
| `cargo xtask idle-audit` | Lists waits shorter than a second | `--enforce`: fail if one has no reason in `xtask/resource-allow.toml` |
| `cargo xtask resource-rules` | Checks the source rules that keep resource use low | |
| `cargo xtask e2e` | Runs one end-to-end suite on the real app | `--suite NAME` (default `harness`), `--repeat N`, `--release` |
| `cargo xtask parity` | Compares pictures of the app with the old Electron app; take them first with `cargo xtask e2e --suite parity` | `--ids A,B`, `--reference DIR`, `--tol N` |
| `cargo xtask resource` | Measures memory, CPU, start time and size; results in `target/resource` | see below |

| `cargo xtask resource` with | What it does |
|---|---|
| `fixtures` | Makes the sample repositories |
| `--scenario A,B` | Measures these scenarios |
| `--runs N` | Number of runs; the default depends on the scenario |
| `--window SECONDS` | How long CPU use is watched (default 300) |
| `--bin PATH`, `--e2e-bin PATH` | The programs to measure (default `target/release/gitext` and `target/release/gitext-e2e`) |
| `--by-crate` | With the scenario `size` on macOS: also the size of each crate; needs a build that keeps its symbols |
| `--check` | Compares the last results with the limits in `xtask/budgets/resource.toml` |
| `--ci` | With `--check`: limits that depend on the computer only warn |
| `--update-ratchet` | Accepts the last measured size as the new limit; **changes `xtask/budgets/resource.toml`** |

Scenarios: `size`, `start-window`, `start-repo`, `start-wide`, `wake-open`, `idle-dashboard`, `idle-demo`, `idle-linear-10k`, `idle-linear-100k`,
`idle-wide-10k-files`, `idle-hidden`, `idle-matrix`, `open-close-50`, `session-soak`, `git-burst`, `scroll-100k`, `diff-5mb`.

`idle-hidden` and `idle-matrix` work on macOS only. The last five drive the app and need the end-to-end build under its own name. Build it first, because both builds write
`target/release/gitext`:

```sh
cargo build --release -p gitext --features e2e && cp target/release/gitext target/release/gitext-e2e
cargo build --release -p gitext
cargo xtask resource --scenario scroll-100k,diff-5mb --runs 3
```
</details>

<details>
<summary><b>Dependencies</b></summary>
<br>

| What | Command |
|---|---|
| What the app is built from | `cargo tree -p gitext` |
| Why a library is included | `cargo tree --workspace -i <library>` |
| Libraries included in more than one version | `cargo tree --workspace -d` |
| Update within the allowed versions (changes `Cargo.lock`) | `cargo update` |
| Licenses, sources and known security problems (rules in `deny.toml`) | `cargo deny check` |

`cargo deny` is a separate tool: `cargo install cargo-deny --locked`. It is not part of `cargo xtask ci`, and **it fails at the moment**: the
project's own crates name no license, and it reports known problems in some libraries.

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
| `fixtures`, `assets` | What the old app returned, for the tests to compare with; fonts, icons and texts |
| `docs/plan/05-rust-migration` | [The plan](docs/plan/05-rust-migration/stages/README.md), [the design](docs/plan/05-rust-migration/ARCHITECTURE.md) and [the rules](docs/plan/05-rust-migration/RULES.md) of the rebuild |

## Status

**The app works on macOS and Linux, but is not released.** It has been tested on one Apple silicon Mac and on Ubuntu 24.04 with a virtual display.
The numbers below are from the Mac.

- **Tested:** all 3,008 automatic tests pass on GitHub's Mac (Linux: 3,021); 596 more drive the real app, 595 of which passed in the last full run. The one that failed passes
  since its window size was fixed.
- **Not tested yet:** Intel Macs, VoiceOver, and dragging from the real Finder.
- **Known problems:** memory stays higher after long use; dialogs cannot be resized; file lists select one file at a time.
- **Languages:** English only.
- **Not there yet:** a signed download, automatic updates, Windows, and the classic Windows-style look.

Details: [progress report](docs/plan/05-rust-migration/PROGRESS-REPORT.md).

## License

No license has been chosen for this repository yet. Licenses of the included fonts and icons: [`ATTRIBUTION.md`](assets/ATTRIBUTION.md).
