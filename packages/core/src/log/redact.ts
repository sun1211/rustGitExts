/**
 * Redacts secrets from argv/URLs/log context before anything reaches a sink or the Git Command Log
 * view (convention §13). Runs on every log entry, and on every argv shown in the UI.
 */

const USERINFO_URL_PATTERN = /^([a-z][a-z0-9+.-]*:\/\/)([^/@]+)@/i;
const TOKEN_LOOKING_FLAG_PATTERN = /^(--(?:token|password|auth)=)(.+)$/i;

/** Strips `user:pass@` userinfo from a URL, keeping the scheme and host for diagnosability. */
export function redactUrl(url: string): string {
  return url.replace(USERINFO_URL_PATTERN, "$1***@");
}

/**
 * Redacts the `user:pass@` userinfo of every URL inside free text (command output such as
 * `git remote -v` or `git config --list`, which echo remote URLs verbatim), keeping scheme and host.
 */
export function redactUrlsInText(text: string): string {
  return text.replace(/\b([a-z][a-z0-9+.-]*:\/\/)[^\s/@]+@/gi, "$1***@");
}

/**
 * Redacts one argv token: URLs get their userinfo stripped, and `--token=`/`--password=`-shaped
 * flags have their value replaced outright. Everything else passes through unchanged.
 */
export function redactArgvToken(token: string): string {
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(token)) {
    return redactUrl(token);
  }
  const flagMatch = TOKEN_LOOKING_FLAG_PATTERN.exec(token);
  if (flagMatch) {
    return `${flagMatch[1]}***`;
  }
  return token;
}

/** Redacts every token in an argv array (used before logging or displaying a `GitCommand`). */
export function redactArgv(argv: readonly string[]): readonly string[] {
  return argv.map(redactArgvToken);
}

/**
 * Fields that may appear in log `context` (convention §13's allow-list). Never log credentials,
 * file contents, diffs, commit messages, author emails, full paths, or `{UserInput}` values.
 */
export type LogContext = Readonly<{
  repoId?: string;
  commandKind?: string;
  exitCode?: number;
  durationMs?: number;
  count?: number;
  size?: number;
  errorKind?: string;
  engine?: string;
  platform?: string;
  gitVersion?: string;
}>;
