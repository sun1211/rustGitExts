/** Parses `git credential fill`'s `key=value\n` stdout (Contract's credential-helper protocol). */
export interface FilledCredential {
  readonly protocol?: string;
  readonly host?: string;
  readonly path?: string;
  readonly username?: string;
  readonly password?: string;
}

const CREDENTIAL_KEYS: ReadonlySet<keyof FilledCredential> = new Set(["protocol", "host", "path", "username", "password"]);

export function parseCredentialOutput(text: string): FilledCredential {
  const result: { -readonly [K in keyof FilledCredential]?: string } = {};
  for (const line of text.split("\n")) {
    const eq = line.indexOf("=");
    if (eq === -1) {
      continue;
    }
    const key = line.slice(0, eq);
    const value = line.slice(eq + 1);
    if (CREDENTIAL_KEYS.has(key as keyof FilledCredential)) {
      result[key as keyof FilledCredential] = value;
    }
  }
  return result;
}

/** Builds the `key=value\n` stdin block `git credential fill` expects, terminated by a blank line. */
export function buildCredentialInput(url: string): Uint8Array {
  return new TextEncoder().encode(`url=${url}\n\n`);
}
