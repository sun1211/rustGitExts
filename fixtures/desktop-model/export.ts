/**
 * Exports `$SRC` desktop-model results to `fixtures/desktop-model/cases.json` (P2-06).
 * Run from `packages/core`:  pnpm exec vite-node ../../fixtures/desktop-model/export.ts
 * Sections: cli, tools, openUrls, terminals, badges, titles, notifications, updates, sheets, menus, chromes, windows, fits.
 * Left out on purpose (the Rust port differs, see libs/desktop-model/src/text.rs): labels cut inside a surrogate pair.
 */
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseCliArgs } from "../../packages/core/src/features/cli-verbs/parse.js";
import { createConfigLookup, defaultToolCommand, isBuiltinTool, readToolConfig, toolNameFromPath } from "../../packages/core/src/features/external-tools/index.js";
import { planMessageSheet, sanitizeContextMenu } from "../../packages/core/src/features/native-dialogs.js";
import { buildOpenInTerminalArgs, dockBadgeText, isAbsolutePath, operationNotification, parseOpenUrl, windowTitleFor } from "../../packages/core/src/features/os-integration.js";
import { WEEK_MS, describeUpdateStatus, isWeeklyCheckDue, sanitizeUpdateError, updateChannel, type UpdateStatus } from "../../packages/core/src/features/updates.js";
import { decodeWindowState, fitWindowState, utilityWindowChrome, windowChrome } from "../../packages/core/src/features/window-chrome.js";

const here = dirname(fileURLToPath(import.meta.url));

function prng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const random = prng(2029);
const int = (n: number): number => Math.floor(random() * n);
const pick = <T>(items: readonly T[]): T => items[int(items.length)] as T;
const json = (value: unknown): unknown => JSON.parse(JSON.stringify(value)); // drops undefined like the wire does

const ARGS = ["browse", "commit", "push", "pull", "fetch", "clone", "settings", "bogus", "Commit", "/repo/path", "C:\\x", "--no-sandbox", "-x", "-", "", "a b", "é"];
const cli = Array.from({ length: 300 }, () => {
  const args = Array.from({ length: int(5) }, () => pick(ARGS));
  return { args, result: json(parseCliArgs(args)) };
});

const TOOLS = ["meld", "vimdiff", "My Diff", "", "  ", " meld ", "kdiff3", "custom", "bc", "BC", "deltawalker", "vscode"];
const KEYS = ["merge.tool", "diff.tool", "mergetool.cmd", "mergetool.path", "difftool.cmd", "difftool.path"];
const toolCases = Array.from({ length: 300 }, () => {
  const entries: { key: string; value: string }[] = [];
  const tool = pick(TOOLS);
  for (let i = int(8); i > 0; i -= 1) {
    const roll = int(3);
    const key = roll === 0 ? pick(KEYS) : `${pick(["mergetool", "difftool"])}.${tool.trim() || "meld"}.${pick(["cmd", "path"])}`;
    entries.push({ key, value: pick(["run", "/p", "", "  ", " x ", tool, "meld", "a=b"]) });
  }
  const lookup = createConfigLookup(entries);
  const kind = pick(["mergetool", "difftool"] as const);
  return { entries, kind, config: json(readToolConfig(kind, lookup)) };
});
const PATHS = ["/Apps/My Diff.exe", "C:\\Tools\\Kdiff3.EXE", "x.cmd", "x.BAT", "x.app", "x.sh", "x.exe.sh", "x.sh.txt", "a  b\tc.exe", "", ".exe", "/x/", "noext", "a.ExE ", "é.exe", "x.sH", " .sh", "a\u00a0b.exe", "\ufeffx", "dir\\sub/file name.app"];
const toolNames = PATHS.map((path) => ({ path, name: toolNameFromPath(path), builtin: isBuiltinTool(path), merge: defaultToolCommand("mergetool", path), diff: defaultToolCommand("difftool", path) }));
const builtins = ["vimdiff", "vimdiff1", "vimdiff3", "nvimdiff2", "gvimdiff3", "vscode", "bc", "bc3", "bc4", "emerge", "winmerge", "araxis", "opendiff", "kdiff3", "meld", "p4merge", "xxdiff", "tkdiff", "diffuse", "diffmerge", "ecmerge", "examdiff", "guiffy", "kompare", "tortoisemerge", "smerge", "codecompare", "deltawalker", "BC", "Meld", "vimdiff4", "nvimdiff", "gvimdiff", "", "bc5"].map((tool) => ({ tool, builtin: isBuiltinTool(tool) }));

const URL_PATHS = ["%2FUsers%2Fme%2Frepo", "/tmp/x", "C%3A%5Ccode%5Crepo", "%5C%5Cserver%5Cshare", "relative%2Fdir", "", "%2F%00x", "%2Ftmp%2Fa%20b", "%2Ftmp%2F%C3%A9", "%2Ftmp%2F%F0%9F%98%80", "%E0%A4%A", "%C3", "%C3%28", "%ED%A0%80", "%F8%80%80%80%80", "%C0%80", "%2F%zz", "%2", "%", "/a+b", "%2Fa%2Bb"];
const URL_VERBS = [undefined, "browse", "commit", "rm", "", "Commit", "settings", "clone", "%63ommit"];
const openUrls: { url: string; result: unknown }[] = [];
for (let i = 0; i < 400; i += 1) {
  const parts: string[] = [];
  const fields = int(4);
  for (let f = 0; f < fields; f += 1) {
    const roll = int(6);
    if (roll < 3) parts.push(`path=${pick(URL_PATHS)}`);
    else if (roll === 3) {
      const verb = pick(URL_VERBS);
      if (verb !== undefined) parts.push(`verb=${verb}`);
    } else if (roll === 4) parts.push(pick(["", "x", "x=1=2", "=", "&", "%70ath=%2Ftmp"]));
    else parts.push(`path=${pick(URL_PATHS)}=ignored`);
  }
  const prefix = pick(["gitext://open?", "gitext://open?", "gitext://open?", "gitext://open", "gitext://run?", "https://example.com/open?", "GITEXT://open?", "gitext://open?\n", " gitext://open?"]);
  const url = prefix + parts.join("&") + pick(["", "", "", "\n", "\u2028"]);
  openUrls.push({ url, result: json(parseOpenUrl(url) ?? null) });
}
openUrls.push(...["gitext://open?path=%2FUsers%2Fme%2Frepo", "gitext://open?path=%2Ftmp%2Fr&verb=commit", "https://example.com/open?path=/tmp/x", "gitext://run?path=/tmp/x", "gitext://open", "gitext://open?path=relative/dir", "gitext://open?path=/tmp/x&verb=rm", "not a url"].map((url) => ({ url, result: json(parseOpenUrl(url) ?? null) })));

const ABS = ["/Users/me/repo", "C:\\code\\repo", "C:/x", "\\\\server\\share", "repo", "../x", "", "/tmp/x\u0000y", "c:", "c:x", "1:\\x", "/", "\\x", "é:\\x", "/a\u001fb", "/a b", "\\\\"];
const absolutes = ABS.map((path) => ({ path, absolute: isAbsolutePath(path) }));
const APPS = ["iTerm", "/Applications/Warp.app", "-n", "/bin/sh", "", "  ", " Terminal ", "Terminal", "/x.app", "/x.APP", "a\u0001b", "\ufeffiTerm", "\u0085iTerm", "-", "/"];
const terminals = Array.from({ length: 150 }, () => {
  const app = pick(APPS);
  const directory = pick(ABS);
  return { app, directory, args: json(buildOpenInTerminalArgs(app, directory) ?? null) };
});
const badges = (["off", "changes", "aheadBehind"] as const).flatMap((mode) => [0, 1, 3, 999, 1000, 5000, -4].flatMap((changed) => [0, 9, 1000].map((ahead) => ({ mode, changed, ahead, text: dockBadgeText(mode, { changedFiles: changed, ahead }) }))));
const NAMES = [undefined, "", "my-repo", "é repo", "x"];
const titles = NAMES.flatMap((repo) => [undefined, "", "main", "feature/x"].map((branch) => ({ repo: repo ?? null, branch: branch ?? null, title: windowTitleFor(repo, branch) })));
const OPS = ["Fetch", "Push https://user:secret@host/x.git", "", "   ", "https://a", "a https://b c", "see ftp://x/y now", "x://", "a:/b", "  Pull  ", "\ufefffoo://bar\ufeffbaz", "a\u0085b://c", "😀://x"];
const notifications = OPS.flatMap((operation) => [undefined, "", "repo", "https://u:p@h/r", "re po://x y"].flatMap((repo) => [true, false].map((ok) => ({ operation, repo: repo ?? null, ok, text: operationNotification(operation, ok, repo) }))));

const WEEKS = [undefined, 0, 1, WEEK_MS, 10 * WEEK_MS - WEEK_MS, 10 * WEEK_MS - WEEK_MS + 1, 10 * WEEK_MS + 1000];
const weekly = WEEKS.map((last) => ({ last: last ?? null, now: 10 * WEEK_MS, due: isWeeklyCheckDue(last, 10 * WEEK_MS) }));
const ERRORS = ["Cannot fetch https://user:tok@example.com/feed.yml: 404", "   ", "", "x".repeat(1000), "a\n\n b\t\tc", "http://a http://b", "err ://x", "😀".repeat(200), "\ufeff\u00a0x\u00a0\ufeff", "a\u0085b", "u://\u3000v://"];
const errors = ERRORS.map((message) => ({ message, clean: sanitizeUpdateError(message) }));
const statuses: UpdateStatus[] = [
  { kind: "unavailable", reason: "Updates are not configured." }, { kind: "idle" }, { kind: "checking" }, { kind: "none", current: "1.2.0" }, { kind: "available", version: "1.3.0", notes: undefined },
  { kind: "available", version: "1.3.0", notes: "n" }, { kind: "ready", version: "1.3.0" }, { kind: "error", message: "boom" },
  ...[0, 0.4, 0.5, 0.49999999999999994, 1.5, 2.5, 41.6, 99.5, 100, -0.5, -1.5, -2.5, -0, 1e21, 123456789.5].map((percent) => ({ kind: "downloading", percent }) as UpdateStatus),
];
const updates = statuses.map((status) => ({ status: json(status), text: describeUpdateStatus(status) }));
const channels = [false, true].map((rc) => ({ rc, channel: updateChannel(rc) }));

const sheets = Array.from({ length: 120 }, () => {
  const input: Record<string, unknown> = { title: pick(["Reset?", "", "é"]), message: pick(["m", "", "line\nbreak"]), okLabel: pick(["OK", "Delete", ""]) };
  if (random() < 0.4) input["cancelLabel"] = pick(["Nope", "", "Cancel"]);
  if (random() < 0.3) input["hideCancel"] = pick([true, false]);
  if (random() < 0.3) input["danger"] = pick([true, false]);
  if (random() < 0.3) input["checkboxLabel"] = pick(["Do not ask again", ""]);
  return { input, plan: json(planMessageSheet(input as never)) };
});

function menuNode(depth: number): unknown {
  const roll = int(14);
  if (roll === 0) return pick([null, 3, "x", [], true]);
  if (roll === 1) return { label: "no id" };
  if (roll === 2) return { id: 5 };
  const item: Record<string, unknown> = { id: pick(["a", "b", "", "é"]) };
  if (random() < 0.6) item["label"] = pick(["Label", "", "x".repeat(450), "é".repeat(401), 5]);
  if (random() < 0.3) item["key"] = pick(["checkout", "k".repeat(450), 3, ""]);
  if (random() < 0.4) item["enabled"] = pick([true, false, "no", 0, null]);
  if (random() < 0.4) item["checked"] = pick([true, false, "yes", 1]);
  if (random() < 0.4) item["type"] = pick(["normal", "checkbox", "radio", "separator", "bogus", 7]);
  if (random() < 0.3 && depth < 9) item["children"] = pick([[menuNode(depth + 1), menuNode(depth + 1)], "x", null, [], { 0: 1 }]);
  return item;
}
const menus: { input: unknown; result: unknown }[] = Array.from({ length: 200 }, () => {
  const input = pick([Array.from({ length: int(6) }, () => menuNode(0)), "x", null, {}, 3]);
  return { input, result: json(sanitizeContextMenu(input)) };
});
let deep: unknown = [{ id: "leaf", label: "leaf" }];
for (let i = 0; i < 20; i += 1) deep = [{ id: `n${i}`, label: "n", children: deep }];
let exact: unknown = [{ id: "leaf", label: "leaf" }];
for (let i = 0; i < 6; i += 1) exact = [{ id: `n${i}`, label: "n", children: exact }];
const many = Array.from({ length: 1000 }, (_, i) => ({ id: `i${i}`, label: "x" }));
const nestedMany = Array.from({ length: 30 }, (_, i) => ({ id: `g${i}`, children: Array.from({ length: 30 }, (_, j) => ({ id: `g${i}-${j}` })) }));
for (const input of [deep, exact, many, nestedMany]) menus.push({ input, result: json(sanitizeContextMenu(input)) });

const chromes = (["mac", "windows", "linux"] as const).flatMap((platform) => (["native", "classic"] as const).flatMap((style) => [true, false].map((dark) => ({ platform, style, dark, main: json(windowChrome(platform, style, dark)), utility: json(utilityWindowChrome(platform, style, dark)) }))));

const NUMS = [0, 100, 199, 200, 640, 1000, 1280.5, 1920, 4000, -50, 3000, 1800, 1200, 2000.25];
const windowTexts: (string | null)[] = [null, "", "not json", "null", "5", "\"x\"", "[]", "{}", "[1]", JSON.stringify({ width: 10, height: 10 }), JSON.stringify({ x: 10, y: 20, width: 1000, height: 700, isMaximized: false, isFullScreen: true })];
for (let i = 0; i < 200; i += 1) {
  const state: Record<string, unknown> = {};
  if (random() < 0.9) state["width"] = pick([...NUMS, "1000", null, true]);
  if (random() < 0.9) state["height"] = pick([...NUMS, "700", null]);
  if (random() < 0.7) state["x"] = pick([...NUMS, "5", null]);
  if (random() < 0.7) state["y"] = pick([...NUMS, null]);
  if (random() < 0.5) state["isMaximized"] = pick([true, false, "true", 1]);
  if (random() < 0.5) state["isFullScreen"] = pick([true, false, 0]);
  windowTexts.push(JSON.stringify(state));
}
const windows = windowTexts.map((text) => ({ text, state: json(decodeWindowState(text === null ? undefined : text) ?? null) }));
const DISPLAYS = [[{ x: 0, y: 0, width: 1920, height: 1080 }], [{ x: 0, y: 0, width: 1920, height: 1080 }, { x: 1920, y: 0, width: 1280, height: 1024 }], [{ x: -1280, y: 0, width: 1280, height: 1024 }, { x: 0, y: 0, width: 1920, height: 1080 }], [{ x: 0, y: 0, width: 1000, height: 1000 }, { x: 0, y: 0, width: 1000, height: 1000 }], []];
const fits = Array.from({ length: 400 }, () => {
  const saved = random() < 0.1 ? null : { x: random() < 0.15 ? undefined : pick(NUMS), y: random() < 0.15 ? undefined : pick(NUMS), width: pick([200, 640, 1000, 1280.5, 4000]), height: pick([200, 700, 800, 3000]), isMaximized: false, isFullScreen: false };
  const displays = pick(DISPLAYS);
  return { saved: json(saved), displays, bounds: json(fitWindowState(saved ?? undefined, displays)) };
});

writeFileSync(join(here, "cases.json"), JSON.stringify({ cli, toolCases, toolNames, builtins, openUrls, absolutes, terminals, badges, titles, notifications, weekly, errors, updates, channels, sheets, menus, chromes, windows, fits }));
console.log(`cli=${cli.length} tools=${toolCases.length} urls=${openUrls.length} notifications=${notifications.length} menus=${menus.length} windows=${windows.length} fits=${fits.length}`);
