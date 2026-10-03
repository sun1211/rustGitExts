/**
 * A small in-memory stand-in for the `vscode` module (V0-06), aliased in `vitest.config.ts`. It records what
 * the extension registers and shows, and lets a test act as the user (run commands, answer pickers) and as
 * the webview (post messages through the created panel). Not a VS Code emulator: only what GitExt calls.
 */
type Listener<T> = (value: T) => void;

export class EventEmitter<T> {
  private readonly listeners = new Set<Listener<T>>();
  readonly event = (listener: Listener<T>): { dispose(): void } => {
    this.listeners.add(listener);
    return { dispose: () => void this.listeners.delete(listener) };
  };
  fire(value: T): void {
    for (const listener of [...this.listeners]) {
      listener(value);
    }
  }
  dispose(): void {
    this.listeners.clear();
  }
}

export class Disposable {
  private readonly callback: () => void;
  constructor(callback: () => void) {
    this.callback = callback;
  }
  dispose(): void {
    this.callback();
  }
  static from(...items: { dispose(): void }[]): Disposable {
    return new Disposable(() => items.forEach((item) => item.dispose()));
  }
}

export class Uri {
  readonly scheme: string;
  readonly path: string;
  readonly query: string;
  readonly fsPath: string;
  private constructor(scheme: string, path: string, query: string) {
    this.scheme = scheme;
    this.path = path;
    this.query = query;
    this.fsPath = path;
  }
  static file(path: string): Uri {
    return new Uri("file", path, "");
  }
  static from(parts: { scheme: string; path?: string; query?: string }): Uri {
    return new Uri(parts.scheme, parts.path ?? "", parts.query ?? "");
  }
  static joinPath(base: Uri, ...segments: string[]): Uri {
    return new Uri(base.scheme, [base.path, ...segments].join("/").replace(/\/+/g, "/"), base.query);
  }
  toString(): string {
    return `${this.scheme}://${this.path}${this.query === "" ? "" : `?${this.query}`}`;
  }
}

export class ThemeColor {
  readonly id: string;
  constructor(id: string) {
    this.id = id;
  }
}
export class ThemeIcon {
  readonly id: string;
  constructor(id: string) {
    this.id = id;
  }
}
export enum TreeItemCollapsibleState {
  None = 0,
  Collapsed = 1,
  Expanded = 2,
}
export class TreeItem {
  label: string;
  collapsibleState: TreeItemCollapsibleState;
  description: string | undefined;
  tooltip: string | undefined;
  iconPath: unknown;
  contextValue: string | undefined;
  command: { command: string; title: string; arguments?: unknown[] } | undefined;
  constructor(label: string, collapsibleState: TreeItemCollapsibleState) {
    this.label = label;
    this.collapsibleState = collapsibleState;
  }
}
export enum StatusBarAlignment {
  Left = 1,
  Right = 2,
}
export enum ProgressLocation {
  Notification = 15,
}
export enum ViewColumn {
  Active = -1,
}

export interface FakeStatusBarItem {
  id: string;
  text: string;
  tooltip: string | undefined;
  command: string | undefined;
  name: string | undefined;
  backgroundColor: unknown;
  visible: boolean;
  show(): void;
  hide(): void;
  dispose(): void;
}

export interface FakePanel {
  readonly viewType: string;
  readonly options: Record<string, unknown>;
  title: string;
  iconPath: unknown;
  active: boolean;
  disposed: boolean;
  readonly webview: {
    html: string;
    options: Record<string, unknown>;
    cspSource: string;
    readonly posted: unknown[];
    asWebviewUri(uri: Uri): Uri;
    postMessage(message: unknown): Promise<boolean>;
    onDidReceiveMessage(listener: Listener<unknown>): { dispose(): void };
    /** Test helper: deliver a message as if the webview posted it. */
    receive(message: unknown): void;
  };
  reveal(): void;
  onDidChangeViewState(listener: Listener<{ webviewPanel: FakePanel }>): { dispose(): void };
  onDidDispose(listener: () => void): { dispose(): void };
  dispose(): void;
  /** Test helper. */
  setActive(active: boolean): void;
}

export interface QuickPickCall {
  readonly items: { label: string; value?: unknown }[];
  readonly options: Record<string, unknown> | undefined;
}

class State {
  commands = new Map<string, (...args: unknown[]) => unknown>();
  executed: { id: string; args: unknown[] }[] = [];
  contexts = new Map<string, unknown>();
  config: Record<string, unknown> = {};
  workspaceFolders: { uri: Uri; name: string }[] | undefined;
  isTrusted = true;
  statusBarItems: FakeStatusBarItem[] = [];
  panels: FakePanel[] = [];
  outputLines: string[] = [];
  infoMessages: string[] = [];
  errorMessages: string[] = [];
  warningMessages: { message: string; options: unknown; items: string[] }[] = [];
  progressTitles: string[] = [];
  clipboard = "";
  treeProviders = new Map<string, { getChildren(): unknown[]; getTreeItem(element: unknown): TreeItem }>();
  serializers = new Map<
    string,
    { deserializeWebviewPanel(panel: FakePanel, state: unknown): Promise<void> }
  >();
  contentProviders = new Map<string, { provideTextDocumentContent(uri: Uri): Promise<string> }>();
  quickPickAnswers: (unknown | undefined)[] = [];
  quickPickCalls: QuickPickCall[] = [];
  inputAnswers: (string | undefined)[] = [];
  warningAnswers: (string | undefined)[] = [];
  trustListeners = new EventEmitter<void>();
  foldersListeners = new EventEmitter<void>();
  configListeners = new EventEmitter<{ affectsConfiguration(section: string): boolean }>();
}

export const fake = { state: new State() };

/** Fresh state between tests. */
export function resetVscodeFake(): void {
  fake.state = new State();
}

function configurationFor(section: string): { get<T>(key: string, fallback?: T): T | undefined } {
  return {
    get: <T>(key: string, fallback?: T): T | undefined => {
      const value = fake.state.config[`${section}.${key}`];
      return (value === undefined ? fallback : value) as T | undefined;
    },
  };
}

export const commands = {
  registerCommand(id: string, handler: (...args: unknown[]) => unknown): Disposable {
    fake.state.commands.set(id, handler);
    return new Disposable(() => void fake.state.commands.delete(id));
  },
  async executeCommand(id: string, ...args: unknown[]): Promise<unknown> {
    if (id === "setContext") {
      fake.state.contexts.set(args[0] as string, args[1]);
      return undefined;
    }
    fake.state.executed.push({ id, args });
    return fake.state.commands.get(id)?.(...args);
  },
};

export const window = {
  createOutputChannel(): {
    appendLine(line: string): void;
    error(line: string): void;
    show(): void;
    dispose(): void;
  } {
    return {
      appendLine: (line) => void fake.state.outputLines.push(line),
      error: (line) => void fake.state.outputLines.push(`ERROR ${line}`),
      show: () => undefined,
      dispose: () => undefined,
    };
  },
  createStatusBarItem(id: string): FakeStatusBarItem {
    const item: FakeStatusBarItem = {
      id,
      text: "",
      tooltip: undefined,
      command: undefined,
      name: undefined,
      backgroundColor: undefined,
      visible: false,
      show: () => void (item.visible = true),
      hide: () => void (item.visible = false),
      dispose: () => void (item.visible = false),
    };
    fake.state.statusBarItems.push(item);
    return item;
  },
  async showInformationMessage(message: string): Promise<undefined> {
    fake.state.infoMessages.push(message);
    return undefined;
  },
  async showErrorMessage(message: string): Promise<undefined> {
    fake.state.errorMessages.push(message);
    return undefined;
  },
  async showWarningMessage(
    message: string,
    options: unknown,
    ...items: string[]
  ): Promise<string | undefined> {
    fake.state.warningMessages.push({ message, options, items });
    return fake.state.warningAnswers.shift();
  },
  async withProgress<T>(
    options: { title: string },
    task: (
      progress: { report(value: unknown): void },
      token: { onCancellationRequested(listener: () => void): { dispose(): void } },
    ) => Promise<T>,
  ): Promise<T> {
    fake.state.progressTitles.push(options.title);
    return task(
      { report: () => undefined },
      { onCancellationRequested: () => ({ dispose: () => undefined }) },
    );
  },
  async showQuickPick(
    items: { label: string; value?: unknown }[],
    options?: Record<string, unknown>,
  ): Promise<unknown> {
    fake.state.quickPickCalls.push({ items, options });
    return fake.state.quickPickAnswers.shift();
  },
  async showInputBox(): Promise<string | undefined> {
    return fake.state.inputAnswers.shift();
  },
  async showOpenDialog(): Promise<Uri[] | undefined> {
    return undefined;
  },
  createWebviewPanel(
    viewType: string,
    title: string,
    _column: unknown,
    options: Record<string, unknown>,
  ): FakePanel {
    return makePanel(viewType, title, options);
  },
  registerWebviewPanelSerializer(
    viewType: string,
    serializer: { deserializeWebviewPanel(panel: FakePanel, state: unknown): Promise<void> },
  ): Disposable {
    fake.state.serializers.set(viewType, serializer);
    return new Disposable(() => void fake.state.serializers.delete(viewType));
  },
  registerTreeDataProvider(
    viewId: string,
    provider: { getChildren(): unknown[]; getTreeItem(element: unknown): TreeItem },
  ): Disposable {
    fake.state.treeProviders.set(viewId, provider);
    return new Disposable(() => void fake.state.treeProviders.delete(viewId));
  },
};

export function makePanel(viewType: string, title: string, options: Record<string, unknown>): FakePanel {
  const received = new EventEmitter<unknown>();
  const viewState = new EventEmitter<{ webviewPanel: FakePanel }>();
  const disposed = new EventEmitter<void>();
  const panel: FakePanel = {
    viewType,
    options,
    title,
    iconPath: undefined,
    active: true,
    disposed: false,
    webview: {
      html: "",
      options: {},
      cspSource: "vscode-webview://fake",
      posted: [],
      asWebviewUri: (uri) => Uri.from({ scheme: "vscode-webview", path: uri.path }),
      postMessage: async (message) => {
        panel.webview.posted.push(message);
        return true;
      },
      onDidReceiveMessage: (listener) => received.event(listener),
      receive: (message) => received.fire(message),
    },
    reveal: () => undefined,
    onDidChangeViewState: (listener) => viewState.event(listener),
    onDidDispose: (listener) => disposed.event(listener),
    dispose: () => {
      panel.disposed = true;
      disposed.fire();
    },
    setActive: (active) => {
      panel.active = active;
      viewState.fire({ webviewPanel: panel });
    },
  };
  fake.state.panels.push(panel);
  return panel;
}

export const workspace = {
  getConfiguration: configurationFor,
  get workspaceFolders(): { uri: Uri; name: string }[] | undefined {
    return fake.state.workspaceFolders;
  },
  get isTrusted(): boolean {
    return fake.state.isTrusted;
  },
  onDidGrantWorkspaceTrust: (listener: () => void): { dispose(): void } =>
    fake.state.trustListeners.event(listener),
  onDidChangeWorkspaceFolders: (listener: () => void): { dispose(): void } =>
    fake.state.foldersListeners.event(listener),
  onDidChangeConfiguration: (
    listener: (event: { affectsConfiguration(section: string): boolean }) => void,
  ): { dispose(): void } => fake.state.configListeners.event(listener),
  registerTextDocumentContentProvider(
    scheme: string,
    provider: { provideTextDocumentContent(uri: Uri): Promise<string> },
  ): Disposable {
    fake.state.contentProviders.set(scheme, provider);
    return new Disposable(() => void fake.state.contentProviders.delete(scheme));
  },
};

export const env = {
  clipboard: {
    writeText: async (text: string): Promise<void> => void (fake.state.clipboard = text),
  },
};
