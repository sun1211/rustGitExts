/**
 * `createRemoteServices<T>(transport)`: a typed client proxy. Every call becomes an `RpcRequest`;
 * the returned `Promise` resolves/rejects when the matching `RpcResponse` arrives. Works
 * identically over Electron IPC, a future WebSocket, or the in-process transport (architect §7.1).
 */
import type { RpcMessage, RpcResponse, Transport } from "./transport.js";

function isResponse(message: RpcMessage): message is RpcResponse {
  return message.kind === "response";
}

let requestCounter = 0;

export function createRemoteServices<T extends Record<string, (...args: never[]) => unknown>>(transport: Transport): T {
  const pending = new Map<string, { resolve: (value: unknown) => void; reject: (reason: unknown) => void }>();

  transport.onMessage((message) => {
    if (!isResponse(message)) {
      return;
    }
    const waiting = pending.get(message.id);
    if (waiting === undefined) {
      return;
    }
    pending.delete(message.id);
    if (message.error !== undefined) {
      waiting.reject(new Error(message.error.message));
    } else {
      waiting.resolve(message.result);
    }
  });

  return new Proxy(
    {},
    {
      get(_target, prop: string) {
        return (...args: unknown[]) =>
          new Promise((resolve, reject) => {
            requestCounter += 1;
            const id = `req-${requestCounter}`;
            pending.set(id, { resolve, reject });
            transport.send({ kind: "request", id, method: prop, params: args });
          });
      },
    },
  ) as T;
}

/** Subscribes to every pushed event frame (`repoChanged`, ...); `useRepo`/`useStatus` build on this. */
export function subscribeToEvents(transport: Transport, listener: (name: string, payload: unknown) => void) {
  return transport.onMessage((message) => {
    if (message.kind === "event") {
      listener(message.name, message.payload);
    }
  });
}
