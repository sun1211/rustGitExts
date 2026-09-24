/** `Clock` and a rotating-file-free `LogSink` for desktop/agent (architect §4.4). */
import { appendFileSync, mkdirSync } from "node:fs";
import { dirname } from "node:path";
import type { Clock } from "@gitext/core/interfaces";
import type { LogEntry, LogSink } from "@gitext/core/log";

export const nodeClock: Clock = { now: () => Date.now() };

/**
 * Appends one JSON line per entry to `filePath`. Rotation is left to the OS/log-shipping setup for
 * now (a future NODE task can add size-based rotation if it proves necessary).
 */
export class FileLogSink implements LogSink {
  private readonly filePath: string;

  constructor(filePath: string) {
    this.filePath = filePath;
    mkdirSync(dirname(filePath), { recursive: true });
  }

  write(entry: LogEntry): void {
    appendFileSync(this.filePath, `${JSON.stringify(entry)}\n`, "utf8");
  }
}

/** A `LogSink` that writes to the dev console — for the entry-file exception in convention §13. */
export const consoleLogSink: LogSink = {
  write(entry: LogEntry): void {
    // eslint-disable-next-line no-console -- this is the one sanctioned console sink (convention §13)
    console.log(`[${entry.level}] ${entry.message}`, entry.context ?? {});
  },
};
