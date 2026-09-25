/**
 * Pure rules of the auto-update flow (docs/plan/02-mac-native M6-03): which release channel to
 * follow, when the weekly check is due, and the text shown for each state. The updater itself
 * (`electron-updater`) lives in the desktop main process.
 */
export type UpdateStatus =
  | { readonly kind: "unavailable"; readonly reason: string }
  | { readonly kind: "idle" }
  | { readonly kind: "checking" }
  | { readonly kind: "none"; readonly current: string }
  | { readonly kind: "available"; readonly version: string; readonly notes: string | undefined }
  | { readonly kind: "downloading"; readonly percent: number }
  | { readonly kind: "ready"; readonly version: string }
  | { readonly kind: "error"; readonly message: string };

/** Release channel: release candidates only for users who opted in. */
export function updateChannel(allowReleaseCandidates: boolean): "latest" | "rc" {
  return allowReleaseCandidates ? "rc" : "latest";
}

export const WEEK_MS = 7 * 24 * 60 * 60 * 1000;

/** A weekly check is due when it never ran, or the last run is at least a week old. A clock that went backwards counts as due. */
export function isWeeklyCheckDue(lastCheckedAt: number | undefined, now: number): boolean {
  return lastCheckedAt === undefined || now < lastCheckedAt || now - lastCheckedAt >= WEEK_MS;
}

/** Update errors can echo the feed URL (which may carry a token): never show or log one. */
export function sanitizeUpdateError(message: string): string {
  const cleaned = message.replace(/\S*:\/\/\S*/g, "the update server").replace(/\s+/g, " ").trim();
  return cleaned.length === 0 ? "The update check failed." : cleaned.slice(0, 300);
}

/** One line for the Check for Updates dialog. */
export function describeUpdateStatus(status: UpdateStatus): string {
  switch (status.kind) {
    case "unavailable":
      return status.reason;
    case "idle":
      return "";
    case "checking":
      return "Checking for updates…";
    case "none":
      return `GitExt ${status.current} is up to date.`;
    case "available":
      return `GitExt ${status.version} is available.`;
    case "downloading":
      return `Downloading… ${Math.round(status.percent)}%`;
    case "ready":
      return `GitExt ${status.version} is ready to install. Restart to finish updating.`;
    case "error":
      return status.message;
  }
}
