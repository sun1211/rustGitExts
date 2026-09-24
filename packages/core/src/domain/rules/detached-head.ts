/**
 * Detects `git symbolic-ref`/branch-display strings that mean "detached HEAD" rather than a real
 * branch name (Original: `DetachedHeadParser`).
 */
export const DETACHED_BRANCH_LABEL = "(no branch)";
export const UNKNOWN_BRANCH_NAME = "???";

const DETACHED_PREFIXES = ["(no branch", "(detached from ", "(HEAD detached at "];
const SHA_SUFFIX_PATTERN = /^\(.* (?<sha1>.*)\)$/;

/** True when `branch` is one of the synthetic labels git/GitExt use for a detached HEAD. */
export function isDetachedHeadLabel(branch: string | undefined): branch is string {
  return branch !== undefined && DETACHED_PREFIXES.some((prefix) => branch.startsWith(prefix));
}

/** Extracts the short SHA from a detached-HEAD label, e.g. `"(HEAD detached at abc1234)"` → `"abc1234"`. */
export function tryParseDetachedHeadSha(text: string): string | undefined {
  if (!isDetachedHeadLabel(text)) {
    return undefined;
  }
  return SHA_SUFFIX_PATTERN.exec(text)?.groups?.["sha1"];
}
