/** Execution-layer capability interfaces (architect §4.4). Implemented by apps, called only from `services/`. */

export interface GitRunnerInfo {
  readonly gitVersion: string;
  readonly platform: "win32" | "darwin" | "linux";
}

export interface GitRunRequest {
  /** Built only by `core/git/commands` + `ArgumentBuilder` — never assembled ad hoc (convention §11.1). */
  readonly argv: readonly string[];
  readonly cwd: string;
  readonly env?: Readonly<Record<string, string>> | undefined;
  readonly stdin?: Uint8Array | undefined;
  readonly interactive?: InteractiveHooks | undefined;
}

/** Askpass/editor callbacks for a git process that may prompt interactively (convention §7.6). */
export interface InteractiveHooks {
  onCredentialPrompt?(prompt: string): Promise<string | undefined>;
}

export interface GitProcessExit {
  readonly code: number;
}

export interface GitProcess {
  readonly stdout: AsyncIterable<Uint8Array>;
  readonly stderr: AsyncIterable<Uint8Array>;
  readonly exit: Promise<GitProcessExit>;
  kill(): void;
}

/** Spawns `git`, streaming raw bytes back; decoding is core's job, never the runner's. */
export interface GitRunner {
  readonly info: GitRunnerInfo;
  run(request: GitRunRequest, signal?: AbortSignal): GitProcess;
}

/** Text encoding is injected because Hermes lacks a full `TextDecoder` (architect §4.4). */
export interface TextCodec {
  decode(bytes: Uint8Array, encoding: string): string;
  encode(text: string, encoding: string): Uint8Array;
}
