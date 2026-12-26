# 1. Structure

Scope: Linux, Rust code at `d8b805a`. No product code changed.

## Verdict

The layering is sound and machine-checked. The weak point is the UI: one crate holds half of the program.

## What the code is

| Part | Lines in `src/` | Lines in `tests/` | Job |
|---|---|---|---|
| `crates/screens` | 71,280 | 408 | every screen and dialog |
| `libs/*` | 27,738 | 8,463 | pure rules, parsers, git command builders |
| `features/*` | 16,518 | 16,527 | what each command does |
| `crates/ui-kit` | 10,623 | 2,318 | widgets |
| `crates/platform` | 5,912 | 5,214 | operating system access |
| `apps/gitext` | 3,556 | 36,327 | wiring and end-to-end tests |
| kernel, test tools, contracts, shell, control | 4,535 | 1,745 | |

Per crate with dependencies: [`raw/crates.txt`](raw/crates.txt) (`name|folder|src lines|test lines|gx dependencies`).
`src/` counts include in-file test modules; `screens` has 812 `#[test]` functions of 3,625 in the workspace.

## Good

| Conclusion | Evidence (verbatim) | Why it supports it |
|---|---|---|
| Layer, idle and resource rules hold today | CI log: `==> tests: cargo test --workspace --no-fail-fast` | `xtask ci` chains `fmt && clippy && layers && idle_audit && resource_rules && tests`; the tests step only starts when all before it passed |
| Panics are banned in product code | `Cargo.toml`: `unwrap_used = "deny"`, `expect_used = "deny"`, `panic = "deny"` | the compiler gate rejects the usual crash sources |
| Git is started without a shell | the only `Command::new("sh")` found is `crates/test-support/src/program.rs:10` | test helper, not shipped |

## Weak

| # | Finding | Evidence | Effect | What to do (not done here) |
|---|---|---|---|---|
| S1 | `screens` is 49 % of all Rust lines; 22 of its 110 files exceed 1,000 lines; `commit_dialog.rs` has about 2,170 lines before its tests | `screens files: 110, >1000 lines: 22`; `test_from=2169` | a change to one screen recompiles all; reviews are hard | split by feature only when a screen is changed anyway |
| S2 | The rule "`render_*` functions only draw a view model" is mostly not followed by name | `fn render_*: 6`, `fn taking egui Ui: 154`, `fn *_vm/is_*/can_*: 53` | decisions can sit in drawing code, where unit tests cannot reach | decide: enforce the rule or reword it. This count does not prove that each of the 154 holds a decision |
| S3 | Platform checks outside `platform`/`apps` | `crates/screens/src/diff_tab.rs:503: if !cfg!(target_os = "macos") \|\| ...` (also `diff_file_menu.rs:77,169`, `commit_keys.rs:21`) | breaks `ARCHITECTURE.md` §5.2; matters when Windows/macOS work resumes | pass the platform as data |
| S4 | `features/domain/browse` is an empty crate | `gx-feature-browse\|features/domain/browse\|1\|0\|`; no crate depends on it | dead entry | remove when allowed |
| S5 | `unsafe` outside `native/**` | `crates/platform/src/memory.rs:20` and `:41` (`mallopt`, `malloc_trim`, both with `SAFETY` notes) | conflicts with `RULES.md` §2.3, allowed by `ARCHITECTURE.md` §5.2 | align the two documents |

The shipped binary pulls 476 crate entries (`cargo tree -p gitext -e normal`), 36 of them in more than one version.
