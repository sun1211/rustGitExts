/**
 * Answers git's credential prompts (askpass) through VS Code UI (V1-03): an input box, masked for
 * passwords, with a remembered answer in `SecretStorage` (CLAUDE.md rule 7: never in logs or settings).
 * `InteractiveHooks` is what core's `RemoteService.fetch/pull/push` accept.
 */
import type { InteractiveHooks, SecureStore } from "@gitext/core/interfaces";

/** The two VS Code calls the prompter needs, so tests can drive it without VS Code. */
export interface PromptUi {
  /** Resolves `undefined` when the user presses Escape. */
  askText(options: { readonly prompt: string; readonly password: boolean }): Promise<string | undefined>;
  /** "Remember" choice shown after a non-empty answer; resolves `false` on dismiss. */
  confirmRemember(prompt: string): Promise<boolean>;
}

/** Git words the prompt like `Password for 'https://user@host': `; these (and passphrases/PINs) are secrets. */
export function isSecretPrompt(prompt: string): boolean {
  return /password|passphrase|pin\b|token|secret/i.test(prompt);
}

export class CredentialPrompter {
  private readonly ui: PromptUi;
  private readonly secrets: SecureStore;

  constructor(ui: PromptUi, secrets: SecureStore) {
    this.ui = ui;
    this.secrets = secrets;
  }

  createInteractiveHooks(): InteractiveHooks {
    return { onCredentialPrompt: (prompt) => this.answer(prompt) };
  }

  private async answer(prompt: string): Promise<string | undefined> {
    const remembered = await this.secrets.get(prompt);
    if (remembered !== undefined) {
      return remembered;
    }
    const value = await this.ui.askText({ prompt, password: isSecretPrompt(prompt) });
    // `undefined` = cancelled: the helper exits non-zero and git reports an ordinary auth failure
    if (value === undefined) {
      return undefined;
    }
    if (value.length > 0 && (await this.ui.confirmRemember(prompt))) {
      await this.secrets.set(prompt, value);
    }
    return value;
  }
}
