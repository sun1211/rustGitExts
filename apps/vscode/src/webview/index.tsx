/** Webview entry (bundled to dist/webview/index.js): wires theme, runtime and React. */
import { createRoot } from "react-dom/client";
import { App } from "./App.js";
import { createVsCodeRuntime } from "./runtime.js";
import { bindTheme } from "./theme.js";
import "./design.css";
import "./vscode.css";

bindTheme(document.body, document.documentElement);
const container = document.getElementById("root");
if (container !== null) {
  createRoot(container).render(<App runtime={createVsCodeRuntime()} />);
}
