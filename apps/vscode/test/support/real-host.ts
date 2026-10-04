/** Builds the real core services over a fixture repo, the way `ExtensionHost` does (minus VS Code). */
import { join } from "node:path";
import { createHostServices, type HostServices } from "../../src/host/composition/create-services.js";
import { OperationRunner, type OperationUi } from "../../src/host/services/operation-runner.js";
import { GitExtCommands } from "../../src/host/workbench/command-handlers.js";
import type {
  CommandUi,
  ConfirmOptions,
  PickItem,
  TextOptions,
} from "../../src/host/workbench/command-ui.js";
import { createBrowseServices } from "../../src/host/services/browse-services.js";
import { BrowseCommands, type WorkbenchActions } from "../../src/host/workbench/browse-commands.js";
import type { DiffPlan } from "../../src/host/workbench/diff-plan.js";
import type { BrowseRequest } from "../../src/shared/service-contract.js";
import { computeBrowseState } from "../../src/host/services/browse-state.js";
import type { RepositorySession } from "@gitext/core/services";
import type { InteractiveHooks } from "@gitext/core/interfaces";

export class RecordingOperationUi implements OperationUi {
  readonly errors: string[] = [];
  readonly infos: string[] = [];
  readonly lines: string[] = [];
  readonly progressTitles: string[] = [];

  withProgress<T>(
    title: string,
    task: (report: (message: string) => void, signal: AbortSignal) => Promise<T>,
  ): Promise<T> {
    this.progressTitles.push(title);
    return task(() => undefined, new AbortController().signal);
  }
  showError(message: string): void {
    this.errors.push(message);
  }
  showInfo(message: string): void {
    this.infos.push(message);
  }
  log(line: string): void {
    this.lines.push(line);
  }
}

/** A `CommandUi` answered from queues, recording every question so tests can assert what the user was asked. */
export class ScriptedUi implements CommandUi {
  readonly picks: { readonly title: string; readonly labels: string[] }[] = [];
  readonly confirms: ConfirmOptions[] = [];
  readonly texts: TextOptions[] = [];
  readonly infos: string[] = [];
  readonly errors: string[] = [];
  clipboard: string | undefined;
  private readonly pickAnswers: unknown[] = [];
  private readonly manyAnswers: (readonly unknown[] | undefined)[] = [];
  private readonly textAnswers: (string | undefined)[] = [];
  private readonly confirmAnswers: boolean[] = [];

  answerPick(value: unknown): this {
    this.pickAnswers.push(value);
    return this;
  }
  answerMany(values: readonly unknown[] | undefined): this {
    this.manyAnswers.push(values);
    return this;
  }
  answerText(value: string | undefined): this {
    this.textAnswers.push(value);
    return this;
  }
  answerConfirm(value: boolean): this {
    this.confirmAnswers.push(value);
    return this;
  }

  async pick<T>(title: string, items: readonly PickItem<T>[]): Promise<T | undefined> {
    this.picks.push({ title, labels: items.map((item) => item.label) });
    return this.pickAnswers.shift() as T | undefined;
  }
  async pickMany<T>(title: string, items: readonly PickItem<T>[]): Promise<readonly T[] | undefined> {
    this.picks.push({ title, labels: items.map((item) => item.label) });
    return this.manyAnswers.shift() as readonly T[] | undefined;
  }
  async askText(options: TextOptions): Promise<string | undefined> {
    this.texts.push(options);
    const answer = this.textAnswers.shift();
    // Run the same validation the real input box would, so an invalid scripted answer fails the test loudly
    const problem = answer === undefined ? undefined : options.validate?.(answer);
    if (problem !== undefined) {
      throw new Error(`Scripted answer "${answer}" rejected by validation: ${problem}`);
    }
    return answer;
  }
  async confirm(options: ConfirmOptions): Promise<boolean> {
    this.confirms.push(options);
    return this.confirmAnswers.shift() ?? false;
  }
  info(message: string): void {
    this.infos.push(message);
  }
  error(message: string): void {
    this.errors.push(message);
  }
  async copyToClipboard(text: string): Promise<void> {
    this.clipboard = text;
  }
  async pickFolder(): Promise<string | undefined> {
    return undefined;
  }
}

/** Records what the commands asked of the VS Code side (grid requests, diffs, files, dialogs). */
export class RecordingWorkbench implements WorkbenchActions {
  readonly requests: BrowseRequest[] = [];
  readonly diffs: { readonly title: string; readonly plans: readonly DiffPlan[] }[] = [];
  readonly openedFiles: { readonly ref: string; readonly path: string; readonly line: number | undefined }[] =
    [];
  readonly workingFiles: string[] = [];
  readonly terminals: string[] = [];
  readonly revealed: string[] = [];
  commandLogShown = 0;
  selected: readonly string[] = [];
  /** What the next save dialog answers. */
  savePath: string | undefined;

  browse(request: BrowseRequest): void {
    this.requests.push(request);
  }
  selection(): readonly string[] {
    return this.selected;
  }
  async openDiffs(_session: RepositorySession, title: string, plans: readonly DiffPlan[]): Promise<void> {
    this.diffs.push({ title, plans });
  }
  async openRevisionFile(
    _session: RepositorySession,
    ref: string,
    path: string,
    line?: number,
  ): Promise<void> {
    this.openedFiles.push({ ref, path, line });
  }
  async pickSaveFile(): Promise<string | undefined> {
    return this.savePath;
  }
  openTerminal(cwd: string): void {
    this.terminals.push(cwd);
  }
  async revealInOS(path: string): Promise<void> {
    this.revealed.push(path);
  }
  showCommandLog(): void {
    this.commandLogShown += 1;
  }
  async openWorkingFile(_session: RepositorySession, path: string): Promise<void> {
    this.workingFiles.push(path);
  }
}

export interface RealHost {
  readonly services: HostServices;
  readonly session: RepositorySession;
  readonly commands: GitExtCommands;
  readonly ui: ScriptedUi;
  readonly operationUi: RecordingOperationUi;
  readonly runner: OperationRunner;
  readonly browse: ReturnType<typeof createBrowseServices>;
  readonly grid: BrowseCommands;
  readonly workbench: RecordingWorkbench;
  /** Links the browse services were asked to open. */
  readonly openedLinks: string[];
  state(): ReturnType<typeof computeBrowseState>;
}

export async function createRealHost(
  repoDir: string,
  storageDir: string,
  hooks: InteractiveHooks = {},
): Promise<RealHost> {
  const services = await createHostServices({
    storageDir: join(storageDir, "storage"),
    gitPath: "",
    platform: process.platform,
    nodePath: process.execPath,
    logSink: undefined,
  });
  const session = services.workspace.openRepository(repoDir);
  const ui = new ScriptedUi();
  const operationUi = new RecordingOperationUi();
  const runner = new OperationRunner(operationUi);
  const commands = new GitExtCommands({ ui, runner, hooks: () => hooks, getSession: () => session });
  const state = (): ReturnType<typeof computeBrowseState> =>
    computeBrowseState({
      gitFound: true,
      repos: [{ path: repoDir, name: "demo-repo" }],
      activeRepo: repoDir,
      session,
      busy: undefined,
    });
  const workbench = new RecordingWorkbench();
  const openedLinks: string[] = [];
  const browse = createBrowseServices({
    getSession: () => session,
    getState: state,
    selectRepository: () => undefined,
    openFile: async () => undefined,
    executeCommand: async () => undefined,
    getSettings: () => services.settings.getSettings(),
    setSelection: (ids) => {
      workbench.selected = ids;
    },
    openExternal: async (url) => {
      openedLinks.push(url);
    },
  });
  const grid = new BrowseCommands({ ui, runner, workbench, getSession: () => session });
  return {
    services,
    session,
    commands,
    ui,
    operationUi,
    runner,
    browse,
    grid,
    workbench,
    openedLinks,
    state,
  };
}
