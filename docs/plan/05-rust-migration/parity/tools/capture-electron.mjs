// Captures screenshots + layout JSON of the Electron app (classic layout) into OUT.
import { _electron as electron } from "playwright";
import electronPath from "electron";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const OUT = process.argv[2];
const STYLE = process.argv[3] ?? "classic";
mkdirSync(OUT, { recursive: true });
const git = (d, ...a) => execFileSync("git", a, { cwd: d, encoding: "utf8", env: { ...process.env, GIT_AUTHOR_DATE: "2025-03-01T10:00:00", GIT_COMMITTER_DATE: "2025-03-01T10:00:00" } });
const write = (d, p, c) => { mkdirSync(join(d, p, ".."), { recursive: true }); writeFileSync(join(d, p), c); };

// A repository with branches, tags, a stash, a remote and local changes.
const repo = join(mkdtempSync(join(tmpdir(), "gitext-shots-")), "demo-repo");
mkdirSync(repo, { recursive: true });
git(repo, "init", "-q", "-b", "main"); git(repo, "config", "user.email", "dev@example.com"); git(repo, "config", "user.name", "Demo Dev");
const commit = (f, c, m) => { write(repo, f, c); git(repo, "add", "."); git(repo, "commit", "-q", "-m", m); };
commit("README.md", "# Demo\n", "Initial commit");
commit("src/app.ts", "export const a = 1;\n", "Add app module");
git(repo, "tag", "v1.0");
git(repo, "checkout", "-q", "-b", "feature/login");
commit("src/login.ts", "export const login = () => 1;\n", "Add login form");
commit("src/login.ts", "export const login = () => 2;\nexport const logout = () => 0;\n", "Fix login redirect\n\nLong body line explaining the change.");
git(repo, "checkout", "-q", "main");
commit("docs/guide.md", "guide\n", "Write the guide");
git(repo, "merge", "-q", "--no-ff", "feature/login", "-m", "Merge branch 'feature/login'");
git(repo, "tag", "-a", "v1.1", "-m", "Release 1.1");
const remote = mkdtempSync(join(tmpdir(), "gitext-shots-remote-"));
git(remote, "init", "-q", "--bare", "-b", "main");
git(repo, "remote", "add", "origin", remote); git(repo, "push", "-q", "origin", "main");
write(repo, "src/app.ts", "export const a = 2;\n"); git(repo, "stash", "push", "-q", "-m", "WIP on app");
write(repo, "src/app.ts", "export const a = 3;\n"); write(repo, "notes.txt", "untracked\n");

const userData = mkdtempSync(join(tmpdir(), "gitext-shots-ud-"));
const app = await electron.launch({
  executablePath: electronPath,
  args: ["dist/main/index.mjs", "--no-sandbox", "--use-mock-keychain", `--user-data-dir=${userData}`],
  env: { ...process.env, GITEXT_INTERFACE_STYLE: STYLE, GITEXT_NO_QUIT_PROMPT: "1" },
});
const page = await app.firstWindow();
await page.waitForLoadState("domcontentloaded");
await app.evaluate(({ BrowserWindow }) => { const w = BrowserWindow.getAllWindows()[0]; w.setSize(1280, 800); w.center(); });
await page.waitForTimeout(1500);

const index = [];
let n = 0;
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 60);
/** Full-window screenshot + layout dump (every data-testid element's rect and key styles). */
async function shot(name, note = "") {
  n += 1;
  const base = `${String(n).padStart(3, "0")}-${slug(name)}`;
  await page.waitForTimeout(350);
  await page.screenshot({ path: join(OUT, `${base}.png`) });
  const layout = await page.evaluate(() => {
    const out = [];
    for (const el of document.querySelectorAll("[data-testid], [role=dialog], .ui-dialog, .ui-menu-popup, .ui-popover")) {
      const r = el.getBoundingClientRect();
      if (r.width === 0 && r.height === 0) continue;
      const cs = getComputedStyle(el);
      out.push({ testid: el.getAttribute("data-testid"), tag: el.tagName.toLowerCase(), cls: el.className?.toString().slice(0, 80), role: el.getAttribute("role"),
        text: (el.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 60),
        x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height),
        font: `${cs.fontSize} ${cs.fontFamily.split(",")[0]}`, color: cs.color, bg: cs.backgroundColor });
    }
    return out;
  });
  writeFileSync(join(OUT, `${base}.layout.json`), JSON.stringify(layout, null, 1));
  index.push({ file: `${base}.png`, name, note });
  console.log(base);
}
async function closeAll() {
  for (let i = 0; i < 6; i++) {
    if ((await page.locator(".ui-dialog, [role=dialog], .ui-menu-popup, .ui-popover").count()) === 0) return;
    await page.keyboard.press("Escape"); await page.waitForTimeout(150);
  }
}
const SKIP = /exit|quit|close|clean|delete|remove|reset|clear|gc|verify|bash|terminal|undo|abort|skip|update|check/i;

await shot("dashboard-empty", "no repositories yet");
// Menus on the Dashboard
for (const m of ["start", "tools", "help"]) {
  if (await page.locator(`[data-testid=menu-${m}]`).count()) { await page.locator(`[data-testid=menu-${m}]`).click(); await shot(`dashboard-menu-${m}`); await closeAll(); }
}

// Open the demo repository through the bridge as the Open dialog would
async function ensureRepo() {
  if (await page.locator("[data-testid=revision-grid]").count()) return;
  await page.evaluate((dir) => new Promise((res) => { const b = globalThis.gitextBridge; const id = "shots-open-" + Math.random(); const off = b.onMessage((m) => { if (m.kind === "response" && m.id === id) { off(); res(); } }); b.send({ kind: "request", id, method: "openRepository", params: [dir] }); }), repo);
  await page.reload(); await page.waitForSelector("[data-testid=revision-grid]", { timeout: 20000 }); await page.waitForTimeout(1200);
}
await ensureRepo();
await shot("browse-no-selection", "repository open, nothing selected");
await page.locator("[data-testid=row-commit]").nth(1).click(); await page.waitForTimeout(800);
await shot("browse-commit-selected", "second row selected: lower pane shows commit info/diff");
// Lower-pane tabs
for (const tab of await page.locator("[role=tab]").all()) {
  const label = ((await tab.textContent()) ?? "").trim(); if (!label) continue;
  await tab.click().catch(() => {}); await shot(`lower-tab-${label}`);
}
await page.locator("[data-testid=row-worktree], [data-testid=row-index]").first().click().catch(() => {}); await page.waitForTimeout(600);
await shot("browse-worktree-row", "working tree / index row selected");
// Context menu on a commit row
await page.locator("[data-testid=row-commit]").first().click({ button: "right" }); await shot("context-menu-commit-row"); await closeAll();
// Toolbar buttons -> popovers / dialogs
for (const id of ["toolbar-branch", "toolbar-branch-filter", "toolbar-pull", "toolbar-push", "toolbar-commit", "toolbar-search", "toolbar-settings", "toolbar-repo", "toolbar-refresh"]) {
  const el = page.locator(`[data-testid=${id}]`).first();
  if (await el.count()) { await el.click().catch(() => {}); await shot(`toolbar-${id.replace("toolbar-", "")}`); await closeAll(); }
}
// Find bar
await page.keyboard.press("Control+f"); await shot("find-bar"); await closeAll();

// Crawl every menu: open it, screenshot the popup, then run each enabled entry and screenshot what it opens
await ensureRepo();
const menus = await page.locator("[data-testid^=menu-]").evaluateAll((els) => els.map((e) => e.getAttribute("data-testid").replace("menu-", "")).filter((s) => !s.includes("-")));
for (const m of menus) {
  await closeAll(); await ensureRepo();
  await page.locator(`[data-testid=menu-${m}]`).click({ timeout: 5000 }).catch(() => {}); await page.waitForSelector(".ui-menu-popup", { timeout: 3000 }).catch(() => {});
  await shot(`menu-${m}-open`);
  const items = await page.locator(".ui-menu-popup [data-menu-id]").evaluateAll((els) => els.map((e) => ({ id: e.getAttribute("data-menu-id"), text: (e.textContent ?? "").replace(/\s+/g, " ").trim(), disabled: e.getAttribute("aria-disabled") === "true" || e.classList.contains("ui-menu-row-disabled"), sub: e.getAttribute("aria-haspopup") })));
  await closeAll();
  for (const it of items) {
    if (it.disabled || it.sub || SKIP.test(it.text) || !it.id) continue;
    try {
      await ensureRepo();
      await page.locator(`[data-testid=menu-${m}]`).click(); await page.waitForSelector(".ui-menu-popup", { timeout: 3000 });
      await page.locator(`.ui-menu-popup [data-menu-id='${it.id}']`).first().click({ timeout: 3000 });
      await page.waitForTimeout(700);
      await shot(`menu-${m}-${it.text}`, `menu ${m} > ${it.text}`);
    } catch (e) { console.log("skip", m, it.text, String(e).slice(0, 80)); }
    await closeAll();
  }
}
// Settings pages
await page.locator("[data-testid=menu-tools]").click().catch(() => {});
await closeAll();
writeFileSync(join(OUT, "index.json"), JSON.stringify(index, null, 1));
await app.close();
console.log("done", n);
