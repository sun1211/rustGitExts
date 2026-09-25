/** Turns a `ScriptDefinition` + `ScriptContext` into a ready-to-launch command (architect §4.3 `features/scripts`). */
import type { ScriptDefinition } from "./schema.js";
import { substituteScriptTokens, type ScriptContext } from "./tokens.js";

export interface ScriptExecutionPlan {
  readonly command: string;
  readonly args: readonly string[];
  readonly cwd: string;
}

/** Splits a token-substituted argument string into argv, honoring `"double quoted"` segments (a script author's `-m "{sSubject}"` shouldn't split on the substituted spaces). */
export function splitScriptArguments(text: string): readonly string[] {
  const args: string[] = [];
  const pattern = /"([^"]*)"|(\S+)/g;
  for (const match of text.matchAll(pattern)) {
    const value = match[1] ?? match[2];
    if (value !== undefined && value.length > 0) {
      args.push(value);
    }
  }
  return args;
}

/** Substitutes tokens in `script.command`/`script.arguments`, then splits the arguments into argv. */
export async function buildScriptExecutionPlan(script: ScriptDefinition, ctx: ScriptContext): Promise<ScriptExecutionPlan> {
  const command = await substituteScriptTokens(script.command, ctx);
  const argsText = await substituteScriptTokens(script.arguments, ctx);
  return { command, args: splitScriptArguments(argsText), cwd: ctx.workingDir };
}
