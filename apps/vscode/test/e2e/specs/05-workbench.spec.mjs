// Integration with the workbench (plan V2-08, V5): which commands the palette offers, the Source Control button, key bindings (chords, and keys that belong to
// the Browse panel only while it has the keyboard), the theme the webview follows, and the Output channel.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { browseFrame, byId, check, click, closeAllEditors, extensionState, MOD, openBrowse, page, paletteCommand, paletteHas, quickInputOpen, quickInputTitle, repos, root, rowIds, runCommandId, selectedRowIds, setUserSettings, shot, suite, test, until, untilFocusSettled, rowOf } from "../lib/harness.mjs";

const manifest = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
/** The theme the webview shows (`data-theme` on its root element). */
const viewerTheme = (frame) => frame.evaluate(() => document.documentElement.dataset.theme);

await suite("workbench", {}, async () => {
  await test("the palette offers the GitExt commands a person runs by name, and hides those that only make sense from a menu with a commit or a file", async () => {
    // Scenario: the manifest hides 40+ commands from the palette (`when: false`): they need an argument that only a menu can give
    const hidden = manifest.contributes.menus.commandPalette.filter((e) => e.when === "false").map((e) => manifest.contributes.commands.find((c) => c.command === e.command));
    check(hidden.length > 30, `only ${hidden.length} commands are hidden`);
    for (const wanted of ["GitExt: Browse", "GitExt: Fetch", "GitExt: Pull (Merge)", "GitExt: Push", "GitExt: Commit…", "GitExt: Checkout Branch…", "GitExt: Stash", "GitExt: Select Active Repository…", "GitExt: Open Repository…", "GitExt: Show Output"]) {
      check(await paletteHas(wanted), `"${wanted}" is not offered`);
    }
    // A sample of the hidden ones, by their titles: none is offered
    for (const entry of hidden.filter((c) => ["Cherry Pick This Commit…", "Revert This Commit…", "Copy Commit Hash", "Discard Changes", "Open Changes", "Rebase Current Branch on This Commit…"].includes(c.title))) {
      check(!(await paletteHas(`GitExt: ${entry.title}`)), `"${entry.title}" is offered in the palette though it needs an argument`);
    }
  });

  await test("the palette shows the key chord beside a command that has one", async () => {
    // Scenario: Commit is bound to Cmd/Ctrl+Alt+G C
    await page().keyboard.press("Escape");
    await runCommandId("workbench.action.showCommands");
    await until(quickInputOpen, "the palette");
    await page().keyboard.type("GitExt: Commit…");
    await page().waitForTimeout(900);
    const rows = await page().evaluate(() => [...document.querySelectorAll(".quick-input-list .monaco-list-row")].map((r) => r.getAttribute("aria-label")));
    await page().keyboard.press("Escape");
    const row = rows.find((r) => r.startsWith("GitExt: Commit…"));
    check(row && /\bC\b/.test(row) && /Command|Ctrl/.test(row), `the Commit row reads "${row}"`);
  });

  await test("the GitExt view container has its Repositories view, and its toolbar buttons open Browse and refresh", async () => {
    // Scenario: the activity bar's GitExt icon; the view's title buttons (`view/title`)
    await runCommandId("workbench.view.extension.gitext");
    await until(async () => (await page().locator(".sidebar .pane-header", { hasText: "Repositories" }).count()) > 0, "the Repositories view");
    const actions = await page().locator(".sidebar .pane-header .action-label, .sidebar .title-actions .action-label").evaluateAll((els) => els.map((e) => e.getAttribute("aria-label") ?? ""));
    // (the label carries the key binding after the title: "Browse (⌥⌘G B)")
    check(actions.some((a) => a.startsWith("Browse")), `no Browse button in the view title: ${actions.join(", ")}`);
    check(actions.some((a) => a.startsWith("Refresh")), `no Refresh button in the view title: ${actions.join(", ")}`);
    await page().locator(`.sidebar .action-label[aria-label^="Browse"]`).first().click();
    await until(async () => (await extensionState()).browseOpen, "Browse to open from the view's button");
    await closeAllEditors();
  });

  await test("Source Control's repository toolbar has the Git Extensions button, and it opens Browse on that repository", async () => {
    // Scenario: the `scm/title` entry for repositories whose provider is Git
    await runCommandId("workbench.view.scm");
    const button = page().locator('.action-label[aria-label="Git Extensions"]').first();
    await button.waitFor({ timeout: 20000 });
    await shot("workbench-scm-button");
    await button.click();
    const state = await until(async () => { const s = await extensionState(); return s.browseOpen ? s : undefined; }, "Browse to open from the Source Control button");
    check(state.active === repos().demo, `Browse opened on ${state.active}`);
    await closeAllEditors();
  });

  await test("the key chord Cmd/Ctrl+Alt+G then B opens Browse, and F fetches, from anywhere in the window", async () => {
    // Scenario: the keyboard is in the editor area (no panel); chords are bound with `gitext.hasRepo`
    await closeAllEditors();
    await runCommandId("workbench.action.focusActiveEditorGroup");
    await untilFocusSettled();
    const chord = async (key) => { await page().keyboard.press(`${MOD}+Alt+g`); await page().waitForTimeout(250); await page().keyboard.press(key); };
    await chord("b");
    await until(async () => (await extensionState()).browseOpen, "Browse to open by its chord");
    await closeAllEditors();
    await runCommandId("workbench.action.focusActiveEditorGroup");
    await untilFocusSettled();
    const before = (await extensionState()).log.length;
    await chord("f");
    await until(async () => (await extensionState()).log.slice(before - 1).some((l) => l.includes("# Fetch")), "a Fetch to be logged by its chord", 20000);
  });

  await test("keys that belong to the Browse panel act only while it has the keyboard: the context key follows the focus, and Cmd/Ctrl+G asks for a commit", async () => {
    // Scenario: click in the panel, then move the focus to a text editor
    const frame = await openBrowse();
    await click(rowOf(frame, (await rowIds(frame))[0]));
    await until(async () => (await extensionState()).contextKeys["gitext.browseFocused"] === true, "browseFocused to be true while the panel has the keyboard");
    await page().keyboard.press(`${MOD}+g`);
    await until(async () => (await quickInputTitle()).includes("Go to commit"), "GitExt's Go to commit (not VS Code's Go to Line)");
    await page().keyboard.press("Escape");
    await until(async () => !(await quickInputOpen()), "the prompt to close");
    // Another editor takes the focus: the key is VS Code's again
    await runCommandId("workbench.action.quickOpen", "README.md");
    await page().waitForTimeout(500);
    await page().keyboard.press("Enter");
    await until(async () => (await extensionState()).contextKeys["gitext.browseFocused"] === false, "browseFocused to be false when a text editor has the keyboard", 20000);
    await closeAllEditors();
  });

  await test("Cmd/Ctrl+R in the panel refreshes the repository: git is asked again", async () => {
    // Scenario: the refresh key, bound for the panel (F5 on Windows and Linux)
    const frame = await openBrowse();
    await click(rowOf(frame, (await rowIds(frame))[0]));
    await until(async () => (await extensionState()).contextKeys["gitext.browseFocused"] === true, "the panel to have the keyboard");
    await page().waitForTimeout(800);
    const before = (await extensionState()).log.length;
    await page().keyboard.press(process.platform === "darwin" ? "Meta+r" : "F5");
    await until(async () => (await extensionState()).log.length > before + 3, "git to be asked again after the refresh key", 20000);
    await closeAllEditors();
  });

  await test("the Browse panel follows VS Code's light, dark and high-contrast themes live, and its graph colours change with them", async () => {
    // Scenario: change the colour theme in the settings (VS Code applies it live)
    const frame = await openBrowse();
    const lane = () => frame.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--gitext-app-graph-branch-1").trim());
    await setUserSettings({ "workbench.colorTheme": "Default Dark Modern" });
    await until(async () => (await viewerTheme(frame)) === "dark", "the dark theme");
    const dark = await lane();
    await setUserSettings({ "workbench.colorTheme": "Default Light Modern" });
    await until(async () => (await viewerTheme(frame)) === "light", "the light theme");
    const light = await lane();
    check(dark.length > 0 && light.length > 0 && dark !== light, `the graph's first lane is "${dark}" in dark and "${light}" in light`);
    await shot("theme-light");
    await setUserSettings({ "workbench.colorTheme": "Default High Contrast" });
    await until(async () => (await viewerTheme(frame)) === "dark", "the high-contrast dark theme");
    await setUserSettings({ "workbench.colorTheme": "Default High Contrast Light" });
    await until(async () => (await viewerTheme(frame)) === "light", "the high-contrast light theme");
    await setUserSettings({ "workbench.colorTheme": "Default Dark Modern" });
    await until(async () => (await viewerTheme(frame)) === "dark", "dark again");
    await closeAllEditors();
  });

  await test("Show Output and Show Command Log reveal the GitExt channel, with the git commands it ran", async () => {
    // Scenario: the channel lists every git call with its exit code
    await runCommandId("gitext.showOutput");
    await until(async () => (await page().locator(".part.panel").count()) > 0 && (await page().locator(".part.panel").isVisible()), "the panel to open");
    // The view shows the end of the log (timestamped lines): any git call will do. (Read through every line element, with the editor's non-breaking spaces made plain)
    const shown = () => page().locator(".part.panel .view-line").evaluateAll((els) => els.map((e) => (e.textContent ?? "").replace(/\u00a0/g, " ")).join("\n"));
    await until(async () => (await shown()).includes("> git "), "a git command in the channel");
    check((await shown()).includes("exit 0"), "the channel shows no exit code");
    // It is GitExt's channel the panel shows (the channel picker names it)
    check(((await page().locator(".part.panel .monaco-select-box, .part.panel select").first().textContent()) ?? "").includes("GitExt"), "the panel shows another channel");
    await shot("workbench-output");
    await runCommandId("workbench.action.closePanel");
  });

  await test("Open GitExt Settings opens the Settings editor filtered to GitExt's settings", async () => {
    // Scenario: the command behind the Browse toolbar's settings button
    await runCommandId("gitext.openSettings");
    await until(async () => (await page().locator(".settings-editor").count()) > 0, "the Settings editor");
    await until(async () => ((await page().locator(".settings-editor .suggest-input-container .view-lines, .settings-editor input").first().textContent().catch(() => "")) ?? "").includes("gitext") || (await page().locator(".settings-editor").textContent())?.includes("Repository Scan Max Depth"), "GitExt's settings to be listed");
    await closeAllEditors();
  });
});
