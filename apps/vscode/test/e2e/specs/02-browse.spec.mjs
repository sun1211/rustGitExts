// The Browse panel as a person uses it (plan V3-02 to V3-10): the grid and its selection, the details pane, changed files and their diffs, filtering,
// finding, the branch menu and the working-tree rows. What the person selects reaches the host, so palette commands act on it.
import { browseFrame, byId, check, click, clearClipboard, clipboardText, closeAllEditors, commitFile, extensionState, git, openBrowse, page, quickInputOpen, repos, rowIds, rowOf, runCommandId, selectedRowIds, shot, suite, test, until, untilState, writeIn } from "../lib/harness.mjs";

/** The hash of the commit whose subject starts with `subject` in the demo repository. */
const commitOf = (subject) => git(repos().demo, "log", "--all", "--format=%H", `--grep=^${subject}`).split("\n")[0];
/** Rows that are commits (the grid may lead with working-tree rows). */
const commitsIn = async (frame) => (await rowIds(frame)).filter((id) => id !== "index" && id !== "worktree");

await suite("browse", {}, async () => {
  let frame;
  await test("Browse opens with the checked-out commit selected and its details closed, and a click on a commit opens the details", async () => {
    // Scenario: the HEAD jump selects the merge commit; the first click of the person opens the pane
    frame = await openBrowse();
    const head = git(repos().demo, "rev-parse", "HEAD");
    await until(async () => (await selectedRowIds(frame)).join() === head, "the HEAD row to be selected");
    check((await byId(frame, "details-panel").count()) === 0, "the details pane is open before anyone asked");
    await byId(frame, "reopen-details").waitFor();
    await click(rowOf(frame, commitOf("Add auth module")));
    await byId(frame, "details-panel").waitFor();
    check(((await byId(frame, "commit-info-hash").textContent()) ?? "").includes(commitOf("Add auth module").slice(0, 7)), "the details show another commit's hash");
  });

  await test("the details pane shows the message, author, parents, children, the branches and tags that contain the commit, and the changed files", async () => {
    // Scenario: "Add auth module" has a parent, two children (the side branch and main), and changed two files
    const message = (await byId(frame, "commit-info-message").textContent()) ?? "";
    check(message.includes("Add auth module") && message.includes("Introduces the login helper"), `message: ${message}`);
    const info = (await byId(frame, "commit-info").textContent()) ?? "";
    check(info.includes("A. Kim"), "the author is missing");
    check((await byId(frame, "commit-info-parents").textContent()).includes(git(repos().demo, "rev-parse", "--short=7", `${commitOf("Add auth module")}^`)), "the parent is missing");
    const children = (await byId(frame, "commit-info-children").textContent()) ?? "";
    check(children.includes(commitOf("Login form").slice(0, 7)) && children.includes(commitOf("Bump changelog").slice(0, 7)), `children: ${children}`);
    check(((await byId(frame, "commit-info-branches").textContent()) ?? "").includes("feature/login"), "the containing branch is missing");
    check(((await byId(frame, "commit-info-tags").textContent()) ?? "").includes("v1.0.0"), "the containing tag is missing");
    const files = await frame.evaluate(() => [...document.querySelectorAll("[data-testid^='file-']")].map((e) => e.getAttribute("data-testid").slice(5)));
    check(files.join() === "src/app.ts,src/auth/login.ts", `files: ${files.join()}`);
    await shot("browse-details");
  });

  await test("selecting a commit tells the host, so a palette command with no argument acts on it", async () => {
    // Scenario: click a row, then run Copy Commit Hash from the command palette's command id (no argument): it copies the selected commit
    const id = commitOf("Bump changelog");
    await click(rowOf(frame, id));
    await until(async () => (await extensionState()).selection.join() === id, "the host to learn the selection");
    await clearClipboard();
    await runCommandId("gitext.copyCommitHash");
    await until(async () => (await clipboardText()) === id, "the hash on the clipboard");
    await runCommandId("gitext.copyCommitSubject");
    await until(async () => (await clipboardText()) === "Bump changelog", "the subject on the clipboard");
  });

  await test("Shift extends the selection over a range and Cmd/Ctrl toggles one commit; the host sees all of them, and Copy takes them one per line", async () => {
    // Scenario: click the first commit, Shift-click the third; then Cmd-click the second to take it out
    const ids = await commitsIn(frame);
    await click(rowOf(frame, ids[0]));
    await click(rowOf(frame, ids[2]), { modifiers: ["Shift"] });
    await until(async () => (await selectedRowIds(frame)).join() === ids.slice(0, 3).join(), "three rows selected");
    await until(async () => (await extensionState()).selection.length === 3, "the host to see three");
    await clearClipboard();
    await runCommandId("gitext.copyCommitHash");
    await until(async () => (await clipboardText()).split("\n").length === 3, "three hashes on the clipboard");
    await click(rowOf(frame, ids[1]), { modifiers: [process.platform === "darwin" ? "Meta" : "Control"] });
    await until(async () => (await selectedRowIds(frame)).join() === [ids[0], ids[2]].join(), "the second row toggled out");
    // A single click goes back to one
    await click(rowOf(frame, ids[3]));
    await until(async () => (await selectedRowIds(frame)).join() === ids[3], "one row again");
  });

  await test("the arrow keys move the selection through the grid", async () => {
    // Scenario: a commit is selected and the grid has the keyboard
    const ids = await commitsIn(frame);
    await click(rowOf(frame, ids[1]));
    await page().keyboard.press("ArrowDown");
    await until(async () => (await selectedRowIds(frame)).join() === ids[2], "the next row");
    await page().keyboard.press("ArrowUp");
    await page().keyboard.press("ArrowUp");
    await until(async () => (await selectedRowIds(frame)).join() === ids[0], "two rows up");
  });

  await test("filtering by text keeps the matching commits, says so when none match, and the Clear button brings the list back", async () => {
    // Scenario: "auth" matches one commit message; "zzz" none
    const all = await commitsIn(frame);
    await click(byId(frame, "toolbar-search"));
    await page().keyboard.type("auth");
    await until(async () => (await commitsIn(frame)).join() === commitOf("Add auth module"), "only the matching commit");
    await byId(frame, "toolbar-search").fill("zzz-nothing-matches");
    await byId(frame, "grid-filter-empty").waitFor({ timeout: 15000 });
    check((await commitsIn(frame)).length === 0, "rows show with no match");
    await click(frame.getByRole("button", { name: "Clear Filter" }));
    await until(async () => (await commitsIn(frame)).join() === all.join(), "the whole list back");
  });

  await test("the field's Aa, ab, .* and Smart toggles narrow the filter, and Smart lists ranked hits above the grid and selects the one picked", async () => {
    // Scenario: the one filter field is also the search box; "auth" is in the subject "Add auth module" only
    const all = await commitsIn(frame);
    const field = byId(frame, "toolbar-search");
    const toggle = (id) => byId(frame, `toolbar-${id}`);
    const pressed = async (id) => (await toggle(id).getAttribute("aria-pressed")) === "true";
    // Each toggle names itself on hover (the webview's tooltip is the element's title)
    for (const [id, text] of [["match-case", "Match case"], ["whole-word", "Match whole word"], ["regex", "Use regular expression"], ["smart", "Smart search"]]) {
      check(((await toggle(id).getAttribute("title")) ?? "").startsWith(text), `the ${id} toggle has no tooltip starting "${text}"`);
    }
    // Case is ignored by default; Match case then drops the commit
    await field.fill("AUTH");
    await until(async () => (await commitsIn(frame)).join() === commitOf("Add auth module"), "the case-insensitive match");
    await click(toggle("match-case"));
    await byId(frame, "grid-filter-empty").waitFor({ timeout: 15000 });
    await click(toggle("match-case"));
    // Whole word: "aut" is only a piece of "auth"
    await field.fill("aut");
    await until(async () => (await commitsIn(frame)).join() === commitOf("Add auth module"), "the substring match");
    await click(toggle("whole-word"));
    await byId(frame, "grid-filter-empty").waitFor({ timeout: 15000 });
    await click(toggle("whole-word"));
    // Regex: "^Add au" is literal text (no match) until Regex is on
    await field.fill("^Add au");
    await byId(frame, "grid-filter-empty").waitFor({ timeout: 15000 });
    await click(toggle("regex"));
    await until(async () => (await commitsIn(frame)).join() === commitOf("Add auth module"), "the regex match");
    // A half-written expression: the error banner says what to check, instead of an empty list with no reason
    await field.fill("(Add");
    await byId(frame, "banner-danger").waitFor({ timeout: 15000 });
    check(((await byId(frame, "banner-danger").textContent()) ?? "").includes("regular expression"), "the banner does not name the regular expression");
    await field.fill("");
    await click(toggle("regex"));
    // Smart: the same field searches, the hits are listed above the grid, and the grid keeps every commit
    await field.fill("auth");
    await click(toggle("smart"));
    await byId(frame, "search-panel").waitFor({ timeout: 15000 });
    await until(async () => (await frame.locator("[data-testid='search-hit']").count()) > 0, "a hit for the word");
    check((await frame.locator("[data-testid='search-hit']").first().getAttribute("data-object-id")) === commitOf("Add auth module"), "the best hit is not Add auth module");
    check((await commitsIn(frame)).join() === all.join(), "Smart mode narrowed the grid");
    check(await toggle("regex").isDisabled(), "Regex is still available in Smart mode");
    await page().keyboard.press("Enter");
    await until(async () => (await selectedRowIds(frame)).join() === commitOf("Add auth module"), "Enter to select the commit in the grid");
    // Escape empties the field, which closes the list; Smart stays on until it is switched off
    await page().keyboard.press("Escape");
    await byId(frame, "search-panel").waitFor({ state: "detached", timeout: 15000 });
    check(await pressed("smart"), "Smart switched itself off");
    await click(toggle("smart"));
    check((await field.inputValue()) === "", "the field kept its text");
  });

  await test("the branch menu lists local and remote branches, and choosing one checks it out", async () => {
    // Scenario: the pill shows main; pick feature/login in its menu
    await click(byId(frame, "branch-pill"));
    const popover = frame.locator("[data-testid='popover-scrim']").locator("xpath=..");
    const text = (await popover.textContent()) ?? "";
    for (const wanted of ["feature/login", "main", "origin/main", "New Branch…", "Checkout…"]) check(text.includes(wanted), `the menu has no "${wanted}": ${text}`);
    await click(popover.getByText("feature/login", { exact: true }).first());
    await untilState((s) => s.branch === "feature/login", "the checkout to finish");
    check(git(repos().demo, "rev-parse", "--abbrev-ref", "HEAD") === "feature/login", "git is not on feature/login");
    await until(async () => ((await byId(frame, "branch-pill").textContent()) ?? "").includes("feature/login"), "the pill to show the branch");
    git(repos().demo, "checkout", "-q", "main");
    await untilState((s) => s.branch === "main", "main again");
  });

  await test("a changed file in the working tree gets its own row, a staged one another, and a file's row opens a diff in the editor area", async () => {
    // Scenario: edit one file and stage another; the rows say how many files each holds
    writeIn(repos().demo, "README.md", "# demo, edited\n");
    writeIn(repos().demo, "staged.txt", "staged\n");
    git(repos().demo, "add", "staged.txt");
    await rowOf(frame, "worktree").waitFor({ timeout: 20000 });
    await rowOf(frame, "index").waitFor({ timeout: 20000 });
    check(((await rowOf(frame, "worktree").textContent()) ?? "").includes("1 file"), "the unstaged row does not say 1 file");
    check(((await rowOf(frame, "index").textContent()) ?? "").includes("Staged changes"), "the staged row is not named");
    await click(rowOf(frame, "worktree"));
    await byId(frame, "file-README.md").waitFor();
    // Double-click the file: VS Code's diff editor opens beside the panel
    await byId(frame, "file-README.md").dblclick();
    await until(async () => (await page().locator(".monaco-diff-editor").count()) > 0, "a diff editor");
    const tabs = await page().locator(".tabs-container .tab").evaluateAll((els) => els.map((e) => e.getAttribute("aria-label") ?? ""));
    check(tabs.some((t) => t.includes("README.md")), `no diff tab for README.md: ${tabs.join(" | ")}`);
    await shot("browse-working-diff");
    await closeAllEditors();
    git(repos().demo, "reset", "-q", "--hard");
    git(repos().demo, "clean", "-fdq");
    await until(async () => (await rowIds(await openBrowse())).every((id) => id !== "worktree" && id !== "index"), "the working-tree rows to go");
    frame = await browseFrame();
  });

  await test("a commit's changed file opens a read-only diff of the two revisions, and the editor title offers Open File", async () => {
    // Scenario: "Add auth module" changed src/app.ts; its diff compares gitext: documents
    frame = await openBrowse();
    await click(rowOf(frame, commitOf("Add auth module")));
    await byId(frame, "file-src/app.ts").waitFor();
    await byId(frame, "file-src/app.ts").dblclick();
    await until(async () => (await page().locator(".monaco-diff-editor").count()) > 0, "the diff editor");
    // The editor draws its text a moment after it opens, with non-breaking spaces
    const shown = () => page().locator(".monaco-diff-editor .view-line").evaluateAll((els) => els.map((e) => (e.textContent ?? "").replace(/\u00a0/g, " ")));
    await until(async () => { const lines = await shown(); return lines.some((l) => l.includes("app = 1")) && lines.some((l) => l.includes("app = 2")); }, "both sides of the diff to show their text");
    const actions = await page().locator(".editor-actions .action-label").evaluateAll((els) => els.map((e) => e.getAttribute("aria-label") ?? ""));
    check(actions.some((a) => a.includes("Open File")), `no Open File action in the editor title: ${actions.join(", ")}`);
    await shot("browse-commit-diff");
    await closeAllEditors();
  });

  await test("find in the list (Cmd/Ctrl+F) opens the find bar inside the panel and selects the commit that matches", async () => {
    // Scenario: the panel has the keyboard; the key is bound for it only while it is focused
    frame = await openBrowse();
    await click(rowOf(frame, (await commitsIn(frame))[0]));
    await page().keyboard.press(`${process.platform === "darwin" ? "Meta" : "Control"}+f`);
    await byId(frame, "find-bar").waitFor({ timeout: 10000 });
    // (Opened from VS Code, by the key or by the command, the input does not take the keyboard by itself: `document.activeElement` stays the page's body,
    // so the field is clicked before typing. Recorded in the handoff note as a finding.)
    await click(byId(frame, "find-input"));
    await page().keyboard.type("changelog");
    await page().keyboard.press("Enter");
    await until(async () => (await selectedRowIds(frame)).join() === commitOf("Bump changelog"), "the matching commit to be selected");
    await page().keyboard.press("Escape");
    await until(async () => (await byId(frame, "find-bar").count()) === 0, "the find bar to close");
  });

  await test("every commit row carries the data the native context menu needs: its id, and the section the manifest's menu entries are scoped to", async () => {
    // Scenario: VS Code's context menu is native on macOS and cannot be clicked, so the data that selects the menu is checked instead
    const id = commitOf("Add auth module");
    const context = JSON.parse((await rowOf(frame, id).getAttribute("data-vscode-context")) ?? "{}");
    check(context.id === id && context.webviewSection === "grid.commit", `context: ${JSON.stringify(context)}`);
    check(context.preventDefaultContextMenuItems === true, "the default Cut/Copy/Paste items are not suppressed");
  });
});
