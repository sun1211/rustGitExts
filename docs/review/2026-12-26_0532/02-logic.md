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

All of F1–F8 and the two related gaps are fixed. Each was reproduced by a test that failed before the fix.

| # | Fix | Commit | What the failing test showed | Limit that remains |
|---|---|---|---|---|
| F1 | Picked file names go to `checkout` and `clean` as literal paths | `6cb0866` | `a1.txt` lost its change | the Clean dialog's path box still takes patterns, on purpose |
| F2 | Line actions refuse a patch whose text holds U+FFFD (lost bytes) | `a81923f` | bytes were changed by line staging | a file that really contains U+FFFD can only be staged whole |
| F3 | A plain force is put on its own ref (`+local:remote`) | `23b18ca` | the row without Force lost their commit | - |
| F4 | "Has local changes" counts only what `stash` can save | `90faf81` | an older stash was popped (1 stash left 0) | - |
| F5 | Unstaging lines builds the patch by the reverse rules | `4a518b3` | `error: patch failed: f.txt:1 ... patch does not apply` | - |
| F6 | Saving a file keeps its mode (Unix) | `d9880cc` | `0755` became `0644` | owner, ACL and extended attributes are not copied; Windows unchanged |
| F7 | A saved answer is deleted when the server refuses the sign-in | `b122920` | `left: Some("wrong")` | recognised: "Authentication failed for" and SSH "Permission denied"; a translated git message or an HTTP 403 keeps the answer |
| F8 | `remote.pushRefs` with a delete needs `confirmed` | `d638edc` | the delete returned `Ok` with no yes | the dialogs send the yes themselves (see below) |
| lease | Force-with-lease names only the leased refs | `419d78b` | another branch was overwritten | - |
| names | Stage, unstage, stop tracking and stash take picked names literally | `77f82e5` | each also took `a1.txt` with `a[1].txt` | assume-unchanged and skip-worktree use `update-index`, which takes paths, not patterns (checked: only `a[1].txt` was marked) |

The `clean` case of F1 was found while fixing: `git clean -f -d -- 'new[1].txt'` printed `Removing new1.txt` and `Removing new[1].txt`, a permanent delete.

**Push dialog (decided by the owner after F8):** a push that deletes a remote branch now asks its own red question first, naming the branches;
Cancel is the default and no setting turns it off. A forced row in the same push is warned about in the same question.

Two older tests in `features/domain/remote/tests/remote.rs` delete on purpose; they now send `"confirmed": true`. Their expected results are unchanged.

The findings table below is the review as it was found (`d8b805a`).

## Confirmed by reading code only (not reproduced at review time)

| # | What can go wrong | Where | Evidence | What to do |
|---|---|---|---|---|
| F7 | A wrong password saved with "Remember" is replayed and never asked again | `crates/platform/src/credentials.rs:84-86` | `if let Some(saved) = self.store.get(prompt) { return Some(saved); }`; no product code calls `SecureStore::delete` | delete the entry when authentication fails |
| F8 | `remote.pushRefs` with `delete: true` deletes a remote branch without the core confirmation | `features/domain/remote/src/lib.rs` (`PushRefs`) | only `check_force(r.force, p.confirmed)?;`, nothing for `r.delete` | require `confirmed` for deletes, if the spec agrees |

## Test gap

At review time the 3,021 passing tests did not catch F1–F6 (each fix has added its test). For line staging, `diff-model/tests/apply_real_git.rs` covers forward (stage) patches.
Add a failing test per finding before fixing (`RULES.md` §5.11).
