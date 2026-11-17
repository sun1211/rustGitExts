/**
 * The toolbar's search toggles (Match case, Whole word, Regex) as the pattern git is given.
 *
 * `git log --grep/--author/--committer/-G` take one regular expression each, and `--regexp-ignore-case` /
 * `--extended-regexp` are global flags of the walk, so everything the toggles mean has to be said inside the
 * pattern text (Whole word) or in those two flags (case, dialect). This is the only place that decides it.
 * Original: `FilterInfo.IgnoreCase` (`--regexp-ignore-case`, on by default); the whole-word and literal modes
 * are new (the original always handed the typed text to git as a regex).
 */

/** What the user switched on beside the search field. */
export interface TextMatchOptions {
  /** Letter case must be identical (the "Aa" toggle). Off: `--regexp-ignore-case`. */
  readonly matchCase: boolean;
  /** The text only counts as a whole word, never inside a longer word (the "ab" toggle). */
  readonly wholeWord: boolean;
  /** The text is a regular expression (the ".*" toggle). Off: every character is taken literally. */
  readonly regex: boolean;
}

/** What a field search starts as: case-insensitive, literal text, anywhere in a word. */
export const DEFAULT_TEXT_MATCH: TextMatchOptions = { matchCase: false, wholeWord: false, regex: false };

/** Characters an extended regular expression gives a meaning to; each one is escaped to be matched as itself. */
const ERE_SPECIAL_CHARS = /[\\^$.|?*+()[\]{}]/g;

/** `text` as an extended regular expression that matches exactly that text. */
export function escapeForExtendedRegex(text: string): string {
  // A backslash before a special character is a literal in every POSIX ERE implementation (glibc, macOS, git's compat/regex)
  return text.replace(ERE_SPECIAL_CHARS, "\\$&");
}

/**
 * A character that cannot be part of a word: anything but a letter, digit or `_`. POSIX classes rather than
 * `\b`, `\<` or `\w`, which are GNU/PCRE extensions: git on macOS (system regex) and on Windows (compat regex)
 * do not agree on them, but all of them know `[[:alnum:]]`.
 */
const NON_WORD = "[^[:alnum:]_]";

/**
 * The pattern git matches for `text` under `options`, always an extended regular expression (so the caller
 * passes `--extended-regexp` whenever it uses this). Empty text gives an empty pattern.
 */
export function buildTextPattern(text: string, options: TextMatchOptions): string {
  // Nothing typed: no pattern, so the caller adds no filter at all
  if (text.length === 0) {
    return "";
  }
  // Literal text is escaped; a regex is the user's own, and a failure to compile it is git's to report
  const body = options.regex ? text : escapeForExtendedRegex(text);
  // Anywhere in a word is what git does with the body as it is
  if (!options.wholeWord) {
    return body;
  }
  // Whole word: a line start or a non-word character before, and a line end or a non-word character after.
  // The body is grouped so an alternation (`a|b`) stays inside the boundaries instead of splitting them
  return `(^|${NON_WORD})(${body})(${NON_WORD}|$)`;
}

/** `true` when the toggles ask for anything other than git's own default (so the walk needs the extra flags). */
export function isDefaultTextMatch(options: TextMatchOptions): boolean {
  return options.matchCase === DEFAULT_TEXT_MATCH.matchCase && options.wholeWord === DEFAULT_TEXT_MATCH.wholeWord && options.regex === DEFAULT_TEXT_MATCH.regex;
}
