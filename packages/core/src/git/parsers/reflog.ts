/** Parses `git reflog show -z <ref>` output. Original: reflog parsing in `GitModule`. */
import { tryParseObjectId, type ObjectId } from "../../domain/primitives.js";

export interface ReflogEntry {
  readonly objectId: ObjectId;
  readonly selector: string;
  readonly message: string;
}

const SELECTOR_PATTERN = /^([0-9a-f]{40,64}) (\S+@\{[^}]*\}): (.*)$/s;

export function parseReflogOutput(text: string): readonly ReflogEntry[] {
  const tokens = text.split("\0");
  if (tokens.length > 0 && tokens[tokens.length - 1] === "") {
    tokens.pop();
  }
  const entries: ReflogEntry[] = [];
  for (const token of tokens) {
    const match = SELECTOR_PATTERN.exec(token);
    if (match === null) {
      continue;
    }
    const [, sha, selector, message] = match;
    const objectId = tryParseObjectId(sha ?? "");
    if (objectId === undefined || selector === undefined) {
      continue;
    }
    entries.push({ objectId, selector, message: message ?? "" });
  }
  return entries;
}
