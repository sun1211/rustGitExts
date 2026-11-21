/**
 * The "GitExt: Browse" webview panel (V3-01, V3-10): the single-view layout of the design screen. One
 * panel per window; its services are the typed `VsCodeServices` served over a `PostMessageTransport`,
 * and host events (state/repo changes) are pushed to it as protocol event frames.
 */
import * as vscode from "vscode";
import { publishEvent, serveServices, type ServiceMap } from "@gitext/protocol";
import { createPostMessageTransport } from "../../shared/post-message-transport.js";
import type { VsCodeServices } from "../../shared/service-contract.js";
import type { Emitter } from "../events.js";
import { createEventGate, type HostEvent } from "./event-gate.js";
import { buildWebviewHtml, createNonce } from "./html.js";

export const BROWSE_VIEW_TYPE = "gitext.browse";

export type { HostEvent } from "./event-gate.js";

export interface BrowsePanelDeps {
  readonly extensionUri: vscode.Uri;
  readonly services: VsCodeServices;
  readonly events: Emitter<HostEvent>;
  readonly onFocusChanged: (focused: boolean) => void;
  /** Runs for every request the page sends: the active repository is in use (its idle release, repository-registry.ts). */
  readonly onRequest?: () => void;
}

export class BrowsePanelManager implements vscode.WebviewPanelSerializer {
  private readonly deps: BrowsePanelDeps;
  private panel: vscode.WebviewPanel | undefined;

  constructor(deps: BrowsePanelDeps) {
    this.deps = deps;
  }

  /** Whether the panel exists in this window (open, in front or behind another tab). */
  get isOpen(): boolean {
    return this.panel !== undefined;
  }

  /** Reveals the panel, creating it on first use. */
  show(): void {
    if (this.panel !== undefined) {
      this.panel.reveal(undefined, false);
      return;
    }
    const panel = vscode.window.createWebviewPanel(
      BROWSE_VIEW_TYPE,
      "GitExt",
      vscode.ViewColumn.Active,
      this.panelOptions(),
    );
    this.attach(panel);
  }

  /** Called by VS Code after a window reload for a panel that was open: the webview is wired up again. */
  deserializeWebviewPanel(panel: vscode.WebviewPanel): Promise<void> {
    // A second restored panel would split the single-view layout: close the extra one
    if (this.panel !== undefined) {
      panel.dispose();
      return Promise.resolve();
    }
    this.attach(panel);
    return Promise.resolve();
  }

  dispose(): void {
    this.panel?.dispose();
  }

  private panelOptions(): vscode.WebviewPanelOptions & vscode.WebviewOptions {
    return {
      enableScripts: true,
      // The grid keeps its scroll position and selection while the tab is in the background
      retainContextWhenHidden: true,
      localResourceRoots: [vscode.Uri.joinPath(this.deps.extensionUri, "dist", "webview")],
    };
  }

  private attach(panel: vscode.WebviewPanel): void {
    this.panel = panel;
    panel.webview.options = this.panelOptions();
    panel.title = "GitExt";
    panel.iconPath = vscode.Uri.joinPath(this.deps.extensionUri, "media", "gitext.svg");
    panel.webview.html = this.html(panel.webview);

    // Set the moment VS Code reports the tab closed. From then on even reading `panel.webview` throws ("Webview is disposed")
    let isDisposed = false;
    const transport = createPostMessageTransport({
      post: (message) => {
        // A reply can be ready after the tab was closed (the answer to a request that was still running): nobody is left to read it, and
        // touching the disposed panel would throw inside the request handler, where nothing catches it
        if (isDisposed) {
          return;
        }
        // The post can also be refused after the fact (the other process already let the webview go): dropped for the same reason
        void Promise.resolve(panel.webview.postMessage(message)).catch(() => undefined);
      },
      listen: (handler) => {
        const subscription = panel.webview.onDidReceiveMessage((message: unknown) => {
          // Only the page's requests are use (it never sends anything else, but a stray frame must not count)
          if (typeof message === "object" && message !== null && (message as { kind?: unknown }).kind === "request") {
            this.deps.onRequest?.();
          }
          handler(message);
        });
        return () => subscription.dispose();
      },
    });
    // The typed services object is a `ServiceMap` of async methods; `serveServices` never exposes anything else
    const stopServing = serveServices(this.deps.services as unknown as ServiceMap, transport);
    // `retainContextWhenHidden` keeps the page alive in a background tab, so without the gate every repository
    // change would make it fetch revisions and changes for a panel nobody sees (see event-gate.ts)
    const gate = createEventGate(
      () => panel.visible,
      (event) => publishEvent(transport, event.name, event.payload),
    );
    const stopEvents = this.deps.events.subscribe((event) => gate.offer(event));
    const focus = panel.onDidChangeViewState((change) => {
      this.deps.onFocusChanged(change.webviewPanel.active);
      // Shown again: one merged change brings the page up to date
      if (change.webviewPanel.visible) {
        gate.flush();
      }
    });
    this.deps.onFocusChanged(panel.active);

    panel.onDidDispose(() => {
      isDisposed = true;
      stopServing();
      stopEvents();
      focus.dispose();
      this.deps.onFocusChanged(false);
      this.panel = undefined;
    });
  }

  private html(webview: vscode.Webview): string {
    const dist = vscode.Uri.joinPath(this.deps.extensionUri, "dist", "webview");
    return buildWebviewHtml({
      cspSource: webview.cspSource,
      nonce: createNonce(),
      scriptUri: webview.asWebviewUri(vscode.Uri.joinPath(dist, "index.js")).toString(),
      styleUri: webview.asWebviewUri(vscode.Uri.joinPath(dist, "index.css")).toString(),
      title: "GitExt",
      initialState: { route: "browse" },
    });
  }
}
