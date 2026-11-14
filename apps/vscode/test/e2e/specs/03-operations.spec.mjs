// Operations through the real prompts (plan V4): the quick picks, input boxes and modal confirmations a person answers, with the result checked in git itself.
// The safety rules show here: a destructive action asks first, Cancel leaves the repository exactly as it was, and a refused push changes nothing.
import { answerInput, browseFrame, byId, check, click, closeAllEditors, commitFile, dialog, extensionState, git, inputMessage, notifications, openBrowse, page, paletteCommand, pickRows, pressDialog, pushFromAnotherClone, quickInputOpen, quickInputTitle, repos, restoreDemo, runCommandId, startCommand, statusBarText, suite, test, until, untilState, waitForDialog, waitForNotification, waitForQuickPick, workFolder, writeIn } from "../lib/harness.mjs";

const demo = () => repos().demo;
/** The hash of the commit whose subject starts with `subject` in the demo repository. */
const commitOf = (subject) => git(demo(), "log", "--all", "--format=%H", `--grep=^${subject}`).split("\n")[0];
/** Waits until the model reads clean and on `main` again (after `restoreDemo`). */
const untilClean = () => untilState((s) => s.activeRepo === demo() && s.branch === "main" && s.changedCount === 0 && s.ahead === 0 && s.behind === 0 && s.stashCount === 0 && s.repoState === "clean", "the demo repository to read as clean again");

await suite("operations", {}, async () => {
  /** Dismisses whatever a failed scenario left open (a prompt, a dialog) and puts the repository back, so one failure cannot spoil the next scenarios. */
  const cleanup = async () => {
    for (let i = 0; i < 3 && ((await quickInputOpen()) || (await dialog())); i++) { await page().keyboard.press("Escape"); await page().waitForTimeout(300); }
    await closeAllEditors();
    await runCommandId("notifications.clearAll");
    restoreDemo();
    await untilClean();
  };
  /** A test whose cleanup runs whether it passed or failed. */
  const scenario = (name, body) => test(name, async () => { try { await body(); } finally { await cleanup(); } });

  await scenario("Checkout Branch… lists the branches with their kind, checks the chosen one out, and the status bar item opens the same list", async () => {
    // Scenario: palette → feature/login; then the status bar item → main
    await paletteCommand("GitExt: Checkout Branch");
    const rows = await waitForQuickPick("Checkout branch");
    check(rows.join(" | ") === "feature/login | main, current | origin/main, remote", `rows: ${rows.join(" | ")}`);
    await page().keyboard.type("feature");
    await page().waitForTimeout(400);
    await page().keyboard.press("Enter");
    await untilState((s) => s.branch === "feature/login", "the checkout");
    check(git(demo(), "rev-parse", "--abbrev-ref", "HEAD") === "feature/login", "git is not on feature/login");
    await until(async () => (await statusBarText()).includes("demo-repo · feature/login"), "the status bar to name the branch");
    // The status bar item's own command is the same quick pick
    await page().locator(".statusbar-item", { hasText: "demo-repo · feature/login" }).click();
    await waitForQuickPick("Checkout branch");
    await page().keyboard.type("main");
    await page().waitForTimeout(400);
    await page().keyboard.press("Enter");
    await untilState((s) => s.branch === "main", "back on main");
  });

  await scenario("Create Branch… asks for a name, explains why a bad one is refused, and creates and checks out a good one", async () => {
    // Scenario: a name with a space; then an empty one; then a valid one
    await paletteCommand("GitExt: Create Branch");
    await until(async () => (await quickInputTitle()).includes("Create branch"), "the input box");
    await page().keyboard.type("bad name");
    await until(async () => (await inputMessage()).length > 0, "a message about the bad name");
    check(!(await inputMessage()).includes("undefined"), `the message reads: ${await inputMessage()}`);
    await page().keyboard.press("Enter");
    await page().waitForTimeout(400);
    check(await quickInputOpen(), "the input box accepted a bad branch name");
    check(git(demo(), "branch", "--list", "bad name").length === 0, "a branch with a space was created");
    await page().keyboard.press(`${process.platform === "darwin" ? "Meta" : "Control"}+a`);
    await page().keyboard.type("topic/new-work");
    await page().keyboard.press("Enter");
    await untilState((s) => s.branch === "topic/new-work", "the new branch to be checked out");
    check(git(demo(), "rev-parse", "topic/new-work") === git(demo(), "rev-parse", "main"), "the branch does not start at HEAD");
  });

  await scenario("Commit… preselects every change when nothing is staged, asks for a message (and insists on one), and commits exactly the chosen files", async () => {
    // Scenario: one edited file and one new file; the new file is unchecked
    writeIn(demo(), "README.md", "# demo, edited\n");
    writeIn(demo(), "notes.txt", "notes\n");
    await untilState((s) => s.changedCount === 2, "two changed files");
    await paletteCommand("GitExt: Commit…");
    await until(async () => (await quickInputTitle()).includes("Files to commit"), "the file picker");
    const rows = await pickRows();
    check(rows.length === 2 && rows.every((r) => r.checked), `rows: ${JSON.stringify(rows)}`);
    // Uncheck notes.txt (click its row's checkbox), then accept
    await page().locator(".quick-input-list .monaco-list-row", { hasText: "notes.txt" }).locator(".quick-input-list-checkbox, input[type=checkbox], .monaco-custom-toggle").first().click();
    await until(async () => (await pickRows()).filter((r) => r.checked).length === 1, "one row to be checked");
    // (With the keyboard in the list, Enter toggles the focused row; the OK button is what accepts the choice)
    await page().locator(".quick-input-widget").getByRole("button", { name: "OK" }).click();
    await until(async () => (await quickInputTitle()).trim() === "Commit", "the message box");
    // An empty message is refused with its reason
    await page().keyboard.press("Enter");
    await until(async () => (await inputMessage()).includes("A commit message is required"), "the reason");
    await page().keyboard.type("Edit the readme from the test");
    await page().keyboard.press("Enter");
    await untilState((s) => s.changedCount === 1, "the commit to leave one file changed");
    check(git(demo(), "log", "-1", "--format=%s") === "Edit the readme from the test", "the commit has another message");
    check(git(demo(), "show", "--name-only", "--format=", "HEAD") === "README.md", "the commit holds other files than the chosen one");
    check(git(demo(), "status", "--porcelain") === "?? notes.txt", "the unchosen file was touched");
  });

  await scenario("Commit… preselects only what is staged, when something is", async () => {
    // Scenario: one staged file, one edited and not staged
    writeIn(demo(), "staged.txt", "staged\n");
    git(demo(), "add", "staged.txt");
    writeIn(demo(), "README.md", "# demo, edited\n");
    await untilState((s) => s.stagedCount === 1 && s.changedCount === 2, "one staged, one edited");
    await paletteCommand("GitExt: Commit…");
    await until(async () => (await quickInputTitle()).includes("Files to commit"), "the file picker");
    const rows = await pickRows();
    const checked = rows.filter((r) => r.checked).map((r) => r.label);
    check(rows.length === 2 && checked.length === 1 && checked[0].startsWith("staged.txt"), `rows: ${JSON.stringify(rows)}`);
    // Escape leaves everything as it was
    await page().keyboard.press("Escape");
    await page().waitForTimeout(400);
    check(git(demo(), "status", "--porcelain").split("\n").length === 2 && git(demo(), "diff", "--cached", "--name-only") === "staged.txt", "cancelling changed the index");
  });

  await scenario("Amend Last Commit… offers the previous message and rewrites the commit, not adding a new one", async () => {
    // Scenario: the last commit's subject is changed
    const before = git(demo(), "rev-list", "--count", "HEAD");
    await paletteCommand("GitExt: Amend Last Commit");
    // No changed files: no file picker, the message box starts with the last message
    await until(async () => (await quickInputTitle()).includes("Amend commit"), "the message box");
    const value = await page().locator(".quick-input-box input").inputValue();
    check(value.includes("Merge branch 'feature/login'"), `the box starts with "${value}"`);
    await page().keyboard.press(`${process.platform === "darwin" ? "Meta" : "Control"}+a`);
    await page().keyboard.type("Merge feature/login (reworded)");
    await page().keyboard.press("Enter");
    await until(() => git(demo(), "log", "-1", "--format=%s") === "Merge feature/login (reworded)", "the new subject");
    check(git(demo(), "rev-list", "--count", "HEAD") === before, "amending added a commit");
  });

  await scenario("Fetch shows a commit pushed by someone else as one behind, Pull brings it in, and Push publishes a local commit", async () => {
    // Scenario: another clone pushes; fetch, pull; then a local commit is pushed
    const pushed = pushFromAnotherClone(workFolder(), "remote.txt", "Add remote file");
    await paletteCommand("GitExt: Fetch");
    await untilState((s) => s.behind === 1, "one commit behind");
    await until(async () => (await statusBarText()).includes("↓1"), "↓1 in the status bar");
    await paletteCommand("GitExt: Pull (Merge)");
    await untilState((s) => s.behind === 0, "the pull to finish");
    check(git(demo(), "rev-parse", "HEAD") === pushed, "HEAD is not the pulled commit");
    const local = commitFile(demo(), "local.txt", "local\n", "Add local file", 11);
    await untilState((s) => s.ahead === 1, "one commit ahead");
    await paletteCommand("GitExt: Push");
    await untilState((s) => s.ahead === 0, "the push to finish");
    check(git(repos().remote, "rev-parse", "main") === local, "the remote does not have the commit");
  });

  await scenario("a push the remote refuses changes nothing and says why; Force with Lease asks first, Cancel changes nothing, and Confirm replaces the remote branch", async () => {
    // Scenario: the last pushed commit is amended locally, so a plain push is not a fast-forward
    const remoteBefore = git(repos().remote, "rev-parse", "main");
    git(demo(), "-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-q", "--amend", "-m", "Merge (amended after it was pushed)");
    const amended = git(demo(), "rev-parse", "HEAD");
    await untilState((s) => s.ahead === 1 && s.behind === 1, "the branches to have diverged");
    // 1. A plain push is refused by the remote: an error, and the remote is untouched
    await paletteCommand("GitExt: Push");
    await waitForNotification("rejected", 30000).catch(async () => { throw new Error(`no refusal was shown: ${(await notifications()).join(" | ")}`); });
    check(git(repos().remote, "rev-parse", "main") === remoteBefore, "a refused push changed the remote");
    await runCommandId("notifications.clearAll");
    // 2. Force with lease asks; Cancel leaves the remote alone
    await paletteCommand("GitExt: Push (Force with Lease)");
    const asked = await waitForDialog("Force-push");
    check(asked.message === 'Force-push "main" with lease?' && asked.buttons.join() === "Cancel,Push (Force with Lease)", `dialog: ${JSON.stringify(asked)}`);
    check(asked.detail.includes("only if nobody else pushed"), `the detail reads: ${asked.detail}`);
    await pressDialog("Cancel");
    await page().waitForTimeout(800);
    check(git(repos().remote, "rev-parse", "main") === remoteBefore, "Cancel changed the remote");
    // 3. Confirm: the remote branch is replaced
    await paletteCommand("GitExt: Push (Force with Lease)");
    await waitForDialog("Force-push");
    await pressDialog("Push (Force with Lease)");
    await until(() => git(repos().remote, "rev-parse", "main") === amended, "the remote to take the amended commit", 30000);
  });

  await scenario("Revert asks for confirmation naming the commit; Cancel adds nothing, Revert adds one commit that undoes it", async () => {
    // Scenario: the command a grid row's menu runs, with the commit's id
    const id = commitOf("Bump changelog");
    const before = git(demo(), "rev-list", "--count", "HEAD");
    await startCommand("gitext.revert", { id });
    const asked = await waitForDialog("Revert");
    check(asked.message === `Revert ${id.slice(0, 7)} onto the current branch?` && asked.detail === "Bump changelog", `dialog: ${JSON.stringify(asked)}`);
    await pressDialog("Cancel");
    await page().waitForTimeout(600);
    check(git(demo(), "rev-list", "--count", "HEAD") === before, "Cancel reverted anyway");
    await startCommand("gitext.revert", { id });
    await waitForDialog("Revert");
    await pressDialog("Revert");
    await until(() => git(demo(), "log", "-1", "--format=%s").startsWith('Revert "Bump changelog"'), "the revert commit", 30000);
    check(git(demo(), "rev-list", "--count", "HEAD") === String(Number(before) + 1), "more than one commit was added");
  });

  await scenario("a hard reset is chosen in a list and confirmed in a dialog that says work will be lost; Cancel keeps both the commit and the uncommitted edit", async () => {
    // Scenario: an uncommitted edit of a tracked file, then Reset Current Branch to an older commit, Hard
    const target = commitOf("Add auth module");
    const head = git(demo(), "rev-parse", "HEAD");
    writeIn(demo(), "README.md", "# demo, work in progress\n");
    await untilState((s) => s.changedCount === 1, "the edit to be seen");
    await startCommand("gitext.resetCurrentBranch", { id: target });
    const modes = await waitForQuickPick("Reset current branch to");
    check(modes.length === 3 && modes[0].startsWith("Soft") && modes[2].startsWith("Hard"), `modes: ${modes.join(" | ")}`);
    await page().keyboard.type("Hard");
    await page().waitForTimeout(400);
    await page().keyboard.press("Enter");
    const asked = await waitForDialog("Hard reset");
    check(asked.detail.includes("cannot be undone") && asked.buttons.join() === "Cancel,Hard Reset", `dialog: ${JSON.stringify(asked)}`);
    await pressDialog("Cancel");
    await page().waitForTimeout(800);
    check(git(demo(), "rev-parse", "HEAD") === head, "Cancel moved HEAD");
    check(git(demo(), "diff", "--name-only") === "README.md", "Cancel lost the uncommitted edit");
    // Confirmed: HEAD moves and the edit goes with it
    await startCommand("gitext.resetCurrentBranch", { id: target });
    await waitForQuickPick("Reset current branch to");
    await page().keyboard.type("Hard");
    await page().waitForTimeout(400);
    await page().keyboard.press("Enter");
    await waitForDialog("Hard reset");
    await pressDialog("Hard Reset");
    await until(() => git(demo(), "rev-parse", "HEAD") === target, "HEAD to move to the older commit", 30000);
    check(git(demo(), "status", "--porcelain") === "", "the hard reset left changes behind");
  });

  await scenario("Stash sets the changes aside and Stash Pop brings them back", async () => {
    // Scenario: one edited file
    writeIn(demo(), "README.md", "# demo, stashed\n");
    await untilState((s) => s.changedCount === 1, "the edit");
    await paletteCommand("GitExt: Stash");
    await untilState((s) => s.stashCount === 1 && s.changedCount === 0, "the stash");
    check(git(demo(), "stash", "list").length > 0 && git(demo(), "status", "--porcelain") === "", "git does not show a stash and a clean tree");
    await paletteCommand("GitExt: Stash Pop");
    await untilState((s) => s.stashCount === 0 && s.changedCount === 1, "the pop");
  });

  await scenario("a merge that stops on a conflict shows a banner in Browse, and Abort Operation asks before discarding it", async () => {
    // Scenario: main and a side branch change README.md; the merge stops; the person aborts through the palette
    git(demo(), "checkout", "-q", "-b", "side");
    commitFile(demo(), "README.md", "# side\n", "Side change", 13);
    git(demo(), "checkout", "-q", "main");
    commitFile(demo(), "README.md", "# main\n", "Main change", 14);
    try { git(demo(), "merge", "side"); } catch { /* it stops on the conflict */ }
    await untilState((s) => s.hasConflicts && s.repoState === "merging", "the conflict to be seen");
    await until(async () => (await statusBarText()).includes("merging"), "the operation item in the status bar");
    const frame = await openBrowse();
    await byId(frame, "repo-state-banner").waitFor({ timeout: 20000 });
    // Cancel keeps the merge going
    await paletteCommand("GitExt: Abort Operation");
    const asked = await waitForDialog("Abort the merging");
    check(asked.buttons.join() === "Cancel,Abort", `dialog: ${JSON.stringify(asked)}`);
    await pressDialog("Cancel");
    await page().waitForTimeout(600);
    check(git(demo(), "status", "--porcelain").includes("UU README.md"), "Cancel ended the merge");
    await paletteCommand("GitExt: Abort Operation");
    await waitForDialog("Abort the merging");
    await pressDialog("Abort");
    await untilState((s) => !s.hasConflicts && s.repoState === "clean", "the merge to be aborted");
    await until(async () => (await byId(frame, "repo-state-banner").count()) === 0, "the banner to go");
    check(git(demo(), "status", "--porcelain") === "", "aborting left changes behind");
  });

  await scenario("Pull on a branch with no upstream says so, and changes nothing", async () => {
    // Scenario: a new local branch was never published
    git(demo(), "checkout", "-q", "-b", "local-only");
    await untilState((s) => s.branch === "local-only", "the branch");
    const head = git(demo(), "rev-parse", "HEAD");
    await paletteCommand("GitExt: Pull (Merge)");
    await waitForNotification("has no upstream branch");
    check(git(demo(), "rev-parse", "HEAD") === head, "HEAD moved");
  });

  await scenario("a dialog that is dismissed with Escape counts as Cancel", async () => {
    // Scenario: the force-push confirmation, closed by the keyboard
    const head = git(repos().remote, "rev-parse", "main");
    await startCommand("gitext.pushForceWithLease");
    await waitForDialog("Force-push");
    await pressDialog(undefined);
    await until(async () => (await dialog()) === undefined, "the dialog to close");
    await page().waitForTimeout(600);
    check(git(repos().remote, "rev-parse", "main") === head, "Escape pushed");
    check((await extensionState()).state.busy === undefined, "an operation is still shown as running");
  });
});
