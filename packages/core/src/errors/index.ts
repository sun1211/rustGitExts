/** Typed errors for @gitext/core (convention §10). Always attach the underlying cause when known. */

/** Base for every typed core error; carries a machine-readable `kind` for `describeError`. */
export abstract class GitExtError extends Error {
  abstract readonly kind: string;
  constructor(message: string, options?: { readonly cause?: unknown }) {
    super(message, options);
    this.name = new.target.name;
  }
}

/** A git process exited non-zero, and the catalog didn't mark that exit code as a valid result. */
export class GitError extends GitExtError {
  readonly kind = "git-error";
  readonly exitCode: number;
  /** The argv actually run, with secrets already redacted by `core/log/redact`. */
  readonly redactedArgv: readonly string[];
  readonly stderr: string;
  constructor(
    message: string,
    fields: { readonly exitCode: number; readonly redactedArgv: readonly string[]; readonly stderr: string },
    options?: { readonly cause?: unknown },
  ) {
    super(message, options);
    this.exitCode = fields.exitCode;
    this.redactedArgv = fields.redactedArgv;
    this.stderr = fields.stderr;
  }
}

/** The working directory is not (or is no longer) a valid git repository. */
export class NotARepoError extends GitExtError {
  readonly kind = "not-a-repo";
}

/** An operation hit unresolved merge conflicts it did not expect. */
export class ConflictError extends GitExtError {
  readonly kind = "conflict";
}

/** Credential/authentication failure talking to a remote. */
export class AuthError extends GitExtError {
  readonly kind = "auth";
}

/** A remote operation failed for a reason other than authentication (e.g. rejected push). */
export class RemoteError extends GitExtError {
  readonly kind = "remote";
}

/** `index.lock` (or an equivalent lock file) is already held by another process. */
export class IndexLockedError extends GitExtError {
  readonly kind = "index-locked";
}

/** The system git is older than `GitVersion.LastSupportedVersion` (convention §11.3). */
export class UnsupportedGitVersionError extends GitExtError {
  readonly kind = "unsupported-git-version";
  readonly foundVersion: string;
  readonly minimumVersion: string;
  constructor(foundVersion: string, minimumVersion: string) {
    super(`git ${foundVersion} is older than the minimum supported version ${minimumVersion}.`);
    this.foundVersion = foundVersion;
    this.minimumVersion = minimumVersion;
  }
}

/** The current `GitRepository` engine doesn't implement a feature (architect §4.5 capability table). */
export class UnsupportedByEngineError extends GitExtError {
  readonly kind = "unsupported-by-engine";
  readonly feature: string;
  readonly engine: string;
  constructor(feature: string, engine: string) {
    super(`"${feature}" is not supported by the ${engine} engine.`);
    this.feature = feature;
    this.engine = engine;
  }
}

/** User input failed a domain rule (invalid branch name, empty commit message, ...). */
export class ValidationError extends GitExtError {
  readonly kind = "validation";
}

/** Reading or writing app-owned data (settings, cache, history) failed. */
export class StorageError extends GitExtError {
  readonly kind = "storage";
}

/** A network request failed (DNS, TLS, connection reset, timeout — not an HTTP error status). */
export class NetworkError extends GitExtError {
  readonly kind = "network";
}

/** The device/agent is offline; the request was never attempted. */
export class OfflineError extends GitExtError {
  readonly kind = "offline";
}

/** An HTTP request completed with a non-2xx status. */
export class HttpError extends GitExtError {
  readonly kind = "http";
  readonly status: number;
  constructor(message: string, status: number, options?: { readonly cause?: unknown }) {
    super(message, options);
    this.status = status;
  }
}

/** The operation was cancelled via `AbortSignal`. The UI treats this as "no error" (convention §10). */
export class CancelledError extends GitExtError {
  readonly kind = "cancelled";
}

/** A plugin failed to load or threw during execution; it is isolated, not fatal to the app. */
export class PluginError extends GitExtError {
  readonly kind = "plugin";
  readonly pluginId: string;
  constructor(message: string, pluginId: string, options?: { readonly cause?: unknown }) {
    super(message, options);
    this.pluginId = pluginId;
  }
}

/** A user-facing description of an error: a translation key plus interpolation params. */
export interface ErrorDescription {
  readonly key: string;
  readonly params: Readonly<Record<string, string | number>>;
}

/**
 * Maps a typed core error (or an unknown thrown value) to a translatable description. Apps pass
 * `key` to `t()`. Raw stderr/exception text is never surfaced here — it belongs only in the
 * operation output panel (convention §10).
 */
export function describeError(err: unknown): ErrorDescription {
  if (err instanceof GitExtError) {
    return { key: `error.${err.kind}`, params: {} };
  }
  return { key: "error.unknown", params: {} };
}
