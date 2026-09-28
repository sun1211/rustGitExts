/**
 * Real avatar images for a commit's author, sourced from the author's own accounts rather than
 * generated locally: GitHub first (when the commit email is one of GitHub's own noreply addresses,
 * which uniquely identifies the account), then Gravatar as a fallback (the same service GitHub's
 * own web UI falls back to for commits whose email isn't tied to a GitHub account). The UI tries
 * each candidate URL in order and only falls back to the initials avatar when every image 404s or
 * the network is unavailable (`avatar.tsx`).
 */

import { md5Hex } from "./md5.js";

/** GitHub's two noreply email shapes: the current `<id>+<login>@…` and the legacy `<login>@…`. */
const GITHUB_NOREPLY_PATTERN = /^(?:(\d+)\+)?([^@]+)@users\.noreply\.github\.com$/i;

/** Default rendered pixel size requested from the avatar services (2x for HiDPI at the grid's 18-22px). */
const DEFAULT_AVATAR_SIZE = 64;

/**
 * The GitHub avatar URL for a commit email, when it is one of GitHub's noreply addresses — the only
 * case where the email deterministically names a GitHub account without an extra network lookup.
 * `undefined` for any other email (a public/company email isn't guaranteed to belong to a GitHub login).
 */
export function getGithubAvatarUrl(email: string, size: number = DEFAULT_AVATAR_SIZE): string | undefined {
  const match = GITHUB_NOREPLY_PATTERN.exec(email.trim());
  if (match === null) {
    return undefined;
  }
  const [, id, login] = match;
  if (id !== undefined && id.length > 0) {
    return `https://avatars.githubusercontent.com/u/${id}?v=4&s=${size}`;
  }
  // Legacy noreply addresses (no numeric id) still resolve through the login-based endpoint.
  return `https://github.com/${login}.png?size=${size}`;
}

/** The Gravatar URL for any email address; `d=404` so the caller's `<img onError>` can detect "no Gravatar" and fall further back. */
export function getGravatarUrl(email: string, size: number = DEFAULT_AVATAR_SIZE): string {
  const hash = md5Hex(email.trim().toLowerCase());
  return `https://www.gravatar.com/avatar/${hash}?s=${size}&d=404`;
}

/**
 * Every avatar URL worth trying for this author, in priority order (GitHub, then Gravatar), or an
 * empty list when there is no email to look one up by — the caller renders initials in that case.
 */
export function getAvatarUrlCandidates(email: string | undefined, size: number = DEFAULT_AVATAR_SIZE): readonly string[] {
  const trimmed = email?.trim();
  if (trimmed === undefined || trimmed.length === 0) {
    return [];
  }
  const github = getGithubAvatarUrl(trimmed, size);
  const candidates = github === undefined ? [] : [github];
  return [...candidates, getGravatarUrl(trimmed, size)];
}
