/**
 * Builds a git argv array (Original: `ArgumentBuilder`/`GitArgumentBuilder`).
 *
 * Deviation from the original: the original joins tokens into one shell command-line string
 * (`ArgumentString`). GitExt never does that — `GitRunner` always receives an argv **array** and
 * spawns without a shell (convention §11.1, §11.3), which removes an entire class of quoting and
 * injection bugs. So this builder collects tokens directly, with no quoting step.
 */
export class ArgumentBuilder {
  private readonly tokens: string[] = [];

  get isEmpty(): boolean {
    return this.tokens.length === 0;
  }

  /** Adds one token. Blank/`undefined` tokens are silently skipped (Original: Add — "null or whitespace has no effect"). */
  add(token: string | undefined): this {
    if (token !== undefined && token.trim().length > 0) {
      this.tokens.push(token);
    }
    return this;
  }

  /** Adds `token` only when `condition` is true. */
  addWhen(condition: boolean, token: string): this {
    return condition ? this.add(token) : this;
  }

  /** Adds `whenTrue` or `whenFalse` depending on `condition` (Original: the `{ isUp, "--up", "--down" }` form). */
  addOneOf(condition: boolean, whenTrue: string, whenFalse: string): this {
    return this.add(condition ? whenTrue : whenFalse);
  }

  /** Adds each of `tokens` in order, skipping blanks (Original: AddRange). */
  addAll(...tokens: readonly (string | undefined)[]): this {
    for (const token of tokens) {
      this.add(token);
    }
    return this;
  }

  /** Adds every item from an iterable, skipping blanks. */
  addRange(tokens: Iterable<string | undefined>): this {
    for (const token of tokens) {
      this.add(token);
    }
    return this;
  }

  /**
   * Adds `--` followed by each path, unless `paths` is empty. Callers must put this before any
   * path list so git never mistakes a path for a revision or option (convention §11.1).
   */
  addPaths(paths: readonly string[]): this {
    if (paths.length === 0) {
      return this;
    }
    this.add("--");
    return this.addRange(paths);
  }

  toArgv(): readonly string[] {
    return [...this.tokens];
  }
}

const GIT_CONFIG_KEY_PATTERN = /^[a-zA-Z][a-zA-Z0-9-]*\.[a-zA-Z0-9.-]+$/;

/** One `-c key=value` override (Original: `GitConfigItem`). */
export interface GitConfigItem {
  readonly key: string;
  readonly value: string;
}

/**
 * A `GitArgumentBuilder` for one command: emits global git options, then `-c key=value` per
 * config item, then the command name, then the command's own arguments (Original: `GitArgumentBuilder`).
 */
export class GitArgumentBuilder extends ArgumentBuilder {
  private readonly command: string;
  private readonly gitOptions: readonly string[];
  private readonly configItems: GitConfigItem[];

  constructor(command: string, options?: { readonly gitOptions?: readonly string[]; readonly configItems?: readonly GitConfigItem[] }) {
    super();
    if (!/^[a-z0-9_.-]+$/.test(command)) {
      throw new Error(`Git command "${command}" contains invalid characters.`);
    }
    this.command = command;
    this.gitOptions = options?.gitOptions ?? [];
    this.configItems = [...(options?.configItems ?? [])];
  }

  /** Adds (or replaces, by key) one `-c key=value` config override. */
  addConfig(item: GitConfigItem): this {
    if (!GIT_CONFIG_KEY_PATTERN.test(item.key)) {
      throw new Error(`Git config key "${item.key}" is not of the form "section.name".`);
    }
    const existingIndex = this.configItems.findIndex((existing) => existing.key.toLowerCase() === item.key.toLowerCase());
    if (existingIndex === -1) {
      this.configItems.push(item);
    } else {
      this.configItems[existingIndex] = item;
    }
    return this;
  }

  override toArgv(): readonly string[] {
    const argv: string[] = [...this.gitOptions];
    for (const item of this.configItems) {
      argv.push("-c", `${item.key}=${item.value}`);
    }
    argv.push(this.command);
    argv.push(...super.toArgv());
    return argv;
  }
}
