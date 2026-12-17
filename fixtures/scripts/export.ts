/**
 * Exports `$SRC` scripts results to `fixtures/scripts/cases.json` (P2-04).
 * Run from `packages/core`:  pnpm exec vite-node ../../fixtures/scripts/export.ts
 * `splits`: argument texts -> splitScriptArguments; `substitutions`: seeded random templates x contexts ->
 * substituteScriptTokens (UserInput answered by a fixed function); `plans`: scripts x contexts -> the execution plan;
 * `parses`: stored texts -> parseScriptDefinitions + encode. Left out on purpose (the Rust port differs, see
 * libs/scripts-model unit tests): context values holding `$`, `{` or `}`, and token names that are JS object members.
 */
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { buildScriptExecutionPlan, splitScriptArguments } from "../../packages/core/src/features/scripts/execution.js";
import { SCRIPT_EVENTS, isCancellableScriptEvent } from "../../packages/core/src/features/scripts/events.js";
import { encodeScriptDefinitions, parseScriptDefinitions } from "../../packages/core/src/features/scripts/schema.js";
import { substituteScriptTokens, type ScriptContext, type ScriptRevisionContext } from "../../packages/core/src/features/scripts/tokens.js";

const here = dirname(fileURLToPath(import.meta.url));

function prng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const random = prng(2026);
const int = (n: number): number => Math.floor(random() * n);
const pick = <T>(items: readonly T[]): T => items[int(items.length)] as T;

const WORDS = ["", "a", "main", "feature/x", "Zoë Ünï", "проект", "😀", "with space", "tab\there", "line\nbreak", "quote\"d", "it's", "back\\slash", "a=b", "x y z", "  padded  "];
const maybe = (): string | undefined => (random() < 0.4 ? undefined : pick(WORDS));
function revision(): ScriptRevisionContext {
  const base = { hash: pick(WORDS), subject: pick(WORDS), message: pick(WORDS), author: pick(WORDS), committer: pick(WORDS), authorDate: pick(WORDS), commitDate: pick(WORDS) };
  const optional = { tag: maybe(), branch: maybe(), localBranch: maybe(), remoteBranch: maybe(), remoteBranchName: maybe(), remote: maybe(), remoteUrl: maybe(), remotePathFromUrl: maybe() };
  const out: Record<string, string> = { ...base };
  for (const [key, value] of Object.entries(optional)) if (value !== undefined) out[key] = value;
  return out as unknown as ScriptRevisionContext;
}
function context(): Record<string, unknown> {
  const ctx: Record<string, unknown> = { workingDir: pick(WORDS), repoName: pick(WORDS) };
  if (random() < 0.7) ctx.selected = revision();
  if (random() < 0.7) ctx.current = revision();
  if (random() < 0.5) ctx.selectedHashes = Array.from({ length: int(4) }, () => pick(WORDS));
  if (random() < 0.5) ctx.userFiles = Array.from({ length: int(4) }, () => pick(WORDS));
  if (random() < 0.4) ctx.pluginName = pick(WORDS);
  return ctx;
}

const SUFFIXES = ["Hash", "Tag", "Branch", "LocalBranch", "RemoteBranch", "RemoteBranchName", "Subject", "Message", "Author", "Committer", "AuthorDate", "CommitDate"];
const TOKENS = [
  ...SUFFIXES.flatMap((s) => [`s${s}`, `c${s}`]),
  "sHashes", "sRemote", "sRemoteUrl", "sRemotePathFromUrl", "cDefaultRemote", "cDefaultRemoteUrl", "cDefaultRemotePathFromUrl",
  "WorkingDir", "RepoName", "UserFiles", "plugin.name",
  "notAToken", "sNothing", "cNothing", "s", "c", "S", "sHASH", "UserInput", "plugin", " ", "sHash ", "WorkingDir/",
  "UserInput:Label=default", "UserInput:Tag name=v1.0", "UserInput:a=b=c", "UserInput:=x", "UserInput:noequals", "UserInput:L=", "UserInput:Zoë=😀",
];
const LITERALS = ["", " ", "  ", "-m ", "\"", "'", "text", "/path/", " --flag=", "{", "}", "{}", "{ }", "{{", "}}", "é", "😀", "\n", "\t", "a\"b", "\\"];
function template(): string {
  return Array.from({ length: 1 + int(7) }, () => (random() < 0.55 ? `{${pick(TOKENS)}}` : pick(LITERALS))).join("");
}

const answer = async (label: string, defaultValue: string): Promise<string> => `<${label}|${defaultValue}>`;

const substitutions: { template: string; context: Record<string, unknown>; prompt: boolean; result: string }[] = [];
for (let i = 0; i < 600; i += 1) {
  const ctx = context();
  const text = template();
  const prompt = random() < 0.5;
  const real: ScriptContext = { ...(ctx as unknown as ScriptContext), ...(prompt ? { promptUserInput: answer } : {}) };
  substitutions.push({ template: text, context: ctx, prompt, result: await substituteScriptTokens(text, real) });
}

const ARGS = ["", "   ", "a b c", "commit -m \"fix the thing\"", "\"abc def", "a\"b c\" d", "\"\" x \"\"", "\"a\"\"b\"", "--path=\"/tmp/dir x\"", "\"C:\\Users\\Zoë Ünï\\repo\" 😀\u00a0end", "\t a\tb \n c ", "\"a\nb\"", "x\u2028y", "\ufefffoo bar", "a\u0085b", "\"", "\"\"", "a \"", "\" a\" \"b \"", "'single quoted'", "é 😀"];
const splits = [...ARGS, ...Array.from({ length: 300 }, () => Array.from({ length: 1 + int(6) }, () => pick(LITERALS.concat(WORDS, ["a b", "\"x y\""]))).join(pick(["", " ", "  "])))].map((text) => ({ text, args: splitScriptArguments(text) }));

const plans: unknown[] = [];
for (let i = 0; i < 200; i += 1) {
  const script = { id: "1", name: "n", command: template(), arguments: template(), event: undefined, enabled: true, askConfirmation: true, runInBackground: false };
  const ctx = context();
  const real: ScriptContext = { ...(ctx as unknown as ScriptContext), promptUserInput: answer };
  plans.push({ script: { command: script.command, arguments: script.arguments }, context: ctx, plan: await buildScriptExecutionPlan(script, real) });
}

const validScript = (): Record<string, unknown> => {
  const script: Record<string, unknown> = { id: pick(["1", "x", "é"]), name: pick(["n", "Zoë", "x y"]), command: pick(["echo", "/bin/ls", "C:\\tools\\a.exe"]) };
  if (random() < 0.5) script.arguments = pick(["", "a b", "\"{sHash}\""]);
  if (random() < 0.5) script.event = pick(SCRIPT_EVENTS);
  if (random() < 0.5) script.enabled = random() < 0.5;
  if (random() < 0.5) script.askConfirmation = random() < 0.5;
  if (random() < 0.5) script.runInBackground = random() < 0.5;
  return script;
};
const parseTexts: (string | undefined)[] = [undefined, "[]", "{}", "null", "5", "[{", "", ...Array.from({ length: 60 }, () => JSON.stringify(Array.from({ length: int(5) }, validScript)))];
const invalidEntries: unknown[] = [{ id: "1", name: "", command: "a" }, { id: "1", name: "n", command: "" }, { id: "1", name: "n", command: "a", event: "Nope" }, { id: "1", name: "n", command: "a", enabled: "yes" }, { id: "1", name: "n", command: "a", arguments: null }, { name: "n", command: "a" }, 5, null, "x", []];
for (const bad of invalidEntries) parseTexts.push(JSON.stringify([validScript(), bad]));
const parses = parseTexts.map((text) => {
  try {
    const parsed = parseScriptDefinitions(text);
    return { text: text ?? null, parsed: JSON.parse(JSON.stringify(parsed)) as unknown, encoded: encodeScriptDefinitions(parsed) };
  } catch {
    return { text: text ?? null, parsed: "throws", encoded: "throws" };
  }
});

const events = SCRIPT_EVENTS.map((event) => ({ event, cancellable: isCancellableScriptEvent(event) }));
writeFileSync(join(here, "cases.json"), JSON.stringify({ splits, substitutions, plans, parses, events }));
console.log(`splits=${splits.length} substitutions=${substitutions.length} plans=${plans.length} parses=${parses.length}`);
