/**
 * Keeps a copy of what is written to the GitExt output channel, so an end-to-end run can check that the channel
 * never holds a secret or repository content (convention §13). VS Code offers no way to read a channel back, so the
 * channel the host uses is wrapped: every write still reaches the real channel, and a bounded copy is kept here.
 */
import type * as vscode from "vscode";

/** The most lines kept: a run reads the recent past, and the copy must not grow without bound. */
const MAX_LINES = 1000;

/** The channel methods that write text; the first argument is the text (`error` may pass an `Error`). */
const WRITERS = new Set<string | symbol>(["append", "appendLine", "trace", "debug", "info", "warn", "error"]);

export interface RecordedOutput {
  /** Behaves exactly like the wrapped channel. */
  readonly channel: vscode.LogOutputChannel;
  /** The lines written so far (oldest first), at most `MAX_LINES`. */
  readonly lines: () => readonly string[];
}

export function recordOutput(channel: vscode.LogOutputChannel): RecordedOutput {
  const recorded: string[] = [];
  const keep = (value: unknown): void => {
    // `append` writes without a newline: a copy per call is still the right unit for a text search
    recorded.push(value instanceof Error ? value.message : String(value));
    if (recorded.length > MAX_LINES) {
      recorded.shift();
    }
  };
  const proxy = new Proxy(channel, {
    get(target, property) {
      // Methods are bound to the real channel: VS Code's channel keeps its state on `this`
      const member: unknown = Reflect.get(target, property, target);
      if (typeof member !== "function") {
        return member;
      }
      const method = member.bind(target) as (...args: unknown[]) => unknown;
      if (!WRITERS.has(property)) {
        return method;
      }
      return (...args: unknown[]): unknown => {
        keep(args[0]);
        return method(...args);
      };
    },
  });
  return { channel: proxy, lines: () => [...recorded] };
}
