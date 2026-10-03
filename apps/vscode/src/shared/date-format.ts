/**
 * Relative dates for the revision grid, matching the design screen ("10:41 AM", "Yesterday",
 * "Mon", "3 months ago"). Pure: `now` and `locale` are parameters so tests are deterministic.
 */

const DAY_MS = 24 * 60 * 60 * 1000;

function startOfDay(date: Date): number {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

/** Whole calendar days between `date` and `now` (0 = same calendar day). */
function calendarDaysAgo(date: Date, now: Date): number {
  return Math.round((startOfDay(now) - startOfDay(date)) / DAY_MS);
}

/** Grid cell text for a unix-seconds timestamp; `undefined`/0 means "no date" and renders as an em dash. */
export function formatGridDate(
  unixSeconds: number | undefined,
  now: Date = new Date(),
  locale?: string,
): string {
  if (unixSeconds === undefined || unixSeconds <= 0) {
    return "—";
  }
  const date = new Date(unixSeconds * 1000);
  const days = calendarDaysAgo(date, now);
  // Future timestamps (clock skew) read as "today" rather than a negative age
  if (days <= 0) {
    return date.toLocaleTimeString(locale, { hour: "numeric", minute: "2-digit" });
  }
  if (days === 1) {
    return "Yesterday";
  }
  // Within the last week: the weekday name is shorter than "4 days ago" and what the design shows
  if (days < 7) {
    return date.toLocaleDateString(locale, { weekday: "short" });
  }
  if (days < 30) {
    const weeks = Math.floor(days / 7);
    return weeks === 1 ? "1 week ago" : `${weeks} weeks ago`;
  }
  const months = Math.floor(days / 30);
  if (months < 12) {
    return months === 1 ? "1 month ago" : `${months} months ago`;
  }
  const years = Math.floor(days / 365);
  return years <= 1 ? "1 year ago" : `${years} years ago`;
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
