/**
 * Pure helpers for OS integration on macOS (and shared where sensible): `gitext://` links, the
 * "Open in Terminal" command line, Dock badge text, window titles and notification text. Kept in
 * core so the rules (what is trusted, what is redacted) are unit-tested without Electron.
 */
import { CLI_VERBS, type CliVerb } from "./cli-verbs/parse.js";
import type { DockBadgeMode } from "./settings/registry.js";

/** True for a POSIX (`/x`) or Windows (`C:\x`, `\\server\x`) absolute path without control characters. */
export function isAbsolutePath(path: string): boolean {
  if (path.length === 0 || /[\u0000-\u001f]/.test(path)) {
    return false;
  }
  return path.startsWith("/") || /^[A-Za-z]:[\\/]/.test(path) || path.startsWith("\\\\");
}

export interface OpenUrlRequest {
  readonly path: string;
  readonly verb: CliVerb;
}

/**
 * `gitext://open?path=/abs/dir&verb=browse`. The link comes from outside the app, so it is only
 * ever allowed to name an absolute directory and one of the known verbs: nothing in it is executed.
 */
export function parseOpenUrl(url: string): OpenUrlRequest | undefined {
  // Core has no URL global (no DOM/Node types), so the tiny fixed shape is matched directly
  const match = /^gitext:\/\/open\?(.*)$/.exec(url);
  if (match?.[1] === undefined) {
    return undefined;
  }
  const params = new Map<string, string>();
  for (const pair of match[1].split("&")) {
    const [rawKey, rawValue = ""] = pair.split("=");
    try {
      params.set(decodeURIComponent(rawKey ?? ""), decodeURIComponent(rawValue));
    } catch {
      return undefined; // malformed percent-encoding
    }
  }
  const path = params.get("path");
  const verb = params.get("verb") ?? "browse";
  if (path === undefined || !isAbsolutePath(path) || !(CLI_VERBS as readonly string[]).includes(verb)) {
    return undefined;
  }
  return { path, verb: verb as CliVerb };
}

/**
 * Argument list for `open -a <App> <dir>` (argv array, never a shell string, so paths with spaces
 * or quotes are safe). `appName` is an app name (`iTerm`) or an absolute `.app` path.
 */
export function buildOpenInTerminalArgs(appName: string, directory: string): readonly string[] | undefined {
  const app = appName.trim();
  const invalid = app.length === 0 || app.startsWith("-") || /[\u0000-\u001f]/.test(app);
  const isPath = app.startsWith("/");
  if (invalid || (isPath && !app.endsWith(".app")) || !isAbsolutePath(directory)) {
    return undefined;
  }
  return ["-a", app, directory];
}

export interface DockBadgeInput {
  readonly changedFiles: number;
  readonly ahead: number;
}

/** Text for `app.dock.setBadge`; empty clears it. */
export function dockBadgeText(mode: DockBadgeMode, input: DockBadgeInput): string {
  const count = mode === "changes" ? input.changedFiles : mode === "aheadBehind" ? input.ahead : 0;
  if (count <= 0) {
    return "";
  }
  return count > 999 ? "999+" : String(count);
}

/** Window title: `repo — branch`, or just the app name on the dashboard. */
export function windowTitleFor(repoName: string | undefined, branch: string | undefined): string {
  if (repoName === undefined || repoName.length === 0) {
    return "GitExt";
  }
  return branch === undefined || branch.length === 0 ? repoName : `${repoName} — ${branch}`;
}

export interface NotificationText {
  readonly title: string;
  readonly body: string;
}

/**
 * Text for a "background operation finished" notification. Repository content never appears:
 * no file names, commit messages, and any URL (which may carry credentials) is replaced.
 */
export function operationNotification(operation: string, succeeded: boolean, repoName: string | undefined): NotificationText {
  const safeOperation = operation.replace(/\S*:\/\/\S*/g, "…").trim() || "Operation";
  const where = repoName === undefined || repoName.length === 0 ? "" : ` in ${repoName.replace(/\S*:\/\/\S*/g, "…")}`;
  return { title: "GitExt", body: `${safeOperation} ${succeeded ? "finished" : "failed"}${where}` };
}
