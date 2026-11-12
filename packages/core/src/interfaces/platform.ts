/** Platform-service capability interfaces (architect §4.4), one per adapter matrix row. */

export interface FileStat {
  readonly isDirectory: boolean;
  readonly isFile: boolean;
  readonly size: number;
  readonly mtimeMs: number;
}

/** Access to repo-owned files (`.gitignore`, `.mailmap`, `COMMITMESSAGE`, themes, ...). */
export interface FileSystem {
  readFile(path: string): Promise<Uint8Array>;
  writeFile(path: string, data: Uint8Array): Promise<void>;
  stat(path: string): Promise<FileStat | undefined>;
  readdir(path: string): Promise<readonly string[]>;
  mkdir(path: string): Promise<void>;
  rm(path: string, options?: { readonly recursive?: boolean }): Promise<void>;
}

export type FsEventKind = "create" | "update" | "delete";
export interface FsEvent {
  readonly kind: FsEventKind;
  readonly path: string;
}
export interface WatchOptions {
  /** Folder or file NAMES that are ignored wherever they appear (`node_modules`). */
  readonly ignore?: readonly string[];
  /**
   * Folder paths relative to the watched root (`dist`, `packages/app/build`) whose events are dropped, matched on
   * whole path segments (`dist` covers `dist/a.js` but not `distribution/x`). Read on every event, so a caller may
   * give an options object whose `ignorePaths` is a getter and update the list later (git's ignored folders are
   * only known after a first `git ls-files`, and change with `.gitignore`).
   */
  readonly ignorePaths?: readonly string[];
}
export type Unsubscribe = () => void;

export interface FileWatcher {
  watch(root: string, options: WatchOptions, listener: (events: readonly FsEvent[]) => void): Unsubscribe;
}

/** Plain, non-secret key/value persistence (app settings, recent repos). */
export interface KeyValueStore {
  get(key: string): string | undefined;
  set(key: string, value: string): void;
  delete(key: string): void;
}

/** Secret persistence backed by the OS keychain or an equivalent (forge/CI tokens, HTTPS creds). */
export interface SecureStore {
  get(key: string): Promise<string | undefined>;
  set(key: string, value: string): Promise<void>;
  delete(key: string): Promise<void>;
}

export interface HttpRequest {
  readonly method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  readonly url: string;
  readonly headers?: Readonly<Record<string, string>>;
  readonly body?: Uint8Array | string;
}
export interface HttpResponse<T> {
  readonly status: number;
  readonly headers: Readonly<Record<string, string>>;
  readonly body: T;
}
export interface HttpClient {
  request<T>(request: HttpRequest, signal?: AbortSignal): Promise<HttpResponse<T>>;
}

export type LaunchKind = "difftool" | "mergetool" | "editor" | "gitk" | "git-gui" | "terminal" | "file-manager" | "browser" | "script";
export interface LaunchRequest {
  readonly kind: LaunchKind;
  readonly command: string;
  readonly args: readonly string[];
  readonly cwd?: string;
}
export interface LaunchResult {
  readonly exitCode: number | undefined;
}
/** External tools: difftool, mergetool, editor, gitk, git gui, terminal, file manager, browser. */
export interface ProcessLauncher {
  readonly supports: ReadonlySet<LaunchKind>;
  launch(request: LaunchRequest): Promise<LaunchResult>;
}

export interface PtyRequest {
  readonly shell: string;
  readonly args: readonly string[];
  readonly cwd: string;
  readonly cols: number;
  readonly rows: number;
  readonly env?: Readonly<Record<string, string>>;
}
export interface PtySession {
  write(data: string): void;
  resize(cols: number, rows: number): void;
  onData(listener: (chunk: string) => void): Unsubscribe;
  onExit(listener: (code: number) => void): Unsubscribe;
  kill(): void;
}
/** Embedded console sessions (desktop, agent). */
export interface PtyProvider {
  spawn(request: PtyRequest): PtySession;
}

export type CredentialPromptKind = "username" | "password" | "ssh-passphrase" | "host-key-verify";
export interface CredentialPromptRequest {
  readonly kind: CredentialPromptKind;
  readonly prompt: string;
  readonly url: string | undefined;
}
export interface CredentialPromptResponse {
  readonly value: string;
  /** Whether the OS credential helper should remember this answer. */
  readonly remember: boolean;
}
/** Answers askpass / credential / host-key prompts raised while a git process runs. */
export interface CredentialPrompter {
  prompt(request: CredentialPromptRequest): Promise<CredentialPromptResponse | undefined>;
}

export type NotificationLevel = "info" | "warning" | "error";
export interface AppNotification {
  readonly level: NotificationLevel;
  readonly title: string;
  readonly body: string | undefined;
}
/** Toasts / OS notifications. */
export interface Notifier {
  notify(notification: AppNotification): void;
}

/** Injected so core never calls `Date.now()` directly (keeps services testable/deterministic). */
export interface Clock {
  now(): number;
}

export interface PluginManifest {
  readonly id: string;
  readonly entry: string;
}
export interface PluginHandle {
  terminate(): void;
}
/** Isolated plugin execution: `utilityProcess` (desktop), `worker_threads` (agent), Web Worker (web). */
export interface PluginSandbox {
  load(manifest: PluginManifest): Promise<PluginHandle>;
}
