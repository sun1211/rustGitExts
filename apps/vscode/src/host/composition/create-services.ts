/**
 * The core composition for the extension host (counterpart of `apps/desktop/src/main/create-services.ts`):
 * builds the git runner stack, the persistent stores and `WorkspaceService`. Nothing outside this file
 * knows how a `GitRepository` is actually built.
 */
import { spawn } from "node:child_process";
import { join } from "node:path";
import { CliGitRepository } from "@gitext/core/engines";
import type { GitRunner } from "@gitext/core/interfaces";
import { HotkeyService, RepoHistoryService, SettingsService, WorkspaceService } from "@gitext/core/services";
import {
  discoverGit,
  nodeClock,
  NodeGitRunner,
  NodeKeyValueStore,
  type DiscoveredGit,
} from "@gitext/node";
import { AskpassSafeGitRunner, type AskpassPlatform } from "./askpass-runner.js";
import { textCodec } from "./text-codec.js";
import { CommandLog, LoggingGitRunner, type LineSink } from "./command-log.js";

export interface HostServices {
  readonly workspace: WorkspaceService;
  readonly settings: SettingsService;
  readonly history: RepoHistoryService;
  readonly hotkeys: HotkeyService;
  readonly commandLog: CommandLog;
  readonly git: DiscoveredGit;
}

export interface CreateServicesOptions {
  /** Folder for GitExt's own settings and history (`context.globalStorageUri.fsPath`). */
  readonly storageDir: string;
  /** Explicit git executable from `gitext.git.path`; empty means "discover". */
  readonly gitPath: string;
  readonly platform: NodeJS.Platform;
  /** VS Code's own Node executable (`process.execPath`) used by the askpass helper. */
  readonly nodePath: string;
  readonly logSink: LineSink | undefined;
  /** Replaces the discovered/real runner (tests inject a fake). */
  readonly runnerOverride?: GitRunner;
}

export class GitNotFoundError extends Error {
  constructor(message = "git was not found. Install git 2.43 or newer, or set `gitext.git.path`.") {
    super(message);
    this.name = "GitNotFoundError";
  }
}

function toRunnerPlatform(platform: NodeJS.Platform): "win32" | "darwin" | "linux" {
  if (platform === "win32" || platform === "darwin") {
    return platform;
  }
  return "linux";
}

/** Runs `<git> --version`; `undefined` when the file is not an executable git. */
function probeGitVersion(gitPath: string): Promise<string | undefined> {
  return new Promise((resolve) => {
    let stdout = "";
    try {
      const child = spawn(gitPath, ["--version"]);
      child.stdout.on("data", (chunk: Buffer) => {
        stdout += chunk.toString("utf8");
      });
      child.on("error", () => resolve(undefined));
      child.on("close", (code) => resolve(code === 0 ? stdout.trim() : undefined));
    } catch {
      resolve(undefined);
    }
  });
}

async function resolveGit(gitPath: string): Promise<DiscoveredGit> {
  // An explicit path wins, but a wrong one must fail loudly instead of silently falling back to another git
  const configured = gitPath.trim();
  if (configured.length > 0) {
    const version = await probeGitVersion(configured);
    if (version === undefined) {
      throw new GitNotFoundError(`The configured git path "${configured}" is not a working git executable.`);
    }
    return { path: configured, version };
  }
  const discovered = await discoverGit();
  if (discovered === undefined) {
    throw new GitNotFoundError();
  }
  return discovered;
}

export async function createHostServices(options: CreateServicesOptions): Promise<HostServices> {
  const git = await resolveGit(options.gitPath);
  const commandLog = new CommandLog(options.logSink);
  const askpassPlatform: AskpassPlatform = {
    nodePath: options.nodePath,
    isWindows: options.platform === "win32",
  };
  const base =
    options.runnerOverride ??
    new NodeGitRunner({
      gitPath: git.path,
      platform: toRunnerPlatform(options.platform),
      gitVersion: git.version,
      // Only set when discovery resolved past a launcher that adds these folders itself (Windows, opt-in)
      pathPrepend: git.pathPrepend,
    });
  // Order matters: logging sees the argv the askpass wrapper forwards, askpass wraps the real runner
  const runner = new LoggingGitRunner(new AskpassSafeGitRunner(base, askpassPlatform), commandLog);

  const settings = new SettingsService(new NodeKeyValueStore(join(options.storageDir, "settings.json")));
  const history = new RepoHistoryService(
    new NodeKeyValueStore(join(options.storageDir, "repositories.json")),
    nodeClock,
  );
  const hotkeys = new HotkeyService(
    new NodeKeyValueStore(join(options.storageDir, "hotkeys.json")),
    options.platform === "darwin" ? "mac" : "other",
  );

  const createRepository = (workingDir: string): CliGitRepository =>
    new CliGitRepository({ runner, codec: textCodec, workingDir });
  const workspace = new WorkspaceService({ createRepository, clock: nodeClock, history });
  return { workspace, settings, history, hotkeys, commandLog, git };
}
