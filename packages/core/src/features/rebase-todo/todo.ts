/**
 * Interactive-rebase todo list (the built-in replacement for hand-editing `git rebase -i`'s file in
 * an external editor). Pure: turns the arranged rows into the todo text git expects.
 */
export const REBASE_ACTIONS = ["pick", "reword", "edit", "squash", "fixup", "drop"] as const;
export type RebaseAction = (typeof REBASE_ACTIONS)[number];

export interface RebaseTodoEntry {
  readonly action: RebaseAction;
  readonly objectId: string;
  readonly subject: string;
  /** For `reword`: the replacement message. */
  readonly message?: string;
}

/**
 * Builds the todo text. `reword` is expressed as `pick` followed by an `exec git commit --amend -F
 * <file>` line, because git's own `reword` opens an editor — which a GUI cannot answer — while the
 * `exec` form applies the message the user already typed. `messageFileFor(index)` supplies that
 * file's path (the caller writes the message there).
 */
export function buildRebaseTodo(entries: readonly RebaseTodoEntry[], messageFileFor: (index: number) => string): string {
  const lines: string[] = [];
  entries.forEach((entry, index) => {
    if (entry.action === "drop") {
      lines.push(`drop ${entry.objectId} ${singleLine(entry.subject)}`);
      return;
    }
    if (entry.action === "reword") {
      lines.push(`pick ${entry.objectId} ${singleLine(entry.subject)}`);
      lines.push(`exec git commit --amend -F '${messageFileFor(index).replaceAll("\\", "/").replaceAll("'", "'\\''")}'`);
      return;
    }
    lines.push(`${entry.action} ${entry.objectId} ${singleLine(entry.subject)}`);
  });
  return `${lines.join("\n")}\n`;
}

/** A subject can't contain a newline in the todo file; collapse anything odd rather than corrupting the list. */
function singleLine(subject: string): string {
  return subject.replace(/[\r\n]+/g, " ");
}

/**
 * The first entry cannot be `squash`/`fixup` (nothing to fold into) — git rejects the todo. Returns
 * a message describing the problem, or `undefined` when the arrangement is valid.
 */
export function validateRebaseTodo(entries: readonly RebaseTodoEntry[]): string | undefined {
  const first = entries.find((entry) => entry.action !== "drop");
  if (first === undefined) {
    return "Every commit is dropped; there is nothing to rebase.";
  }
  if (first.action === "squash" || first.action === "fixup") {
    return `The first commit cannot be "${first.action}": there is no earlier commit to combine it with.`;
  }
  return undefined;
}
