# 2. Logic

Scope: Linux, code at `d8b805a`. **Nothing was fixed**: the task asks to evaluate and not to break current behaviour.

## Verdict

The safety basics are in place (CI green, `apply --check` before line staging, confirmation for hard reset and plain force).
**Six defects were reproduced, four of them can lose or damage a user's data.** Two more are confirmed by reading code only.

Not checked: whether each behaviour is the same in `$SRC` (the old app, which by `RULES.md` defines the spec). `$SRC` is not in this session.
So "defect" means: against the safety rule in `CLAUDE.md` ("Never lose user work") or against what the action's name says.

## Reproduced (ordered by severity)

| # | What can go wrong | Where | Evidence (verbatim) | What to do |
|---|---|---|---|---|
| F1 | Discarding `a[1].txt` also discards `a1.txt` | `libs/git-commands/src/commands/local.rs:66` (`checkout -- <paths>`, no literal pathspec) | after `git checkout -- a[1].txt`: status empty, `a1.txt=o` | pass paths as literal (`--literal-pathspecs`); check clean, restore, add, stash too |
| F3 | "Force" ticked on one branch of a multi-branch push overwrites the others | `libs/git-commands/src/commands/remote.rs:261` | `+ 04b1eb2...06e6712 B -> B (forced update)`; remote B went from `theirs` to `base` | use `+local:remote` for the forced row only |
| F4 | Checkout with "stash" can pop an **older** stash onto the tree | `features/domain/operations/src/lib.rs:540`, `branches/src/lib.rs:113` | `status: [ M sub]`, `No local changes to save`, `push exit=0`, then `Dropped refs/stash@{0}`, `f=OLD-WORK; stashes=0` | pop only if the push really created an entry |
| F2 | Staging a line from a non-UTF-8 (e.g. Latin-1) file stores a different byte | `features/domain/files/src/lib.rs:403` (`decode` = `from_utf8_lossy`), patch sent back by `commit/src/lib.rs:415` | work file `63 61 66 e9`, index `63 61 66 ef bf bd`; `check=Some(0) apply=Some(0)` (no warning) | keep the patch as bytes, or refuse line actions on non-UTF-8 files |
| F5 | Unstaging only one of two added lines fails | `libs/diff-model/src/patch_builder.rs:87-102` (forward-apply rules used with `--reverse`) | `error: patch failed: f.txt:1` / `f.txt: patch does not apply` | build reverse patches with the mirrored rule. No data lost: `--check` stops it |
| F6 | Saving a working file in the app removes its executable bit | `crates/platform/src/file_system.rs:68-80` (temp file + rename) | `F6 before=755`, `F6 after=644` | copy the old mode to the temp file |

Why the evidence counts: F1, F3 and F4 run real git with the arguments the app's builders produce (the app UI was not driven).
F2, F5 and F6 call the app's own functions (`build_partial_patch`, `write_atomic`).
Re-run: [`raw/repro_git.sh`](raw/repro_git.sh); the two `.rs.txt` files go into `libs/diff-model/tests/` and `crates/platform/tests/` as `.rs`.
Output: `raw/repro_*.log`.

## Fixed after the review (on request)

| # | Fix | Commit | Proof |
|---|---|---|---|
| F1 | Picked file names go to `git checkout` and, from "Reset changes", to `git clean` as literal paths | `6cb0866` | new tests failed first (`a1.txt keeps its change`: `left: "old\n"`), then passed |
| F3 | A plain force is put on its own ref (`+local:remote`) when another pushed ref is not forced | `23b18ca` | new test failed first (`the row without Force keeps their commit`), then passed |

The `clean` case of F1 was found while fixing: `git clean -f -d -- 'new[1].txt'` printed `Removing new1.txt` and `Removing new[1].txt`, a permanent delete.

**Still open in the same area:**

- **Force-with-lease on a multi-branch push** still covers every ref. With the remote-tracking ref current, `git push --force-with-lease origin A B`
  printed `+ 2f3a48d...f86cd5c B -> B (forced update)`. The push dialog never sends it (it sends `force` or `none`); only a direct `remote.pushRefs` call can.
- **Stage, unstage and stash** still pass names as patterns (same helper `add_paths`; not reproduced). They can touch an extra file but do not discard content in the working tree by themselves.
- The Clean dialog's path box still takes patterns, on purpose.

## Confirmed by reading code only (NOT reproduced)

| # | What can go wrong | Where | Evidence | What to do |
|---|---|---|---|---|
| F7 | A wrong password saved with "Remember" is replayed and never asked again | `crates/platform/src/credentials.rs:84-86` | `if let Some(saved) = self.store.get(prompt) { return Some(saved); }`; no product code calls `SecureStore::delete` | delete the entry when authentication fails |
| F8 | `remote.pushRefs` with `delete: true` deletes a remote branch without the core confirmation | `features/domain/remote/src/lib.rs` (`PushRefs`) | only `check_force(r.force, p.confirmed)?;`, nothing for `r.delete` | require `confirmed` for deletes, if the spec agrees |

## Test gap

The 3,021 passing tests do not catch F1–F6. For line staging, `diff-model/tests/apply_real_git.rs` covers forward (stage) patches.
Add a failing test per finding before fixing (`RULES.md` §5.11).
