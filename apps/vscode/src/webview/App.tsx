/** Webview root: provides the runtime and mounts the Browse screen. */
import type { ReactElement } from "react";
import { BrowsePanel } from "./browse/BrowsePanel.js";
import { RuntimeContext, type WebviewRuntime } from "./runtime.js";

function renderBrowse(now: (() => Date) | undefined): ReactElement {
  // `now` is only passed by tests, to pin relative dates
  return now === undefined ? <BrowsePanel /> : <BrowsePanel now={now} />;
}

export function App(props: { readonly runtime: WebviewRuntime; readonly now?: () => Date }): ReactElement {
  return <RuntimeContext.Provider value={props.runtime}>{renderBrowse(props.now)}</RuntimeContext.Provider>;
}
