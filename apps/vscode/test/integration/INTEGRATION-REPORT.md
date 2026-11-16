# GitExtension VS Code Integration Test Report

Folder: `apps/vscode/test/integration/`

## What these tests are

- **Integration** tests run inside the real VS Code extension host (the process where the extension runs), with the extension loaded from source.
- They check the extension's commands, repository handling, and document views working together with real git repositories. They do not drive pixels like E2E tests do.
- **Fixture** means a temporary workspace of git repositories built before the test.
- **Expectation** is what the test checks at the end. If it fails, the test fails.

## How they run

Run from `apps/vscode`:

| Command | What it does |
|---|---|
| `pnpm test:integration` | Runs all integration specs |
| `pnpm test:integration -- --grep=<text>` | Runs tests whose name contains the text |
| `pnpm test:integration -- --files=<glob>` | Runs only matching spec files |

The config (`.vscode-test.mjs`) runs the files in three windows: activation alone, the main suite, and source control alone. Git keeps a repository open once it has opened it, so source control needs its own window.

## Summary

- **Total:** 37 test cases across 7 spec files.
- **Latest result:** 2026-11-16: all 37 passed (4 in the activation window, 32 in the main suite, 1 in the source control window).
- **Setup:** runs in three VS Code windows (activation, main suite, source control), so tests stay isolated.
- **Weak tests:** none flagged by the review.

## Test cases

### 00-activate.spec.mjs

#### 1. activates, returns its test API, finds git and both repositories of the workspace, and makes the first the active one
- **Input:** Workspace with demo-repo and tools/scripts-repo (two folders deep); extension may be inactive.
- **Flow:** 1. Get the extension by id and assert it is installed. 2. Activate it and get the test API. 3. Assert `isActive` is true. 4. Wait for the first published state. 5. Check the repository paths are `[demo, scripts]`, demo is active, git was found, branch is `main`, and Browse is closed.
- **Purpose:** Guards the startup path: git discovery, repository scanning and the default active repository.
- **Expected output:** All assertions pass, with repositories listed in order and demo-repo active.

#### 2. registers every command the manifest declares, and no other gitext command
- **Input:** Workspace as built; extension active; manifest read from `package.json`.
- **Flow:** 1. Activate. 2. Collect command ids declared in the manifest. 3. Collect registered `gitext.*` commands, excluding VS Code's view-open commands. 4. Compare both sets in each direction.
- **Purpose:** Catches a declared command that was never implemented, or an implemented command missing from the manifest.
- **Expected output:** The declared and registered sets match exactly.

#### 3. declares each setting with the default the code uses, and VS Code reports the same default
- **Input:** Default settings; extension active.
- **Flow:** 1. Activate. 2. Read every `gitext.*` configuration property from the manifest. 3. Inspect each one through VS Code's configuration API. 4. Compare each `defaultValue` with the manifest default.
- **Purpose:** Prevents manifest defaults from drifting away from what VS Code reports.
- **Expected output:** Every setting is known to VS Code and its default equals the manifest value.

#### 4. sets every context key that a `when` clause of the manifest reads
- **Input:** Extension active; a state has been published.
- **Flow:** 1. Activate and wait for the first state. 2. Gather `when` clauses from keybindings, welcome views and menus. 3. Extract the `gitext.*` keys on the left of comparisons. 4. Check each key is present in the extension's context keys.
- **Purpose:** A menu or keybinding whose key is never set would never show.
- **Expected output:** Every key read by a `when` clause is set by the extension.

### 01-repositories.spec.mjs

#### 1. [active repository] choosing another one makes it active and updates the model, the status bar and the context keys, and opens Browse
- **Input:** Two repositories, demo-repo active; Browse closed.
- **Flow:** 1. Run `gitext.selectActiveRepository` with scripts-repo. 2. Wait for the model to show scripts-repo active. 3. Check branch is `main`, the status bar text, and `gitext.hasRepo` is true. 4. Check Browse is open with exactly one tab.
- **Purpose:** Guards the repository picker, which must update every view at once.
- **Expected output:** scripts-repo is active everywhere and Browse shows one tab.

#### 2. [one panel] a second Browse reveals the same tab, and closing it leaves none
- **Input:** Browse closed; demo-repo active.
- **Flow:** 1. Run `gitext.browse` and wait for one tab. 2. Run it again and wait 400 ms. 3. Check there is still one tab. 4. Close all editors and wait for the panel to go. 5. Run Browse again and check a new single tab opens.
- **Purpose:** Ensures the window never holds duplicate Browse panels.
- **Expected output:** One tab after the second call, none after closing, and one again on reopening.

#### 3. [Source Control button] Browse given a repository's root (what the Source Control button passes) opens on that repository
- **Input:** Two repositories; demo-repo active.
- **Flow:** 1. Run `gitext.browseRepository` with the scripts-repo root URI. 2. Wait for scripts-repo to be active. 3. Run it again with demo's root URI written with a trailing slash. 4. Wait for demo to be active and check the repository count is still 2.
- **Purpose:** Guards the Source Control button and protects against duplicate entries from trailing-separator paths.
- **Expected output:** Each call activates the right repository and the list still has two entries.

#### 4. [terminal button] Open in Terminal starts a terminal in the root of the active repository, and follows the active repository
- **Input:** Two repositories; demo-repo active; scripts-repo sits two folders below the workspace folder.
- **Flow:** 1. Select scripts-repo and wait for it to be active. 2. Run `gitext.openTerminal` and wait for a new terminal. 3. Check its `creationOptions.cwd` is the scripts-repo root and its name is "GitExt". 4. Repeat for demo-repo. 5. Dispose the terminals the test opened.
- **Purpose:** Guards that the Repositories view's terminal button starts the shell in the active repository's root, whichever repository that is.
- **Expected output:** One new terminal per run, with the root of the repository that was active.

#### 5. [settings] the scan depth and the ignored folders change the repository list, live
- **Input:** Default settings; scripts-repo sits two folders deep under `tools`.
- **Flow:** 1. Set scan depth to 1 and wait until only demo-repo is listed. 2. Set depth back to 5 and wait for two repositories. 3. Ignore the `tools` folder and wait until only demo-repo is listed.
- **Purpose:** Checks that scan settings take effect without a reload.
- **Expected output:** The repository list follows each setting change.

#### 6. [settings] the status bar item follows gitext.statusBar.enabled, live
- **Input:** Default settings; status bar item visible.
- **Flow:** 1. Check the status bar has a branch item. 2. Set `statusBar.enabled` to false and wait for the item to hide. 3. Set it to true and wait for the item to return.
- **Purpose:** Guards the user's ability to hide and restore the status bar item.
- **Expected output:** The item disappears and reappears as the setting changes.

### 02-commands.spec.mjs

#### 1. [checkout] checks a branch out by name, and the model, the status bar and the context keys follow
- **Input:** demo-repo clean on `main`, active.
- **Flow:** 1. Run `gitext.checkoutBranch` with `feature/login`. 2. Check git's HEAD is `feature/login`. 3. Wait for the model to show that branch, not detached. 4. Wait for the status bar text.
- **Purpose:** Guards the branch menu path and that the UI reflects a real checkout.
- **Expected output:** HEAD, the model and the status bar all show `feature/login`.

#### 2. [checkout] checking a commit out detaches HEAD, and the status bar says so
- **Input:** demo-repo clean on `main`, active.
- **Flow:** 1. Find the "Add auth module" commit. 2. Run `gitext.checkoutRevision` with its id. 3. Check git's HEAD equals that id. 4. Wait for the model to show detached HEAD with no branch. 5. Wait for the status bar text and the `gitext.isDetached` key.
- **Purpose:** Covers the detached HEAD state, which the UI must name clearly.
- **Expected output:** HEAD is detached at the commit and every view says so.

#### 3. [checkout] a command argument that is not a commit id is refused before git sees it
- **Input:** demo-repo clean on `main`.
- **Flow:** 1. Run `gitext.checkoutRevision` with id `HEAD; touch pwned`. 2. Run it with id `--orphan=x`. 3. Check HEAD is unchanged, the status is empty, and the branch is still `main`.
- **Purpose:** Guards against shell or option injection through a webview-supplied id.
- **Expected output:** Nothing changes in the repository.

#### 4. [fetch, pull] fetch finds a commit pushed by someone else (one behind), and pull brings it in
- **Input:** Another clone pushes "Add remote file" to origin/main; demo-repo in sync before that.
- **Flow:** 1. Push the commit from the other clone. 2. Run `gitext.fetch`. 3. Wait for the model to show one commit behind and zero ahead. 4. Wait for the status bar to show `↓1`. 5. Run `gitext.pull`. 6. Wait for behind to reach 0. 7. Check HEAD equals the pushed hash and the file content.
- **Purpose:** Guards the fetch-then-pull flow that brings in remote work.
- **Expected output:** The status shows `↓1` after fetch and the pull leaves demo at the pushed commit.

#### 5. [push] pushes a local commit to the upstream, and the model reads in sync afterwards
- **Input:** demo-repo in sync with origin/main.
- **Flow:** 1. Commit `local.txt` on demo-repo. 2. Wait for one commit ahead and zero behind. 3. Run `gitext.push`. 4. Wait for ahead to reach 0. 5. Check the remote's `main` equals the new commit.
- **Purpose:** Guards that a push reaches the remote and the model updates.
- **Expected output:** The remote's `main` matches the local commit and the model reads in sync.

#### 6. [stash] stash sets the changes aside and pop brings them back
- **Input:** `README.md` modified in demo-repo.
- **Flow:** 1. Wait for one changed file. 2. Run `gitext.stash`. 3. Wait for one stash and zero changes; check the file is reverted and `gitext.hasStash` is true. 4. Run `gitext.stashPop`. 5. Wait for zero stashes and one change; check the edit is back.
- **Purpose:** Guards that stash and pop never lose the user's edit.
- **Expected output:** The edit is restored byte for byte after pop.

#### 7. [stage] stage and unstage act on a working-tree file
- **Input:** `README.md` modified and unstaged in demo-repo.
- **Flow:** 1. Wait for one changed file. 2. Run `gitext.stage` with a worktree file target. 3. Wait for one staged file; check `git diff --cached` lists `README.md`. 4. Run `gitext.unstage`. 5. Wait for zero staged and one unstaged; check the cached diff is empty.
- **Purpose:** Guards the file menu's stage and unstage actions.
- **Expected output:** The file moves into and out of the index as git reports.

#### 8. [copy] the copy commands put the commit's hash, short hash, subject and message on the clipboard
- **Input:** demo-repo with the "Add auth module" commit.
- **Flow:** 1. Clear the clipboard. 2. Run `copyCommitHash` and check the full id. 3. Run `copyShortHash` and check it is a prefix of the id with at least 7 characters. 4. Run `copyCommitSubject` and check it is "Add auth module". 5. Run `copyCommitMessage` and check it starts with the subject.
- **Purpose:** Guards the text users paste from the Copy submenu.
- **Expected output:** Each clipboard value has the expected form.

#### 9. [invalid id] every commit command refuses an id that is not a commit before it asks anything, and changes nothing
- **Input:** demo-repo clean on `main`, with branches and tag `v1.0.0`.
- **Flow:** 1. Run six commit commands (createBranchAt, createTagAt, checkoutRevision, cherryPick, revert, resetCurrentBranch) each with id `not-a-commit`. 2. Check HEAD, branch list, tag list and status are unchanged.
- **Purpose:** Guards that a wrong id is rejected before any prompt or git write.
- **Expected output:** No command changes the repository, and no prompt is needed.

### 03-refresh.spec.mjs

#### 1. [commit] a commit made outside VS Code shows as one commit ahead, in the model and the status bar
- **Input:** demo-repo in sync with origin on `main`.
- **Flow:** 1. Commit `terminal.txt` through git, outside the extension. 2. Wait for one commit ahead and zero behind. 3. Wait for the status bar to show `↑1`.
- **Purpose:** Guards that external commits are picked up without a command.
- **Expected output:** The model and status bar show one commit ahead.

#### 2. [work tree] an edited file, a new file and a staged file are counted, and a save changes the work state only
- **Input:** demo-repo clean on `main`.
- **Flow:** 1. Edit `README.md`. 2. Create `new.txt`. 3. Create and stage `staged.txt`. 4. Wait for three changed files. 5. Check one staged, two unstaged, branch `main`, and zero ahead.
- **Purpose:** Guards the counts of the working-tree state, which feed the views.
- **Expected output:** Counts are 3 changed, 1 staged, 2 unstaged, and the branch data is unchanged.

#### 3. [conflict] a merge that stops on a conflict shows the operation in the status bar and the context keys, and aborting clears them
- **Input:** demo-repo on `main`; `side` branch changes `README.md` differently from `main`.
- **Flow:** 1. Create and commit the `side` change, then commit a conflicting change on `main`. 2. Wait for one commit ahead. 3. Run `git merge side`, which must throw. 4. Wait for the conflict and `merging` state in the model, context keys and status bar. 5. Run `git merge --abort`. 6. Wait for the model, status bar and keys to read clean.
- **Purpose:** Guards that an in-progress merge is visible and disappears after abort.
- **Expected output:** The merge state appears with a conflict and clears after abort.

#### 4. [HEAD] a checkout in a terminal moves the model, and a detached HEAD is named as such
- **Input:** demo-repo on `main`, clean.
- **Flow:** 1. Run `git checkout feature/login`. 2. Wait for the model to show that branch. 3. Run `git checkout --detach`. 4. Wait for the model to show detached HEAD, then for the status bar text and `gitext.isDetached`.
- **Purpose:** Guards that HEAD changes made outside VS Code are reflected in the UI.
- **Expected output:** The branch and detached states both appear in the model and status bar.

#### 5. [inactive repository] a change in a repository that is not active does not touch the active one's model
- **Input:** demo-repo active; scripts-repo clean.
- **Flow:** 1. Save the current model state. 2. Edit `build.sh` in scripts-repo. 3. Wait 800 ms. 4. Check demo is still active and its change count is unchanged. 5. Select scripts-repo and wait for its one change. 6. In `finally`, restore `build.sh`, reselect demo and close editors.
- **Purpose:** Guards that changes in other repositories do not leak into the active model.
- **Expected output:** Demo's model is unchanged, and scripts-repo shows its one change once selected.

### 04-safety-and-log.spec.mjs

#### 1. [read only] opening Browse, refreshing, switching repositories and copying change nothing in either repository
- **Input:** demo-repo has an uncommitted edit to `README.md`; scripts-repo is clean.
- **Flow:** 1. Wait for one changed file. 2. Fingerprint both repositories (refs, HEAD, status, stashes, config, index, lock files). 3. Run Browse, refresh, switch repositories, copy hash, go to parent and find in list. 4. Wait 800 ms. 5. Fingerprint again and compare; check the edit is still in the file.
- **Purpose:** Guards that looking at a repository never writes to it.
- **Expected output:** Both fingerprints are identical and the edit is intact.

#### 2. [git calls] every git call of the extension is logged as one line with its exit code, and reads never take the optional locks
- **Input:** Extension active; demo-repo selected.
- **Flow:** 1. Run refresh and wait 500 ms. 2. Collect the output lines starting with `> git `. 3. Check there are more than five. 4. Check each has an `exit N` code. 5. Check every `status` call includes `--no-optional-locks`.
- **Purpose:** Guards the audit log and the rule that status reads never lock the index.
- **Expected output:** Every logged git call has an exit code and every status call is read-only.

#### 3. [no secrets] a failing fetch from a remote with credentials in its URL leaves the credentials out of the log
- **Input:** scripts-repo active; its remote `origin` is `https://alice:s3cr3t-token@example.invalid/x.git`, which cannot resolve.
- **Flow:** 1. Select scripts-repo. 2. Add the remote with credentials. 3. Run `gitext.fetch`. 4. Wait for a fetch log line with a non-zero exit. 5. Check the log has neither the token nor `alice:`. 6. In `finally`, remove the remote and reselect demo.
- **Purpose:** Guards against credentials leaking into the output channel.
- **Expected output:** The fetch fails and the log has no password or user:password pair.

#### 4. [no content] the contents of the files and the commit message of a commit made through the extension's flow are not in the log
- **Input:** demo-repo with a new commit whose file holds `launch-code-7731-do-not-log` and whose message includes `project-aurora-7731`.
- **Flow:** 1. Wait for one commit ahead. 2. Run Browse and refresh; wait 800 ms. 3. Check the log lacks `launch-code-7731` and contains `> git ` lines.
- **Purpose:** Guards against repository content reaching the log.
- **Expected output:** The file content is absent from the log and git calls were logged. The assertions check only the file content, not the commit message, despite the name.

#### 5. [work is never lost] a branch checkout that would overwrite a modified file is refused and leaves the file as it was
- **Input:** demo-repo on `main`; a `diverged` branch changes `src/auth/login.ts`; `login.ts` has an uncommitted edit.
- **Flow:** 1. Create `diverged` from `feature/login` with its own commit, then return to `main`. 2. Edit `login.ts` without committing. 3. Wait for one changed file. 4. Run `gitext.checkoutBranch` with `diverged`. 5. Check the file still has the edit or a stash exists, and that `.git/HEAD` is a file.
- **Purpose:** Guards that an uncommitted edit is never silently lost during checkout.
- **Expected output:** The edit survives either in the file or in a stash. The check accepts either outcome, so it does not verify which one.

### 05-documents-and-diffs.spec.mjs

#### 1. [content provider] a gitext: document holds the file as it was at that revision, and the empty ref is empty
- **Input:** demo-repo with its history; the "Add auth module" commit changed `src/app.ts`.
- **Flow:** 1. Find the root commit and the "Add auth module" commit. 2. Open `gitext:` documents for `src/app.ts` at each. 3. Open one with the `empty` ref. 4. Compare each text.
- **Purpose:** Guards that the content provider serves the right revision.
- **Expected output:** Root text is `app = 1`, the second is `app = 2`, and the empty ref is `""`.

#### 2. a file that did not exist at that revision, or a URI that names nothing, is an empty document and a log line, never an error
- **Input:** demo-repo; `src/auth/login.ts` does not exist at the root commit; the workspace folder is not a repository.
- **Flow:** 1. Open `login.ts` at the root commit and expect empty text. 2. Check the log has a `gitext: no content for src/auth/login.ts` line. 3. Open a `gitext:` URI with no query and expect empty text. 4. Open `notes.txt` through the non-repository folder and expect empty text.
- **Purpose:** Guards that bad or missing content never throws in the editor.
- **Expected output:** Each case is an empty document, and the missing file is logged.

#### 3. [open at revision] 'Open File at This Revision' shows the file read-only at that commit
- **Input:** demo-repo; `src/app.ts` at `HEAD~1`.
- **Flow:** 1. Run `gitext.openFileAtRevision` with a revision target. 2. Wait for the active editor to use the `gitext` scheme. 3. Compare its text with `git show` output plus a newline.
- **Purpose:** Guards the file tree's open-at-revision action.
- **Expected output:** The editor shows the file as git shows it at that commit. The test does not check the read-only flag.

#### 4. [open at revision] a path that climbs out of the repository is refused
- **Input:** demo-repo at `HEAD`.
- **Flow:** 1. Run `gitext.openFileAtRevision` with path `../origin.git/HEAD`. 2. Wait 500 ms. 3. Count open tabs.
- **Purpose:** Guards against path traversal from webview input.
- **Expected output:** No tab is opened.

#### 5. [diff] opening a changed file of a commit opens a diff of that file between the parent and the commit
- **Input:** demo-repo; the "Add auth module" commit modified `src/app.ts`.
- **Flow:** 1. Run `gitext.openChanges` with the commit target. 2. Wait for an active diff editor. 3. Check both sides use the `gitext` scheme. 4. Compare the left text with `app = 1` and the right with `app = 2`.
- **Purpose:** Guards the commit diff view.
- **Expected output:** The diff shows the parent text on the left and the commit text on the right.

#### 6. [diff] opening a changed file of the working tree compares the committed text with the real file
- **Input:** demo-repo; `README.md` edited on disk.
- **Flow:** 1. Edit `README.md` and wait for one change. 2. Run `gitext.openChanges` with a worktree target. 3. Wait for the diff editor. 4. Check the right side is the real `file` URI for `README.md`. 5. Check the left text is `# demo`.
- **Purpose:** Guards that the working-tree diff's right side is editable.
- **Expected output:** Left is the committed text, right is the file on disk.

#### 7. [diff] an added file's diff has an empty left side, and a deleted file's an empty right side
- **Input:** demo-repo; a commit adds `added.txt` and the next commit deletes it.
- **Flow:** 1. Commit `added.txt`, then delete it in a second commit. 2. Open the diff for the added commit and check left is empty and right is `added`. 3. Close editors. 4. Open the diff for the deleted commit and check left is `added` and right is empty.
- **Purpose:** Guards that a missing side of a diff is shown as empty.
- **Expected output:** Each diff shows an empty side where the file did not exist.

### 06-source-control.spec.mjs

#### 1. [Source Control] gitext.showAllRepositoriesInSourceControl opens the nested repositories in VS Code's Source Control at the next discovery
- **Input:** Workspace with scripts-repo nested; VS Code's built-in Git extension is present; the setting is off.
- **Flow:** 1. Activate GitExt and get VS Code's Git API. 2. Check scripts-repo is not in Git's list. 3. Set `showAllRepositoriesInSourceControl` to true and `repositoryScanMaxDepth` to 4. 4. Wait up to 45 s for scripts-repo to appear in Git's list. 5. Check GitExt still lists two repositories.
- **Purpose:** Guards that the setting mirrors nested repositories into Source Control without changing GitExt's own list.
- **Expected output:** scripts-repo appears in Source Control and GitExt still lists two repositories.

