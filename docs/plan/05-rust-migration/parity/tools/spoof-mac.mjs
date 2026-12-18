import { appendFileSync } from "node:fs";
const log = (m) => appendFileSync("/tmp/spoof.log", m + "\n");
const show = (e) => String(e && e.stack) + " | " + String(e && e.message) + " | " + String(e);
const real = process.platform;
// Only the app's own code sees "darwin"; Electron internals keep the real platform (screenshot capture only).
Object.defineProperty(process, "platform", { get: () => ((new Error().stack ?? "").split("\n")[2] ?? "").includes("dist/main/index.mjs") ? "darwin" : real });
process.on("uncaughtException", (e) => log("UNCAUGHT " + show(e)));
process.on("unhandledRejection", (e) => log("REJECT " + show(e)));
await import("./index.mjs");
