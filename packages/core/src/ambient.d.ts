// Core compiles with `lib: ["ES2022"]` and `types: []` (no DOM, no Node types), so it
// cannot accidentally depend on a platform. The runtime globals it legitimately needs
// are declared here, one at a time, with the reason.

// Used to cancel git reads and operations ("latest request wins", convention §11.3).
declare class AbortController {
  readonly signal: AbortSignal;
  abort(reason?: unknown): void;
}
declare interface AbortSignal {
  readonly aborted: boolean;
  readonly reason: unknown;
  addEventListener(type: "abort", listener: () => void): void;
  removeEventListener(type: "abort", listener: () => void): void;
  throwIfAborted(): void;
}

// Used by TextCodec adapters and fixture byte handling; core never decodes bytes itself
// with a hard-coded UTF-8 (convention §7), but it needs the constructor types.
declare class TextEncoder {
  encode(input?: string): Uint8Array;
}
declare class TextDecoder {
  constructor(label?: string, options?: { fatal?: boolean });
  decode(input?: Uint8Array): string;
}

// Used to defer store notifications to a microtask without pulling in a Node/DOM timer type.
declare function queueMicrotask(callback: () => void): void;

// Used by debounce/interval logic in services (status monitor, cancellation timeouts).
// The return type is deliberately `unknown`: Node and DOM disagree on it, and core only
// ever passes the value back into clearTimeout/clearInterval, never inspects it.
declare function setTimeout(callback: () => void, ms?: number): unknown;
declare function clearTimeout(handle: unknown): void;
declare function setInterval(callback: () => void, ms?: number): unknown;
declare function clearInterval(handle: unknown): void;

// Structured-clone friendly byte arrays cross every core boundary (git bytes, protocol frames).
declare class Uint8Array {
  readonly length: number;
  readonly buffer: unknown;
  [index: number]: number;
  slice(start?: number, end?: number): Uint8Array;
  subarray(start?: number, end?: number): Uint8Array;
  set(array: ArrayLike<number>, offset?: number): void;
  [Symbol.iterator](): IterableIterator<number>;
  static from(data: ArrayLike<number> | Iterable<number>): Uint8Array;
}
