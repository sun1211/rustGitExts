/**
 * The wire types every transport carries (architect §4.3 `@gitext/protocol`). A reduced version of
 * the planned design: JSON-RPC-shaped request/response for service calls, plus a push "event"
 * frame for store-style updates (`repoChanged`, `onOutput`, ...). The full design additionally
 * validates every payload with a zod schema per method; that per-method schema registry is future
 * work (this still keeps the one hard rule: no raw argv, shell, or arbitrary file access crosses
 * the wire — every frame names a service method, never a command to run).
 */

export interface RpcRequest {
  readonly kind: "request";
  readonly id: string;
  readonly method: string;
  readonly params: readonly unknown[];
}

export interface RpcResponse {
  readonly kind: "response";
  readonly id: string;
  readonly result?: unknown;
  readonly error?: { readonly message: string };
}

export interface RpcEvent {
  readonly kind: "event";
  readonly name: string;
  readonly payload: unknown;
}

export type RpcMessage = RpcRequest | RpcResponse | RpcEvent;

export type Unsubscribe = () => void;

/** Electron IPC now, WebSocket later (architect §6.1-§6.2) — both just need to move `RpcMessage`s. */
export interface Transport {
  send(message: RpcMessage): void;
  onMessage(listener: (message: RpcMessage) => void): Unsubscribe;
}
