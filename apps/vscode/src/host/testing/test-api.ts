/**
 * What an end-to-end run may ask the extension (convention §15: test hooks are designed in, not patched in). `activate`
 * returns this object only when the run sets `GITEXT_E2E=1`; in a user's window the extension exports nothing.
 * Everything here is read-only state: the driver acts through VS Code commands, like a user does.
 */
import type { BrowseStateModel } from "../../shared/service-contract.js";

/** One repository the extension knows. */
export interface TestRepository {
  readonly path: string;
  readonly name: string;
}

/** The text each GitExt status bar item shows now; `undefined` while the item is hidden. */
export interface TestStatusBar {
  readonly branch: string | undefined;
  readonly operation: string | undefined;
}

export interface GitExtTestApi {
  /** Repositories found by discovery (and the ones opened by hand), in list order. */
  repositories(): readonly TestRepository[];
  /** The repository the Browse panel, status bar and palette commands act on. */
  activeRepository(): string | undefined;
  /** Whether the Browse webview panel exists in this window. */
  browseOpen(): boolean;
  /** The model last published to the webview, status bar and tree (`undefined` before the first one). */
  browseState(): BrowseStateModel | undefined;
  /** The Browse grid's selection, primary first: what palette commands act on. */
  selection(): readonly string[];
  statusBar(): TestStatusBar;
  /** Every context key the extension set, by name (`gitext.hasRepo`, `gitext.repoState`…). */
  contextKeys(): Readonly<Record<string, unknown>>;
  /** The most recent lines written to the GitExt output channel. */
  logLines(): readonly string[];
  /** URLs the webview asked the host to open; a test run records them instead of starting a browser. */
  openedUrls(): readonly string[];
}
