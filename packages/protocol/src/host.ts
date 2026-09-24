/**
 * `serveServices(services, transport)`: dispatches incoming `RpcRequest`s to a plain object of
 * async methods and replies with `RpcResponse`. Original design intent: architect §4.3.
 */
import type { RpcRequest, Transport, Unsubscribe } from "./transport.js";

export type ServiceMethod = (...args: readonly unknown[]) => unknown;
export type ServiceMap = Readonly<Record<string, ServiceMethod>>;

function isRequest(message: { readonly kind: string }): message is RpcRequest {
  return message.kind === "request";
}

/** Every method call is awaited even if synchronous, so callers never need to special-case sync vs async. */
export function serveServices(services: ServiceMap, transport: Transport): Unsubscribe {
  return transport.onMessage((message) => {
    if (!isRequest(message)) {
      return;
    }
    void handleRequest(services, transport, message);
  });
}

async function handleRequest(services: ServiceMap, transport: Transport, request: RpcRequest): Promise<void> {
  const method = services[request.method];
  if (method === undefined) {
    transport.send({ kind: "response", id: request.id, error: { message: `Unknown method "${request.method}"` } });
    return;
  }
  try {
    const result = await method(...request.params);
    transport.send({ kind: "response", id: request.id, result });
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    transport.send({ kind: "response", id: request.id, error: { message } });
  }
}

/** Pushes a named event frame (e.g. `repoChanged`) to every client on `transport`. */
export function publishEvent(transport: Transport, name: string, payload: unknown): void {
  transport.send({ kind: "event", name, payload });
}
