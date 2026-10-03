/** Avatar initials and a stable lane color for an author, as drawn in the design ("AK", "JS"). */

/** Up to two initials from a display name ("A. Kim" → "AK", "madonna" → "M"). */
export function authorInitials(name: string): string {
  const words = name
    .split(/[\s._-]+/)
    .map((word) => word.trim())
    .filter((word) => word.length > 0);
  if (words.length === 0) {
    return "?";
  }
  const first = words[0]?.charAt(0) ?? "";
  // A single word contributes one letter; two or more use the first and the last word
  const last = words.length > 1 ? (words[words.length - 1]?.charAt(0) ?? "") : "";
  return `${first}${last}`.toUpperCase();
}

/** Lane color slot (1-based, 1..8: the design's `--lane-N` tokens) derived from the e-mail so one person always keeps one color. */
export function avatarColorSlot(authorEmail: string): number {
  let hash = 0;
  for (const char of authorEmail.toLowerCase()) {
    hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  }
  return (hash % 8) + 1;
}
