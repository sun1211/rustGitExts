/**
 * Builds the HTML of a GitExt webview (V3-01): a strict CSP (scripts only with the per-load nonce, no
 * `unsafe-inline`, no `unsafe-eval`, no remote origins), the bundled stylesheet and script, and the
 * initial state as an inert JSON block. Pure, so a test can assert the policy.
 */
export interface WebviewHtmlOptions {
  /** `webview.cspSource`: the origin VS Code serves local resources from. */
  readonly cspSource: string;
  readonly nonce: string;
  readonly scriptUri: string;
  readonly styleUri: string;
  readonly title: string;
  /** Anything JSON-serializable the webview needs before its first request (route, theme kind). */
  readonly initialState: unknown;
}

export function contentSecurityPolicy(cspSource: string, nonce: string): string {
  return [
    "default-src 'none'",
    // Styles come only from the bundled file; React sets element styles through the CSSOM, which this allows
    `style-src ${cspSource}`,
    `script-src 'nonce-${nonce}'`,
    `font-src ${cspSource}`,
    `img-src ${cspSource} data:`,
  ].join("; ");
}

/** A random value per page load; `crypto.randomUUID` is available in the extension host. */
export function createNonce(): string {
  return globalThis.crypto.randomUUID().replaceAll("-", "");
}

function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

/** JSON inside a `<script>` block must not be able to close it: `<` is escaped. */
export function serializeInitialState(state: unknown): string {
  return JSON.stringify(state).replaceAll("<", "\\u003c");
}

export function buildWebviewHtml(options: WebviewHtmlOptions): string {
  const csp = contentSecurityPolicy(options.cspSource, options.nonce);
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="${escapeHtml(csp)}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<link rel="stylesheet" href="${escapeHtml(options.styleUri)}">
<title>${escapeHtml(options.title)}</title>
</head>
<body>
<div id="root"></div>
<script type="application/json" id="gitext-initial-state" nonce="${options.nonce}">${serializeInitialState(options.initialState)}</script>
<script nonce="${options.nonce}" src="${escapeHtml(options.scriptUri)}"></script>
</body>
</html>`;
}
