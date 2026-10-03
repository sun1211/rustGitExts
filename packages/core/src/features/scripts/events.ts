/**
 * Script trigger events (architect Appendix D). Kept apart from `schema.ts` on purpose: the
 * renderer only needs this list (the Scripts settings page), and importing it from the zod schema
 * module would drag all of zod into the renderer bundle, since bundlers keep a module's top-level
 * `z.object(...)` call even when its result is unused.
 */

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
