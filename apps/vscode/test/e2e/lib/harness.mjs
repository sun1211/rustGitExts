// The end-to-end harness (plan V6-03): starts the real VS Code with the extension under development, drives it with Playwright (`_electron`),
// reaches the Browse webview's frame, and offers the helpers every spec uses. The extension exposes a file-based control channel in this mode
// (src/host/testing/e2e-control.ts) for what Playwright cannot do from outside: state probes and running a command by id.
// Ported from the ViewDocs extension's harness (apps/vscode/test/e2e/lib/harness.mjs there); keep the two in step where they overlap.
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { _electron as electron } from "playwright-core";
import { findVsCode, findVsCodeCli } from "../../support/vscode-binary.mjs";
import { compareToBaseline } from "./visual.mjs";
import { buildEmptyFolder, buildWorkspace, createRestorer } from "../../support/repos.mjs";

// The git helpers scenarios use to change a repository from outside VS Code
export { commitFile, git, gitAt, pushFromAnotherClone, writeIn } from "../../support/repos.mjs";

const here = dirname(fileURLToPath(import.meta.url));
export const root = join(here, "..", "..", "..");
export const shotsDir = join(here, "..", "screenshots");
/** The platform's modifier for "the command key" (VS Code binds Cmd on macOS, Ctrl elsewhere). */
export const MOD = process.platform === "darwin" ? "Meta" : "Control";

/** Command line: --grep=<text> runs only matching tests (`a|b` for several), --update-baselines rewrites visual baselines, --visual includes the pixel comparisons. */
export const flags = {
  // `--grep=a|b` runs the tests whose name contains `a` or `b`
  grep: process.argv.find((a) => a.startsWith("--grep="))?.slice(7).toLowerCase().split("|"),
  updateBaselines: process.argv.includes("--update-baselines"),
  visual: process.argv.includes("--visual") || process.argv.includes("--update-baselines"),
  vsix: process.argv.includes("--vsix"),
};

/** Shared state of the run. */
const state = { app: undefined, page: undefined, work: undefined, repos: undefined, ctrl: undefined, profile: undefined, results: [], problems: [], requestId: 0, suite: "", vsix: undefined };

/** The workbench window's page. */
export const page = () => state.page;
/** The Electron application handle (main-process access). */
export const app = () => state.app;
/** Puts the demo repository and its remote back as they were built (call between scenarios that change them). */
export const restoreDemo = () => state.restore();
/** The folders and repositories of the run: `{ root, workspace, demo, remote, scripts }` (see support/repos.mjs). */
export const repos = () => state.repos;
/** The folder the run's files live in (workspace, remote, profiles). */
export const workFolder = () => state.work;

/** Fails the test unless the condition holds. */
export function check(condition, message) {
  if (!condition) throw new Error(message);
}

/** Waits for a condition (polled), failing with `what` after `timeout` ms. */
export async function until(condition, what, timeout = 25000) {
  // Short polls: the extension answers through promises, webview messages and animation frames
  const started = Date.now();
  for (;;) {
    const value = await condition();
    if (value) return value;
    check(Date.now() - started < timeout, `timed out waiting for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
}

/** Prepares the work folder: a clean screenshots folder and the workspace with its repositories. */
export function prepare() {
  rmSync(shotsDir, { recursive: true, force: true });
  mkdirSync(shotsDir, { recursive: true });
  // (short names: VS Code puts a socket in the user data folder, and a socket path may not be longer than about 100 characters on macOS)
  state.work = mkdtempSync(join(tmpdir(), "gxe-"));
  state.repos = buildWorkspace(state.work);
  state.restore = createRestorer(state.repos);
  return state.work;
}

/** Writes the profile's settings.json (merged over the defaults that keep a test window quiet). */
function writeSettings(profile, extra) {
  // VS Code reads `<user-data-dir>/User/settings.json`, and the user data dir is `<profile>/data`
  const dir = join(profile, "data", "User");
  mkdirSync(dir, { recursive: true });
  const settings = {
    "workbench.startupEditor": "none", "workbench.tips.enabled": false, "workbench.welcomePage.walkthroughs.openOnInstall": false,
    "security.workspace.trust.enabled": false, "update.mode": "none", "telemetry.telemetryLevel": "off", "extensions.autoUpdate": false,
    "chat.disableAIFeatures": true, "window.commandCenter": false, "editor.minimap.enabled": false, "workbench.editor.enablePreview": false,
    // Dialogs and file pickers drawn by VS Code itself: a native one is outside the page and cannot be driven
    "window.dialogStyle": "custom", "files.simpleDialog.enable": true,
    "workbench.secondarySideBar.defaultVisibility": "hidden", "workbench.auxiliaryBar.visible": false, "chat.commandCenter.enabled": false,
    ...extra,
  };
  writeFileSync(join(dir, "settings.json"), JSON.stringify(settings, undefined, 2));
}

/**
 * Starts VS Code.
 * `env` adds test hooks; `folder` is what opens (default: the workspace, `false`: an empty window, or any path); `keepProfile` reuses the previous profile;
 * `waitReady: false` skips waiting for the first repository state (a window where the extension does not read repositories);
 * `keepNotifications` leaves the messages the extension showed while starting (a missing git, Restricted Mode) on screen instead of clearing them.
 */
export async function launch({ env = {}, folder, args = [], settings = {}, keepProfile = false, size = [1280, 800], trust = true, waitReady = true, keepNotifications = false, vsix } = {}) {
  // 1. A profile (user data and extensions folders) per suite unless the suite continues the previous one
  if (!keepProfile || !state.profile) state.profile = mkdtempSync(join(state.work, "p-"));
  // Without `trust` the window starts with Workspace Trust switched on (no --disable-workspace-trust)
  writeSettings(state.profile, trust ? settings : { "security.workspace.trust.enabled": true, "security.workspace.trust.banner": "never", ...settings });
  state.ctrl = mkdtempSync(join(state.work, "c-"));
  const executablePath = findVsCode();
  check(executablePath, "no VS Code found: set GITEXT_VSCODE_PATH to its executable");
  const opens = folder === false ? undefined : (folder ?? state.repos.workspace);
  // 2. The real VS Code: with this extension loaded from source (`--disable-extensions` switches off the installed ones; VS Code's built-in Git extension stays,
  // as it does for a user), or, for `vsix`, the packaged extension installed into the profile and loaded the way a user's VS Code loads it
  if (vsix) installVsix(executablePath, vsix);
  state.app = await electron.launch({
    executablePath,
    args: [...(opens ? [opens] : []), ...(vsix ? [] : [`--extensionDevelopmentPath=${root}`]), `--user-data-dir=${join(state.profile, "data")}`, `--extensions-dir=${join(state.profile, "ext")}`,
      ...(vsix ? [] : ["--disable-extensions"]), "--skip-welcome", "--skip-release-notes", "--disable-telemetry", ...(trust ? ["--disable-workspace-trust"] : []), "--disable-gpu", "--no-sandbox", "--new-window", ...args],
    env: { ...process.env, GITEXT_E2E: "1", GITEXT_E2E_CONTROL: state.ctrl, ...env },
  });
  state.page = await state.app.firstWindow();
  // 3. Webview errors are collected and reported at the end of the suite (VS Code's own console noise is not ours to judge)
  state.page.on("console", (m) => {
    const url = m.location().url ?? "";
    if (m.type() === "error" && /vscode-webview|fake\.html/.test(url)) state.problems.push(`webview console: ${m.text()}`);
  });
  await state.page.waitForSelector(".monaco-workbench", { timeout: 60000 });
  // In Restricted Mode runs VS Code asks whether to trust the folder; Escape answers "no" and the window stays restricted
  if (!trust) { await state.page.waitForTimeout(2500); await state.page.keyboard.press("Escape"); await state.page.waitForTimeout(500); }
  // 4. A fixed window size, so layouts mean the same on every screen
  await state.app.evaluate(({ BrowserWindow }, [w, h]) => { BrowserWindow.getAllWindows()[0].setContentSize(w, h); }, size).catch(() => undefined);
  await state.page.waitForTimeout(500);
  // 5. The extension activates when VS Code has finished starting; its control channel answers from then on, and the first state follows discovery
  await extensionState();
  if (waitReady) await until(async () => (await extensionState()).state !== undefined, "the extension's first repository state", 40000);
  await ensureWindowFocus();
  // 6. A quiet window: no chat side bar, no notification toasts over the editor (VS Code's own "extensions are temporarily disabled" one is always there)
  await runCommandId("workbench.action.closeAuxiliaryBar");
  if (!keepNotifications) await runCommandId("notifications.clearAll");
}

/** Installs a VSIX into the current profile with VS Code's own command line (once per profile). */
function installVsix(executablePath, vsix) {
  const marker = join(state.profile, "vsix-installed");
  if (existsSync(marker)) return;
  const cli = findVsCodeCli(executablePath);
  check(cli, "no `code` command line tool found next to the VS Code executable");
  const result = spawnSync(cli, ["--install-extension", vsix, "--force", `--extensions-dir=${join(state.profile, "ext")}`, `--user-data-dir=${join(state.profile, "data")}`], { encoding: "utf8", shell: process.platform === "win32" });
  check(result.status === 0, `installing the VSIX failed: ${result.stdout}${result.stderr}`.slice(0, 600));
  writeFileSync(marker, "ok");
}

/** Packages the extension (a production build) into a VSIX once per run. Returns the VSIX path in the work folder. */
export function ensureVsix() {
  if (state.vsix) return state.vsix;
  execFileSync("pnpm", ["run", "package"], { cwd: root, stdio: "ignore" });
  state.vsix = join(state.work, "gitext.vsix");
  // The package script writes `gitext.vsix` next to package.json (ignored by git); the run works on a copy
  writeFileSync(state.vsix, readFileSync(join(root, "gitext.vsix")));
  return state.vsix;
}

/** Closes VS Code (if running). */
export async function quit() {
  await state.app?.close().catch(() => undefined);
  state.app = undefined;
  state.page = undefined;
}

/** Closes and starts again with the same profile: what a user does by quitting and reopening VS Code. */
export async function relaunch(options = {}) {
  await quit();
  await launch({ keepProfile: true, ...options });
}

/** A group of tests that share one VS Code window (fresh profile, optional hooks). */
export async function suite(name, options, body) {
  // 1. Announce the suite and start with a fresh problem list
  state.suite = name;
  console.log(`\n${name}`);
  state.problems.length = 0;
  await launch(options);
  // 2. Run the tests; whatever happens VS Code is closed afterwards
  try {
    await body();
  } finally {
    // A suite must end without errors in its webviews (CSP violations, React errors)
    const issues = [...state.problems];
    await test(`${name}: no console errors in the webviews`, async () => { check(issues.length === 0, issues.slice(0, 5).join("\n")); }, { quiet: issues.length === 0 });
    await quit();
  }
}

/** Runs one test: records pass or fail and keeps going. The name carries the plan id `[F-VSC-nn]`-style tag where the plan has one. */
export async function test(name, fn, { quiet = false, setup = false } = {}) {
  // --grep filters by name; a `setup` test (it opens what the following tests use) always runs
  if (flags.grep && !setup && !flags.grep.some((text) => name.toLowerCase().includes(text))) return;
  const started = Date.now();
  try {
    await fn();
    state.results.push({ name, ok: true });
    if (!quiet) console.log(`  ok   ${name} (${Date.now() - started} ms)`);
  } catch (err) {
    // Keep what the user would have seen at the point of failure
    await state.page?.screenshot({ path: join(shotsDir, `FAIL-${state.results.length}.png`) }).catch(() => undefined);
    state.results.push({ name, ok: false, error: String(err.message ?? err) });
    console.log(`  FAIL ${name}\n       ${String(err.message ?? err).split("\n").slice(0, 4).join("\n       ")}`);
  }
}

/** Removes the work folder (workspace, remote, profiles) unless `GITEXT_E2E_KEEP=1` asks to keep it for a look. */
export function cleanup() {
  if (!state.work) return;
  if (process.env.GITEXT_E2E_KEEP === "1") { console.log(`work folder kept: ${state.work}`); return; }
  // (VS Code may still be letting go of its profile files: a folder that cannot be removed now is left to the system's temp cleaning)
  try { rmSync(state.work, { recursive: true, force: true }); } catch { /* not worth failing a run for */ }
}

/** Prints the summary and returns the process exit code. */
export function report() {
  // 1. Count and list what failed
  const failed = state.results.filter((r) => !r.ok);
  console.log(`\n${state.results.length - failed.length}/${state.results.length} passed`);
  for (const f of failed) console.log(`  - ${f.name}`);
  // 2. The exit code tells CI whether anything failed
  return failed.length === 0 ? 0 : 1;
}

// ---- the control channel ---------------------------------------------------------------------------------------

/** Sends a request to the extension through the control folder and waits for its answer. */
export async function control(action, args = {}) {
  // 1. Write the request atomically (a half-written file is never read), with an id that the answer must carry
  const id = ++state.requestId;
  const inFile = join(state.ctrl, "in.json");
  writeFileSync(`${inFile}.tmp`, JSON.stringify({ id, action, args }));
  renameSync(`${inFile}.tmp`, inFile);
  // 2. Wait for the answer with the same id (the first one can take a while: the extension is still starting)
  const outFile = join(state.ctrl, "out.json");
  const answer = await until(() => { try { const a = JSON.parse(readFileSync(outFile, "utf8")); return a.id === id ? a : undefined; } catch { return undefined; } }, `the extension's answer to ${action}`, 60000);
  try { unlinkSync(outFile); } catch { /* the answer was already collected */ }
  check(!answer.error, `${action} failed: ${answer.error}`);
  return answer.result;
}

/** Sends a request and does not wait for the answer (for commands that end the extension host, such as reloading the window). */
export function fireControl(action, args = {}) {
  const id = ++state.requestId;
  const inFile = join(state.ctrl, "in.json");
  writeFileSync(`${inFile}.tmp`, JSON.stringify({ id, action, args }));
  renameSync(`${inFile}.tmp`, inFile);
}

/** The extension's state: repositories, the model behind the views, status bar texts, context keys, recent log lines. */
export const extensionState = () => control("state");

/** Runs a VS Code command by id and waits for it to finish. */
export const runCommandId = (id, ...args) => control("command", { id, args });

/**
 * Starts a command and returns at once: for a command that asks the person something (a quick pick, an input box, a confirmation), which the test
 * then answers through the window. Waiting for such a command would hold the control channel until it was answered.
 */
export const startCommand = (id, ...args) => control("command", { id, args, wait: false });

/** Waits until the published model satisfies `predicate` (the host refreshes it a moment after a repository changes). */
export const untilState = (predicate, what, timeout = 25000) => until(async () => { const s = await extensionState(); return s.state && predicate(s.state, s) ? s : undefined; }, what, timeout);

// ---- the workbench ---------------------------------------------------------------------------------------------

/**
 * Gives the VS Code window the operating system's focus when it has lost it (another application came to the front while a run was going on).
 * A window without focus gets no palette and no key bindings, whatever is sent to its page.
 */
export async function ensureWindowFocus() {
  if (await state.page.evaluate(() => document.hasFocus())) return;
  await state.app.evaluate(({ app, BrowserWindow }) => { app.focus({ steal: true }); BrowserWindow.getAllWindows()[0]?.focus(); }).catch(() => undefined);
  await state.page.bringToFront().catch(() => undefined);
  await state.page.waitForTimeout(300);
}

/**
 * Opens VS Code's command palette. It is opened by its command, not by the F1 key: a key pressed while the keyboard focus is inside a webview frame
 * (the Browse panel) sometimes never reaches VS Code, and the palette then does not open. The input is focused by VS Code itself, so typing works from here on.
 * (The key bindings are tested on their own, in 08-keys.)
 */
async function openPalette(prefix = "") {
  await ensureWindowFocus();
  await startCommand("workbench.action.showCommands");
  await until(quickInputOpen, "the command palette to open", 8000);
  if (prefix) await state.page.keyboard.type(prefix);
}

/** Quick Open: types the name of a file and opens it the way a user does. */
export async function quickOpen(name) {
  await ensureWindowFocus();
  await startCommand("workbench.action.quickOpen");
  await until(quickInputOpen, "Quick Open", 8000);
  await state.page.keyboard.type(name);
  await state.page.waitForTimeout(400);
  await state.page.keyboard.press("Enter");
}

/** The labels of the rows VS Code's quick input lists now (the command palette, a quick pick). */
export const quickInputRows = () => state.page.evaluate(() => [...document.querySelectorAll(".quick-input-list .monaco-list-row")].map((r) => r.getAttribute("aria-label") ?? r.textContent ?? ""));

/** The rows of the quick input once its list has stopped changing (the palette filters and re-sorts while the typed text is still being processed). */
async function settledRows(timeout = 4000) {
  let last = JSON.stringify(await quickInputRows());
  let stableSince = Date.now();
  const started = Date.now();
  while (Date.now() - stableSince < 400 && Date.now() - started < timeout) {
    await state.page.waitForTimeout(100);
    const now = JSON.stringify(await quickInputRows());
    if (now !== last) { last = now; stableSince = Date.now(); }
  }
  return JSON.parse(last);
}

/**
 * The command palette: runs the command whose title is `title`.
 * The list is let to settle first (a half-filtered list may hold a built-in `Git: Close Repository` on top while the typed text is still being processed),
 * then the row that is exactly this command is reached with the arrow keys: the palette ranks by its own score, and a longer title that contains the words
 * (`Amend Last Commit…` for `Commit…`) can come first. A row is the title alone, or followed by an ellipsis (part of the label of a command that asks something), or by its key binding or a note after a comma.
 */
export async function paletteCommand(title) {
  let seen;
  for (let attempt = 0; attempt < 6; attempt++) {
    await openPalette(title);
    const rows = await settledRows();
    const index = rows.findIndex((r) => r.startsWith(title) && [undefined, ",", "…"].includes(r[title.length]));
    if (index >= 0) {
      for (let i = 0; i < index; i++) await state.page.keyboard.press("ArrowDown");
      await state.page.keyboard.press("Enter");
      return;
    }
    // What the last attempt saw, for the failure message
    seen = { rows: rows.slice(0, 4), typed: await state.page.evaluate(() => document.querySelector(".quick-input-box input")?.value), hasFocus: await state.page.evaluate(() => document.hasFocus()) };
    await state.page.keyboard.press("Escape");
    await state.page.waitForTimeout(600);
  }
  throw new Error(`the command palette never listed "${title}" (last attempt: ${JSON.stringify(seen)})`);
}

/** True when the command palette lists a command whose title contains `title` (the palette is closed again afterwards). */
export async function paletteHas(title) {
  await openPalette(title);
  const rows = await settledRows();
  await state.page.keyboard.press("Escape");
  await state.page.waitForTimeout(150);
  return rows.some((r) => r.toLowerCase().includes(title.toLowerCase()));
}

/** True while VS Code's quick input (palette, quick pick, input box) is on screen. */
export const quickInputOpen = () => state.page.evaluate(() => { const w = document.querySelector(".quick-input-widget"); return Boolean(w) && getComputedStyle(w).display !== "none" && w.getBoundingClientRect().height > 0; });

/** The title line of the open quick input (a command's `title` option), or an empty string. */
export const quickInputTitle = () => state.page.evaluate(() => {
  // A closed quick input keeps its last title in the page, hidden: only a visible one counts
  const widget = document.querySelector(".quick-input-widget");
  const open = Boolean(widget) && getComputedStyle(widget).display !== "none" && widget.getBoundingClientRect().height > 0;
  return open ? (document.querySelector(".quick-input-title")?.textContent ?? "") : "";
});

/**
 * In VS Code's folder picker (`files.simpleDialog.enable`): types the folder's path, goes into it, and presses the picker's accept button.
 * The path is typed key by key: setting the field's value at once leaves the picker's idea of the current folder behind, and it then accepts the wrong one.
 */
export async function pickFolder(path) {
  const input = state.page.locator(".quick-input-box input");
  await input.click();
  await state.page.keyboard.press(`${MOD}+a`);
  await state.page.keyboard.type(path, { delay: 8 });
  await state.page.waitForTimeout(800);
  // Enter on a folder goes into it; the button then accepts the folder that is shown
  await state.page.keyboard.press("Enter");
  await state.page.waitForTimeout(800);
  await state.page.locator(".quick-input-widget").getByRole("button", { name: "Open Repository" }).click();
}

/**
 * Waits until the keyboard focus has stopped moving: it stays on the same element for a while. A panel just opened or revealed takes the focus a moment
 * later (or leaves it where it was, depending on what was clicked), and a quick input opened before that move is closed by it.
 */
export async function untilFocusSettled(timeout = 10000) {
  // The element's identity as far as a person could tell: its tag, classes and label
  const signature = () => state.page.evaluate(() => { const e = document.activeElement; return `${e?.tagName}|${e?.className}|${e?.getAttribute?.("aria-label") ?? ""}`; });
  let last = await signature();
  let stableSince = Date.now();
  const started = Date.now();
  while (Date.now() - stableSince < 600) {
    check(Date.now() - started < timeout, "the keyboard focus never settled");
    await state.page.waitForTimeout(100);
    const now = await signature();
    if (now !== last) { last = now; stableSince = Date.now(); }
  }
}

/** The validation message an input box shows under its field (empty when there is none). */
export const inputMessage = () => state.page.evaluate(() => document.querySelector(".quick-input-message")?.textContent?.trim() ?? "");

/** The rows of the open multi-select quick pick as `{ label, checked }` (a checkbox per row). */
export const pickRows = () => state.page.evaluate(() => [...document.querySelectorAll(".quick-input-list .monaco-list-row")].map((r) => ({ label: r.getAttribute("aria-label") ?? r.textContent ?? "", checked: r.getAttribute("aria-checked") === "true" })));

/** Waits for a quick pick whose title contains `title`, then returns its row labels. */
export async function waitForQuickPick(title, timeout = 15000) {
  try {
    return await until(async () => ((await quickInputTitle()).includes(title) ? await quickInputRows() : undefined), `the quick pick "${title}"`, timeout);
  } catch (error) {
    // Say what was on screen instead: a quick input that opened and closed again, or the wrong one, reads very differently
    const seen = { open: await quickInputOpen(), title: await quickInputTitle(), rows: (await quickInputRows()).slice(0, 4), toasts: await notifications() };
    throw new Error(`${error.message} (on screen: ${JSON.stringify(seen)})`);
  }
}

/** In an open quick pick: filters by `text`, then accepts the first row (Enter). */
export async function choose(text) {
  await state.page.keyboard.type(text);
  await state.page.waitForTimeout(400);
  await state.page.keyboard.press("Enter");
}

/** Waits for an input box (a command's `showInputBox`) with this title, types `text` and accepts it. */
export async function answerInput(title, text, timeout = 15000) {
  await until(async () => (await quickInputTitle()).includes(title), `the input box "${title}"`, timeout);
  // The box may start with a suggested value: select it all so the typed text replaces it
  await state.page.keyboard.press(`${MOD}+a`);
  await state.page.keyboard.type(text);
  await state.page.keyboard.press("Enter");
}

/** The open modal dialog (`window.dialogStyle: custom`): its message, detail and button labels, or `undefined` when none shows. */
export const dialog = () => state.page.evaluate(() => {
  const box = document.querySelector(".monaco-dialog-box");
  if (!box) return undefined;
  const text = (selector) => box.querySelector(selector)?.textContent?.trim() ?? "";
  return { message: text(".dialog-message-text"), detail: text(".dialog-message-detail"), buttons: [...box.querySelectorAll(".dialog-buttons .monaco-button")].map((b) => b.textContent?.trim() ?? "") };
});

/** Waits for a modal dialog whose message contains `text`. */
export const waitForDialog = (text, timeout = 15000) => until(async () => { const d = await dialog(); return d && d.message.includes(text) ? d : undefined; }, `a dialog saying "${text}"`, timeout);

/** Presses the dialog button with this label (or Cancel/Escape when `label` is undefined). */
export async function pressDialog(label) {
  if (label === undefined) { await state.page.keyboard.press("Escape"); return; }
  await state.page.locator(".monaco-dialog-box .dialog-buttons .monaco-button", { hasText: label }).first().click();
  await until(async () => (await dialog()) === undefined, "the dialog to close");
}

/** The messages of VS Code's notifications now on screen (error, warning and information toasts). */
export const notifications = () => state.page.evaluate(() => [...document.querySelectorAll(".notifications-toasts .notification-list-item-message")].map((n) => n.textContent ?? ""));

/** Waits for a notification whose text contains `text`. */
export const waitForNotification = (text, timeout = 15000) => until(async () => (await notifications()).find((n) => n.includes(text)), `a notification saying "${text}"`, timeout);

/** The text of the status bar (all items), for what a user reads at the bottom of the window. */
export const statusBarText = () => state.page.evaluate(() => document.querySelector(".statusbar")?.textContent ?? "");

/** Closes every editor. */
export async function closeAllEditors() {
  await runCommandId("workbench.action.closeAllEditors");
  await state.page.waitForTimeout(300);
}

/**
 * Changes user settings in the running window, one key at a time, through VS Code's configuration API (what the Settings editor does), and returns when
 * VS Code has applied them. A value of `undefined` removes the setting. (Editing settings.json from outside depends on VS Code's file watcher, which sometimes misses it.)
 */
export async function setUserSettings(extra) {
  for (const [key, value] of Object.entries(extra)) await control("setting", { key, value });
}

/** The text on the system clipboard (read in the main process). */
export const clipboardText = () => state.app.evaluate(({ clipboard }) => clipboard.readText());
/** Empties the clipboard. */
export const clearClipboard = () => state.app.evaluate(({ clipboard }) => clipboard.clear());

/** Saves a screenshot of the window for a human to look at. */
export const shot = (name) => state.page.screenshot({ path: join(shotsDir, `${name}.png`) });

/** Gives the editor the whole window (no side bars), so the Browse panel has the wide layout. */
export async function wideLayout(width = 1700, height = 950) {
  await state.app.evaluate(({ BrowserWindow }, [w, h]) => { BrowserWindow.getAllWindows()[0].setContentSize(w, h); }, [width, height]);
  await runCommandId("workbench.action.closeSidebar");
  await runCommandId("workbench.action.closeAuxiliaryBar");
  await state.page.waitForTimeout(500);
}

// ---- the Browse webview ----------------------------------------------------------------------------------------

/** Every frame of the page that holds the GitExt webview (its root element is `.vsc-root`). */
async function browseFrames() {
  const found = [];
  for (const frame of state.page.frames()) {
    if (await frame.$(".vsc-root").catch(() => undefined)) found.push(frame);
  }
  return found;
}

/** The frame of the Browse panel; waits for it. */
export const browseFrame = (timeout = 30000) => until(async () => (await browseFrames())[0], "the Browse webview", timeout);

/** Opens Browse (command `gitext.browse`) and returns its frame once the revision grid has rows. */
export async function openBrowse(timeout = 30000) {
  await runCommandId("gitext.browse");
  const frame = await browseFrame(timeout);
  await byId(frame, "grid-scroll").waitFor({ timeout });
  await byId(frame, "grid-scroll").locator("[data-testid^='row-']").first().waitFor({ timeout });
  await untilFocusSettled();
  return frame;
}

/** Locator by `data-testid` inside a frame. */
export const byId = (frame, id) => frame.locator(`[data-testid="${id}"]`);

/** The grid row of a commit (`row-<hash>`), or of a working-tree row (`index`, `worktree`). */
export const rowOf = (frame, id) => byId(frame, `row-${id}`);

/** The ids of the rows the grid shows now, top to bottom (commit hashes, with `index` and `worktree` for the working-tree rows). */
export const rowIds = (frame) => frame.evaluate(() => [...document.querySelectorAll("[data-testid='grid-scroll'] [data-testid^='row-']")].map((r) => r.getAttribute("data-testid").slice(4)));

/** The ids of the selected rows. */
export const selectedRowIds = (frame) => frame.evaluate(() => [...document.querySelectorAll("[data-testid='grid-scroll'] [data-testid^='row-'].grid-row-selected")].map((r) => r.getAttribute("data-testid").slice(4)));

/**
 * Clicks an element of a webview the way a hand does: the pointer arrives, rests for a moment, then presses. Playwright's own `click()` presses
 * at once, and a VS Code webview does not take such a click (its pointer overlay needs the move first).
 */
export async function click(locator, { timeout = 15000, modifiers = [], button = "left" } = {}) {
  // 1. Wait until the element is on screen, then find its centre in window coordinates
  await locator.waitFor({ state: "visible", timeout });
  const box = await locator.boundingBox();
  check(box, "the element to click has no box");
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await ensureWindowFocus();
  // 2. Move, rest, press and release (with modifier keys held when asked: Shift and Cmd/Ctrl extend a selection)
  await state.page.mouse.move(x, y);
  await state.page.waitForTimeout(120);
  for (const key of modifiers) await state.page.keyboard.down(key);
  await state.page.mouse.down({ button });
  await state.page.mouse.up({ button });
  for (const key of modifiers.slice().reverse()) await state.page.keyboard.up(key);
  await state.page.waitForTimeout(80);
}

/** Clicks the element with a test id inside a frame. */
export const clickId = (frame, id) => click(byId(frame, id));

/** Compares the Browse frame (its iframe element) with its pixel baseline; the mouse is parked on a blank part of the panel so no hover shows. */
export async function visual(name, frame) {
  // 0. VS Code's own toasts cover the corner of the frame and time out by themselves
  await runCommandId("notifications.clearAll");
  const element = await frame.frameElement();
  // The mouse is parked on a blank part of the panel itself (the grid below the last row): outside the webview, its page is never told the pointer left, and a hover card stays
  const area = await element.boundingBox();
  await state.page.mouse.move(area.x + area.width * 0.75, area.y + 330);
  await state.page.waitForTimeout(200);
  const shoot = () => element.screenshot({ animations: "disabled", caret: "hide" });
  // 1. Wait until two shots in a row are identical: rows and relative dates arrive in the background
  await state.page.waitForTimeout(300);
  let buffer = await shoot();
  for (let i = 0; i < 25; i++) {
    await state.page.waitForTimeout(200);
    const next = await shoot();
    const same = next.equals(buffer);
    buffer = next;
    if (same) break;
  }
  // 2. Compare with (or write) the baseline of this platform
  const result = compareToBaseline(name, buffer, flags.updateBaselines);
  check(result.ok, result.message);
}

/** A folder with no repository inside the work folder (for the "no repository" screens). */
export const emptyFolder = () => buildEmptyFolder(state.work);
