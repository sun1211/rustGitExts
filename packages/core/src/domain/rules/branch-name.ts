/**
 * Branch-name normalization per `git check-ref-format` (Original: `GitBranchNameNormaliser`).
 * Ported rule-by-rule (numbers match the original's, matching git's own rule numbering); rule 2
 * ("must contain at least one '/'") is not applicable here, same as the original.
 */
export interface GitBranchNameOptions {
  /** Replaces each illegal character/sequence removed by rules 1, 3, 4, 5, 7, 8, 9, 10. */
  readonly replacementToken: string;
  /** When false (the default), rule 6 also strips a trailing slash. */
  readonly allowTrailingSlash: boolean;
}

const RULE_03_CONSECUTIVE_DOTS = /\.{2,}/g;
const RULE_05_GLOB_CHARS = /[?*[]/g;
const RULE_06_CONSECUTIVE_SLASHES = /\/{2,}/g;
const RULE_07_TRAILING_DOTS = /\.+$/;
const RULE_08_AT_BRACE = /@\{/g;
const RULE_10_BACKSLASHES = /\\+/g;

/**
 * Normalizes `branchName` so it satisfies every `git check-ref-format` rule.
 * Returns `""` for a blank/whitespace-only input.
 */
export function normaliseBranchName(branchName: string | undefined, options: GitBranchNameOptions): string {
  if (branchName === undefined || branchName.trim().length === 0) {
    return "";
  }

  // Rules run in reverse numeric order so an earlier rule doesn't reintroduce a pattern a later
  // one already removed (Original: Normalise — "run rules in reverse order").
  let name = branchName;
  name = rule10RemoveBackslashes(name, options);
  name = rule09RejectBareAt(name, options);
  name = rule08RemoveAtBrace(name, options);
  name = rule07RemoveTrailingDots(name, options);
  name = rule05RemoveGlobChars(name, options);
  name = rule04ReplaceControlAndPunctuation(name, options);
  name = rule03CollapseConsecutiveDots(name, options);
  // Rule 6 runs after the character-level rules so it collapses slashes those rules may have left.
  name = rule06CollapseSlashes(name, options);
  name = rule01FixComponentBoundaries(name, options);
  return name;
}

/** Rule 1: no path component may start with `.` or end with `.lock`. */
function rule01FixComponentBoundaries(branchName: string, options: GitBranchNameOptions): string {
  const tokens = branchName.split("/").map((token) => {
    let t = token;
    if (t.startsWith(".")) {
      t = options.replacementToken + t.replace(/^\.+/, "");
    }
    if (t.toLowerCase().endsWith(".lock")) {
      t = t.slice(0, -".lock".length) + options.replacementToken + "lock";
    }
    return t;
  });
  return tokens.join("/");
}

/** Rule 3: no two consecutive dots anywhere. */
function rule03CollapseConsecutiveDots(branchName: string, options: GitBranchNameOptions): string {
  return branchName.replace(RULE_03_CONSECUTIVE_DOTS, options.replacementToken);
}

/**
 * Rule 4: no ASCII control chars, space, `~`, `^`, or `:`. Letters/digits (incl. Unicode) and
 * other printable path characters are kept.
 */
function rule04ReplaceControlAndPunctuation(branchName: string, options: GitBranchNameOptions): string {
  let result = "";
  for (const ch of branchName) {
    if (isValidBranchNameChar(ch)) {
      result += ch;
    } else {
      result += options.replacementToken;
    }
  }
  return result;
}

/**
 * A char is invalid under rule 4 when it is an ASCII control char, DEL, space, `~`, `^`, or `:`.
 * Everything else — letters/digits (incl. Unicode) and other punctuation — is left to rules 1, 3,
 * 5, 8, and 10, which each target one specific forbidden sequence.
 */
function isValidBranchNameChar(ch: string): boolean {
  const code = ch.codePointAt(0) ?? 0;
  if (code < 0x20 || code === 0x7f) {
    return false;
  }
  return ch !== " " && ch !== "~" && ch !== "^" && ch !== ":";
}

/** Rule 5: no `?`, `*`, or `[`. */
function rule05RemoveGlobChars(branchName: string, options: GitBranchNameOptions): string {
  return branchName.replace(RULE_05_GLOB_CHARS, options.replacementToken);
}

/** Rule 6: no leading/trailing slash, no repeated slashes. */
function rule06CollapseSlashes(branchName: string, options: GitBranchNameOptions): string {
  let name = branchName.replace(RULE_06_CONSECUTIVE_SLASHES, "/");
  if (name.startsWith("/")) {
    name = name.slice(1);
  }
  if (!options.allowTrailingSlash && name.endsWith("/")) {
    name = name.slice(0, -1);
  }
  return name;
}

/** Rule 7: no trailing dot. */
function rule07RemoveTrailingDots(branchName: string, options: GitBranchNameOptions): string {
  return branchName.replace(RULE_07_TRAILING_DOTS, options.replacementToken);
}

/** Rule 8: no `@{` sequence (reflog syntax). */
function rule08RemoveAtBrace(branchName: string, options: GitBranchNameOptions): string {
  return branchName.replace(RULE_08_AT_BRACE, options.replacementToken);
}

/** Rule 9: cannot be the single character `@`. */
function rule09RejectBareAt(branchName: string, options: GitBranchNameOptions): string {
  return branchName === "@" ? options.replacementToken : branchName;
}

/** Rule 10: no backslashes. */
function rule10RemoveBackslashes(branchName: string, options: GitBranchNameOptions): string {
  return branchName.replace(RULE_10_BACKSLASHES, options.replacementToken);
}
