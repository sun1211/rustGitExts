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
  args: [process.env.CAPTURE_MAIN ?? "dist/main/index.mjs", "--no-sandbox", "--use-mock-keychain", `--user-data-dir=${userData}`],
  env: { ...process.env, GITEXT_INTERFACE_STYLE: STYLE, GITEXT_NO_QUIT_PROMPT: "1" },
});
const page = await app.firstWindow();
await page.waitForLoadState("domcontentloaded");
await app.evaluate(({ BrowserWindow }) => { const w = BrowserWindow.getAllWindows()[0]; w.setContentSize(1280, 773); w.center(); });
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

async function ensureRepo() {
  if (await page.locator("[data-testid=revision-grid]").count()) return;
  await page.evaluate((dir) => new Promise((res) => { const b = globalThis.gitextBridge; const id = "shots-open-" + Math.random(); const off = b.onMessage((m) => { if (m.kind === "response" && m.id === id) { off(); res(); } }); b.send({ kind: "request", id, method: "openRepository", params: [dir] }); }), repo);
  await page.reload(); await page.waitForSelector("[data-testid=revision-grid]", { timeout: 20000 }); await page.waitForTimeout(1200);
}

// P8-01: the dialogs of the menu bar that the first set skipped. Only these entries are run: none opens Finder, a terminal or the network.
const WANTED = process.argv[4].split(",");
const click = (id) => app.evaluate(({ Menu }, wanted) => { const walk = (items) => { for (const it of items) { if (it.id === wanted) return it; const r = it.submenu ? walk(it.submenu.items) : undefined; if (r) return r; } }; const f = walk(Menu.getApplicationMenu()?.items ?? []); if (!f || !f.enabled) return false; f.click(); return true; }, id);
await ensureRepo();
await page.locator("[data-testid=row-commit]").nth(1).click(); await page.waitForTimeout(600);
for (const theme of ["light", "dark"]) {
  await page.evaluate((t) => new Promise((res) => { const b = globalThis.gitextBridge; const ask = (method, params, then) => { const id = "p8-" + method + Math.random(); const off = b.onMessage((m) => { if (m.kind === "response" && m.id === id) { off(); then(m.result); } }); b.send({ kind: "request", id, method, params }); }; ask("getSettings", [], (s) => ask("updateSettings", [{ appearance: { ...s.appearance, theme: t } }], res)); }), theme);
  await page.waitForTimeout(500);
  await shot(`${theme}-browse`);
  for (const id of WANTED) {
    const ok = await click(id); await page.waitForTimeout(700);
    if (!ok) { console.log("DISABLED", id); continue; }
    if ((await page.locator("[role=dialog]").count()) === 0) { console.log("NO DIALOG", id); continue; }
    await page.mouse.move(2, 2); await shot(`${theme}-${id}`); await closeAll();
  }
}
writeFileSync(join(OUT, "index.json"), JSON.stringify(index, null, 1));
await app.close();
