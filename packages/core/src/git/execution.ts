/**
 * The execution layer: runs a `GitCommand` through a `GitRunner`, decodes its output with the
 * repo's `TextCodec`/encoding, and turns a non-zero exit into a `GitError` (convention §11.3).
 * Original: `ExecutableExtensions`, `SystemEncodingReader`.
 */
import { GitError } from "../errors/index.js";
import { redactArgv } from "../log/redact.js";
import type { GitRunner, InteractiveHooks, TextCodec } from "../interfaces/git-runner.js";
import type { GitCommand } from "./commands/types.js";

async function readAllBytes(stream: AsyncIterable<Uint8Array>, onChunk?: (chunk: Uint8Array) => void): Promise<Uint8Array> {
  const chunks: Uint8Array[] = [];
  let total = 0;
  for await (const chunk of stream) {
    chunks.push(chunk);
    total += chunk.length;
    onChunk?.(chunk);
  }
  const result = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    result.set(chunk, offset);
    offset += chunk.length;
  }
  return result;
}

export interface RunGitOptions {
  readonly cwd: string;
  readonly signal?: AbortSignal | undefined;
  /** The repo's configured commit/log-output encoding (i18n.commitEncoding); defaults to UTF-8. */
  readonly encoding?: string | undefined;
  /** Exit codes besides 0 that are a valid result, not a `GitError` (e.g. `diff --exit-code`). */
  readonly acceptExitCodes?: readonly number[] | undefined;
  readonly env?: Readonly<Record<string, string>> | undefined;
  readonly stdin?: Uint8Array | undefined;
  /** Askpass/credential callbacks for a command that may prompt (`git credential fill`, fetch/pull/push/clone) — convention §7.6. */
  readonly interactive?: InteractiveHooks | undefined;
  /**
   * Called with each piece of stderr text as git writes it, while the command is still running (git
   * prints its transfer progress there). The complete stderr is still returned in the result; this is
   * only for showing progress live.
   */
  readonly onStderr?: ((text: string) => void) | undefined;
}

export interface RunGitResult {
  readonly stdout: string;
  readonly stderr: string;
  readonly exitCode: number;
}

/**
 * Runs `command`, decodes stdout/stderr with `codec`, and throws `GitError` for an exit code the
 * caller didn't declare acceptable.
 */
export async function runGit(runner: GitRunner, codec: TextCodec, command: GitCommand, options: RunGitOptions): Promise<RunGitResult> {
  const process = runner.run(
    { argv: command.argv, cwd: options.cwd, env: options.env, stdin: options.stdin, interactive: options.interactive },
    options.signal,
  );
  const encoding = options.encoding ?? "utf-8";
  // Progress text is ASCII, so decoding each piece on its own is safe; the final stderr below is decoded whole
  const onStderrChunk = options.onStderr === undefined ? undefined : (chunk: Uint8Array): void => options.onStderr?.(codec.decode(chunk, encoding));
  const [stdoutBytes, stderrBytes] = await Promise.all([readAllBytes(process.stdout), readAllBytes(process.stderr, onStderrChunk)]);
  const exit = await process.exit;
  const stdout = codec.decode(stdoutBytes, encoding);
  const stderr = codec.decode(stderrBytes, encoding);

  const isAcceptable = exit.code === 0 || (options.acceptExitCodes?.includes(exit.code) ?? false);
  if (!isAcceptable) {
    throw new GitError(`git ${command.argv[0] ?? ""} exited with code ${exit.code}`, {
      exitCode: exit.code,
      redactedArgv: redactArgv(command.argv),
      stderr,
    });
  }
  return { stdout, stderr, exitCode: exit.code };
}

/**
 * A read-only cache of command output, keyed by argv + cwd (Original: `CommandCache`). Only
 * `read` commands should ever be cached; callers invalidate on every `changesRepoState` command.
 */
export class CommandCache {
  private readonly cache = new Map<string, string>();

  private key(argv: readonly string[], cwd: string): string {
    return `${cwd}\u0000${argv.join("\u0000")}`;
  }

  get(argv: readonly string[], cwd: string): string | undefined {
    return this.cache.get(this.key(argv, cwd));
  }

  set(argv: readonly string[], cwd: string, value: string): void {
    this.cache.set(this.key(argv, cwd), value);
  }

  /** Called after every `changesRepoState` command (convention §11.3). */
  invalidate(): void {
    this.cache.clear();
  }
}
