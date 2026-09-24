/**
 * A `Transport` pair wired directly together in-process: useful for tests, and for any app that
 * composes services and UI in the same process without a real IPC boundary (e.g. mobile's local
 * isogit repos, architect §6.4).
 */
import type { RpcMessage, Transport, Unsubscribe } from "./transport.js";

class DirectTransport implements Transport {
  private peer: DirectTransport | undefined;
  private readonly listeners = new Set<(message: RpcMessage) => void>();

  connect(peer: DirectTransport): void {
    this.peer = peer;
  }

  send(message: RpcMessage): void {
    // Deliver asynchronously so callers can't accidentally rely on synchronous request/response
    // timing that a real IPC/WebSocket transport would never give them.
    queueMicrotask(() => this.peer?.deliver(message));
  }

  private deliver(message: RpcMessage): void {
    for (const listener of this.listeners) {
      listener(message);
    }
  }

  onMessage(listener: (message: RpcMessage) => void): Unsubscribe {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }
}

export function createInProcessTransportPair(): readonly [Transport, Transport] {
  const a = new DirectTransport();
  const b = new DirectTransport();
  a.connect(b);
  b.connect(a);
  return [a, b];
}
