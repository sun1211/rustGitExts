/**
 * The webview's connection to the host: a typed `VsCodeServices` client over the protocol, a way to
 * subscribe to host events, and the `getState/setState` store VS Code keeps across hides and reloads.
 * Built from a `Transport` so tests run the whole UI over an in-process transport pair.
 */
import { createContext, useContext } from "react";
import { createRemoteServices, subscribeToEvents, type Transport } from "@gitext/protocol";
import { createPostMessageTransport } from "../shared/post-message-transport.js";
import type { VsCodeServices } from "../shared/service-contract.js";

export interface StateStore {
  get(): unknown;
  set(state: unknown): void;
}

export interface WebviewRuntime {
  readonly services: VsCodeServices;
  /** Subscribes to one named host event; returns the unsubscribe. */
  onEvent(name: string, handler: (payload: unknown) => void): () => void;
  readonly store: StateStore;
}

export function createRuntime(transport: Transport, store: StateStore): WebviewRuntime {
  return {
    services: createRemoteServices<VsCodeServices>(transport),
    onEvent: (name, handler) =>
      subscribeToEvents(transport, (eventName, payload) =>
        eventName === name ? handler(payload) : undefined,
      ),
    store,
  };
}

/** What `acquireVsCodeApi()` returns (the subset used here). */
export interface VsCodeApi {
  postMessage(message: unknown): void;
  getState(): unknown;
  setState(state: unknown): void;
}

declare function acquireVsCodeApi(): VsCodeApi;

/** Production wiring: `acquireVsCodeApi` (callable once per page) and `window` message events. */
export function createVsCodeRuntime(
  api: VsCodeApi = acquireVsCodeApi(),
  target: Window = window,
): WebviewRuntime {
  const transport = createPostMessageTransport({
    post: (message) => api.postMessage(message),
    listen: (handler) => {
      const listener = (event: MessageEvent): void => handler(event.data);
      target.addEventListener("message", listener);
      return () => target.removeEventListener("message", listener);
    },
  });
  return createRuntime(transport, { get: () => api.getState(), set: (state) => api.setState(state) });
}

export const RuntimeContext = createContext<WebviewRuntime | undefined>(undefined);

export function useRuntime(): WebviewRuntime {
  const runtime = useContext(RuntimeContext);
  if (runtime === undefined) {
    throw new Error("useRuntime must be used inside a RuntimeContext provider");
  }
  return runtime;
}
