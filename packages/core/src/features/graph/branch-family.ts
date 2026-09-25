/**
 * Branch-family classification (architect §4.3 `features/graph`): groups a branch name by its
 * conventional prefix (`feature/*`, `hotfix/*`, ...) so the revision graph and ref badges can give
 * every branch of the same kind the same color, independent of the arbitrary hash-picked palette
 * `layoutRevisionGraph` otherwise uses. Not part of the original app — a deviation adopted deliberately
 * (see docs/design/mac-refresh/branch-colors.html), not a port.
 */

/** Stable order: also the graph's family color-slot index (`layout.ts`) and `@gitext/tokens`' family key order. */
export const BRANCH_FAMILIES = ["main", "develop", "feature", "release", "hotfix", "bugfix", "chore", "refactor", "docs"] as const;

export type BranchFamily = (typeof BRANCH_FAMILIES)[number];

// Checked in array order; the first match wins. `main`/`develop` match the exact name (no owner
// gets to have a branch literally called "main" mean something else); everything else matches a
// `prefix/` convention. `bugfix` also covers the shorter `fix/` some teams use for the same thing.
const FAMILY_PATTERNS: readonly (readonly [BranchFamily, RegExp])[] = [
  ["main", /^(main|master)$/],
  ["develop", /^(develop|dev)$/],
  ["feature", /^feature\//],
  ["release", /^release\//],
  ["hotfix", /^hotfix\//],
  ["bugfix", /^(bugfix|fix)\//],
  ["chore", /^chore\//],
  ["refactor", /^refactor\//],
  ["docs", /^docs\//],
];

/** Classifies a branch's short name (not `refs/heads/...`) by its conventional prefix; `undefined` when it matches none. */
export function classifyBranchFamily(branchName: string): BranchFamily | undefined {
  return FAMILY_PATTERNS.find(([, pattern]) => pattern.test(branchName))?.[0];
}
