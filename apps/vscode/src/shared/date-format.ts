const MINUTE = 60;
const HOUR = 3600;
const DAY = 86400;

function plural(count: number, unit: string): string {
  return count === 1 ? `1 ${unit} ago` : `${count} ${unit}s ago`;
}

/**
 * The revision grid's date cell: "3 minutes ago" style, the desktop's default "relative" date format
 * (same thresholds), so the two grids read the same. Pure: `now` is a parameter so tests are deterministic.
 * No date (0) is an empty cell, as in the desktop.
 */
export function formatRelativeDate(unixSeconds: number | undefined, now: Date = new Date()): string {
  if (unixSeconds === undefined || unixSeconds <= 0) {
    return "";
  }
  // A timestamp in the future (clock skew) reads as "0 seconds ago" rather than a negative age
  const seconds = Math.max(0, Math.round(now.getTime() / 1000 - unixSeconds));
  if (seconds < MINUTE) {
    return plural(seconds, "second");
  }
  if (seconds < HOUR) {
    return plural(Math.floor(seconds / MINUTE), "minute");
  }
  if (seconds < DAY) {
    return plural(Math.floor(seconds / HOUR), "hour");
  }
  if (seconds < DAY * 30) {
    return plural(Math.floor(seconds / DAY), "day");
  }
  if (seconds < DAY * 365) {
    return plural(Math.floor(seconds / (DAY * 30)), "month");
  }
  return plural(Math.floor(seconds / (DAY * 365)), "year");
}

/** "committed Mon, Jan 12 at 10:41 AM" for the commit details header. */
export function formatDetailDate(unixSeconds: number, locale?: string): string {
  if (unixSeconds <= 0) {
    return "";
  }
  const date = new Date(unixSeconds * 1000);
  const day = date.toLocaleDateString(locale, { weekday: "short", month: "short", day: "numeric" });
  const time = date.toLocaleTimeString(locale, { hour: "numeric", minute: "2-digit" });
  return `${day} at ${time}`;
}

/**
 * The grid's date cell in the desktop's chosen format (`appearance.dateFormat`): relative ("3 hours ago"),
 * ISO ("2026-01-14 10:41:00", local time) or the locale's own. No date (0) is an empty cell.
 */
export function formatGridDate(
  unixSeconds: number | undefined,
  format: "relative" | "iso" | "locale",
  now: Date = new Date(),
): string {
  if (unixSeconds === undefined || unixSeconds <= 0) {
    return "";
  }
  if (format === "relative") {
    return formatRelativeDate(unixSeconds, now);
  }
  const date = new Date(unixSeconds * 1000);
  if (format === "iso") {
    // Date and time both local (the desktop takes the date from `toISOString`, which is UTC: a commit made
    // late in the evening would show the next day there)
    const pad = (value: number): string => String(value).padStart(2, "0");
    return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${date.toTimeString().slice(0, 8)}`;
  }
  return date.toLocaleString();
}
