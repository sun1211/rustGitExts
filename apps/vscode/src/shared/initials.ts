/**
 * Avatar initials and color for an author. Same rules as the desktop's `Avatar` (initials of the first and
 * last word of the name; the background is one of the graph's lane colors picked by a hash of the name), so an
 * author looks the same in both apps. No picture lookup: the webview makes no network requests.
 */

/** Up to two initials from a display name ("A. Kim" → "AK", "madonna" → "M"). */
export function authorInitials(name: string): string {
  const parts = name
    .trim()
    .split(/\s+/)
    .filter((part) => part.length > 0);
  const first = parts[0]?.[0] ?? "?";
  // A single word contributes one letter; two or more use the first and the last word
  const second = parts.length > 1 ? (parts[parts.length - 1]?.[0] ?? "") : "";
  return `${first}${second}`.toUpperCase();
}

/** The graph has seven lane colors (`--gitext-app-graph-branch-1..7`). */
const LANE_COUNT = 7;

/** Deterministic hue of a name: the desktop's hash, kept identical so colors match across the two apps. */
function hueFromString(text: string): number {
  let hash = 0;
  for (const character of text) {
    hash = (hash * 31 + character.charCodeAt(0)) % 360;
  }
  return hash;
}

/** CSS color of an author's avatar: a lane color picked from the name, so one person always keeps one color. */
export function avatarColor(name: string): string {
  return `var(--gitext-app-graph-branch-${(hueFromString(name) % LANE_COUNT) + 1})`;
}
