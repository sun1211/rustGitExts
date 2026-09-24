/** Parses `git config --list -z --show-origin` output. Original: `EffectiveGitConfigSettings` support. */

export interface GitConfigEntry {
  readonly key: string;
  readonly value: string;
  readonly origin: string | undefined;
}

/**
 * With `--show-origin -z`, each entry is `<origin>\t<key>=<value>` NUL-terminated; multi-line
 * values keep embedded newlines intact (that's exactly why `-z` is required here, not `\n`).
 */
export function parseConfigListOutput(text: string): readonly GitConfigEntry[] {
  const tokens = text.split("\0");
  if (tokens.length > 0 && tokens[tokens.length - 1] === "") {
    tokens.pop();
  }
  const entries: GitConfigEntry[] = [];
  for (const token of tokens) {
    if (token.length === 0) {
      continue;
    }
    const tabIndex = token.indexOf("\t");
    const hasOrigin = tabIndex !== -1;
    const origin = hasOrigin ? token.slice(0, tabIndex) : undefined;
    const rest = hasOrigin ? token.slice(tabIndex + 1) : token;
    const eqIndex = rest.indexOf("\n");
    if (eqIndex === -1) {
      // No embedded newline: key=value on the single remaining line.
      const equalsIndex = rest.indexOf("=");
      entries.push({
        key: equalsIndex === -1 ? rest : rest.slice(0, equalsIndex),
        value: equalsIndex === -1 ? "" : rest.slice(equalsIndex + 1),
        origin,
      });
      continue;
    }
    // Multi-line value form: "key\nvalue..." (git emits this instead of key=value when the value
    // contains a newline, to keep the format unambiguous).
    entries.push({ key: rest.slice(0, eqIndex), value: rest.slice(eqIndex + 1), origin });
  }
  return entries;
}

/** Looks up the last value for `key` (git config semantics: later entries override earlier ones). */
export function getLastConfigValue(entries: readonly GitConfigEntry[], key: string): string | undefined {
  let value: string | undefined;
  for (const entry of entries) {
    if (entry.key === key) {
      value = entry.value;
    }
  }
  return value;
}
