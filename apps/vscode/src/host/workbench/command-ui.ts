/**
 * The user-interaction surface the command handlers need, as an interface so the handlers are testable
 * without VS Code (V2-06 quick-pick library). `vscode-command-ui.ts` implements it with QuickPick,
 * InputBox and modal messages.
 */
export interface PickItem<T> {
  readonly label: string;
  readonly description?: string;
  readonly detail?: string;
  readonly value: T;
  /** Preselected in a multi-select pick. */
  readonly picked?: boolean;
}

export interface TextOptions {
  readonly title: string;
  readonly prompt?: string;
  readonly value?: string;
  readonly placeHolder?: string;
  /** Returns an error message to block submission, or `undefined` when the text is acceptable. */
  readonly validate?: (text: string) => string | undefined;
}

export interface ConfirmOptions {
  readonly message: string;
  readonly detail?: string;
  readonly confirmLabel: string;
}

export interface CommandUi {
  /** Single choice; `undefined` when dismissed. */
  pick<T>(title: string, items: readonly PickItem<T>[], placeHolder?: string): Promise<T | undefined>;
  /** Multiple choice; `undefined` when dismissed (an empty array means "none chosen"). */
  pickMany<T>(
    title: string,
    items: readonly PickItem<T>[],
    placeHolder?: string,
  ): Promise<readonly T[] | undefined>;
  askText(options: TextOptions): Promise<string | undefined>;
  /** Modal confirmation for anything that can lose work or rewrite history (CLAUDE.md rule 3). */
  confirm(options: ConfirmOptions): Promise<boolean>;
  info(message: string): void;
  error(message: string): void;
  copyToClipboard(text: string): Promise<void>;
  pickFolder(title: string): Promise<string | undefined>;
}

/** Valid-enough branch/tag name check: git itself has the last word (`check-ref-format`), this catches typos early. */
export function validateRefName(text: string): string | undefined {
  const name = text.trim();
  if (name.length === 0) {
    return "A name is required.";
  }
  if (
    /[\s~^:?*[\\]/.test(name) ||
    name.includes("..") ||
    name.startsWith("-") ||
    name.startsWith("/") ||
    name.endsWith("/") ||
    name.endsWith(".") ||
    name.endsWith(".lock") ||
    name.includes("@{")
  ) {
    return "This is not a valid git reference name.";
  }
  return undefined;
}
