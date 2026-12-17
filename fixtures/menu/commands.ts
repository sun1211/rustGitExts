/** Every hotkey command id, in `$SRC` order, for the menu exporter. */
import { COMMANDS_BY_SCOPE, HOTKEY_SCOPES } from "../../packages/core/src/features/hotkeys/commands.js";
import type { HotkeyCommand } from "../../packages/core/src/features/hotkeys/commands.js";

export const HOTKEY_COMMANDS_FOR_EXPORT: readonly HotkeyCommand[] = HOTKEY_SCOPES.flatMap((scope) => [...COMMANDS_BY_SCOPE[scope]]);
