/**
 * A small lexicon of the concepts commit messages are written about. Words of one concept are
 * near-synonyms in this domain (`fix`, `bug`, `patch`, `repair`; `retry`, `backoff`, `timeout`), so a
 * query written in one wording reaches a commit written in another. It is the built-in semantic
 * provider's source of meaning; a neural `EmbeddingProvider` replaces it where one is available.
 *
 * Words are base forms in lower case; `conceptsOf` also finds their inflections (`fixes`, `fixed`, `fixing`).
 */

/** concept id → its words. A word may belong to more than one concept. */
const CONCEPT_WORDS: Readonly<Record<string, readonly string[]>> = {
  fix: ["fix", "bug", "bugfix", "hotfix", "patch", "repair", "resolve", "correct", "defect", "regression", "workaround", "glitch", "mistake", "broken"],
  add: ["add", "introduce", "implement", "create", "new", "feature", "support", "enable", "include", "initial", "init"],
  remove: ["remove", "delete", "drop", "purge", "strip", "eliminate", "deprecate", "obsolete", "unused", "discard"],
  change: ["update", "upgrade", "bump", "change", "modify", "adjust", "tweak", "revise", "alter", "switch", "replace"],
  refactor: ["refactor", "restructure", "rework", "cleanup", "tidy", "simplify", "reorganize", "rename", "extract", "move", "split", "consolidate", "polish"],
  performance: ["perf", "performance", "optimize", "optimise", "speed", "fast", "faster", "slow", "latency", "cache", "throughput", "memory", "efficient", "lazy", "bottleneck", "scalability"],
  docs: ["doc", "docs", "documentation", "readme", "comment", "changelog", "guide", "typo", "tutorial", "example", "explain"],
  test: ["test", "testing", "spec", "e2e", "unit", "coverage", "assert", "mock", "fixture", "flaky", "integration"],
  build: ["build", "ci", "pipeline", "workflow", "deploy", "release", "package", "bundle", "compile", "publish", "docker", "installer", "version", "ship"],
  resilience: ["retry", "backoff", "timeout", "reconnect", "resilient", "resilience", "fallback", "recover", "recovery", "rerun", "reliability", "robust"],
  security: ["security", "vulnerability", "cve", "auth", "authentication", "authorization", "login", "token", "credential", "password", "permission", "secure", "xss", "csrf", "sanitize", "encrypt", "secret", "ssl", "tls"],
  revert: ["revert", "rollback", "undo", "restore", "reset", "backout"],
  merge: ["merge", "rebase", "conflict", "cherry-pick", "integrate", "squash"],
  ui: ["ui", "ux", "style", "css", "layout", "theme", "color", "colour", "design", "button", "dialog", "icon", "view", "render", "display", "screen", "window", "toolbar", "menu", "panel", "font"],
  config: ["config", "configuration", "settings", "setting", "option", "flag", "env", "environment", "preference", "default", "customize"],
  dependency: ["dependency", "deps", "library", "lib", "module", "vendor", "npm", "pnpm", "yarn", "lockfile"],
  logging: ["log", "logging", "trace", "debug", "telemetry", "metric", "diagnostic", "monitor", "observability", "verbose"],
  data: ["db", "database", "sql", "query", "schema", "migration", "index", "table", "storage", "persist", "store"],
  git: ["branch", "tag", "commit", "checkout", "stash", "fetch", "pull", "push", "remote", "clone", "repository", "repo", "history", "blame", "diff"],
  search: ["search", "find", "filter", "lookup", "match", "grep", "locate", "discover"],
  error: ["error", "exception", "throw", "catch", "panic", "failure", "fail", "handle", "validate", "guard"],
  network: ["network", "http", "https", "request", "response", "api", "endpoint", "socket", "websocket", "url", "server", "client"],
  i18n: ["i18n", "translation", "locale", "language", "localization", "l10n", "translate"],
  accessibility: ["accessibility", "a11y", "aria", "screenreader", "keyboard", "focus"],
  platform: ["windows", "mac", "macos", "linux", "darwin", "win32", "platform", "cross-platform"],
  concurrency: ["async", "await", "promise", "concurrency", "thread", "race", "deadlock", "lock", "mutex", "parallel", "queue", "worker", "debounce"],
  file: ["file", "directory", "folder", "path", "filesystem", "fs", "read", "write"],
  format: ["format", "lint", "prettier", "eslint", "whitespace", "indent", "style"],
};

/** word → the concepts it belongs to, built once from `CONCEPT_WORDS`. */
const CONCEPTS_BY_WORD: ReadonlyMap<string, readonly string[]> = buildWordIndex();

function buildWordIndex(): ReadonlyMap<string, readonly string[]> {
  const index = new Map<string, string[]>();
  for (const [concept, words] of Object.entries(CONCEPT_WORDS)) {
    for (const word of words) {
      const list = index.get(word);
      if (list === undefined) {
        index.set(word, [concept]);
      } else {
        list.push(concept);
      }
    }
  }
  return index;
}

/** The base forms an inflected word may come from: `fixes` → `fix`, `retried` → `retry`, `fixing` → `fix`. */
function baseForms(word: string): string[] {
  const forms: string[] = [];
  if (word.endsWith("ies") && word.length > 4) {
    forms.push(`${word.slice(0, -3)}y`);
  }
  if (word.endsWith("ied") && word.length > 4) {
    forms.push(`${word.slice(0, -3)}y`);
  }
  if (word.endsWith("es") && word.length > 3) {
    forms.push(word.slice(0, -2));
  }
  if (word.endsWith("s") && word.length > 3) {
    forms.push(word.slice(0, -1));
  }
  if (word.endsWith("ed") && word.length > 4) {
    // `removed` → `remove`, `fixed` → `fix`, `stopped` → `stop`
    forms.push(word.slice(0, -1), word.slice(0, -2));
  }
  if (word.endsWith("ing") && word.length > 5) {
    // `fixing` → `fix`, `removing` → `remove`
    forms.push(word.slice(0, -3), `${word.slice(0, -3)}e`);
  }
  return forms;
}

/** The concepts `word` (lower case) stands for, directly or through its inflection; empty when it is not in the lexicon. */
export function conceptsOf(word: string): readonly string[] {
  const direct = CONCEPTS_BY_WORD.get(word);
  if (direct !== undefined) {
    return direct;
  }
  for (const form of baseForms(word)) {
    const found = CONCEPTS_BY_WORD.get(form);
    if (found !== undefined) {
      return found;
    }
  }
  return [];
}
