/** Script definitions (architect §4.3 `features/scripts`, Appendix D). Reduced from the original's full settings-XML `ScriptInfo` shape — the fields the desktop Scripts UI and `ScriptsService` need. */
import { z } from "zod";

/** `Before*` events can cancel the operation (architect Appendix D); `After*` and the menu-bar entry cannot. */
export const SCRIPT_EVENTS = [
  "BeforeCommit",
  "AfterCommit",
  "BeforePull",
  "AfterPull",
  "BeforePush",
  "AfterPush",
  "BeforeCheckout",
  "AfterCheckout",
  "BeforeMerge",
  "AfterMerge",
  "BeforeFetch",
  "AfterFetch",
  "ShowInUserMenuBar",
] as const;
export type ScriptEvent = (typeof SCRIPT_EVENTS)[number];

export const CANCELLABLE_SCRIPT_EVENTS: ReadonlySet<ScriptEvent> = new Set([
  "BeforeCommit",
  "BeforePull",
  "BeforePush",
  "BeforeCheckout",
  "BeforeMerge",
  "BeforeFetch",
]);

export function isCancellableScriptEvent(event: ScriptEvent): boolean {
  return CANCELLABLE_SCRIPT_EVENTS.has(event);
}

export const scriptDefinitionSchema = z.object({
  id: z.string(),
  name: z.string().min(1),
  /** The executable (`{token}`s allowed, same as `arguments`). */
  command: z.string().min(1),
  arguments: z.string().default(""),
  /** `undefined` = manual-run only (still listed in the Scripts UI, never auto-fires). */
  event: z.enum(SCRIPT_EVENTS).optional(),
  enabled: z.boolean().default(true),
  /** Convention §11.4: a script that runs on a `Before*` event can be destructive, so confirm by default. */
  askConfirmation: z.boolean().default(true),
  runInBackground: z.boolean().default(false),
});

export type ScriptDefinition = z.infer<typeof scriptDefinitionSchema>;

export function parseScriptDefinitions(json: string | undefined): readonly ScriptDefinition[] {
  if (json === undefined) {
    return [];
  }
  const parsed = z.array(scriptDefinitionSchema).safeParse(JSON.parse(json));
  return parsed.success ? parsed.data : [];
}

export function encodeScriptDefinitions(scripts: readonly ScriptDefinition[]): string {
  return JSON.stringify(scripts);
}
