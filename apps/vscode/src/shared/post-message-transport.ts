/**
 * `PostMessageTransport` (V0-05): adapts a VS Code `postMessage` channel to `@gitext/protocol`'s
 * `Transport`, so `serveServices` / `createRemoteServices` run unchanged over a webview. The same
 * function serves both ends: the host passes `webview.postMessage` / `onDidReceiveMessage`, the
 * webview passes `acquireVsCodeApi().postMessage` / `window` message events.
 */
import type { RpcMessage, Transport } from "@gitext/protocol";

/** The two operations every side of a webview channel has. */
export interface MessagePort {
  post(message: unknown): void;
  /** Registers a handler for raw incoming data; returns a function that removes it. */
  listen(handler: (data: unknown) => void): () => void;
}

/** True for a well-formed protocol frame; anything else on the channel (other extensions, devtools) is ignored. */
export function isRpcMessage(data: unknown): data is RpcMessage {
  if (typeof data !== "object" || data === null) {
    return false;
  }
  const frame = data as {
    readonly kind?: unknown;
    readonly id?: unknown;
    readonly method?: unknown;
    readonly name?: unknown;
  };
  if (frame.kind === "request") {
    return typeof frame.id === "string" && typeof frame.method === "string";
  }
  if (frame.kind === "response") {
    return typeof frame.id === "string";
  }
  return frame.kind === "event" && typeof frame.name === "string";
}

export function createPostMessageTransport(port: MessagePort): Transport {
  return {
    send(message) {
      port.post(message);
    },
    onMessage(listener) {
      return port.listen((data) => {
        if (isRpcMessage(data)) {
          listener(data);
        }
      });
    },
  };
}
