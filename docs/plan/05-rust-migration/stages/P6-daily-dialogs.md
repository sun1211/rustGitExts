# P6 · Daily-work dialogs (macOS, classic skin)

**Goal:** a user can do daily git work in the Rust app:

- commit with file, hunk and line staging;
- create, check out, rename and delete branches and tags;
- stash;
- fetch, pull, push and clone, with credential prompts;
- watch progress in the process dialog.

Every dialog follows the shared dialog rules. The daily user flows of `$SRC` pass 3 runs in a row.

**Read first:** `../ARCHITECTURE.md` §7.3, §9.4 (operation pipeline), §12 (safety policies); P5's "Recipe for every
UI step" (it applies here too). `$SRC` UI paths are under `apps/desktop/src/renderer/`, and E2E files are under
`apps/desktop/e2e/`.

**Splitting a `$SRC` suite across steps:**

- The Rust file has the same name as the `$SRC` suite and one `mod` per `describe` block.
- A step ports the `describe` blocks and cases named in its row.
- Its "Done when" runs them with `--filter <mod>`.

## Dialog list of this phase (16 of the 64)

| `$SRC` component | File | Rust feature `ui` | Step |
|---|---|---|---|
| `AlertDialog`, `ConfirmDialog`, `PromptDialog` | `dialogs/basic-dialogs.tsx` | `crates/shell` (basic dialogs) | P6-01 |
| `OperationDialog` | `dialogs/dialog-kit.tsx` | `features/domain/operations` | P6-01 |
| `ProcessDialog`, `ClassicProcessDialog` | `dialogs/basic-dialogs.tsx` | `features/domain/operations` | P6-02 |
| credential prompt | `credential-prompt-modal.tsx` | `features/domain/remote` | P6-02 |
| `CommitDialog`, `CommitTemplatesDialog` | `dialogs/commit-dialog.tsx`, `commit-templates.tsx` | `features/domain/commit` | P6-03 |
| `CreateBranchDialog`, `CheckoutBranchDialog`, `RenameBranchDialog`, `DeleteBranchDialog`, `DeleteRemoteBranchDialog` | `dialogs/branch-dialogs.tsx` | `features/domain/branches` | P6-04 |
| `CreateTagDialog`, `DeleteTagDialog` | `dialogs/tag-dialogs.tsx` | `features/domain/branches` | P6-04 |
| `CheckoutRevisionDialog` | `dialogs/revision-dialogs.tsx` | `features/domain/branches` | P6-04 |
| `StashDialog` | `dialogs/stash-patch-dialogs.tsx` | `features/domain/stash` | P6-05 |
| `PullDialog`, `PushDialog`, `CloneDialog`, `RemotesDialog` | `dialogs/remote-dialogs.tsx` (960 lines) | `features/domain/remote` | P6-06 |

## Steps

| Step | Do | Port from (`$SRC`) | Tests (port) | Done when |
|---|---|---|---|---|
| P6-01 | Dialog base, enforced once in ui-kit `Modal` and tested on 3 different dialogs: modal (dims and blocks the window behind), Escape closes only the top dialog, focus starts in the first field, Enter submits, OK disabled while required input is missing, failure keeps the dialog open with git's message inline and the input kept, every input has an accessible name, a destructive confirmation focuses Cancel. Alert/Confirm/Prompt; "don't ask again" confirmation suppression (`confirm-suppression.ts`) wired to the `Confirmations` settings; `OperationDialog` (running state, cancel) | `dialogs/{basic-dialogs,dialog-kit,confirm-suppression,process-state}.tsx/ts` | E2E `app-dialogs` › "rules every dialog follows" (8 cases; the "cleanup ▸ confirm" stacked case waits for P7-02) | `cargo xtask e2e --suite app_dialogs --filter rules_every_dialog_follows --repeat 3` → 7/7 ported cases pass |
| P6-02 | Process dialog (classic + modern): live output, progress from the parser, Show details, cancel (kills the process tree), result state, auto-close setting; credential prompt (title from URL, password/passphrase, remember choice) driven by `remote` `AwaitingUser{Credential}` | `dialogs/{basic-dialogs,progress-title,credential-prompt-title}.tsx/ts`, `credential-prompt-modal.tsx` | E2E `credentials` 3, `credential-helper` 4, `tools-dialogs` › "Worktrees, submodules, sparse checkout, reflog and the process window" › case "the process window's Show details toggle…" (1); unit `progress-title` 3, `credential-prompt-title` 2 | `cargo xtask e2e --suite credentials --suite credential_helper --repeat 3` → 7/7; the process-window case passes |
| P6-03 | Commit dialog: unstaged/staged lists, stage/unstage by file, hunk and **line** (diff viewer gutter checkboxes), discard, amend (+ Reset author, Reset soft), sign-off, author, `--no-verify`, subject counter, status strip (author, branch), commit templates (add/edit/choose), previous messages, Commit & push, stash staged, reset all changes, conflict state with "Solve merge conflicts" (opens the resolver from P7-01, so that case waits) | `dialogs/{commit-dialog,commit-templates}.tsx` (871 lines) | E2E `commit` **8**; `tools-dialogs` › "Commit dialog extras" (6 cases) and › "Commit dialog during a merge" (1, after P7-01) | `cargo xtask e2e --suite commit --suite tools_dialogs --filter commit_dialog_extras --repeat 3` → 14/14 |
| P6-04 | Branch dialogs: create (+ orphan, checkout after), checkout (local-changes action: merge / reset / stash / don't change; auto-stash pop with conflicts shown), rename, delete (merged/unmerged, current and worktree branch refused, force + confirm), delete remote branch; tag create (annotated/lightweight, message, sign) and delete (+ remote); checkout revision | `dialogs/{branch-dialogs,tag-dialogs,revision-dialogs}.tsx`, `branch-names.ts` | E2E `branches-tags` 10, `branch-checkout-external` 1, `revision-dialogs` › "Tags" and › "Checkout revision and checkout branch" | `cargo xtask e2e --suite branches_tags --suite branch_checkout_external --suite revision_dialogs --filter tags --filter checkout_revision_and_checkout_branch --repeat 3` → all ported cases pass |
| P6-05 | Stash dialog: list, preview diff of the selected stash, save (message, include untracked, keep index), apply, pop, drop (confirm), create branch from stash | `dialogs/stash-patch-dialogs.tsx` (`StashDialog`) | E2E `revision-dialogs` › "Stash dialog" | `cargo xtask e2e --suite revision_dialogs --filter stash_dialog --repeat 3` → pass |
| P6-06 | Pull (merge/rebase/fetch only, remote + branch, prune, tags, local-changes action), Push (branch mapping, tags, force-with-lease by default, plain force only after confirmation, push multiple, set upstream), Clone (URL, destination, branch, depth, recurse submodules), Remotes (add, rename, remove, URL, separate push URL, colour, prune, default pull behaviour per branch) | `dialogs/remote-dialogs.tsx` | E2E `remote` 8, `remote-dialogs` 29, `tools-dialogs` › "Remotes dialog: push URL and default pull behavior" (2) | `cargo xtask e2e --suite remote --suite remote_dialogs --suite tools_dialogs --filter remotes_dialog --repeat 3` → 39/39 |
| P6-07 | Daily user flows across the whole app (clone → branch → commit → push → amend → force-with-lease → merge → tag → stash → close/reopen) | `e2e/user-flows.test.ts` | E2E `user-flows` cases 1, 2, 3, 4, 5, 8, 12 (7 cases). Cases 6, 7, 9, 11 → P7-01; case 10 → P7-02 (weak in `$SRC`: its recovery check is missing; port it strong) | `cargo xtask e2e --suite user_flows --repeat 3` → 7/7 ported cases pass 3× |

## Phase done result

- [ ] 16 dialogs built. Each one passes its cases, and the dialog rules hold on 3 different dialogs.
- [ ] Suites green 3×: `credentials`, `credential_helper`, `commit`, `branches_tags`, `branch_checkout_external`,
  `remote`, `remote_dialogs`, plus the named `describe` blocks of `app_dialogs`, `tools_dialogs`,
  `revision_dialogs`, and 7/12 of `user_flows`.
- [ ] Unit: `progress-title` 3 + `credential-prompt-title` 2 ported.
- [ ] Safety visible in the UI: plain force push, unmerged branch delete and stash drop each need confirmation (E2E
  cases red-checked by removing the confirmation).
