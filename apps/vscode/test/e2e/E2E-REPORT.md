# GitExtension VS Code E2E Test Report

Folder: `apps/vscode/test/e2e/`

## What these tests are

- **E2E (end-to-end)** tests start the real VS Code application with the GitExtension extension installed, then drive the real UI with Playwright.
- **Fixture** means test data prepared before a test, such as a temporary git repository with known commits.
- **Expectation** is what the test checks at the end. If it fails, the test fails.
- Tests in `specs/` run in order. Each spec file prepares its own repositories and cleans them up.

## How they run

Run from `apps/vscode`:

| Command | What it does |
|---|---|
| `pnpm test:e2e` | Runs every spec in `test/e2e/specs/` |
| `pnpm test:e2e -- --spec=<name>` | Runs one spec file |
| `pnpm test:e2e -- --grep=<text>` | Runs tests whose name contains the text |
| `pnpm test:e2e -- --visual` | Adds the screenshot comparisons (`07-visual`) |
| `pnpm test:e2e -- --vsix` | Adds the installed-VSIX suite (`06-vsix`) |

VS Code is found through `GITEXT_VSCODE_PATH`, then an installed copy. VS Code 1.101 or newer is required.

Shared helpers live in `test/e2e/lib/harness.mjs` (launches VS Code, opens the GitExtension view, runs commands, reads git state) and `test/support/repos.mjs` (builds the demo repositories).

## Summary

- **Total:** 64 test cases across 8 spec files.
- **Latest result:** 2026-11-17, after moving search into the toolbar's filter field (Aa / ab / .* / Smart toggles): `02-browse` 13/13 passed (re-run after adding the toggle tooltip checks) and `07-visual` 6/6 passed against the existing baselines (VS Code on macOS). On 2026-11-16, after moving the Repositories view into Source Control and adding the terminal buttons: `01-repositories` 15/15 passed, `05-workbench` 13/13 passed. The other specs were not re-run for these changes.
- **Opt-in suites:** `06-vsix` needs `--vsix`; `07-visual` needs `--visual`. Without those flags they are skipped.
- **Weak tests to review:**
  - Two test names say more than their bodies check.
  - The "Show Output" test does not open "Show Command Log".
  - The theme-loop test runs three times, so one failure may repeat.

## Test cases

### 00-smoke.spec.mjs

#### 1. the extension finds the repositories of the workspace, the nested one included, and makes the first the active one
- **Input:** Workspace with demo-repo at the root and scripts-repo nested at tools/scripts-repo.
- **Flow:**
  1. Read the extension state.
  2. Compare the discovered repository names with demo-repo and scripts-repo.
  3. Check the active repository and the gitext.hasRepo and gitext.repoCount context keys.
- **Purpose:** Guards discovery of nested repositories and the default active repository.
- **Expected output:** Names are exactly demo-repo then scripts-repo, demo-repo is active, hasRepo is true and repoCount is 2.

#### 2. Browse opens as a tab and lists the commits of the demo repository, newest first
- **Input:** demo-repo on main with its full history (including the merge), no uncommitted changes.
- **Flow:**
  1. Open Browse.
  2. Read the row ids in the grid.
  3. Compare the commit rows with `git log --topo-order` of main.
  4. Check that the extension reports an open Browse panel, and take a screenshot.
- **Purpose:** Guards that the grid shows the complete, correctly ordered history of the active repository.
- **Expected output:** Commit rows match the start of the git log, there are at least four, and browseOpen is true.

#### 3. the status bar shows the checked-out branch of the active repository
- **Input:** demo-repo checked out on main and in sync with origin; two repositories in the workspace.
- **Flow:**
  1. Wait until the real status bar text includes "main".
  2. Read the host's status bar item.
  3. Check the item text and the real status bar text.
- **Purpose:** Guards that the branch is shown, with the repository name prefix when several repositories exist.
- **Expected output:** Host item is exactly "$(git-branch) demo-repo · main", and the real status bar shows "demo-repo · main".

### 01-repositories.spec.mjs

#### 1. the Repositories view lists every repository with the active one marked, and choosing a row makes it active and opens Browse on it
- **Input:** Two repositories, demo-repo active, scripts-repo second in the list.
- **Flow:**
  1. Reveal the GitExt Repositories view in Source Control and wait for two tree rows in that pane.
  2. Check the names, the active marker, and that the second row's tooltip is the scripts-repo path.
  3. Click scripts-repo and wait for it to become active with Browse open.
  4. Wait for the grid to show scripts-repo's history and check the toolbar branch includes "main".
  5. Check the active marker moved, and take a screenshot.
- **Purpose:** Guards the Repositories tree, its marker, and that choosing a repository switches the model and Browse together.
- **Expected output:** Rows read demo-repo (active) then scripts-repo; after the click scripts-repo is active, Browse is open on its history, and the marker has moved.

#### 2. Select Active Repository… from the palette lists the repositories with their folders, and the status bar follows the choice
- **Input:** scripts-repo is active (left by test 1); both repositories are listed.
- **Flow:**
  1. Run "GitExt: Select Active Repository" from the palette.
  2. Read the quick pick rows and check that one row has demo-repo and its path.
  3. Type "demo" and press Enter.
  4. Wait for demo-repo to become active, the status bar to read "demo-repo · main", and the grid to show demo-repo's history.
- **Purpose:** Guards that the quick pick shows folders and that choosing a repository updates the status bar and Browse.
- **Expected output:** Two rows, one naming demo-repo with its path; demo-repo becomes active and the status bar and grid follow.

#### 3. the active repository's commits stay in step when it changes: the context keys follow the model
- **Input:** demo-repo active and clean.
- **Flow:**
  1. Read the context keys from the extension state.
  2. Check gitFound and hasRepo are true.
  3. Check repoState is "clean", hasConflicts and hasStash are false, and isDetached is false.
- **Purpose:** Guards the context keys that the manifest's menu `when` clauses read. The name mentions commits, but the body checks only context keys.
- **Expected output:** gitFound and hasRepo are true; repoState is "clean"; hasConflicts, hasStash and isDetached are false.

#### 4. Open Repository… takes a folder in VS Code's picker: a folder of repositories offers them in a multi-select, and a folder with none is refused
- **Input:** A projects folder outside the workspace holding two new repositories (alpha, beta), and an empty plain folder.
- **Flow:**
  1. Close editors and run "GitExt: Open Repository".
  2. Pick the projects folder and check that the multi-select offers alpha and beta.
  3. Uncheck beta and click OK.
  4. Wait for alpha to become active; check three repositories, Browse open, and the grid showing alpha's history.
  5. Run Open Repository again and pick the plain folder; wait for the "is not a git repository" notification.
  6. Check the active repository did not change, then close editors.
- **Purpose:** Guards adding repositories through the picker, choosing a subset, and refusing a folder with none.
- **Expected output:** Only alpha is added and made active, Browse opens on it, and the plain folder shows the error and changes nothing.

#### 5. a repository opened by hand stays in the list when discovery runs again
- **Input:** alpha was added by test 4; scan depth is 5.
- **Flow:**
  1. Read the repository names and check alpha is present.
  2. Set gitext.repositoryScanMaxDepth to 4 and wait a fixed 1.2 seconds.
  3. Read the names again.
  4. In `finally`, restore the depth to 5.
- **Purpose:** Guards that a manually opened repository is not dropped when discovery re-runs after a settings change. The fixed wait is not a poll, so a slow re-scan could go unseen.
- **Expected output:** After the change the list still contains alpha and demo-repo.

#### 6. the scan depth and the ignored folders change the repository list live
- **Input:** demo-repo at the root and scripts-repo two folders deep under tools; the list is expected to hold only these two.
- **Flow:**
  1. Check the list is "demo-repo,scripts-repo".
  2. Set scan depth to 1 and wait for only demo-repo.
  3. Set scan depth to 5 and wait for both again.
  4. Set ignored folders to ["tools"] and wait for only demo-repo.
  5. In `finally`, reset depth to 5 and ignored folders to ["node_modules"]; wait for both repositories.
- **Purpose:** Guards that the scan depth and ignored folder settings re-filter the list live.
- **Expected output:** Each setting change updates the list within 15 seconds as described, and the defaults are restored.

#### 7. the status bar item can be switched off and on in the settings, live
- **Input:** The status bar item shows "demo-repo · main".
- **Flow:**
  1. Check the host status bar item exists.
  2. Set gitext.statusBar.enabled to false.
  3. Wait for the host item to disappear and for the real status bar to lose "demo-repo · main".
  4. In `finally`, set the setting back to true and wait for the item to return.
- **Purpose:** Guards that the status bar toggle takes effect live in both directions.
- **Expected output:** The item hides and then returns, and the real status bar follows.

#### 8. the Repositories view explains that there is no repository and offers to open one
- **Input:** A window opened on a folder with one text file and no git repository.
- **Flow:**
  1. Check there are no repositories, no active repository, hasRepo is false, gitFound is true, and no status bar branch item.
  2. Open the GitExt view and wait for the welcome text "No git repository was found in this workspace."
  3. Check an "Open repository" link or button exists, and take a screenshot.
- **Purpose:** Guards the empty state of the Repositories view in a window with no repository.
- **Expected output:** All the checks hold and the welcome text and the open action are shown.

#### 9. Browse says there is no repository, and its button starts the folder picker
- **Input:** The same folder with no repository.
- **Flow:**
  1. Run "gitext.browse" and wait for the "No git repository" text in the Browse panel.
  2. Click the "Open Repository…" button and wait for the quick input.
  3. Press Escape and wait for the picker to close.
  4. Check no repository was added, then close editors.
- **Purpose:** Guards the empty Browse screen, its button, and that cancelling the picker adds nothing.
- **Expected output:** The empty-state text appears, the picker opens and closes, and the repository count stays 0.

#### 10. a command that needs a repository says so instead of failing silently
- **Input:** The folder with no repository.
- **Flow:**
  1. Clear all notifications.
  2. Run "gitext.fetch".
  3. Wait for the notification "open a git repository first", then clear notifications.
- **Purpose:** Guards that repository-dependent commands explain the problem instead of doing nothing.
- **Expected output:** The notification "open a git repository first" appears.

#### 11. the extension says git was not found, in the view, in a message and on the Browse screen, and the commands keep working
- **Input:** gitext.git.path points to "/definitely/not/git"; the window does not wait for ready; notifications are kept.
- **Flow:**
  1. Wait for gitFound to be false, then for the "not a working git executable" notification.
  2. Open the GitExt view and wait for the "git was not found" welcome text.
  3. Run "gitext.browse" and wait for the same text on the Browse screen.
  4. Click "Open settings" and wait for the Settings editor; take a screenshot and close editors.
  5. Clear notifications, run "gitext.fetch", and wait for "open a git repository first".
  6. Check the extension log does not mention "password".
- **Purpose:** Guards the git-not-found message in every place it is shown, that commands still respond, and that the log does not leak credentials.
- **Expected output:** Each message and screen appears as described, and the log has no "password" entry.

### 02-browse.spec.mjs

#### 1. Browse opens with the checked-out commit selected and its details closed, and a click on a commit opens the details
- **Input:** demo-repo on main with HEAD at the merge commit; no uncommitted changes.
- **Flow:**
  1. Open Browse and wait for the HEAD row to be selected.
  2. Check the details pane is not open.
  3. Wait for the reopen-details button, then click the "Add auth module" row.
  4. Wait for the details pane and check it shows that commit's short hash.
- **Purpose:** Guards the HEAD jump on open and that details stay closed until the person asks.
- **Expected output:** The selected row is HEAD, no details pane appears before the click, and after it the hash shown is that of "Add auth module".

#### 2. the details pane shows the message, author, parents, children, the branches and tags that contain the commit, and the changed files
- **Input:** The Browse panel from test 1, with "Add auth module" selected.
- **Flow:**
  1. Read the message and check it has the subject and the body line.
  2. Check the author "A. Kim" is shown and the parent's short hash is shown.
  3. Check the children include the "Login form" and "Bump changelog" hashes.
  4. Check the branches include feature/login and the tags include v1.0.0.
  5. List the changed-file rows and check them, then take a screenshot.
- **Purpose:** Guards the full content of the commit details pane.
- **Expected output:** All details are present and the changed files are exactly src/app.ts and src/auth/login.ts.

#### 3. selecting a commit tells the host, so a palette command with no argument acts on it
- **Input:** Browse open on demo-repo; the clipboard is cleared first.
- **Flow:**
  1. Click the "Bump changelog" row and wait for the host to report it as the selection.
  2. Clear the clipboard and run "gitext.copyCommitHash" with no argument.
  3. Wait for the clipboard to hold that hash.
  4. Run "gitext.copyCommitSubject" and wait for the clipboard to read "Bump changelog".
- **Purpose:** Guards the channel from the webview selection to host commands.
- **Expected output:** The clipboard receives the full hash, then the subject.

#### 4. Shift extends the selection over a range and Cmd/Ctrl toggles one commit; the host sees all of them, and Copy takes them one per line
- **Input:** Browse open on demo-repo with its commits in grid order.
- **Flow:**
  1. Click the first commit row, then Shift-click the third.
  2. Wait for three rows selected and for the host to see three.
  3. Copy the hashes and wait for three lines on the clipboard.
  4. Cmd-click (Ctrl on other systems) the second row to toggle it out.
  5. Click the fourth row, leaving only it selected.
- **Purpose:** Guards range and toggle multi-selection, and that the host receives the whole selection.
- **Expected output:** Selections match each step, and the clipboard has three hashes.

#### 5. the arrow keys move the selection through the grid
- **Input:** Browse open with several commits, the grid focused.
- **Flow:**
  1. Click the second commit row.
  2. Press ArrowDown and wait for the third row to be selected.
  3. Press ArrowUp twice and wait for the first row.
- **Purpose:** Guards keyboard navigation in the grid.
- **Expected output:** The selection moves down one row and up two rows.

#### 6. filtering by text keeps the matching commits, says so when none match, and the Clear button brings the list back
- **Input:** Browse open with the full history.
- **Flow:**
  1. Record the full list of commit rows.
  2. Open the search box and type "auth"; wait for only "Add auth module" to remain.
  3. Fill the box with "zzz-nothing-matches" and wait for the empty-filter message.
  4. Check there are no commit rows.
  5. Click "Clear Filter" and wait for the full list.
- **Purpose:** Guards text filtering, the empty-result message, and clearing the filter.
- **Expected output:** Each step shows the expected rows, and the full list returns.

#### 7. the field's Aa, ab, .* and Smart toggles narrow the filter, and Smart lists ranked hits above the grid and selects the one picked
- **Input:** The demo repository; "Add auth module" is the only commit whose message mentions "auth".
- **Flow:**
  1. Read the tooltips of the four toggles. Type "AUTH" in the toolbar field, then turn Match case on and off.
  2. Type "aut", then turn Whole word on and off.
  3. Type "^Add au" (no match as text), then turn Regex on; then type the half-written "(Add", read the error banner, clear the field and turn Regex off.
  4. Type "auth" and turn Smart on; read the hits above the grid and check the grid still holds every commit and Regex is disabled.
  5. Press Enter, then Escape, then turn Smart off.
- **Purpose:** Guards that the one filter field carries the search options: case is ignored by default, Whole word and Regex change what git matches, and Smart searches without narrowing the grid.
- **Expected output:** The tooltips read "Match case", "Match whole word", "Use regular expression" and start "Smart search". "AUTH" keeps only "Add auth module" and Match case empties the list; "aut" matches and Whole word empties it; "^Add au" empties the list until Regex is on, and a half-written "(Add" shows the error banner naming the regular expression; in Smart mode the first hit is "Add auth module", the grid is unchanged, Enter selects that commit, Escape empties the field and closes the list, and Smart stays on until switched off.

#### 8. the branch menu lists local and remote branches, and choosing one checks it out
- **Input:** demo-repo on main, with feature/login and origin/main present.
- **Flow:**
  1. Click the branch pill to open its menu.
  2. Check the menu contains feature/login, main, origin/main, "New Branch…" and "Checkout…".
  3. Click feature/login and wait for the model to report that branch.
  4. Check git is on feature/login and the pill shows it.
  5. Check out main with git and wait for the model to report main.
- **Purpose:** Guards the branch picker's contents and checkout from Browse.
- **Expected output:** All menu entries are present, and checkout changes the branch in git and in the pill.

#### 9. a changed file in the working tree gets its own row, a staged one another, and a file's row opens a diff in the editor area
- **Input:** demo-repo on main; README.md edited, and staged.txt created and staged.
- **Flow:**
  1. Wait for the "Uncommitted changes" row and the "Staged changes" row.
  2. Check the unstaged row says "1 file" and the staged row is named.
  3. Click the working-tree row and wait for the README.md file row.
  4. Double-click README.md and wait for a diff editor with a README.md tab; take a screenshot.
  5. Close editors, hard-reset and clean demo-repo, and wait for the working-tree rows to disappear.
- **Purpose:** Guards the working-tree and index rows and opening a working-tree diff.
- **Expected output:** Both rows and their labels are as described and the diff tab opens. The reset and clean run only if the checks pass, so a failure can leave the repository changed.

#### 10. a commit's changed file opens a read-only diff of the two revisions, and the editor title offers Open File
- **Input:** demo-repo; "Add auth module" changed src/app.ts.
- **Flow:**
  1. Open Browse and click the "Add auth module" row.
  2. Double-click the src/app.ts file row.
  3. Wait for a diff editor showing "app = 1" on one side and "app = 2" on the other.
  4. Check the editor title has an "Open File" action; take a screenshot and close editors.
- **Purpose:** Guards the commit-to-commit diff and its title action. The name says read-only, but the body does not check that.
- **Expected output:** Both revisions' text is shown and the Open File action exists.

#### 11. find in the list (Cmd/Ctrl+F) opens the find bar inside the panel and selects the commit that matches
- **Input:** Browse open with the full history.
- **Flow:**
  1. Open Browse and click the first commit row.
  2. Press Cmd/Ctrl+F and wait for the find bar.
  3. Click the find field, type "changelog", and press Enter.
  4. Wait for "Bump changelog" to be selected.
  5. Press Escape and wait for the find bar to close.
- **Purpose:** Guards the find shortcut inside the panel and its selection of the match.
- **Expected output:** The matching commit is selected and the find bar opens and closes.

#### 12. every commit row carries the data the native context menu needs: its id, and the section the manifest's menu entries are scoped to
- **Input:** The Browse panel from test 10.
- **Flow:**
  1. Read the data-vscode-context attribute of the "Add auth module" row.
  2. Check its id is that commit and its webviewSection is "grid.commit".
  3. Check preventDefaultContextMenuItems is true.
- **Purpose:** Guards the context menu wiring, since the native menu cannot be clicked in a test.
- **Expected output:** The id, the section, and the suppression flag are as described.

### 03-operations.spec.mjs

#### 1. Checkout Branch… lists the branches with their kind, checks the chosen one out, and the status bar item opens the same list
- **Input:** demo-repo on main with feature/login and origin/main.
- **Flow:**
  1. Run "GitExt: Checkout Branch" and check the rows "feature/login", "main, current", "origin/main, remote".
  2. Type "feature" and press Enter; wait for feature/login and git to confirm it.
  3. Wait for the status bar to read "demo-repo · feature/login".
  4. Click that status bar item, type "main", and press Enter; wait for main.
  5. Cleanup restores the demo repository.
- **Purpose:** Guards the branch list labels, checkout, and that the status bar item runs the same command.
- **Expected output:** Rows match exactly, the checkout succeeds from both entry points.

#### 2. Create Branch… asks for a name, explains why a bad one is refused, and creates and checks out a good one
- **Input:** demo-repo on main, clean.
- **Flow:**
  1. Run "GitExt: Create Branch" and wait for the input box.
  2. Type "bad name" and wait for a message; check the message does not say "undefined".
  3. Press Enter; check the box stays open and no "bad name" branch exists.
  4. Select all, type "topic/new-work", and press Enter.
  5. Wait for that branch to be checked out and confirm it points at main's HEAD.
  6. Cleanup restores the demo repository.
- **Purpose:** Guards branch name validation with a reason, and creating a branch from HEAD.
- **Expected output:** The bad name is refused with a readable message, and the good name is created and checked out.

#### 3. Commit… preselects every change when nothing is staged, asks for a message (and insists on one), and commits exactly the chosen files
- **Input:** README.md edited and notes.txt new; nothing staged.
- **Flow:**
  1. Wait for two changed files.
  2. Run "GitExt: Commit…" and wait for the file picker.
  3. Check both rows are pre-checked.
  4. Uncheck notes.txt and click OK.
  5. Press Enter on the empty message box and wait for "A commit message is required".
  6. Type a message and press Enter; wait for one changed file to remain.
  7. Check the commit subject, that the commit holds only README.md, and that notes.txt is still untracked.
  8. Cleanup restores the demo repository.
- **Purpose:** Guards pre-selection, the required message, and committing only the chosen files.
- **Expected output:** Every check holds and the unchosen file is left untouched.

#### 4. Commit… preselects only what is staged, when something is
- **Input:** staged.txt is staged; README.md is edited but not staged.
- **Flow:**
  1. Wait for one staged and two changed files.
  2. Run "GitExt: Commit…" and wait for the file picker.
  3. Check there are two rows and only staged.txt is checked.
  4. Press Escape and wait.
  5. Check the status shows two lines and staged.txt is still the only staged file.
  6. Cleanup restores the demo repository.
- **Purpose:** Guards that an existing index is respected, and that cancelling leaves it unchanged.
- **Expected output:** Only staged.txt is pre-checked and the index is unchanged after cancel.

#### 5. Amend Last Commit… offers the previous message and rewrites the commit, not adding a new one
- **Input:** demo-repo with the merge commit as HEAD and no changes.
- **Flow:**
  1. Record the commit count.
  2. Run "GitExt: Amend Last Commit" and wait for the "Amend commit" box.
  3. Check the box starts with "Merge branch 'feature/login'".
  4. Select all, type "Merge feature/login (reworded)", and press Enter.
  5. Wait for the new subject; check the commit count is unchanged.
  6. Cleanup restores the demo repository.
- **Purpose:** Guards amend pre-filling and rewriting HEAD rather than adding a commit.
- **Expected output:** The box starts with the old message, the subject changes, and the count is the same.

#### 6. Fetch shows a commit pushed by someone else as one behind, Pull brings it in, and Push publishes a local commit
- **Input:** Another clone pushes a commit to origin/main; demo-repo is in sync with origin.
- **Flow:**
  1. Push a commit from another clone to origin main.
  2. Run "GitExt: Fetch" and wait for behind = 1 and "↓1" in the status bar.
  3. Run "GitExt: Pull (Merge)" and wait for behind = 0; check HEAD is the pushed commit.
  4. Commit local.txt and wait for ahead = 1.
  5. Run "GitExt: Push" and wait for ahead = 0; check the remote main is the local commit.
  6. Cleanup restores the demo repository and the remote.
- **Purpose:** Guards fetch counts, pull and push against a real remote.
- **Expected output:** Counts and HEAD move as described, and the remote receives the local commit.

#### 7. a push the remote refuses changes nothing and says why; Force with Lease asks first, Cancel changes nothing, and Confirm replaces the remote branch
- **Input:** demo-repo's last pushed commit is amended locally, so the branches have diverged (ahead 1, behind 1).
- **Flow:**
  1. Wait for the diverged state.
  2. Run "GitExt: Push" and wait for a "rejected" notification; check the remote is unchanged.
  3. Clear notifications and run "GitExt: Push (Force with Lease)".
  4. Check the dialog title, buttons "Cancel" and "Push (Force with Lease)", and its detail text.
  5. Press Cancel; check the remote is unchanged.
  6. Run it again and press "Push (Force with Lease)"; wait for the remote main to be the amended commit.
  7. Cleanup restores the demo repository and the remote.
- **Purpose:** Guards refusal of a non-fast-forward push and the confirm and cancel paths of a forced push.
- **Expected output:** The refused push leaves the remote alone, Cancel leaves it alone, and Confirm replaces it.

#### 8. Revert asks for confirmation naming the commit; Cancel adds nothing, Revert adds one commit that undoes it
- **Input:** demo-repo with "Bump changelog" in its history.
- **Flow:**
  1. Record the commit count.
  2. Run "gitext.revert" with that commit's id.
  3. Check the dialog reads "Revert <short hash> onto the current branch?" with detail "Bump changelog".
  4. Press Cancel and check the count is unchanged.
  5. Run it again and press Revert.
  6. Wait for a commit starting with 'Revert "Bump changelog"' and check the count is one higher.
  7. Cleanup restores the demo repository.
- **Purpose:** Guards the revert confirmation and that cancelling adds no commit.
- **Expected output:** The dialog text is correct, Cancel adds nothing, and Revert adds exactly one commit.

#### 9. a hard reset is chosen in a list and confirmed in a dialog that says work will be lost; Cancel keeps both the commit and the uncommitted edit
- **Input:** Uncommitted edit to README.md; HEAD at the merge; target is "Add auth module".
- **Flow:**
  1. Record HEAD, edit README.md, and wait for one changed file.
  2. Run "Reset Current Branch" with the target and check the picker lists three modes, starting "Soft" and "Hard".
  3. Type "Hard" and press Enter; check the dialog mentions it cannot be undone, with buttons "Cancel" and "Hard Reset".
  4. Press Cancel; check HEAD and the edit are unchanged.
  5. Run it again, choose Hard, and press "Hard Reset".
  6. Wait for HEAD to equal the target and check the status is empty.
  7. Cleanup restores the demo repository.
- **Purpose:** Guards the hard-reset choice, its warning, and that cancelling keeps the work.
- **Expected output:** Cancel keeps HEAD and the edit; the confirmed reset moves HEAD and leaves a clean tree.

#### 10. Stash sets the changes aside and Stash Pop brings them back
- **Input:** README.md edited.
- **Flow:**
  1. Wait for one changed file.
  2. Run "GitExt: Stash" and wait for one stash and no changes.
  3. Check git lists a stash and the tree is clean.
  4. Run "GitExt: Stash Pop" and wait for no stash and one changed file.
  5. Cleanup restores the demo repository.
- **Purpose:** Guards that stash and pop return the edit without loss.
- **Expected output:** Stash count and change count move as described, and git agrees.

#### 11. a merge that stops on a conflict shows a banner in Browse, and Abort Operation asks before discarding it
- **Input:** The side branch and main both change README.md, so the merge stops on a conflict.
- **Flow:**
  1. Create a side branch with a README change, return to main, and commit a different README change.
  2. Run the merge with git; it stops on the conflict.
  3. Wait for the conflict state and the "merging" status bar item.
  4. Open Browse and wait for the repository state banner.
  5. Run "GitExt: Abort Operation", check the dialog with buttons "Cancel" and "Abort", and press Cancel; check git still shows "UU README.md".
  6. Run it again and press Abort; wait for a clean state, no banner, and an empty status.
  7. Cleanup restores the demo repository.
- **Purpose:** Guards the conflict display and that aborting asks first.
- **Expected output:** Cancel keeps the merge; Abort ends it and removes the banner.

#### 12. Pull on a branch with no upstream says so, and changes nothing
- **Input:** demo-repo with a new local branch "local-only" that has no upstream.
- **Flow:**
  1. Create and check out "local-only", then record HEAD.
  2. Run "GitExt: Pull (Merge)".
  3. Wait for the "has no upstream branch" notification.
  4. Check HEAD is unchanged.
  5. Cleanup restores the demo repository.
- **Purpose:** Guards the clear message for pulling without an upstream, and that nothing moves.
- **Expected output:** The notification appears and HEAD does not move.

#### 13. a dialog that is dismissed with Escape counts as Cancel
- **Input:** demo-repo with the remote's main at its head.
- **Flow:**
  1. Record the remote's main.
  2. Start "gitext.pushForceWithLease" and wait for the force-push dialog.
  3. Press Escape and wait for the dialog to close.
  4. Check the remote is unchanged and no operation is shown as busy.
  5. Cleanup restores the demo repository.
- **Purpose:** Guards that Escape never confirms a destructive push.
- **Expected output:** The remote is unchanged and the state has no busy operation.

### 04-lifecycle.spec.mjs

#### 1. Browse shows a commit made in a terminal, and selects it as the new HEAD, without a click
- **Input:** Browse open on demo-repo at the merge commit.
- **Flow:**
  1. Open Browse and record the commit rows.
  2. Commit terminal.txt from outside VS Code.
  3. Wait for the new commit at the top of the grid, and check there is one more commit row.
  4. Wait for the new commit to be selected and for the Push button to count one commit.
  5. Restore the demo repository and wait for the commit to leave the grid.
- **Purpose:** Guards live refresh of the grid and the HEAD selection without user action.
- **Expected output:** The new commit appears at the top, is selected, and the Push count shows one.

#### 2. an edit in the working tree adds the Uncommitted changes row, and undoing it removes the row
- **Input:** Browse open from test 1, with demo-repo restored.
- **Flow:**
  1. Edit README.md from outside VS Code.
  2. Wait for the working-tree row and check it says "1 file".
  3. Run `git checkout -- README.md`.
  4. Wait for the row to disappear, then for the toolbar commit button to have text.
- **Purpose:** Guards that working-tree rows appear and disappear live.
- **Expected output:** The row appears with one file and is removed after the undo.

#### 3. a Browse tab in the background catches up when it is shown again
- **Input:** Browse open; another text editor (README.md) is in front.
- **Flow:**
  1. Open README.md in the front and wait for the text editor.
  2. Commit background.txt from outside VS Code and wait for the host to see one commit ahead.
  3. Click the GitExt tab and wait for the new commit at the top of the grid.
  4. Close editors, restore the demo repository, and wait for ahead = 0.
- **Purpose:** Guards that a hidden Browse panel catches up with the repository when it is shown again.
- **Expected output:** When the tab is shown, the new commit is at the top of the grid.

#### 4. reloading the window brings the Browse tab back with the repository and the filter the person had
- **Input:** Two repositories; Browse open.
- **Flow:**
  1. Choose scripts-repo and wait for it to be active.
  2. Click the older "Add build script" commit and wait for it to be selected.
  3. Type "script" in the search box and wait for both commits to match.
  4. Fire the window reload command, then wait for the window and the extension to return.
  5. Check scripts-repo is still active.
  6. Wait for the filter text to read "script" and for a commit to be selected; log which one.
  7. Check Browse is open, take a screenshot, switch back to demo-repo, and close editors.
- **Purpose:** Guards that a window reload restores the repository, the filter, and the panel.
- **Expected output:** After the reload scripts-repo is active, the filter is restored, Browse is open, and some commit is selected. The selection is not checked against the picked commit, because the grid's HEAD jump can replace it.

#### 5. closing the Browse tab and running Browse again opens one new panel
- **Input:** Browse tab open.
- **Flow:**
  1. Close editors and wait for the host to report Browse closed.
  2. Open Browse again.
  3. Check there is exactly one GitExt tab and that the host reports Browse open.
  4. Close editors.
- **Purpose:** Guards that a closed panel is forgotten and reopening yields exactly one panel.
- **Expected output:** One GitExt tab exists and browseOpen is true.

#### 6. with gitext.browse.openOnStartup the panel is open as soon as a repository is found, with no command run
- **Input:** gitext.browse.openOnStartup is true; the window starts with the two workspace repositories.
- **Flow:**
  1. Wait for the host to report Browse open, with no command run.
  2. Check two repositories were found.
  3. Get the Browse frame and wait for its first commit row.
  4. Check there is exactly one GitExt tab.
- **Purpose:** Guards the open-on-startup setting.
- **Expected output:** Browse opens by itself, lists commits, and there is one tab.

#### 7. a window opened on a repository's own folder finds that repository, and the status bar names the branch without a repository prefix
- **Input:** The window is opened on the demo-repo folder itself, so it is the only repository at the root.
- **Flow:**
  1. Check one repository with demo-repo's path, repoCount 1, and hasRepo true.
  2. Check the host status bar reads "$(git-branch) main".
  3. Wait for the real status bar to include "main".
  4. Open Browse and check it lists 5 commits; close editors.
- **Purpose:** Guards the single-repository window and the status bar format without a prefix.
- **Expected output:** One repository is found, the status bar reads "main" without a name, and the full five-commit history is shown.

### 05-workbench.spec.mjs

#### 1. the palette offers the GitExt commands a person runs by name, and hides those that only make sense from a menu with a commit or a file
- **Input:** The demo workspace (demo-repo, scripts-repo, notes.txt) in a VS Code window with the extension loaded from source. The test reads `package.json`.
- **Flow:**
  1. Collect the commands whose palette menu entry has `when: "false"`.
  2. Check the palette offers Browse, Fetch, Pull (Merge), Push, Commit…, Checkout Branch…, Stash, Select Active Repository…, Open Repository… and Show Output.
  3. Check the palette does not offer six menu-only commands (Cherry Pick, Revert, Copy Commit Hash, Discard Changes, Open Changes, Rebase on This Commit).
- **Purpose:** Guards the palette contents: useful commands are findable, and commands that need a commit or file argument do not show up where they would fail.
- **Expected output:** More than 30 hidden commands, every listed command present, and none of the sampled menu-only commands offered.

#### 2. the palette shows the key chord beside a command that has one
- **Input:** The demo workspace window. Commit is bound to Cmd/Ctrl+Alt+G C.
- **Flow:**
  1. Open the command palette and type "GitExt: Commit…".
  2. Wait for the list to settle and read the aria-label of the Commit row.
  3. Close the palette.
- **Purpose:** Guards the key binding labels that let users learn shortcuts from the palette.
- **Expected output:** The Commit row's label contains the "C" key and "Command" or "Ctrl".

#### 3. Source Control has the GitExt Repositories view and no GitExt activity bar icon, and the view's toolbar buttons open Browse and refresh
- **Input:** The demo workspace window, with no panel open.
- **Flow:**
  1. Reveal the GitExt Repositories view (`gitext.repositories.focus`) and wait for its pane in the sidebar.
  2. Read the activity bar's icon labels and check none starts with "GitExt" and one starts with "Source Control".
  3. Read the GitExt pane's action labels and check Browse and Refresh exist (Source Control's own panes are not read).
  4. Click the Browse button and wait for Browse to open, then close the editors.
- **Purpose:** Guards that GitExt adds no activity bar icon (Source Control already has one), that its view is reachable from Source Control, and the `view/title` menu wiring.
- **Expected output:** No GitExt icon in the activity bar; Browse and Refresh buttons are present in the pane, and clicking Browse opens the Browse panel.

#### 4. the Repositories view's terminal button, next to Refresh, opens a terminal in the root of the active repository
- **Input:** The demo workspace window with demo-repo active; demo-repo sits one folder below the workspace folder.
- **Flow:**
  1. Reveal the GitExt Repositories view and wait for its pane.
  2. Read the pane's action labels and check "Open in Terminal" comes right after "Refresh".
  3. Click the terminal button and wait for a terminal to open.
  4. Type `pwd` and wait until the terminal output names the demo-repo folder, then save a screenshot.
  5. Kill the terminals and close the panel.
- **Purpose:** Guards the terminal button in the view title, and that the terminal starts in the repository root, not in the workspace folder above it.
- **Expected output:** The button follows Refresh, a terminal opens, and `pwd` prints the demo-repo path.

#### 5. the Browse toolbar's terminal button, next to Refresh, opens a terminal in the root of the active repository
- **Input:** The demo workspace window with demo-repo active; demo-repo sits one folder below the workspace folder.
- **Flow:**
  1. Open Browse and wait for the grid rows.
  2. Read the toolbar's icon button titles and check they are, in order, "Refresh", "Open in terminal", "Filter options".
  3. Click "Open in terminal" and wait for a terminal to open.
  4. Type `pwd` and wait until the terminal output names the demo-repo folder, then save a screenshot.
  5. Kill the terminals, close the panel and close the editors.
- **Purpose:** Guards the terminal button in the Browse panel's own toolbar, and that the terminal starts in the repository root, not in the workspace folder above it.
- **Expected output:** The button follows Refresh, a terminal opens, and `pwd` prints the demo-repo path.

#### 6. Source Control's repository toolbar has the Git Extensions button, and it opens Browse on that repository
- **Input:** The demo workspace window with demo-repo as the active repository.
- **Flow:**
  1. Open the Source Control view and wait up to 20 s for the Git Extensions button.
  2. Save a screenshot and click the button.
  3. Wait for Browse to open and check its active repository is demo-repo, then close the editors.
- **Purpose:** Guards the `scm/title` entry, and that it opens Browse for the right repository rather than another one.
- **Expected output:** The button appears, and Browse opens with `active` equal to the demo-repo path.

#### 7. the key chord Cmd/Ctrl+Alt+G then B opens Browse, and F fetches, from anywhere in the window
- **Input:** The demo workspace window with the editor area focused (no panel). demo-repo has its origin remote and is in sync.
- **Flow:**
  1. Close the editors and focus the editor group, waiting for focus to settle.
  2. Press Cmd/Ctrl+Alt+G then B, and wait for Browse to open. Close the editors.
  3. Refocus the editor group, record the log length, press the chord then F.
  4. Wait up to 20 s for a logged "# Fetch".
- **Purpose:** Guards the chords bound with `gitext.hasRepo`, which keyboard users depend on.
- **Expected output:** The B chord opens Browse, and the F chord logs a Fetch.

#### 8. keys that belong to the Browse panel act only while it has the keyboard: the context key follows the focus, and Cmd/Ctrl+G asks for a commit
- **Input:** The Browse panel open on demo-repo, with its first row clicked so the panel has the keyboard.
- **Flow:**
  1. Wait for the `gitext.browseFocused` context key to be true.
  2. Press Cmd/Ctrl+G and check the quick input is titled "Go to commit".
  3. Press Escape, then Quick Open `README.md` and Enter, which moves focus to the editor.
  4. Wait for `gitext.browseFocused` to become false, then close the editors.
- **Purpose:** Guards against the panel's key taking over VS Code's Go to Line in text editors.
- **Expected output:** The "Go to commit" prompt appears while the panel has focus, and the context key is false once an editor has focus.

#### 9. Cmd/Ctrl+R in the panel refreshes the repository: git is asked again
- **Input:** The Browse panel open on demo-repo, with its first row clicked so the panel has the keyboard.
- **Flow:**
  1. Wait for `gitext.browseFocused` to be true, wait 800 ms, and record the log length.
  2. Press Cmd+R on macOS, or F5 elsewhere.
  3. Wait up to 20 s for the log to grow by more than three lines, then close the editors.
- **Purpose:** Guards that the refresh key reaches the panel and makes the extension re-read git, so the view is not stale.
- **Expected output:** More git calls are logged after the key press.

#### 10. the Browse panel follows VS Code's light, dark and high-contrast themes live, and its graph colours change with them
- **Input:** The Browse panel open on demo-repo. The test changes `workbench.colorTheme` through settings.
- **Flow:**
  1. Read the `--gitext-app-graph-branch-1` CSS variable.
  2. Set Default Dark Modern, wait for the webview's `data-theme` to be "dark", and read the variable.
  3. Set Default Light Modern, wait for "light", read the variable, and save `theme-light`.
  4. Cycle High Contrast (dark), High Contrast Light, then Dark Modern, waiting for each `data-theme`. Close the editors.
- **Purpose:** Guards live theme following and that the graph colours are defined per theme.
- **Expected output:** Dark and light lane colours are both non-empty and differ, and the webview's `data-theme` matches each theme in turn.

#### 11. Show Output and Show Command Log reveal the GitExt channel, with the git commands it ran
- **Input:** The demo workspace window. Startup has already run git, so the log is not empty.
- **Flow:**
  1. Run `gitext.showOutput` and wait for the bottom panel to open.
  2. Wait for the panel text to contain "> git ".
  3. Check the text contains "exit 0" and the channel picker names GitExt. Save `workbench-output`.
  4. Close the panel.
- **Purpose:** Guards the command trail users read when debugging. The test runs only "Show Output"; "Show Command Log" is not run here despite the title.
- **Expected output:** Git command lines with exit codes are shown, and the panel's channel is GitExt.

#### 12. Open GitExt Settings opens the Settings editor filtered to GitExt's settings
- **Input:** The demo workspace window with no Settings editor open.
- **Flow:**
  1. Run `gitext.openSettings`.
  2. Wait for a `.settings-editor` element.
  3. Wait until the editor text contains "gitext" or "Repository Scan Max Depth", then close the editors.
- **Purpose:** Guards the settings button in the Browse toolbar, which should land users on GitExt's settings.
- **Expected output:** A Settings editor opens that lists GitExt settings. The filter itself is not checked: any Settings editor showing that text passes.

### 06-vsix.spec.mjs

#### 1. the installed extension finds the repositories and answers its test API, with Workspace Trust switched on
- **Input:** The extension packaged with `pnpm run package` and installed into a fresh profile with `--install-extension`. The window opens the workspace with Workspace Trust enabled. The suite runs only with `--vsix`.
- **Flow:**
  1. Read the extension state.
  2. Check the repository names are "demo-repo,scripts-repo" in that order.
  3. Print whether the workspace is trusted (printed only, not asserted).
  4. Check the `gitext.gitFound` and `gitext.hasRepo` context keys are both true.
- **Purpose:** Proves the production bundle discovers repositories in a clean install with trust on.
- **Expected output:** The repository names match exactly, and both context keys are true.

#### 2. Browse opens from the packaged build and draws the history, with the minified webview and the extension's own styles
- **Input:** The packaged-build window on demo-repo.
- **Flow:**
  1. Open Browse and wait for the rows.
  2. Collect the commit row ids, skipping `index` and `worktree`.
  3. Compare them with `git log --topo-order` of `main`.
  4. Measure the toolbar box. Save `vsix-browse`.
- **Purpose:** Guards that the minified webview and its styles work under the strict Content Security Policy (CSP).
- **Expected output:** The row order equals the repository's `main` history, and the toolbar is between 20 and 80 px tall.

#### 3. a command runs through the packaged build: fetch from the local remote logs its git call and succeeds
- **Input:** The packaged-build window on demo-repo, which has an origin remote and is in sync.
- **Flow:**
  1. Run `gitext.fetch`.
  2. Wait up to 30 s for a log line containing "fetch" and "exit 0".
  3. Wait until the extension reports no busy operation.
- **Purpose:** Guards that the git runner and credential helper inside the bundle work.
- **Expected output:** A successful fetch is logged and no operation is left running.

### 07-visual.spec.mjs

#### 1. setup: the editor has the whole window
- **Input:** The visual suite window with `TZ=UTC` and the demo workspace.
- **Flow:**
  1. Set the window to 1400×900 and close the sidebar and auxiliary bar.
- **Purpose:** Gives every baseline the same layout. It is marked `setup`, so it runs even with `--grep`.
- **Expected output:** No assertion; it passes when the layout commands succeed.

#### 2. visual: Browse with the history, and with a commit's details, in the ${name} theme
- **Input:** The demo workspace. The test runs three times, for dark, light and hc. Baselines: `browse-dark.png` and `browse-details-dark.png` (Default Dark Modern); `browse-light.png` and `browse-details-light.png` (Default Light Modern); `browse-hc.png` and `browse-details-hc.png` (Default High Contrast, reported as dark).
- **Flow:**
  1. Set `workbench.colorTheme` to the theme and open Browse, waiting for the expected `data-theme`.
  2. Hide the Date column so the relative dates do not go stale.
  3. Compare the panel with `browse-<name>.png`.
  4. Click the "Add auth module" commit and wait for the details pane.
  5. Compare with `browse-details-<name>.png`, then close the editors.
- **Purpose:** Catches visual regressions in the history grid and details pane for each theme.
- **Expected output:** Both screenshots match their baselines within tolerance, and the webview reports the expected theme. A missing baseline fails the test.

#### 3. visual: the empty state of a filter that matches nothing, dark
- **Input:** Dark theme, demo workspace, Browse open with the Date column hidden. Baseline: `browse-filter-empty-dark.png`.
- **Flow:**
  1. Set the dark theme and open Browse, hiding the Date column.
  2. Type "zzz-nothing-matches" in the toolbar search.
  3. Wait for the `grid-filter-empty` element.
  4. Compare the panel with `browse-filter-empty-dark.png`, then close the editors.
- **Purpose:** Guards the layout and text of the no-match screen a user sees after a typo in the filter.
- **Expected output:** The empty-state element appears and the screenshot matches its baseline.

