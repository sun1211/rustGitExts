import type { LogContext } from "./redact.js";

export * from "./redact.js";

export type LogLevel = "debug" | "info" | "warn" | "error";

export interface LogEntry {
  readonly level: LogLevel;
  readonly message: string;
  readonly context: LogContext | undefined;
  readonly timestamp: number;
}

/** A destination for log entries (dev console, rotating file, crash breadcrumbs). Apps register these. */
export interface LogSink {
  write(entry: LogEntry): void;
}

/**
 * The log facade every layer of core uses instead of `console.*` (convention §13, forbidden
 * outside entry files). Construct one per app with `createLog(sinks)`; core code takes an instance
 * through its constructor, never a module-level singleton (convention §7 "no mutable module-level
 * state").
 */
export interface Log {
  debug(message: string, context?: LogContext): void;
  info(message: string, context?: LogContext): void;
  warn(message: string, context?: LogContext): void;
  error(message: string, context?: LogContext): void;
}

/** Builds a {@link Log} that fans every entry out to `sinks`, stamping level/message/context/time. */
export function createLog(sinks: readonly LogSink[]): Log {
  function write(level: LogLevel, message: string, context: LogContext | undefined): void {
    const entry: LogEntry = { level, message, context, timestamp: Date.now() };
    for (const sink of sinks) {
      sink.write(entry);
    }
  }
  return {
    debug: (message, context) => write("debug", message, context),
    info: (message, context) => write("info", message, context),
    warn: (message, context) => write("warn", message, context),
    error: (message, context) => write("error", message, context),
  };
}

/** A {@link Log} that discards everything — the default for tests that don't assert on logging. */
export const NULL_LOG: Log = {
  debug: () => undefined,
  info: () => undefined,
  warn: () => undefined,
  error: () => undefined,
};
