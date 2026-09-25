/**
 * Parses the "verb" style CLI invocation GitExt supports for OS shell integration (convention
 * §11 packaging notes): `gitext <verb> [path]`, e.g. what a "Git Extensions" Explorer context
 * menu entry or a `git gitext` alias would run. Pure parsing only — no `process.argv`/Node
 * access, so this stays in core and both desktop (Electron argv) and a future CLI wrapper can
 * reuse it.
 */

export const CLI_VERBS = ["browse", "commit", "push", "pull", "fetch", "clone", "settings"] as const;
export type CliVerb = (typeof CLI_VERBS)[number];

export interface CliInvocation {
  readonly verb: CliVerb;
  /** The repo (or clone destination, for `clone`) the verb should act on; absent opens the dashboard. */
  readonly path: string | undefined;
}

function isCliVerb(value: string): value is CliVerb {
  return (CLI_VERBS as readonly string[]).includes(value);
}

/**
 * `args` is the invocation's own argument list — e.g. `process.argv.slice(2)` for a plain Node
 * CLI, or `process.argv.slice(app.isPackaged ? 1 : 2)` for packaged-vs-dev Electron (Electron
 * has no built-in way to strip its own argv0/script path; the caller resolves that split).
 * Any leading flag (starting with "-") is skipped so `--no-sandbox` etc. never gets mistaken
 * for a verb or a path.
 */
export function parseCliArgs(args: readonly string[]): CliInvocation {
  const positional = args.filter((arg) => !arg.startsWith("-"));
  const [first, second] = positional;
  if (first !== undefined && isCliVerb(first)) {
    return { verb: first, path: second };
  }
  // No recognized verb: a bare path argument (e.g. double-clicking a repo folder association)
  // defaults to "browse", GitExt's normal landing view.
  return { verb: "browse", path: first };
}
